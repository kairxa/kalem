import { afterEach, describe, expect, it, vi } from 'vitest';
import { Compartment, EditorSelection, EditorState } from '@codemirror/state';
import type { EditorView } from '@codemirror/view';
import { markdownLanguage } from '@codemirror/lang-markdown';
import { LanguageSupport } from '@codemirror/language';
import { makeView } from '../../test/dom';
import { setLocale } from '../../i18n';
import { comicEditorExtension } from './comic';
import { COMIC_MODE_OFF, COMIC_MODE_ON, comicMode } from './comicMode';
import { markdownHighlight } from './highlight';
import { imageDocId } from './images';
import { liveStyling, marksMode } from './live';
import { storyboardStore } from '../../storyboard/store.svelte';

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

  it('renders human Rough sketch chip for primary sketch without UUID filename and keeps underlay/prior non-interactive', () => {
    const doc = [
      '## Page — Opening',
      '![rough](../_assets/roughs/sk-df1f6c4b3c77.ksketch.json)',
      '![rough underlay](../_assets/roughs/underlay.png)',
      '![prior rough (leading)](../_assets/roughs/sk-old.ksketch.json)',
      '',
      '### Panel',
      'SORA: Late again.',
    ].join('\n');
    const prevAssets = storyboardStore.roughsVersion;
    const hasSpy = vi.spyOn(storyboardStore, 'hasRough').mockReturnValue(true);
    try {
      void prevAssets;
      view = makeView(
        EditorState.create({
          doc,
          selection: { anchor: 0 },
          extensions: [
            new LanguageSupport(markdownLanguage),
            imageDocId.of('doc-1'),
            comicMode.of(true),
            liveStyling,
            comicEditorExtension,
          ],
        }),
      );

      const primary = view.dom.querySelector('[data-testid="comic-rough-chip"].is-interactive');
      expect(primary).not.toBeNull();
      expect(primary?.textContent).toContain('Rough sketch');
      expect(primary?.textContent).toContain('Edit');
      expect(primary?.textContent).not.toContain('.ksketch.json');
      expect(primary?.getAttribute('role')).toBeNull();
      expect(primary?.getAttribute('tabindex')).toBeNull();

      const underlay = view.dom.querySelector('[data-testid="comic-underlay-chip"]');
      expect(underlay).not.toBeNull();
      expect(underlay?.classList.contains('is-interactive')).toBe(false);

      const nonInteractiveChips = Array.from(view.dom.querySelectorAll('[data-testid="comic-rough-chip"]')).filter(
        (el) => !el.classList.contains('is-interactive'),
      );
      expect(nonInteractiveChips).toHaveLength(1);
      expect(nonInteractiveChips[0].textContent).toContain('sk-old.ksketch.json');
    } finally {
      hasSpy.mockRestore();
    }
  });

  it('decorates unmasked leading shot cues as .cm-comic-cue without amber .cm-md-link and skips fenced cues', () => {
    const doc = [
      '## Page — Opening',
      '',
      '### Panel',
      '[wide] Opening beat of the chapter.',
      '[close] SORA: Late again.',
      '~~~',
      '[wide] fenced example',
      '~~~',
      'See [notes](https://example.com) for details.',
    ].join('\n');
    view = makeView(
      EditorState.create({
        doc,
        selection: { anchor: 0 },
        extensions: [
          new LanguageSupport(markdownLanguage),
          comicMode.of(true),
          markdownHighlight,
          liveStyling,
          comicEditorExtension,
        ],
      }),
    );

    const cues = Array.from(view.dom.querySelectorAll('.cm-comic-cue')).map((el) => el.textContent);
    expect(cues).toEqual(['[wide]', '[close]']);
    const links = Array.from(view.dom.querySelectorAll('.cm-md-link')).map((el) => el.textContent);
    expect(links.some((txt) => txt?.includes('wide') || txt?.includes('close'))).toBe(false);
    expect(links.some((txt) => txt?.includes('notes'))).toBe(true);
    const speakers = Array.from(view.dom.querySelectorAll('.cm-comic-speaker')).map((el) => el.textContent);
    expect(speakers).toEqual(['SORA']);
  });
});
