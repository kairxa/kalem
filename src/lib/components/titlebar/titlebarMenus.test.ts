import { afterEach, describe, expect, it } from 'vitest';
import { mobile } from '../../mobile/hooks.svelte';
import { binder } from '../../stores/binder.svelte';
import { project } from '../../stores/project.svelte';
import { series } from '../../stores/series.svelte';
import { ui } from '../../stores/ui.svelte';
import { buildProjectMenuItems, resolveWebCopyScope } from './titlebarMenus';

function fakeSibling(n: number) {
  return {
    project_id: `b${n}`,
    title: `Book ${n}`,
    book_number: String(n),
    path: `/books/b${n}`,
    status: 'available' as const,
  };
}

describe('titlebarMenus', () => {
  afterEach(() => {
    series.list = [];
    project.info = null;
    project.busy = false;
    binder.tree = null;
    ui.reset();
  });

  it('orders sections cleanly and collapses sibling books at 3+', () => {
    project.info = { id: 'b0', title: 'Book 0', root: '/books/b0' } as never;
    series.list = [
      {
        id: 's1',
        title: 'Cycle',
        book_count: 3,
        books: [fakeSibling(0), fakeSibling(1), fakeSibling(2)],
      } as never,
    ];
    const twoSiblings = buildProjectMenuItems(() => {});
    expect(twoSiblings.some((i) => i.id === 'series-books')).toBe(false);
    expect(twoSiblings.some((i) => i.id === 'series-book-b1')).toBe(true);
    expect(twoSiblings.some((i) => i.id === 'series-book-b2')).toBe(true);

    series.list = [
      {
        id: 's1',
        title: 'Cycle',
        book_count: 4,
        books: [fakeSibling(0), fakeSibling(1), fakeSibling(2), fakeSibling(3)],
      } as never,
    ];
    const threeSiblings = buildProjectMenuItems(() => {});
    const group = threeSiblings.find((i) => i.id === 'series-books');
    expect(group?.kind).toBe('group');
    if (group?.kind === 'group') expect(group.choices).toHaveLength(3);
  });

  it('hides Quick Switcher only on compact mobile and returns null scope without tree', () => {
    expect(resolveWebCopyScope()).toBeNull();
    const origCompact = mobile.isCompact;
    const desktop = buildProjectMenuItems(() => {});
    expect(desktop.some((i) => i.id === 'switcher')).toBe(!origCompact);
  });
});
