import { readingLine, sectionAt, type ContentsSection } from '../stores/spine';
import { ui } from '../stores/ui.svelte';

const SECTION_ANCHORS: readonly [ContentsSection, string][] = [
  ['codex', 'contents-codex'],
  ['research', 'contents-research'],
  ['collections', 'contents-collections'],
  ['trash', 'contents-trash'],
];

interface Geometry {
  headings: { section: ContentsSection; top: number }[];
  clientHeight: number;
  scrollHeight: number;
}

function measure(scroller: HTMLElement): Geometry {
  const box = scroller.getBoundingClientRect();
  const headings = [];
  for (const [section, id] of SECTION_ANCHORS) {
    const el = scroller.querySelector(`#${id}`);
    if (el) headings.push({ section, top: el.getBoundingClientRect().top - box.top + scroller.scrollTop });
  }
  return { headings, clientHeight: scroller.clientHeight, scrollHeight: scroller.scrollHeight };
}

function sectionFor(g: Geometry, scrollTop: number): ContentsSection {
  if (scrollTop <= 1 && g.scrollHeight <= g.clientHeight + 1) return 'manuscript';
  const line = readingLine(g.clientHeight, scrollTop, g.scrollHeight);
  return sectionAt(
    g.headings.map((h) => ({ section: h.section, top: h.top - scrollTop })),
    line,
  );
}

export function contentsSection(scroller: HTMLElement) {
  let frame = 0;
  let geometry: Geometry | null = null;
  const raf = typeof requestAnimationFrame === 'function' ? requestAnimationFrame : (fn: FrameRequestCallback) => setTimeout(fn, 16) as unknown as number;
  const caf = typeof cancelAnimationFrame === 'function' ? cancelAnimationFrame : clearTimeout;

  const update = () => {
    if (!geometry || ui.contentsPin) return;
    const next = sectionFor(geometry, scroller.scrollTop);
    if (ui.contentsSection !== next) ui.contentsSection = next;
  };
  const remeasure = () => {
    if (frame) return;
    frame = raf(() => {
      frame = 0;
      geometry = measure(scroller);
      for (const child of scroller.children) ro?.observe(child);
      update();
    });
  };
  const onScroll = () => {
    if (ui.contentsPin && Math.abs(scroller.scrollTop - ui.contentsPin.top) > 2) ui.contentsPin = null;
    update();
  };

  const ro = typeof ResizeObserver === 'function' ? new ResizeObserver(remeasure) : null;
  ro?.observe(scroller);
  const mo = typeof MutationObserver === 'function' ? new MutationObserver(remeasure) : null;
  mo?.observe(scroller, { childList: true, subtree: true });
  scroller.addEventListener('scroll', onScroll, { passive: true });
  const unwatch = ui.watchSection(update);
  remeasure();

  return {
    destroy() {
      caf(frame);
      scroller.removeEventListener('scroll', onScroll);
      unwatch();
      mo?.disconnect();
      ro?.disconnect();
    },
  };
}
