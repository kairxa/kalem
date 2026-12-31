import { afterEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import { tick } from 'svelte';
import QuickSwitcher from './QuickSwitcher.svelte';
import { project } from '../../stores/project.svelte';
import { series } from '../../stores/series.svelte';
import { ui } from '../../stores/ui.svelte';

describe('QuickSwitcher sibling book execution', () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
    series.list = [];
    project.info = null;
    project.busy = false;
    ui.reset();
  });

  it('opens an available sibling book via project.open when chosen', async () => {
    project.info = { id: 'b1', title: 'Book One', root: '/books/b1' } as never;
    series.list = [
      {
        id: 's1',
        title: 'Harbour Cycle',
        book_count: 2,
        books: [
          { project_id: 'b1', title: 'Book One', book_number: '1', path: '/books/b1', status: 'available' },
          { project_id: 'b2', title: 'Book Two', book_number: '2', path: '/books/b2', status: 'available' },
        ],
      } as never,
    ];
    const openSpy = vi.spyOn(project, 'open').mockResolvedValue(true as never);
    const onclose = vi.fn();

    render(QuickSwitcher, {
      open: true,
      mode: 'all',
      onclose,
      onruncommand: () => {},
      onexitfocus: async () => {},
      giveKeysToView: () => {},
    });

    const input = screen.getByTestId('quick-switcher-input');
    await fireEvent.input(input, { target: { value: 'Book Two' } });
    await tick();

    const item = screen.getByTestId('quick-switcher-item');
    expect(item.getAttribute('data-kind')).toBe('series-book');
    await fireEvent.click(item);
    await tick();

    expect(onclose).toHaveBeenCalledWith(false);
    expect(openSpy).toHaveBeenCalledWith('/books/b2');
  });
});
