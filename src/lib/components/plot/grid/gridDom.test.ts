import { describe, expect, it } from 'vitest';
import {
  classifyFocusTarget,
  classifyGridClick,
  classifyGridDblClick,
  classifyGridKeyTarget,
} from './gridDom';

function makeDom(html: string): HTMLElement {
  const root = document.createElement('div');
  root.innerHTML = html;
  return root;
}

describe('gridDom classifiers', () => {
  it('classifies click targets and enforces non-fallthrough guards', () => {
    const dom = makeDom(`
      <div data-grid-cell data-column="ch1" data-plotline="main" data-empty="false">
        <div data-grid-card data-id="s1">
          <span class="title">Title</span>
          <button data-card-more><span class="ico">...</span></button>
          <span data-no-drag><span class="nd">x</span></span>
          <div role="menu"><button class="mi">Open</button></div>
          <input class="ren" />
        </div>
        <div data-grid-card data-id="s2" data-echo="true"><span class="echo-t">Echo</span></div>
        <div data-grid-card><button data-card-more class="no-id-more"></button></div>
        <button data-testid="plot-cell-add"><span class="plus">+</span></button>
      </div>
      <div data-grid-cell data-column="ch2" data-plotline="sub" data-empty="true">
        <span class="knot">+</span>
      </div>
    `);

    expect(classifyGridClick(null)).toBeNull();
    expect(classifyGridClick(dom.querySelector('.mi'))).toBeNull();
    expect(classifyGridClick(dom.querySelector('.ren'))).toBeNull();
    expect(classifyGridClick(dom.querySelector('.ico'))).toEqual({
      kind: 'card-more',
      id: 's1',
      column: 'ch1',
      row: 'main',
    });
    expect(classifyGridClick(dom.querySelector('.no-id-more'))).toBeNull();
    expect(classifyGridClick(dom.querySelector('.plus'))).toEqual({
      kind: 'add',
      column: 'ch1',
      row: 'main',
    });
    expect(classifyGridClick(dom.querySelector('.title'))).toEqual({
      kind: 'card',
      id: 's1',
      echo: false,
    });
    expect(classifyGridClick(dom.querySelector('.echo-t'))).toEqual({
      kind: 'card',
      id: 's2',
      echo: true,
    });
    expect(classifyGridClick(dom.querySelector('.nd'))).toBeNull();
    expect(classifyGridClick(dom.querySelector('.knot'))).toEqual({
      kind: 'empty-cell',
      column: 'ch2',
      row: 'sub',
    });
  });

  it('classifies focus, double-click, and key targets', () => {
    const dom = makeDom(`
      <div data-grid-cell data-column="ch1" data-plotline="main" data-empty="false">
        <div data-grid-card data-id="s1">
          <span class="title">Title</span>
          <span data-no-drag class="nd">x</span>
          <div role="menu"><button class="mi">Open</button></div>
          <input class="ren" />
        </div>
        <button data-testid="plot-cell-add">+</button>
      </div>
      <div data-grid-cell data-column="ch2" data-plotline="sub" data-empty="true"></div>
    `);

    const card = dom.querySelector<HTMLElement>('[data-grid-card]')!;
    const addBtn = dom.querySelector<HTMLElement>('[data-testid="plot-cell-add"]')!;
    const emptyCell = dom.querySelector<HTMLElement>('[data-empty="true"]')!;
    const menuBtn = dom.querySelector<HTMLElement>('.mi')!;
    const input = dom.querySelector<HTMLElement>('.ren')!;

    expect(classifyFocusTarget(card)).toEqual({
      keysHere: true,
      focus: { column: 'ch1', row: 'main', id: 's1' },
      dedupe: true,
    });
    expect(classifyFocusTarget(addBtn)).toEqual({
      keysHere: true,
      focus: { column: 'ch1', row: 'main', id: null },
      dedupe: false,
    });
    expect(classifyFocusTarget(emptyCell)).toEqual({
      keysHere: true,
      focus: { column: 'ch2', row: 'sub', id: null },
      dedupe: false,
    });
    expect(classifyFocusTarget(menuBtn)).toEqual({
      keysHere: true,
      focus: null,
      dedupe: false,
    });

    expect(classifyGridDblClick(dom.querySelector('.title'))).toEqual({ id: 's1', row: 'main' });
    expect(classifyGridDblClick(dom.querySelector('.nd'))).toBeNull();
    expect(classifyGridDblClick(menuBtn)).toBeNull();
    expect(classifyGridDblClick(input)).toBeNull();

    expect(classifyGridKeyTarget(card)).toEqual({ kind: 'card', id: 's1', row: 'main' });
    expect(classifyGridKeyTarget(addBtn)).toEqual({ kind: 'slot', column: 'ch1', row: 'main' });
    expect(classifyGridKeyTarget(emptyCell)).toEqual({ kind: 'slot', column: 'ch2', row: 'sub' });
    expect(classifyGridKeyTarget(input)).toBeNull();
    expect(classifyGridKeyTarget(menuBtn)).toBeNull();
  });
});
