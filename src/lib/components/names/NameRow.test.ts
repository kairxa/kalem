import { afterEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import { tick } from 'svelte';
import '../../test/dom';
import { codex } from '../../stores/codex.svelte';
import { ui } from '../../stores/ui.svelte';
import NameRow from './NameRow.svelte';

const settle = async () => {
  for (let i = 0; i < 6; i++) await Promise.resolve();
  await tick();
};

const ROW = {
  key: 1,
  locked: [] as number[],
  name: {
    display: 'Mara Kisaragi',
    culture: 'ja',
    order: 'given-family' as const,
    gender: 'f' as const,
    parts: [
      { kind: 'given' as const, text: 'Mara', native: null, culture: 'ja' },
      { kind: 'family' as const, text: 'Kisaragi', native: null, culture: 'ja' },
    ],
  },
};

afterEach(() => {
  cleanup();
  codex.reset();
  ui.reset();
  vi.restoreAllMocks();
});

describe('NameRow menu focus', () => {
  it('outside pointer click closes RowMenu without stealing focus back to More, while Escape restores focus to More', async () => {
    const outside = document.createElement('button');
    outside.textContent = 'Outside';
    document.body.append(outside);
    try {
      render(NameRow, { props: { row: ROW, tabindex: 0 } });
      const moreBtn = screen.getByTestId('name-more');

      await fireEvent.click(moreBtn);
      await settle();
      expect(screen.getByTestId('name-more-menu')).toBeTruthy();

      outside.focus();
      outside.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }));
      await settle();
      expect(screen.queryByTestId('name-more-menu')).toBeNull();
      expect(document.activeElement).toBe(outside);

      await fireEvent.click(moreBtn);
      await settle();
      const menu = screen.getByTestId('name-more-menu');
      await fireEvent.keyDown(menu, { key: 'Escape' });
      await settle();
      expect(screen.queryByTestId('name-more-menu')).toBeNull();
      expect(document.activeElement).toBe(moreBtn);
    } finally {
      outside.remove();
    }
  });

  it('preserves Cancel focus when Create Codex entry hands off to clash confirmation', async () => {
    codex.entries = [{ id: 'c1', kind: 'character', title: 'Mara Kisaragi', aliases: [], fields: {}, excerpt: '' }] as never;
    render(NameRow, { props: { row: ROW, tabindex: 0 } });
    const moreBtn = screen.getByTestId('name-more');

    await fireEvent.click(moreBtn);
    await settle();
    await fireEvent.click(screen.getByTestId('name-more-menu-create'));
    await settle();

    const cancelBtn = screen.getByTestId('name-clash-cancel');
    expect(document.activeElement).toBe(cancelBtn);
  });
});
