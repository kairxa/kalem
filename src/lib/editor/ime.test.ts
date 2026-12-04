import { afterEach, describe, expect, it } from 'vitest';
import { ChangeSet, EditorState, type TransactionSpec } from '@codemirror/state';
import { Decoration, type DecorationSet, type EditorView } from '@codemirror/view';
import { markdownLanguage } from '@codemirror/lang-markdown';
import { LanguageSupport, forceParsing } from '@codemirror/language';
import { makeView, setComposing } from '../test/dom';
import { buildHighlight, markdownHighlight } from './extensions/highlight';
import { buildLive, liveStyling } from './extensions/live';
import { buildFocus, focusDim } from './extensions/focus';
import { buildParagraphs, paragraphDecorations, paragraphKeymap, paragraphsFor } from './extensions/paragraphs';
import { buildCodex, codexExtension, codexMarks } from './extensions/codex';
import { marksCommands, marksFor } from './extensions/marks';
import { imageDecorations, images } from './extensions/images';
import { imeRebuild, imeSafe, imeSafeDecorations, imeSafeKeymap, isImeKey } from './ime';
import { buildMatcher } from '../codex/matcher';
import { buildCritic, criticDecorations, criticLayer } from './extensions/critic';
import { buildFootnotes, footnoteDecorations } from './extensions/footnote';
import { footnoteLayer, proseDialect } from './setup';
import { buildPatterns } from '../codex/patterns';
import { revisionDecorations, revisionLayer, revisionRanges, setRevisionMarks } from './extensions/revision';

let view: EditorView | null = null;
afterEach(() => {
  view?.destroy();
  view = null;
});

function ranges(v: EditorView, set: DecorationSet) {
  const out: [number, number, string, string][] = [];
  set.between(0, v.state.doc.length, (from, to, deco) => {
    out.push([from, to, deco.spec.class as string, v.state.sliceDoc(from, to)]);
  });
  return out;
}

function decoOf(v: EditorView, plugin: ReturnType<typeof imeSafeDecorations>): DecorationSet {
  return v.plugin(plugin)!.decorations;
}

describe('composition mapping', () => {
  it('maps (does not rebuild) highlight decorations during composition and keeps them valid', () => {
    const doc = 'She said **hello** to Kai.\n\n# Rooftop\n\nThe *end*.';
    view = makeView(
      EditorState.create({ doc, extensions: [new LanguageSupport(markdownLanguage), markdownHighlight] }),
    );
    const v = view;
    forceParsing(v, doc.length, 5000);
    const before = ranges(v, decoOf(v, markdownHighlight));
    expect(before).toContainEqual([9, 18, 'cm-md-strong', '**hello**']);

    setComposing(v, true);
    v.dispatch({ changes: { from: 12, insert: 'に' } });
    v.dispatch({ changes: { from: 12, to: 13, insert: '日本' } });
    v.dispatch({ changes: { from: v.state.doc.length, insert: '!' } });

    const during = ranges(v, decoOf(v, markdownHighlight));
    for (const [from, to] of during) {
      expect(from).toBeGreaterThanOrEqual(0);
      expect(to).toBeLessThanOrEqual(v.state.doc.length);
      expect(from).toBeLessThanOrEqual(to);
    }
    expect(during).toContainEqual([9, 20, 'cm-md-strong', '**h日本ello**']);
    expect(during).toContainEqual([expect.any(Number), expect.any(Number), 'cm-md-h1', '# Rooftop']);
    expect(during).toContainEqual([expect.any(Number), expect.any(Number), 'cm-md-em', '*end*']);

    setComposing(v, false);
    v.dispatch({ effects: imeRebuild.of(null) });
    const after = ranges(v, decoOf(v, markdownHighlight));
    expect(after).toEqual(ranges(v, buildHighlight(v)));
  });

  it('maps highlight + live + focus + paragraphs together during composition (DoD M1b #3, P1 #5)', () => {
    const doc = 'She said **hello** to Kai.\n\nThe *end* of [the map](https://x.y).\n\n* * *\n\nLast.';
    view = makeView(
      EditorState.create({
        doc,
        selection: { anchor: 12 },
        extensions: [new LanguageSupport(markdownLanguage), markdownHighlight, liveStyling, focusDim, paragraphsFor.book],
      }),
    );
    const v = view;
    forceParsing(v, doc.length, 5000);
    const plugins = [markdownHighlight, liveStyling, focusDim, paragraphDecorations];
    const gaps = () => ranges(v, decoOf(v, paragraphDecorations)).map(([from, , cls]) => [v.state.doc.lineAt(from).number, cls]);
    expect(gaps()).toEqual([
      [2, 'cm-para-gap'],
      [3, 'cm-para-indent'],
      [4, 'cm-para-gap'],
      [6, 'cm-para-gap'],
    ]);
    const sets = () => plugins.map((p) => decoOf(v, p));
    const hiddenText = () => {
      const out: string[] = [];
      decoOf(v, liveStyling).between(0, v.state.doc.length, (from, to, deco) => {
        if (deco.spec.live) out.push(v.state.sliceDoc(from, to));
      });
      return out;
    };
    const before = hiddenText();
    expect(before).toEqual(['*', '*', '[', '](https://x.y)', '* * *']);

    setComposing(v, true);
    const atStart = sets();
    v.dispatch({ selection: { anchor: 40 } });
    expect(sets()).toEqual(atStart);
    v.dispatch({ selection: { anchor: 12 } });
    v.dispatch({ changes: { from: 12, insert: 'に' }, selection: { anchor: 13 } });
    v.dispatch({ changes: { from: 12, to: 13, insert: '日本' }, selection: { anchor: 14 } });
    v.dispatch({ changes: { from: v.state.doc.length, insert: '!' } });

    for (const set of sets()) {
      set.between(0, v.state.doc.length, (from, to) => {
        expect(from).toBeGreaterThanOrEqual(0);
        expect(to).toBeLessThanOrEqual(v.state.doc.length);
        expect(from).toBeLessThanOrEqual(to);
      });
    }
    expect(hiddenText()).toEqual(before);
    expect(ranges(v, decoOf(v, markdownHighlight))).toContainEqual([9, 20, 'cm-md-strong', '**h日本ello**']);

    setComposing(v, false);
    v.dispatch({ effects: imeRebuild.of(null) });
    expect(ranges(v, decoOf(v, liveStyling))).toEqual(ranges(v, buildLive(v)));
    expect(ranges(v, decoOf(v, focusDim))).toEqual(ranges(v, buildFocus(v)));
    expect(ranges(v, decoOf(v, paragraphDecorations))).toEqual(ranges(v, buildParagraphs(v)));
    expect(gaps()).toEqual([
      [2, 'cm-para-gap'],
      [3, 'cm-para-indent'],
      [4, 'cm-para-gap'],
      [6, 'cm-para-gap'],
    ]);
    expect(v.state.sliceDoc()).toBe(doc.slice(0, 12) + '日本' + doc.slice(12) + '!');
  });

  it('maps codex marks with highlight + live + focus + paragraphs during composition (M4 #9)', () => {
    const codex = codexExtension({
      matcher: buildMatcher(
        buildPatterns([
          { id: 'kaia0001', title: 'Kai Asano', aliases: [{ text: 'Kai', case: 'auto', disabled: false }] },
          { id: 'mara0001', title: 'Mara', aliases: [] },
          { id: 'sumi0001', title: 'Sumi', aliases: [] },
        ]),
      ),
      entries: new Map([
        ['kaia0001', { id: 'kaia0001', kind: 'character', ink: 'kaki' }],
        ['mara0001', { id: 'mara0001', kind: 'character', ink: 'kaki' }],
        ['sumi0001', { id: 'sumi0001', kind: 'character', ink: 'kaki' }],
      ]),
    });
    const doc = 'She said **hello** to **Kai**.\n\nMara waited by the pier.';
    view = makeView(
      EditorState.create({
        doc,
        selection: { anchor: 4 },
        extensions: [new LanguageSupport(markdownLanguage), markdownHighlight, liveStyling, focusDim, paragraphsFor.book, codex],
      }),
    );
    const v = view;
    forceParsing(v, doc.length, 5000);
    const marks = () => ranges(v, decoOf(v, codexMarks)).map(([from, to, , text]) => [from, to, text]);
    expect(marks()).toEqual([
      [24, 27, 'Kai'],
      [32, 36, 'Mara'],
    ]);
    const plugins = [markdownHighlight, liveStyling, focusDim, paragraphDecorations, codexMarks];
    const sets = () => plugins.map((p) => decoOf(v, p));

    setComposing(v, true);
    const atStart = sets();
    v.dispatch({ selection: { anchor: 40 } });
    expect(sets()).toEqual(atStart);
    v.dispatch({ changes: { from: 37, insert: 'S' }, selection: { anchor: 38 } });
    v.dispatch({ changes: { from: 37, to: 38, insert: 'Sumi ' }, selection: { anchor: 42 } });
    v.dispatch({ changes: { from: v.state.doc.length, insert: '!' } });
    for (const set of sets()) {
      set.between(0, v.state.doc.length, (from, to) => {
        expect(from).toBeGreaterThanOrEqual(0);
        expect(to).toBeLessThanOrEqual(v.state.doc.length);
        expect(from).toBeLessThanOrEqual(to);
      });
    }
    expect(marks()).toEqual([
      [24, 27, 'Kai'],
      [32, 36, 'Mara'],
    ]);

    setComposing(v, false);
    v.dispatch({ effects: imeRebuild.of(null) });
    expect(ranges(v, decoOf(v, codexMarks))).toEqual(ranges(v, buildCodex(v)));
    expect(marks()).toEqual([
      [24, 27, 'Kai'],
      [32, 36, 'Mara'],
      [37, 41, 'Sumi'],
    ]);
    expect(ranges(v, decoOf(v, liveStyling))).toEqual(ranges(v, buildLive(v)));
    expect(v.state.sliceDoc()).toBe(doc.slice(0, 37) + 'Sumi ' + doc.slice(37) + '!');
  });

  it('maps everything in "Never show marks" too: highlight + live + focus + paragraphs + codex + marks (M5a #7)', () => {
    const codex = codexExtension({
      matcher: buildMatcher(buildPatterns([{ id: 'mara0001', title: 'Mara', aliases: [] }])),
      entries: new Map([['mara0001', { id: 'mara0001', kind: 'character', ink: 'kaki' }]]),
    });
    const doc = 'She said **hello** to Mara.\n\n# The pier\n\nThe *end*.\n\n![Cap](_assets/x-000000000001.png)\n\nAfter.';
    view = makeView(
      EditorState.create({
        doc,
        selection: { anchor: 12 },
        extensions: [new LanguageSupport(markdownLanguage), markdownHighlight, liveStyling, focusDim, paragraphsFor.book, codex, marksFor.never, images],
      }),
    );
    const v = view;
    forceParsing(v, doc.length, 5000);
    const plugins = [markdownHighlight, liveStyling, focusDim, paragraphDecorations, codexMarks];
    const sets = () => plugins.map((p) => decoOf(v, p));
    const hiddenText = () => {
      const out: string[] = [];
      decoOf(v, liveStyling).between(0, v.state.doc.length, (from, to, deco) => {
        if (deco.spec.live) out.push(v.state.sliceDoc(from, to));
      });
      return out;
    };
    const before = hiddenText();
    expect(before).toEqual(['**', '**', '# ', '*', '*']);

    setComposing(v, true);
    const atStart = sets();
    const imagesAtStart = imageDecorations(v.state);
    expect(ranges(v, imagesAtStart).map(([, , , text]) => text)).toEqual(['![Cap](_assets/x-000000000001.png)']);
    v.dispatch({ selection: { anchor: 40 } });
    expect(sets()).toEqual(atStart);
    v.dispatch({ selection: { anchor: 12 } });
    let changes = ChangeSet.empty(v.state.doc.length);
    const step = (spec: TransactionSpec) => {
      const tr = v.state.update(spec);
      v.dispatch(tr);
      changes = changes.compose(tr.changes);
    };
    step({ changes: { from: 12, insert: 'に' }, selection: { anchor: 13 }, userEvent: 'input.type.compose' });
    step({ changes: { from: 12, to: 13, insert: '日本' }, selection: { anchor: 14 }, userEvent: 'input.type.compose' });
    step({ selection: { anchor: 14, head: 20 } });
    step({ changes: { from: 14, to: 20, insert: '語' }, selection: { anchor: 15 }, userEvent: 'input.type.compose' });
    step({ changes: { from: v.state.doc.length, insert: '!' } });
    for (const set of sets()) {
      set.between(0, v.state.doc.length, (from, to) => {
        expect(from).toBeGreaterThanOrEqual(0);
        expect(to).toBeLessThanOrEqual(v.state.doc.length);
        expect(from).toBeLessThanOrEqual(to);
      });
    }
    expect(v.state.sliceDoc()).toBe('She said **h日本語 to Mara.\n\n# The pier\n\nThe *end*.\n\n![Cap](_assets/x-000000000001.png)\n\nAfter.!');
    expect(ranges(v, imageDecorations(v.state))).toEqual(ranges(v, imagesAtStart.map(changes)));
    plugins.forEach((p, i) => expect(ranges(v, decoOf(v, p))).toEqual(ranges(v, atStart[i].map(changes))));
    expect(hiddenText()).toEqual(['**', '# ', '*', '*']);
    expect(ranges(v, decoOf(v, codexMarks)).map(([, , , text]) => text)).toEqual(['Mara']);
    const s = v.state;
    expect(imeSafe(marksCommands.backspace)(v)).toBe(false);
    expect(v.state).toBe(s);

    setComposing(v, false);
    v.dispatch({ effects: imeRebuild.of(null) });
    expect(hiddenText()).toEqual(['# ', '*', '*']);
    expect(ranges(v, decoOf(v, liveStyling))).toEqual(ranges(v, buildLive(v)));
    expect(ranges(v, decoOf(v, codexMarks))).toEqual(ranges(v, buildCodex(v)));
    expect(ranges(v, decoOf(v, paragraphDecorations))).toEqual(ranges(v, buildParagraphs(v)));
  });

  for (const mode of ['active-line', 'never'] as const) {
    it(`maps critic + footnote with everything else during composition, ${mode} mode (M6a #4)`, () => {
      const codex = codexExtension({
        matcher: buildMatcher(buildPatterns([{ id: 'mara0001', title: 'Mara', aliases: [] }])),
        entries: new Map([['mara0001', { id: 'mara0001', kind: 'character', ink: 'kaki' }]]),
      });
      const doc = 'She {++said **hello**++} to {==Mara==}{>>who?<<} at {--dusk--}[^1].\n\n# The pier {>>x<<}\n\n[^1]: A {~~note~>line~~}.';
      view = makeView(
        EditorState.create({
          doc,
          selection: { anchor: 9 },
          extensions: [proseDialect(), markdownHighlight, liveStyling, focusDim, paragraphsFor.book, codex, marksFor[mode], criticLayer, footnoteLayer],
        }),
      );
      const v = view;
      forceParsing(v, doc.length, 5000);
      const plugins = [markdownHighlight, liveStyling, focusDim, paragraphDecorations, codexMarks, criticDecorations, footnoteDecorations];
      const sets = () => plugins.map((p) => decoOf(v, p));
      const atStart = sets();
      let changes = ChangeSet.empty(v.state.doc.length);
      const step = (spec: TransactionSpec) => {
        const tr = v.state.update(spec);
        v.dispatch(tr);
        changes = changes.compose(tr.changes);
      };
      setComposing(v, true);
      step({ selection: { anchor: doc.indexOf('pier') } });
      expect(sets()).toEqual(atStart);
      step({ selection: { anchor: 9 } });
      step({ changes: { from: 9, insert: 'に' }, selection: { anchor: 10 }, userEvent: 'input.type.compose' });
      step({ changes: { from: 9, to: 10, insert: '日本' }, selection: { anchor: 11 }, userEvent: 'input.type.compose' });
      const ref = v.state.sliceDoc().indexOf('[^1]');
      step({ changes: { from: ref - 1, to: ref + 4, insert: '語' }, userEvent: 'input.type.compose' });
      step({ changes: { from: v.state.doc.length, insert: '!' } });
      for (const set of sets()) {
        set.between(0, v.state.doc.length, (from, to) => {
          expect(from).toBeGreaterThanOrEqual(0);
          expect(to).toBeLessThanOrEqual(v.state.doc.length);
          expect(from).toBeLessThanOrEqual(to);
        });
      }
      expect(v.state.sliceDoc()).toContain('[^1]: A {~~note~>line~~}.!');
      plugins.forEach((p, i) => expect(ranges(v, decoOf(v, p))).toEqual(ranges(v, atStart[i].map(changes))));
      const critic: string[] = [];
      decoOf(v, criticDecorations).between(0, v.state.doc.length, (from, to, deco) => void critic.push(`${v.state.sliceDoc(from, to)}:${deco.spec.class ?? deco.spec.live}`));
      expect(critic).toContain('{++:' + (mode === 'never' ? 'hide' : 'cm-critic-mark cm-md-mark'));
      expect(critic).toContain('{==:hide');
      expect(critic).toContain('Mara:cm-critic-highlight');

      setComposing(v, false);
      v.dispatch({ effects: imeRebuild.of(null) });
      expect(ranges(v, decoOf(v, criticDecorations))).toEqual(ranges(v, buildCritic(v)));
      expect(ranges(v, decoOf(v, footnoteDecorations))).toEqual(ranges(v, buildFootnotes(v)));
    });
  }

  for (const mode of ['active-line', 'never'] as const) {
    it(`maps revision marks with everything else during composition, then colours the composed text, ${mode} mode (M6b #4)`, () => {
      const codex = codexExtension({
        matcher: buildMatcher(buildPatterns([{ id: 'mara0001', title: 'Mara', aliases: [] }])),
        entries: new Map([['mara0001', { id: 'mara0001', kind: 'character', ink: 'kaki' }]]),
      });
      const doc = 'Mara chewed it like it owed him money.{>>why?<<}\n\n# The pier\n\nThe *end*[^1].\n\n[^1]: A note.';
      view = makeView(
        EditorState.create({
          doc,
          selection: { anchor: 9 },
          extensions: [proseDialect(), markdownHighlight, liveStyling, focusDim, paragraphsFor.book, codex, marksFor[mode], criticLayer, footnoteLayer, revisionLayer(2)],
        }),
      );
      const v = view;
      forceParsing(v, doc.length, 5000);
      v.dispatch({ effects: setRevisionMarks.of({ text: doc, marks: [{ from: 5, to: 11, round: 1 }, { from: 15, to: 37, round: 2 }], current: 2 }) });
      const marks = () => revisionRanges(v.state).map((m) => [v.state.sliceDoc(m.from, m.to), m.round]);
      expect(marks()).toEqual([
        ['chewed', 1],
        ['like it owed him money', 2],
      ]);
      const plugins = [markdownHighlight, liveStyling, focusDim, paragraphDecorations, codexMarks, criticDecorations, footnoteDecorations];
      const sets = () => plugins.map((p) => decoOf(v, p));
      const atStart = sets();
      const revAtStart = revisionDecorations(v.state)!;
      let changes = ChangeSet.empty(v.state.doc.length);
      const step = (spec: TransactionSpec) => {
        const tr = v.state.update(spec);
        v.dispatch(tr);
        changes = changes.compose(tr.changes);
      };
      setComposing(v, true);
      step({ selection: { anchor: doc.indexOf('pier') } });
      expect(sets()).toEqual(atStart);
      expect(revisionDecorations(v.state)).toBe(revAtStart);
      step({ selection: { anchor: 9 } });
      step({ changes: { from: 9, insert: 'に' }, selection: { anchor: 10 }, userEvent: 'input.type.compose' });
      step({ changes: { from: 9, to: 10, insert: '日本' }, selection: { anchor: 11 }, userEvent: 'input.type.compose' });
      const money = v.state.sliceDoc().indexOf('money');
      step({ changes: { from: money + 3, to: money + 6, insert: '語' }, userEvent: 'input.type.compose' });
      step({ changes: { from: v.state.doc.length, insert: '!' } });
      plugins.forEach((p, i) => expect(ranges(v, decoOf(v, p))).toEqual(ranges(v, atStart[i].map(changes))));
      expect(ranges(v, revisionDecorations(v.state)!)).toEqual(ranges(v, revAtStart.map(changes)));
      for (const m of revisionRanges(v.state)) {
        expect(m.from).toBeGreaterThanOrEqual(0);
        expect(m.to).toBeLessThanOrEqual(v.state.doc.length);
        expect(m.from).toBeLessThan(m.to);
      }
      expect(marks()).toEqual([
        ['chew日本ed', 1],
        ['like it owed him mon', 2],
      ]);

      setComposing(v, false);
      v.dispatch({ effects: imeRebuild.of(null) });
      expect(marks()).toEqual([
        ['chew', 1],
        ['日本', 2],
        ['ed', 1],
        ['like it owed him mon語', 2],
        ['!', 2],
      ]);
      expect(ranges(v, decoOf(v, criticDecorations))).toEqual(ranges(v, buildCritic(v)));
      expect(v.state.sliceDoc()).toContain('A note.!');
    });
  }

  it('the paragraph Enter is not handled while composing (P1 #1)', () => {
    view = makeView(
      EditorState.create({
        doc: 'かな',
        selection: { anchor: 2 },
        extensions: [new LanguageSupport(markdownLanguage), paragraphsFor.book, imeSafeKeymap(paragraphKeymap)],
      }),
    );
    const v = view;
    setComposing(v, true);
    const enter = new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true });
    v.contentDOM.dispatchEvent(enter);
    expect(enter.defaultPrevented).toBe(false);
    expect(v.state.sliceDoc()).toBe('かな');
    setComposing(v, false);
    const confirm = new KeyboardEvent('keydown', { key: 'Enter', keyCode: 229, bubbles: true, cancelable: true });
    v.contentDOM.dispatchEvent(confirm);
    expect(v.state.sliceDoc()).toBe('かな');
    v.contentDOM.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
    expect(v.state.sliceDoc()).toBe('かな\n\n');
  });

  it('never calls build while composing, then rebuilds once after', () => {
    let builds = 0;
    const mark = Decoration.mark({ class: 'x' });
    const plugin = imeSafeDecorations((v) => {
      builds++;
      const at = v.state.doc.toString().indexOf('Kai');
      return at < 0 ? Decoration.none : Decoration.set([mark.range(at, at + 3)]);
    });
    view = makeView(EditorState.create({ doc: 'Hello Kai', extensions: [plugin] }));
    const v = view;
    const initial = builds;

    setComposing(v, true);
    v.dispatch({ changes: { from: 0, insert: 'かな' } });
    v.dispatch({ changes: { from: 0, to: 2, insert: '仮名' } });
    expect(builds).toBe(initial);
    expect(ranges(v, decoOf(v, plugin))).toEqual([[8, 11, 'x', 'Kai']]);

    v.dispatch({ changes: { from: 5, to: v.state.doc.length } });
    expect(ranges(v, decoOf(v, plugin))).toEqual([]);

    setComposing(v, false);
    v.dispatch({ effects: imeRebuild.of(null) });
    expect(builds).toBe(initial + 1);
  });
});

describe('ime keys', () => {
  it('recognises IME keydowns', () => {
    expect(isImeKey(new KeyboardEvent('keydown', { key: 'Enter', isComposing: true }))).toBe(true);
    expect(isImeKey(new KeyboardEvent('keydown', { key: 'Process', keyCode: 229 }))).toBe(true);
    expect(isImeKey(new KeyboardEvent('keydown', { key: 'Enter' }))).toBe(false);
  });

  it('imeSafe commands bail out while composing', () => {
    view = makeView(EditorState.create({ doc: 'x' }));
    let ran = 0;
    const cmd = imeSafe(() => {
      ran++;
      return true;
    });
    expect(cmd(view)).toBe(true);
    setComposing(view, true);
    expect(cmd(view)).toBe(false);
    expect(ran).toBe(1);
  });
});
