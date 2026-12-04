import { afterEach, describe, expect, it } from 'vitest';
import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import { tick } from 'svelte';
import '../../test/resize-observer';
import { leaderPath } from './layout';
import FakeDesk from './test/FakeDesk.svelte';

const NOTE_H = 60;

function rect(top: number, left: number, width: number, height: number): DOMRect {
  return { x: left, y: top, top, left, width, height, right: left + width, bottom: top + height, toJSON() {} } as DOMRect;
}
function stubRect(el: Element, r: DOMRect) {
  el.getBoundingClientRect = () => r;
}

async function desk(notes: { id: string; line: string; order: number }[], lineTops: Record<string, number>) {
  render(FakeDesk, { props: { notes } });
  stubRect(screen.getByTestId('margin-notes'), rect(100, 700, 236, 800));
  stubRect(screen.getByTestId('fake-column'), rect(100, 12, 640, 800));
  for (const [line, top] of Object.entries(lineTops)) stubRect(screen.getByTestId(`line-${line}`), rect(top, 20, 300, 30));
  for (const el of screen.getAllByTestId('fake-note')) Object.defineProperty(el, 'offsetHeight', { configurable: true, get: () => NOTE_H });
  window.dispatchEvent(new Event('resize'));
  await frame();
}

const frame = async () => {
  await new Promise((r) => requestAnimationFrame(() => r(null)));
  await tick();
};
const noteOf = (id: string) => document.querySelector<HTMLElement>(`[data-testid="fake-note"][data-note-id="${id}"]`)!;
const leaderOf = (id: string) => document.querySelector<SVGPathElement>(`path[data-testid="fake-leader"][data-note-id="${id}"]`);
const dotOf = (id: string) => document.querySelector<SVGCircleElement>(`circle[data-testid="fake-leader-dot"][data-note-id="${id}"]`);

afterEach(() => cleanup());

describe('a fake note type on the layer', () => {
  it('is placed at its line middle − 12 and gets a fake-leader path and dot', async () => {
    await desk([{ id: 'f1', line: 'a', order: 10 }], { a: 300 });
    const n = noteOf('f1');
    expect(n.style.top).toBe('203px');
    expect(n.dataset.noteKind).toBe('fake');
    expect(n.dataset.hot).toBe('false');
    expect(n.classList.contains('hidden')).toBe(false);
    expect(n.style.getPropertyValue('--c')).toBe('var(--akari)');
    expect(leaderOf('f1')?.getAttribute('d')).toBe(leaderPath(215, 203, 48));
    expect(dotOf('f1')?.getAttribute('cy')).toBe('215');
    expect(dotOf('f1')?.getAttribute('r')).toBe('1.8');
    const svg = screen.getByTestId('margin-leaders');
    expect(svg.style.left).toBe('-48px');
    expect(svg.style.width).toBe('48px');
  });

  it('goes hot on focus inside it and back on focusout; the leader and the anchor follow', async () => {
    await desk([{ id: 'f1', line: 'a', order: 10 }], { a: 300 });
    const n = noteOf('f1');
    const button = n.querySelector('button')!;
    await fireEvent.focusIn(button);
    await tick();
    expect(n.dataset.hot).toBe('true');
    expect(n.classList.contains('hot')).toBe(true);
    expect(dotOf('f1')?.getAttribute('r')).toBe('2.4');
    expect(leaderOf('f1')?.parentElement?.classList.contains('hot')).toBe(true);
    expect(screen.getByTestId('line-a').classList.contains('hot')).toBe(true);
    await fireEvent.focusOut(button, { relatedTarget: n.querySelector('p') });
    await tick();
    expect(n.dataset.hot).toBe('true');
    await fireEvent.focusOut(button, { relatedTarget: null });
    await tick();
    expect(n.dataset.hot).toBe('false');
    expect(dotOf('f1')?.getAttribute('r')).toBe('1.8');
    expect(screen.getByTestId('line-a').classList.contains('hot')).toBe(false);
  });

  it('goes hot on mouseenter of its anchor (and of the note), and back on mouseleave', async () => {
    await desk([{ id: 'f1', line: 'a', order: 10 }], { a: 300 });
    const n = noteOf('f1');
    const anchor = screen.getByTestId('line-a');
    await fireEvent.mouseEnter(anchor);
    await tick();
    expect(n.dataset.hot).toBe('true');
    expect(anchor.classList.contains('hot')).toBe(true);
    await fireEvent.mouseLeave(anchor);
    await tick();
    expect(n.dataset.hot).toBe('false');
    expect(anchor.classList.contains('hot')).toBe(false);
    await fireEvent.mouseEnter(n);
    await tick();
    expect(n.dataset.hot).toBe('true');
    expect(anchor.classList.contains('hot')).toBe(true);
    await fireEvent.mouseLeave(n);
    await tick();
    expect(n.dataset.hot).toBe('false');
  });

  it('two fake notes on one line don\'t overlap: the second starts 22 px below the first', async () => {
    await desk(
      [
        { id: 'f1', line: 'a', order: 10 },
        { id: 'f2', line: 'a', order: 12 },
      ],
      { a: 300 },
    );
    const a = parseFloat(noteOf('f1').style.top);
    const b = parseFloat(noteOf('f2').style.top);
    expect(a).toBe(203);
    expect(b).toBe(203 + NOTE_H + 22);
    expect(leaderOf('f1')?.getAttribute('d')).toBe(leaderPath(215, a, 48));
    expect(leaderOf('f2')?.getAttribute('d')).toBe(leaderPath(215, b, 48));
  });

  it('a note whose anchor is gone is hidden, with no leader', async () => {
    await desk([{ id: 'f1', line: 'a', order: 10 }], { a: 300 });
    stubRect(screen.getByTestId('line-a'), rect(0, 0, 0, 0));
    window.dispatchEvent(new Event('resize'));
    await frame();
    expect(noteOf('f1').classList.contains('hidden')).toBe(true);
    expect(leaderOf('f1')).toBeNull();
  });
});
