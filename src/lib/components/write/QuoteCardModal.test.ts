import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import { tick } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { PublishQuoteLinkOutcome } from '../../ipc/types/PublishQuoteLinkOutcome';
import '../../test/dom';
import { publishCapabilities } from '../../publish/capabilities.svelte';
import { settings } from '../../stores/settings.svelte';
import { ui } from '../../stores/ui.svelte';
import QuoteCardModal from './QuoteCardModal.svelte';

vi.mock('../../quoteCard/render', async (orig) => {
  const actual = await orig<typeof import('../../quoteCard/render')>();
  return {
    ...actual,
    renderQuoteCardCanvas: vi.fn().mockResolvedValue(undefined),
  };
});

beforeEach(() => {
  ui.reset();
  publishCapabilities.reset();
  settings.set('quoteCardTheme', 'paper');
  settings.set('quoteCardColophon', false);
  Object.defineProperty(navigator, 'clipboard', {
    configurable: true,
    value: { writeText: vi.fn().mockResolvedValue(undefined) },
  });
});

afterEach(() => {
  cleanup();
  publishCapabilities.reset();
  ui.reset();
});

describe('QuoteCardModal hosted quote link UX', () => {
  it('hides hosted link controls when the active chapter is not published', async () => {
    ui.openQuoteCard('The lamp went out.', null, 'doc_1');
    render(QuoteCardModal, { props: { open: true, onclose: vi.fn() } });
    await tick();

    expect(screen.queryByTestId('quote-card-link-section')).toBeNull();
    expect(screen.queryByTestId('quote-card-share-link')).toBeNull();
    expect(screen.getByTestId('quote-card-save')).toBeTruthy();
  });

  it('shows opt-in Share quote link, enforces 600-char limit without disabling PNG export, and handles create/revoke', async () => {
    const createMock = vi.fn().mockResolvedValue({
      kind: 'created',
      result: {
        reused: false,
        item: {
          quote_id: 'aaaaaaaaaaaaaaaaaaaaaaaaaa',
          node_id: 'ch_1',
          theme_id: 'paper',
          quote_text: 'The lamp went out.',
          show_colophon: true,
          url: 'https://demo.kalem.page/q/aaaaaaaaaaaaaaaaaaaaaaaaaa',
          image_url: 'https://demo.kalem.page/_quotes/aaaaaaaaaaaaaaaaaaaaaaaaaa.png',
          chapter_url: 'https://demo.kalem.page/c/ch_1',
          created_at: 100,
          updated_at: 100,
        },
      },
    });
    const deleteMock = vi.fn().mockResolvedValue({ kind: 'deleted' });

    publishCapabilities.enabled = true;
    publishCapabilities.linked = true;
    publishCapabilities.quoteTarget = (docId) =>
      docId === 'doc_1'
        ? { slug: 'demo', nodeId: 'ch_1', isFree: true, customDomain: null }
        : null;
    publishCapabilities.createQuoteLink = createMock;
    publishCapabilities.deleteQuoteLink = deleteMock;

    ui.openQuoteCard('The lamp went out.', null, 'doc_1');
    render(QuoteCardModal, { props: { open: true, onclose: vi.fn() } });
    await tick();

    const shareBtn = screen.getByTestId('quote-card-share-link') as HTMLButtonElement;
    expect(shareBtn.disabled).toBe(false);
    expect(screen.getByTestId('quote-card-link-section').textContent).toContain('demo.kalem.page');

    await fireEvent.click(shareBtn);
    await tick();
    await Promise.resolve();
    await tick();

    expect(createMock).toHaveBeenCalledWith({
      doc_id: 'doc_1',
      quote_text: 'The lamp went out.',
      theme_id: 'paper',
      show_colophon: false,
    });
    expect(screen.getByTestId('quote-card-link-url').textContent?.trim()).toBe(
      'https://demo.kalem.page/q/aaaaaaaaaaaaaaaaaaaaaaaaaa',
    );

    await fireEvent.click(screen.getByTestId('quote-card-link-revoke'));
    await tick();
    await Promise.resolve();
    await tick();

    expect(deleteMock).toHaveBeenCalledWith('aaaaaaaaaaaaaaaaaaaaaaaaaa');
    expect(screen.queryByTestId('quote-card-link-result')).toBeNull();

    const textarea = screen.getByTestId('quote-card-text') as HTMLTextAreaElement;
    await fireEvent.input(textarea, { target: { value: 'x'.repeat(601) } });
    await tick();

    expect(screen.getByTestId('quote-card-link-limit')).toBeTruthy();
    expect((screen.getByTestId('quote-card-share-link') as HTMLButtonElement).disabled).toBe(true);
    expect((screen.getByTestId('quote-card-save') as HTMLButtonElement).disabled).toBe(false);
  });

  it('keeps newly created link visible without auto-copying when text changes in flight, and notifies if closed in flight', async () => {
    const writeText = vi.fn(async () => {});
    Object.defineProperty(navigator, 'clipboard', {
      configurable: true,
      value: { writeText },
    });
    const toastSpy = vi.spyOn(ui, 'toast');

    let resolveCreate: ((v: PublishQuoteLinkOutcome) => void) | null = null;
    publishCapabilities.enabled = true;
    publishCapabilities.linked = true;
    publishCapabilities.quoteTarget = () => ({ slug: 'demo', nodeId: 'ch_1', isFree: false, customDomain: null });
    publishCapabilities.createQuoteLink = () =>
      new Promise<PublishQuoteLinkOutcome>((resolve) => {
        resolveCreate = resolve;
      });

    ui.openQuoteCard('A quiet harbour.', null, 'doc_1');
    const { rerender } = render(QuoteCardModal, { props: { open: true, onclose: vi.fn() } });
    await tick();

    await fireEvent.click(screen.getByTestId('quote-card-share-link'));
    await tick();
    expect((screen.getByTestId('quote-card-share-link') as HTMLButtonElement).disabled).toBe(true);

    const textarea = screen.getByTestId('quote-card-text') as HTMLTextAreaElement;
    await fireEvent.input(textarea, { target: { value: 'A different passage.' } });
    await tick();

    const resolve1 = resolveCreate as ((v: PublishQuoteLinkOutcome) => void) | null;
    resolve1?.({
      kind: 'created',
      result: {
        reused: false,
        item: {
          quote_id: 'bbbbbbbbbbbbbbbbbbbbbbbbba',
          node_id: 'ch_1',
          theme_id: 'paper',
          quote_text: 'A quiet harbour.',
          show_colophon: false,
          url: 'https://demo.kalem.page/q/bbbbbbbbbbbbbbbbbbbbbbbbba',
          image_url: 'https://demo.kalem.page/_quotes/bbbbbbbbbbbbbbbbbbbbbbbbba.png',
          chapter_url: 'https://demo.kalem.page/c/ch_1',
          created_at: 100,
          updated_at: 100,
        },
      },
    });
    await tick();
    await Promise.resolve();
    await tick();

    expect(screen.getByTestId('quote-card-link-result')).toBeTruthy();
    expect(screen.getByTestId('quote-card-link-stale')).toBeTruthy();
    expect(screen.getByTestId('quote-card-link-revoke')).toBeTruthy();
    expect(writeText).not.toHaveBeenCalled();

    let resolveCreate2: ((v: PublishQuoteLinkOutcome) => void) | null = null;
    publishCapabilities.createQuoteLink = () =>
      new Promise<PublishQuoteLinkOutcome>((resolve) => {
        resolveCreate2 = resolve;
      });
    await fireEvent.click(screen.getByTestId('quote-card-share-link'));
    await tick();
    expect((screen.getByTestId('quote-card-link-revoke') as HTMLButtonElement).disabled).toBe(true);
    await rerender({ open: false, onclose: vi.fn() });
    await tick();
    const resolve2 = resolveCreate2 as ((v: PublishQuoteLinkOutcome) => void) | null;
    resolve2?.({
      kind: 'created',
      result: {
        reused: false,
        item: {
          quote_id: 'ccccccccccccccccccccccccca',
          node_id: 'ch_1',
          theme_id: 'paper',
          quote_text: 'A different passage.',
          show_colophon: false,
          url: 'https://demo.kalem.page/q/ccccccccccccccccccccccccca',
          image_url: 'https://demo.kalem.page/_quotes/ccccccccccccccccccccccccca.png',
          chapter_url: 'https://demo.kalem.page/c/ch_1',
          created_at: 101,
          updated_at: 101,
        },
      },
    });
    await Promise.resolve();
    await tick();
    expect(toastSpy).toHaveBeenCalledWith(expect.stringContaining('Publish'), 'info');

    await rerender({ open: true, onclose: vi.fn() });
    await tick();
    expect(screen.queryByTestId('quote-card-link-result')).toBeNull();
  });
});
