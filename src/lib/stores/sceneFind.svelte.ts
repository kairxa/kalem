import { editorView } from '../editor/codemirror';
import { isComposing } from '../editor/ime';
import { t } from '../i18n';
import { settings } from './settings.svelte';
import { formatNumber } from './stats.svelte';
import { ui } from './ui.svelte';

interface SceneFindMatch {
  from: number;
  to: number;
}

type FindEngine = typeof import('../writing/sceneFindEngine');

let enginePromise: Promise<FindEngine> | null = null;
function loadEngine(): Promise<FindEngine> {
  return (enginePromise ??= import('../writing/sceneFindEngine'));
}

class SceneFindStore {
  open = $state(false);
  showReplace = $state(false);
  query = $state('');
  replacement = $state('');
  matchCase = $state(false);
  wholeWord = $state(false);
  matches = $state.raw<readonly SceneFindMatch[]>([]);
  activeIndex = $state(-1);
  focusSeq = $state(0);
  #seq = 0;
  #replacing = false;
  #touched = false;

  get activeMatch(): SceneFindMatch | null {
    return this.activeIndex >= 0 && this.activeIndex < this.matches.length ? this.matches[this.activeIndex] : null;
  }

  openBar(opts?: { replace?: boolean; seed?: string }): void {
    this.open = true;
    if (opts?.replace !== undefined) this.showReplace = opts.replace;
    const seed = opts?.seed?.trim();
    if (seed && seed.length <= 120 && !seed.includes('\n')) {
      this.query = seed;
      this.#touched = true;
    }
    this.focusSeq++;
    void this.recompute(true);
  }

  openFromSelection(replace = false): void {
    const view = editorView();
    const shouldSeed = !!view && (!this.open || view.hasFocus);
    const sel = shouldSeed ? view.state.selection.main : null;
    const seed = shouldSeed && sel && !sel.empty ? view.state.doc.sliceString(sel.from, sel.to) : undefined;
    this.openBar({ replace, seed });
  }

  close(restoreEditor = false): void {
    if (!this.open) return;
    const target = restoreEditor && this.#touched ? this.activeMatch : null;
    this.open = false;
    this.matches = [];
    this.activeIndex = -1;
    this.#touched = false;
    this.#seq++;
    if (!restoreEditor) return;
    const view = editorView();
    if (!view) return;
    if (target) {
      void loadEngine().then((engine) => {
        if (editorView() === view) engine.selectMatchAndFocus(view, target);
      });
    } else {
      view.focus();
    }
  }

  setQuery(next: string): void {
    if (this.query === next) return;
    this.query = next;
    this.#touched = true;
    void this.recompute(true);
  }

  setReplacement(next: string): void {
    this.replacement = next;
  }

  toggleCase(): void {
    this.matchCase = !this.matchCase;
    void this.recompute(true);
  }

  toggleWholeWord(): void {
    this.wholeWord = !this.wholeWord;
    void this.recompute(true);
  }

  toggleReplace(): void {
    this.showReplace = !this.showReplace;
  }

  #clearMatches(): void {
    this.matches = [];
    this.activeIndex = -1;
  }

  #applyMatches(found: readonly SceneFindMatch[], anchor: number, revealNearest: boolean): void {
    this.matches = found;
    if (!found.length) {
      this.activeIndex = -1;
      return;
    }
    const idx = found.findIndex((m) => m.from >= anchor);
    this.activeIndex = idx >= 0 ? idx : 0;
    if (revealNearest) this.#scrollToActive();
  }

  async recompute(revealNearest = false, resetActive = false): Promise<void> {
    if (!this.open) return;
    const seq = ++this.#seq;
    const prevFrom = resetActive ? null : (this.activeMatch?.from ?? null);
    if (resetActive) this.#clearMatches();
    if (!editorView()?.state || !this.query) return this.#clearMatches();
    const engine = await loadEngine();
    if (seq !== this.#seq || !this.open) return;
    const liveState = editorView()?.state;
    if (!liveState || !this.query) return this.#clearMatches();
    const found = engine.computeSceneMatches(liveState, this.#opts());
    const anchor = revealNearest || prevFrom === null ? liveState.selection.main.from : prevFrom;
    this.#applyMatches(found, anchor, revealNearest);
  }

  step(dir: 1 | -1): void {
    if (!this.open || !this.matches.length) return;
    this.#touched = true;
    const n = this.matches.length;
    this.activeIndex = this.activeIndex < 0 ? (dir > 0 ? 0 : n - 1) : (this.activeIndex + dir + n) % n;
    this.#scrollToActive();
  }

  #canMutate(view: ReturnType<typeof editorView>): view is NonNullable<ReturnType<typeof editorView>> {
    return !!view && this.open && editorView() === view && !view.state.readOnly && !isComposing(view) && !!this.query;
  }

  async replaceCurrent(): Promise<boolean> {
    const view = editorView();
    if (this.#replacing || !this.#canMutate(view)) return false;
    this.#replacing = true;
    try {
      const engine = await loadEngine();
      if (!this.#canMutate(view)) return false;
      const fresh = engine.computeSceneMatches(view.state, this.#opts());
      if (!fresh.length) {
        this.matches = [];
        this.activeIndex = -1;
        return false;
      }
      const anchor = this.activeMatch?.from ?? view.state.selection.main.from;
      const idx = fresh.findIndex((m) => m.from >= anchor);
      const target = fresh[idx >= 0 ? idx : 0];
      this.#touched = true;
      const res = engine.applyReplaceOne(view, target, this.replacement);
      if (res.skippedRubyBoundary) {
        ui.toast(t('furigana.replaceSkippedBoundary', { n: '1' }), 'info', { key: 'scene-find-replace' });
        if (this.matches.length > 1) this.step(1);
        return false;
      }
      if (res.touchesRuby) {
        ui.toast(t('furigana.replacedInsideNotice'), 'info', { key: 'scene-find-ruby' });
      }
      await this.recompute(true);
      return res.replaced;
    } finally {
      this.#replacing = false;
    }
  }

  async replaceAll(): Promise<number> {
    const view = editorView();
    if (this.#replacing || !this.#canMutate(view)) return 0;
    this.#replacing = true;
    try {
      const engine = await loadEngine();
      if (!this.#canMutate(view)) return 0;
      const res = engine.applyReplaceAllDetailed(view, this.#opts(), this.replacement);
      await this.recompute(false);
      if (res.replaced > 0) {
        const msg = res.replaced === 1 ? t('search.replaced1') : t('search.replaced', { n: formatNumber(res.replaced) });
        const suffix = res.skippedRubyBoundary > 0
          ? ` · ${t('furigana.replaceSkippedBoundary', { n: formatNumber(res.skippedRubyBoundary) })}`
          : res.touchesRuby
            ? ` · ${t('furigana.replacedInsideNotice')}`
            : '';
        ui.toast(`${msg}${suffix}`, 'info', { key: 'scene-find-replace' });
      } else if (res.skippedRubyBoundary > 0) {
        ui.toast(t('furigana.replaceSkippedBoundary', { n: formatNumber(res.skippedRubyBoundary) }), 'info', { key: 'scene-find-replace' });
      }
      return res.replaced;
    } finally {
      this.#replacing = false;
    }
  }

  #opts() {
    return {
      query: this.query,
      matchCase: this.matchCase,
      wholeWord: this.wholeWord,
      marksMode: settings.formattingMarks,
    };
  }

  #scrollToActive(): void {
    const view = editorView();
    const cur = this.activeMatch;
    if (!view || !cur) return;
    const from = cur.from;
    void loadEngine().then((engine) => {
      if (editorView() === view) engine.scrollMatchIntoView(view, from);
    });
  }

  reset(): void {
    this.open = false;
    this.showReplace = false;
    this.query = '';
    this.replacement = '';
    this.matches = [];
    this.activeIndex = -1;
    this.#touched = false;
    this.#seq++;
  }
}

export const sceneFind = new SceneFindStore();
