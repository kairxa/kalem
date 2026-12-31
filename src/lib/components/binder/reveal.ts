import { tick } from 'svelte';
import { binder } from '../../stores/binder.svelte';
import { besideRoom } from '../../stores/media.svelte';
import { search } from '../../stores/search.svelte';
import { settings } from '../../stores/settings.svelte';
import { mobile } from '../../mobile/hooks.svelte';
import type { ContentsSection } from '../../stores/spine';
import { ui } from '../../stores/ui.svelte';

const contentsScroller = (): HTMLElement | null => document.querySelector('[data-testid="contents"] [data-sortable-scroll]');

async function showContents(): Promise<HTMLElement | null> {
  search.hide();
  if (mobile.isCompact) {
    if (!mobile.contentsOpen) mobile.openContents();
  } else if (!besideRoom.matches) {
    ui.narrowContentsOpen = true;
  } else if (!settings.contentsOpen) {
    settings.set('contentsOpen', true);
  }
  await tick();
  return contentsScroller();
}

const FLASH_MS = 500;
let flashed: { row: HTMLElement; timer: ReturnType<typeof setTimeout> } | null = null;

function greet(section: ContentsSection): void {
  const head = document.querySelector<HTMLElement>(`#contents [data-section-head="${section}"]`);
  if (!head) return;
  head.focus({ preventScroll: true });
  const row = head.closest<HTMLElement>('.sec') ?? head;
  if (flashed) {
    clearTimeout(flashed.timer);
    flashed.row.removeAttribute('data-flash');
    void row.offsetWidth;
  }
  row.setAttribute('data-flash', '');
  flashed = {
    row,
    timer: setTimeout(() => {
      row.removeAttribute('data-flash');
      flashed = null;
    }, FLASH_MS + 50),
  };
}

export async function revealSection(section: ContentsSection): Promise<void> {
  const scroller = await showContents();
  if (section === 'manuscript') {
    const head = mobile.isCompact ? scroller?.querySelector<HTMLElement>('[data-section-head="manuscript"]') : null;
    if (head) head.scrollIntoView?.({ block: 'start' });
    else scroller?.scrollTo?.({ top: 0 });
  } else {
    document.getElementById(`contents-${section}`)?.scrollIntoView?.({ block: 'start' });
  }
  ui.pinSection(section, scroller?.scrollTop ?? 0);
  greet(section);
}

export async function revealScene(id: string): Promise<void> {
  binder.expandTo(id);
  binder.selectedId = id;
  const scroller = await showContents();
  const row = scroller?.querySelector<HTMLElement>(`[data-testid="binder-node"][data-node-id="${CSS.escape(id)}"]`);
  if (!row) return;
  row.scrollIntoView?.({ block: 'center' });
  row.focus({ preventScroll: true });
  ui.pinSection('manuscript', scroller?.scrollTop ?? 0);
}
