import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { history, undo } from '@codemirror/commands';
import { markdownLanguage } from '@codemirror/lang-markdown';
import { forceParsing, LanguageSupport } from '@codemirror/language';
import { ChangeSet, EditorSelection, EditorState, type TransactionSpec } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { setLocale } from '../../i18n';
import { makeView, setComposing } from '../../test/dom';
import { imeRebuild } from '../ime';
import {
  captionText,
  escapeCaption,
  findImages,
  imageCommands as cmd,
  imageDecorations,
  imageDocId,
  imageSyncEffect,
  images,
  selectedImage,
  setImageHost,
  type ImageHost,
} from './images';
import { liveStyling } from './live';
import { marksFor } from './marks';
import { paragraphsFor } from './paragraphs';

const LANTERNS = '_assets/lanterns-0123456789ab.png';

let known: Map<string, { width: number; height: number }>;
let version = 0;
let srcCalls: string[] = [];
let docPath = 'manuscript/part/chapter/scene.md';
const host: ImageHost = {
  pathOf: (id) => (id ? docPath : null),
  asset: (p) => known.get(p),
  src: (p) => {
    srcCalls.push(p);
    return `data:image/png;base64,${btoa(p)}`;
  },
  version: () => version,
};

let view: EditorView | null = null;
beforeEach(() => {
  known = new Map([[LANTERNS, { width: 1600, height: 900 }]]);
  version = 1;
  srcCalls = [];
  docPath = 'manuscript/part/chapter/scene.md';
  setImageHost(host);
});
afterEach(() => {
  view?.destroy();
  view = null;
  setImageHost(null);
  setLocale('en');
});

function open(doc: string, anchor = 0, mode: 'never' | 'active-line' = 'active-line'): EditorView {
  view = makeView(
    EditorState.create({
      doc,
      selection: EditorSelection.cursor(anchor),
      extensions: [new LanguageSupport(markdownLanguage), history(), liveStyling, paragraphsFor.book, marksFor[mode], images, imageDocId.of('s1')],
    }),
  );
  forceParsing(view, doc.length, 5000);
  return view;
}

const figures = (v: EditorView) => [...v.contentDOM.querySelectorAll<HTMLElement>('[data-testid="editor-image"]')];
const lineTexts = (v: EditorView) => [...v.contentDOM.querySelectorAll('.cm-line')].map((l) => l.textContent);

describe('which lines are images', () => {
  it('a line holding only an image (title, <…> destination and spaces allowed); never inside a paragraph, a quote or code', () => {
    const doc = [
      '![a](x.png)',
      '',
      '  ![b](<my file.png> "Title")  ',
      '',
      'Text ![c](x.png) inline.',
      '',
      'Line one',
      '![d](x.png)',
      '',
      '> ![e](x.png)',
      '',
      '```',
      '![f](x.png)',
      '```',
      '',
      '![g][ref]',
      '',
      '![h](x.png) ![i](y.png)',
    ].join('\n');
    const v = open(doc);
    expect(findImages(v.state).map((s) => v.state.sliceDoc(s.from, s.to))).toEqual(['![a](x.png)', '![b](<my file.png> "Title")']);
    expect(figures(v)).toHaveLength(2);
  });

  it('rendering never changes the doc', () => {
    const doc = 'A\n\n![Lanterns](../../../' + LANTERNS + ')\n\nB';
    const v = open(doc);
    expect(figures(v)).toHaveLength(1);
    expect(v.state.sliceDoc()).toBe(doc);
  });

  it('captions: escapes undone for show, and added for the doc', () => {
    expect(captionText('Lan\\[t\\]erns \\\\ x')).toBe('Lan[t]erns \\ x');
    expect(escapeCaption('a [b] \\ c')).toBe('a \\[b\\] \\\\ c');
  });
});

describe('states', () => {
  it('loaded: the img from the host at its natural size; missing: the placeholder and no src asked for', () => {
    const doc = `A\n\n![Lanterns drifting](../../../${LANTERNS})\n\nB\n\n![](../../../_assets/gone-000000000000.png)`;
    const v = open(doc);
    const [loaded, missing] = figures(v);
    expect(loaded.dataset).toMatchObject({ state: 'loaded', asset: LANTERNS, selected: 'false' });
    const img = loaded.querySelector<HTMLImageElement>('[data-testid="editor-image-img"]')!;
    expect(img.getAttribute('src')).toBe(`data:image/png;base64,${btoa(LANTERNS)}`);
    expect([img.width, img.height]).toEqual([1600, 900]);
    expect(img.alt).toBe('Lanterns drifting');
    expect(loaded.querySelector('[data-testid="editor-image-caption"]')?.textContent).toBe('Lanterns drifting');

    expect(missing.dataset).toMatchObject({ state: 'missing', asset: '_assets/gone-000000000000.png' });
    expect(missing.querySelector('img')).toBeNull();
    const box = missing.querySelector('[data-testid="editor-image-missing"]')!;
    expect(box.textContent).toContain('Image not found');
    expect(box.textContent).toContain('gone-000000000000.png');
    const cap = missing.querySelector<HTMLElement>('[data-testid="editor-image-caption"]')!;
    expect(cap.textContent).toBe('Add a caption');
    expect(cap.classList.contains('empty')).toBe(true);
    expect(new Set(srcCalls)).toEqual(new Set([LANTERNS]));
  });

  it('outside: a URL or a path above the project root shows "Not in this project", fetched never', () => {
    const v = open('![](https://example.com/a.png)\n\n![](../../../../../up.png)\n\n![](/etc/x.png)');
    const figs = figures(v);
    expect(figs.map((f) => f.dataset.state)).toEqual(['outside', 'outside', 'outside']);
    expect(figs.map((f) => f.dataset.asset)).toEqual(['', '', '']);
    expect(figs[0].textContent).toContain('Not in this project');
    expect(figs[0].textContent).toContain('a.png');
    expect(srcCalls).toEqual([]);
  });

  it('an img that fails to decode falls back to the placeholder (error), quietly', () => {
    const v = open(`![x](../../../${LANTERNS})`, 0, 'never');
    figures(v)[0].querySelector('img')!.dispatchEvent(new Event('error'));
    expect(figures(v)[0].dataset.state).toBe('error');
    expect(figures(v)[0].querySelector('[data-testid="editor-image-missing"]')?.textContent).toContain("This image can't be shown");
  });

  it('a new asset list (ASSETS_CHANGED) swaps placeholder and image without reopening; the doc path follows a move', () => {
    const v = open('![](../../../_assets/new-111111111111.png)', 0, 'never');
    expect(figures(v)[0].dataset.state).toBe('missing');
    known.set('_assets/new-111111111111.png', { width: 64, height: 48 });
    version++;
    v.dispatch({ effects: imageSyncEffect(v.state)! });
    expect(figures(v)[0].dataset.state).toBe('loaded');
    expect(figures(v)[0].querySelector('img')!.width).toBe(64);
    known.delete('_assets/new-111111111111.png');
    version++;
    v.dispatch({ effects: imageSyncEffect(v.state)! });
    expect(figures(v)[0].dataset.state).toBe('missing');
    expect(imageSyncEffect(v.state)).toBeNull();
    v.dispatch({ changes: { from: 0, to: v.state.doc.length, insert: '![](pic.png)' } });
    forceParsing(v, v.state.doc.length, 5000);
    expect(figures(v)[0].dataset.asset).toBe('manuscript/part/chapter/pic.png');
    docPath = 'manuscript/scene.md';
    v.dispatch({ effects: imageSyncEffect(v.state)! });
    expect(figures(v)[0].dataset.asset).toBe('manuscript/pic.png');
  });

  it('the placeholder speaks the UI language', () => {
    setLocale('id');
    const v = open('![](../../../_assets/gone-000000000000.png)');
    expect(figures(v)[0].textContent).toContain('Gambar tidak ditemukan');
    expect(figures(v)[0].textContent).toContain('Tambah keterangan');
  });
});

describe('marks modes', () => {
  const doc = `First.\n\n![Cap](../../../${LANTERNS})\n\nLast.`;
  const imageLine = doc.indexOf('![');

  it('active-line: off the caret line the source is hidden; on it the source shows above the figure', () => {
    const v = open(doc, 0);
    expect(lineTexts(v)).not.toContain(`![Cap](../../../${LANTERNS})`);
    expect(figures(v)).toHaveLength(1);
    v.dispatch({ selection: EditorSelection.cursor(imageLine + 3) });
    expect(lineTexts(v)).toContain('![Cap](…)');
    v.dispatch({ selection: EditorSelection.cursor(imageLine + 9) });
    expect(lineTexts(v)).toContain(`![Cap](../../../${LANTERNS})`);
    const figs = figures(v);
    expect(figs).toHaveLength(1);
    const line = [...v.contentDOM.querySelectorAll('.cm-line')].find((l) => l.textContent?.startsWith('![Cap]'))!;
    expect(line.compareDocumentPosition(figs[0]) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(v.state.sliceDoc()).toBe(doc);
  });

  it('never: the source never shows, even with the caret around it', () => {
    const v = open(doc, imageLine, 'never');
    expect(lineTexts(v).some((t) => t?.includes('!['))).toBe(false);
    expect(figures(v)).toHaveLength(1);
  });

  it('never: Backspace at the start of the paragraph after it selects it, a second removes it and one blank line; one undo restores', () => {
    const v = open(doc, doc.indexOf('Last.'), 'never');
    expect(cmd.backspace(v)).toBe(true);
    expect(selectedImage(v.state)).toBe(imageLine);
    expect(figures(v)[0].dataset.selected).toBe('true');
    expect(v.state.sliceDoc()).toBe(doc);
    expect(cmd.backspace(v)).toBe(true);
    expect(v.state.sliceDoc()).toBe('First.\n\nLast.');
    expect(v.state.selection.main.head).toBe('First.\n\n'.length);
    undo(v);
    expect(v.state.sliceDoc()).toBe(doc);
  });

  it('never: Delete at the end of the paragraph before it selects it, Delete again removes it', () => {
    const v = open(doc, 'First.'.length, 'never');
    expect(cmd.delete(v)).toBe(true);
    expect(selectedImage(v.state)).toBe(imageLine);
    expect(cmd.delete(v)).toBe(true);
    expect(v.state.sliceDoc()).toBe('First.\n\nLast.');
  });

  it('removing keeps the paragraphs apart at the doc edges, in exact bytes', () => {
    const cases: [string, string][] = [
      ['A\n\n![](x.png)', 'A'],
      ['![](x.png)\n\nB', 'B'],
      ['![](x.png)', ''],
      ['A\n\n![](x.png)\n', 'A\n'],
      ['A\n\n![](x.png)\n\n![](y.png)\n\nB', 'A\n\n![](y.png)\n\nB'],
    ];
    for (const [before, after] of cases) {
      const v = open(before, 0, 'never');
      v.dispatch({ effects: [] });
      const spot = findImages(v.state)[0];
      figures(v)[0].dispatchEvent(new MouseEvent('mousedown', { button: 0, bubbles: true, cancelable: true }));
      expect(selectedImage(v.state)).toBe(spot.lineFrom);
      expect(cmd.backspace(v)).toBe(true);
      expect(v.state.sliceDoc()).toBe(after);
      v.destroy();
      view = null;
    }
  });

  it('a click selects it in active-line mode too; Esc or a caret move drops the selection', () => {
    const v = open(doc, 0);
    figures(v)[0].dispatchEvent(new MouseEvent('mousedown', { button: 0, bubbles: true, cancelable: true }));
    expect(figures(v)[0].dataset.selected).toBe('true');
    expect(cmd.escape(v)).toBe(true);
    expect(selectedImage(v.state)).toBeNull();
    figures(v)[0].dispatchEvent(new MouseEvent('mousedown', { button: 0, bubbles: true, cancelable: true }));
    v.dispatch({ selection: EditorSelection.cursor(3) });
    expect(selectedImage(v.state)).toBeNull();
    v.dispatch({ selection: EditorSelection.cursor(doc.indexOf('Last.')) });
    expect(cmd.backspace(v)).toBe(false);
  });

  it('a click back on the caret\'s own place, an equal selection or leaving the editor drops the selection, so Backspace deletes a letter', () => {
    const v = open(doc, 0, 'never');
    const caret = 'First.'.length;
    v.dispatch({ selection: EditorSelection.cursor(caret) });
    const select = () => figures(v)[0].dispatchEvent(new MouseEvent('mousedown', { button: 0, bubbles: true, cancelable: true }));
    select();
    expect(selectedImage(v.state)).not.toBeNull();
    v.contentDOM.querySelector('.cm-line')!.dispatchEvent(new MouseEvent('mousedown', { button: 0, bubbles: true, cancelable: true }));
    expect(selectedImage(v.state)).toBeNull();
    v.dispatch({ selection: EditorSelection.cursor(doc.length) });
    expect(cmd.backspace(v)).toBe(false);
    v.dispatch({ selection: EditorSelection.cursor(caret) });
    select();
    v.dispatch({ selection: EditorSelection.cursor(caret) });
    expect(selectedImage(v.state)).toBeNull();
    select();
    v.dispatch({ userEvent: 'select.pointer' });
    expect(selectedImage(v.state)).toBeNull();
    select();
    v.contentDOM.dispatchEvent(new FocusEvent('focusout', { bubbles: true, relatedTarget: document.body }));
    expect(selectedImage(v.state)).toBeNull();
    select();
    v.contentDOM.dispatchEvent(new FocusEvent('focusout', { bubbles: true, relatedTarget: figures(v)[0] }));
    expect(selectedImage(v.state)).not.toBeNull();
  });

  it('never: the image is atomic from the text before it to the text after it', () => {
    const v = open(doc, 0, 'never');
    const ranges: [number, number][] = [];
    for (const f of v.state.facet(EditorView.atomicRanges)) {
      f(v).between(0, v.state.doc.length, (from, to) => {
        ranges.push([from, to]);
      });
    }
    expect(ranges).toContainEqual(['First.'.length, doc.indexOf('Last.')]);
    v.dispatch({ changes: [{ from: 'First.'.length, insert: ' More' }, { from: doc.indexOf('Last.'), insert: 'So. ' }], userEvent: 'input.type' });
    const after: [number, number][] = [];
    for (const f of v.state.facet(EditorView.atomicRanges)) {
      f(v).between(0, v.state.doc.length, (from, to) => {
        after.push([from, to]);
      });
    }
    const now = v.state.sliceDoc();
    expect(after).toContainEqual(['First. More'.length, now.indexOf('So. Last.')]);
  });
});

describe('caption', () => {
  const src = `../../../${LANTERNS}`;

  it('a click opens the input with the caption selected; typing and Enter write the escaped alt as one undo step', () => {
    const doc = `A\n\n![Old](${src})\n\nB`;
    const v = open(doc, 0);
    const button = figures(v)[0].querySelector<HTMLButtonElement>('[data-testid="editor-image-caption"]')!;
    button.click();
    const input = figures(v)[0].querySelector<HTMLInputElement>('[data-testid="editor-image-caption-input"]')!;
    expect(input).not.toBeNull();
    expect(input.getAttribute('aria-label')).toBe('Caption');
    expect(input.value).toBe('Old');
    expect([input.selectionStart, input.selectionEnd]).toEqual([0, 3]);
    expect(document.activeElement).toBe(input);
    input.value = 'Lanterns [at dusk] \\ two';
    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
    const want = `A\n\n![Lanterns \\[at dusk\\] \\\\ two](${src})\n\nB`;
    expect(v.state.sliceDoc()).toBe(want);
    expect(v.state.selection.main.head).toBe(want.indexOf('\n\nB'));
    expect(figures(v)[0].querySelector('input')).toBeNull();
    expect(figures(v)[0].querySelector('[data-testid="editor-image-caption"]')?.textContent).toBe('Lanterns [at dusk] \\ two');
    undo(v);
    expect(v.state.sliceDoc()).toBe(doc);
  });

  it('Esc cancels (bytes unchanged); blur commits; an empty caption writes ![](…)', () => {
    const doc = `![Old](${src})`;
    const v = open(doc, 0, 'never');
    figures(v)[0].querySelector<HTMLButtonElement>('[data-testid="editor-image-caption"]')!.click();
    let input = figures(v)[0].querySelector<HTMLInputElement>('input')!;
    input.value = 'Changed';
    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
    expect(v.state.sliceDoc()).toBe(doc);
    expect(figures(v)[0].querySelector('input')).toBeNull();

    figures(v)[0].querySelector<HTMLButtonElement>('[data-testid="editor-image-caption"]')!.click();
    input = figures(v)[0].querySelector<HTMLInputElement>('input')!;
    input.value = '';
    input.dispatchEvent(new FocusEvent('blur'));
    expect(v.state.sliceDoc()).toBe(`![](${src})`);
    const cap = figures(v)[0].querySelector<HTMLElement>('[data-testid="editor-image-caption"]')!;
    expect(cap.textContent).toBe('Add a caption');
  });

  it('opening the caption and leaving it unchanged writes nothing: escapes and spaces stay as they were', () => {
    for (const alt of ['Kucing \\*hitam\\*', 'a\\_b\\#c', ' spaced ', 'x \\[y\\]']) {
      const doc = `A\n\n![${alt}](${src})\n\nB`;
      const v = open(doc, 0);
      for (const how of ['blur', 'Enter'] as const) {
        figures(v)[0].querySelector<HTMLButtonElement>('[data-testid="editor-image-caption"]')!.click();
        const input = figures(v)[0].querySelector<HTMLInputElement>('input')!;
        if (how === 'blur') input.dispatchEvent(new FocusEvent('blur'));
        else input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
        expect(v.state.sliceDoc(), `${alt} (${how})`).toBe(doc);
      }
      v.destroy();
      view = null;
    }
  });
});

describe('IME rule', () => {
  it('maps the image field during composition (nothing rebuilt), and rebuilds after compositionend', () => {
    const doc = `Kana here.\n\n![Cap](../../../${LANTERNS})\n\nEnd.`;
    const v = open(doc, 4, 'never');
    const ranges = () => {
      const out: [number, number][] = [];
      imageDecorations(v.state).between(0, v.state.doc.length, (from, to) => {
        out.push([from, to]);
      });
      return out;
    };
    const before = ranges();
    expect(before).toEqual([[doc.indexOf('!['), doc.indexOf('\n\nEnd.')]]);
    const startDeco = imageDecorations(v.state);
    v.contentDOM.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true }));
    setComposing(v, true);
    let changes = ChangeSet.empty(v.state.doc.length);
    const step = (spec: TransactionSpec) => {
      const tr = v.state.update(spec);
      v.dispatch(tr);
      changes = changes.compose(tr.changes);
    };
    step({ changes: { from: 4, insert: 'に' }, userEvent: 'input.type.compose' });
    step({ changes: { from: 4, to: 5, insert: '日本' }, userEvent: 'input.type.compose' });
    step({ changes: { from: v.state.doc.length, insert: '\n\n![](../../../_assets/gone-000000000000.png)' } });
    step({ selection: EditorSelection.cursor(5) });
    expect(ranges()).toEqual(
      (() => {
        const out: [number, number][] = [];
        startDeco.map(changes).between(0, v.state.doc.length, (from, to) => {
          out.push([from, to]);
        });
        return out;
      })(),
    );
    for (const [from, to] of ranges()) {
      expect(from).toBeGreaterThanOrEqual(0);
      expect(to).toBeLessThanOrEqual(v.state.doc.length);
    }
    expect(v.state.sliceDoc(ranges()[0][0], ranges()[0][1])).toBe(`![Cap](../../../${LANTERNS})`);

    setComposing(v, false);
    forceParsing(v, v.state.doc.length, 5000);
    v.dispatch({ effects: imeRebuild.of(null) });
    expect(ranges()).toHaveLength(2);
    expect(figures(v).map((f) => f.dataset.state)).toEqual(['loaded', 'missing']);
  });
});

describe('typing around images', () => {
  it('typing a paragraph into the blank lines next to an image keeps it out of the never-mode span; typing elsewhere only moves the figure', () => {
    const doc = `First.\n\n\n\n![Cap](../../../${LANTERNS})\n\nLast.`;
    const v = open(doc, 'First.\n\n'.length, 'never');
    const spans = () => {
      const out: [number, number][] = [];
      for (const f of v.state.facet(EditorView.atomicRanges)) f(v).between(0, v.state.doc.length, (from, to) => void out.push([from, to]));
      return out;
    };
    v.dispatch({ changes: { from: 'First.\n\n'.length, insert: 'Mid.' }, userEvent: 'input.type' });
    const now = v.state.sliceDoc();
    expect(spans()).toContainEqual([now.indexOf('Mid.') + 4, now.indexOf('Last.')]);
    const deco = imageDecorations(v.state);
    v.dispatch({ changes: { from: 2, insert: 'zz' }, userEvent: 'input.type' });
    const after: number[] = [];
    imageDecorations(v.state).between(0, v.state.doc.length, (from) => void after.push(from));
    const before: number[] = [];
    deco.between(0, v.state.doc.length, (from) => void before.push(from));
    expect(after).toEqual(before.map((p) => p + 2));
    expect(figures(v)).toHaveLength(1);
  });
});
