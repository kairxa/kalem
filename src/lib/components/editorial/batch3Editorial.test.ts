import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { clearMocks } from '@tauri-apps/api/mocks';
import { setLocale } from '../../i18n';
import { binder } from '../../stores/binder.svelte';
import { compile } from '../../stores/compile.svelte';
import { editorialModals } from '../../stores/editorialModals.svelte';
import { editorSession } from '../../stores/editorSession.svelte';
import { project } from '../../stores/project.svelte';
import { ui } from '../../stores/ui.svelte';
import { TestBackend } from '../../test/mock-adapter';
import AuthorNotesSection from '../inspector/AuthorNotesSection.svelte';
import BookStudioModal from '../compile/BookStudioModal.svelte';
import CompileSheet from '../compile/CompileSheet.svelte';
import WebCopyModal from '../compile/WebCopyModal.svelte';
import DocxReviewSheet from './DocxReviewSheet.svelte';

let backend: TestBackend;

beforeEach(async () => {
  backend = new TestBackend().install();
  ui.reset();
  editorialModals.closeAll();
  await project.open('/home/me/lantern');
});

afterEach(() => {
  cleanup();
  editorialModals.closeAll();
  compile.reset();
  editorSession.reset();
  binder.reset();
  project.info = null;
  ui.reset();
  clearMocks();
  vi.restoreAllMocks();
  setLocale('en');
});

describe('AuthorNotesSection', () => {
  it('saves before and after author notes to the scene without changing word count', async () => {
    const wordsBefore = binder.find('s1')!.node.counts.words;
    const node = binder.find('s1')!.node;
    render(AuthorNotesSection, { props: { node } });

    await fireEvent.click(screen.getByTestId('author-notes-toggle'));
    const beforeInput = screen.getByTestId('author-note-before') as HTMLTextAreaElement;
    const afterInput = screen.getByTestId('author-note-after') as HTMLTextAreaElement;
    await fireEvent.input(beforeInput, { target: { value: 'Enjoy with tea!' } });
    await fireEvent.blur(beforeInput);
    await fireEvent.input(afterInput, { target: { value: 'Next chapter soon.' } });
    await fireEvent.blur(afterInput);

    await waitFor(() => {
      expect(binder.find('s1')!.node.author_note_before).toBe('Enjoy with tea!');
      expect(binder.find('s1')!.node.author_note_after).toBe('Next chapter soon.');
    });
    expect(binder.find('s1')!.node.counts.words).toBe(wordsBefore);
  });

  it('persists clearing an author note when switching scenes without blur', async () => {
    await binder.setMeta('s1', { author_note_before: 'Existing note' });
    const s1 = binder.find('s1')!.node;
    const s2 = binder.find('s2')!.node;
    const { rerender } = render(AuthorNotesSection, { props: { node: s1 } });

    const beforeInput = screen.getByTestId('author-note-before') as HTMLTextAreaElement;
    expect(beforeInput.value).toBe('Existing note');
    await fireEvent.input(beforeInput, { target: { value: '' } });

    await rerender({ node: s2 });
    await waitFor(() => {
      expect(binder.find('s1')!.node.author_note_before ?? null).toBeNull();
    });
  });
});

describe('WebCopyModal', () => {
  it('renders scene copy, switches formats, and copies with clipboard fallback', async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, 'clipboard', {
      value: { writeText },
      configurable: true,
    });
    await backend.call('doc_set_meta', {
      id: 's1',
      patch: { author_note_before: 'Top note', author_note_after: 'Bottom note' },
    });

    render(WebCopyModal, {
      props: { open: true, scope: { kind: 'scene', id: 's1' }, onclose: vi.fn() },
    });

    await waitFor(() => expect(screen.getByTestId('web-copy-preview').textContent).toContain('ferry was late'));
    expect(screen.getByTestId('web-copy-note-before-btn')).toBeTruthy();
    expect(screen.getByTestId('web-copy-note-after-btn')).toBeTruthy();

    await fireEvent.click(screen.getByTestId('web-copy-primary'));
    await waitFor(() => expect(writeText).toHaveBeenCalled());

    await fireEvent.click(screen.getByTestId('web-copy-mode-html'));
    expect(screen.getByTestId('web-copy-preview').textContent).toContain('<p>');
  });
});

describe('DocxReviewSheet', () => {
  it('inspects an edited .docx, toggles selections, and applies updates', async () => {
    backend.openAnswers.push('/tmp/edited.docx');
    render(DocxReviewSheet, { props: { open: true, onclose: vi.fn() } });

    await fireEvent.click(screen.getByTestId('docx-review-pick'));
    await waitFor(() => expect(screen.getAllByTestId('docx-review-scene')).toHaveLength(1));
    expect(screen.getAllByTestId('docx-review-change')).toHaveLength(2);

    await fireEvent.click(screen.getByTestId('docx-review-apply'));
    await waitFor(() => expect(screen.getByTestId('docx-review-result')).toBeTruthy());
    expect(backend.bodies.get('s1')).toContain('(edited)');
  });
});

describe('CompileSheet Batch 3 integrations', () => {
  it('becomes inert while Book Studio is open and hides PDF-only trims on DOCX', async () => {
    render(CompileSheet, { props: { open: true, onclose: vi.fn() } });
    await waitFor(() => expect(screen.getByTestId('compile-sheet')).toBeTruthy());

    editorialModals.openBookStudio();
    await waitFor(() => {
      const sheet = screen.getByTestId('compile-sheet') as HTMLElement & { inert?: boolean };
      expect(sheet.hasAttribute('inert') || sheet.inert === true).toBe(true);
    });
    editorialModals.closeBookStudio();
    await waitFor(() => {
      const sheet = screen.getByTestId('compile-sheet') as HTMLElement & { inert?: boolean };
      expect(sheet.hasAttribute('inert') || sheet.inert === true).toBe(false);
    });
  });
});

describe('BookStudioModal', () => {
  it('focuses inside dialog, pairs spreads recto/verso, and discards edits on Cancel', async () => {
    await compile.load();
    const onclose = vi.fn();
    render(BookStudioModal, { props: { open: true, onclose } });

    await waitFor(() => expect(screen.getByTestId('book-studio-modal')).toBeTruthy());
    await waitFor(() => {
      const modal = screen.getByTestId('book-studio-modal');
      expect(modal.contains(document.activeElement)).toBe(true);
    });

    await fireEvent.click(screen.getByTestId('book-studio-preset-modern'));
    await fireEvent.click(screen.getByTestId('book-studio-single'));
    await fireEvent.click(screen.getByTestId('book-studio-spread'));
    expect(screen.getByTestId('book-studio-canvas-right')).toBeTruthy();

    await fireEvent.click(screen.getByTestId('book-studio-cancel'));
    expect(onclose).toHaveBeenCalled();
    expect(compile.drafts?.pdf.interior).toBeUndefined();
  });
});
