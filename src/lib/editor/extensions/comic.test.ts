import { afterEach, describe, expect, it } from 'vitest';
import { Compartment, EditorSelection, EditorState } from '@codemirror/state';
import type { EditorView } from '@codemirror/view';
import { markdownLanguage } from '@codemirror/lang-markdown';
import { LanguageSupport } from '@codemirror/language';
import { makeView } from '../../test/dom';
import { setLocale } from '../../i18n';
import { comicEditorExtension } from './comic';
import { COMIC_MODE_OFF, COMIC_MODE_ON, comicMode } from './comicMode';
import { liveStyling, marksMode } from './live';

let view: EditorView | null = null;
afterEach(() => {
  view?.destroy();
  view = null;
  setLocale('en');
});

const SAMPLE = [
  '## Page — Opening',
  '![rough](../_assets/roughs/sk-df1f6c4b3c77.ksketch.json)',
  '',
  '### Panel',
  'SORA: Late again.',
].join('\n');

describe('comic Live Preview rough chips', () => {
  it('replaces untouched rough lines with RoughChipWidget without AddressWidget overlap and expands on caret', () => {
    view = makeView(
      EditorState.create({
        doc: SAMPLE,
        selection: { anchor: 0 },
        extensions: [
          new LanguageSupport(markdownLanguage),
          comicMode.of(true),
          liveStyling,
          comicEditorExtension,
        ],
      }),
    );

    const roughLine = view.state.doc.line(2);
    expect(view.dom.querySelector('.cm-comic-rough-chip.is-replaced')).not.toBeNull();
    expect(view.dom.querySelector('.cm-md-addr')).toBeNull();
    expect(view.dom.textContent).not.toContain('../_assets/roughs/sk-df1f6c4b3c77.ksketch.json');

    view.dispatch({ selection: EditorSelection.cursor(roughLine.from + 2) });
    expect(view.dom.querySelector('.cm-comic-rough-chip.is-replaced')).toBeNull();
    expect(view.dom.querySelector('.cm-comic-rough-chip')).not.toBeNull();
    expect(view.dom.textContent).toContain('../_assets/roughs/sk-df1f6c4b3c77.ksketch.json');

    view.dispatch({ selection: EditorSelection.cursor(view.state.doc.line(5).from) });
    expect(view.dom.querySelector('.cm-comic-rough-chip.is-replaced')).not.toBeNull();
    expect(view.dom.textContent).not.toContain('../_assets/roughs/sk-df1f6c4b3c77.ksketch.json');
  });

  it('still expands rough line on caret under default marksMode never so cursor is never trapped', () => {
    const roughStart = SAMPLE.indexOf('![rough]');
    view = makeView(
      EditorState.create({
        doc: SAMPLE,
        selection: { anchor: 0 },
        extensions: [
          new LanguageSupport(markdownLanguage),
          comicMode.of(true),
          marksMode.of('never'),
          liveStyling,
          comicEditorExtension,
        ],
      }),
    );

    expect(view.dom.querySelector('.cm-comic-rough-chip.is-replaced')).not.toBeNull();
    view.dispatch({ selection: EditorSelection.cursor(roughStart + 3) });
    expect(view.dom.querySelector('.cm-comic-rough-chip.is-replaced')).toBeNull();
    expect(view.dom.textContent).toContain('../_assets/roughs/sk-df1f6c4b3c77.ksketch.json');
  });

  it('clears AddressWidget cleanly when comicMode compartment reconfigures from off to on', () => {
    const comicComp = new Compartment();
    view = makeView(
      EditorState.create({
        doc: SAMPLE,
        selection: { anchor: 0 },
        extensions: [
          new LanguageSupport(markdownLanguage),
          comicComp.of(COMIC_MODE_OFF),
          marksMode.of('active-line'),
          liveStyling,
          comicEditorExtension,
        ],
      }),
    );

    expect(view.dom.querySelector('.cm-md-addr')).not.toBeNull();
    view.dispatch({ effects: comicComp.reconfigure(COMIC_MODE_ON) });
    expect(view.dom.querySelector('.cm-md-addr')).toBeNull();
    expect(view.dom.querySelector('.cm-comic-rough-chip.is-replaced')).not.toBeNull();
  });
});
