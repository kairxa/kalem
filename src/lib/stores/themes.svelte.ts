import { open } from '../ipc/dialog';
import { getLocale, t, type MessageKey } from '../i18n';
import { ipc, KalemError, type ThemeFile, type ThemesListing } from '../ipc';
import { applyTheme, CACHE_KEY, type CacheEntry } from '../themes/apply';
import { BUILTIN, builtinTheme, utsuwa } from '../themes/builtin';
import { parseColor, parseLength } from '../themes/color';
import { THEME_ID, TOKENS } from '../themes/tokens';
import { baseName, themeFileName } from '../themes/fileName';
import { fileProblem, parseTheme, type Theme, type ThemeProblem } from '../themes/validate';
import { ui } from './ui.svelte';

type CardState = 'ok' | 'notes' | 'unusable';

export interface ThemeCard {
  key: string;
  theme: Theme | null;
  source: 'builtin' | 'community';
  file: string | null;
  problems: ThemeProblem[];
  state: CardState;
}

interface ThemeChoice {
  theme: string;
  themeLight: string;
  themeDark: string;
}

export type WhyCode = 'not_absolute' | 'not_file' | 'not_json_ext' | 'too_large' | 'not_utf8' | 'other';

const stateOf = (theme: Theme | null, problems: ThemeProblem[]): CardState => (!theme ? 'unusable' : problems.length ? 'notes' : 'ok');

const BUILTIN_CARDS: ThemeCard[] = BUILTIN.map(({ theme, problems }) => ({
  key: theme.id,
  theme,
  source: 'builtin',
  file: null,
  problems,
  state: stateOf(theme, problems),
}));

export const themeName = (theme: Theme) => theme.name[getLocale()] ?? theme.name.en;
export const cardLabel = (card: ThemeCard) => (card.theme ? themeName(card.theme) : (card.file ?? card.key));

export function problemText(p: ThemeProblem): string {
  return t(`theme.problem.${p.code}` as MessageKey, { key: p.key ?? '', on: p.on ?? '', ratio: p.ratio ?? '' });
}

export function communityCards(files: readonly ThemeFile[]): ThemeCard[] {
  const taken: string[] = [];
  const sorted = [...files].sort((a, b) => (a.file < b.file ? -1 : a.file > b.file ? 1 : 0));
  return sorted.map((f) => {
    const { theme, problems } =
      f.error || f.text === null ? { theme: null, problems: [fileProblem(f.error ?? 'unreadable')] } : parseTheme(f.text, { source: 'community', file: f.file, takenIds: taken });
    if (theme) taken.push(theme.id);
    return { key: theme ? theme.id : `file:${f.file}`, theme, source: 'community', file: f.file, problems, state: stateOf(theme, problems) };
  });
}

export function whyCode(e: unknown): WhyCode {
  if (!(e instanceof KalemError) || e.kind !== 'invalid') return 'other';
  const m = e.message.toLowerCase();
  for (const code of ['not_absolute', 'not_file', 'not_json_ext', 'too_large', 'not_utf8'] as const) if (m.includes(code)) return code;
  if (m.includes('absolute')) return 'not_absolute';
  if (m.includes('utf-8') || m.includes('utf8')) return 'not_utf8';
  if (m.includes('.json')) return 'not_json_ext';
  if (m.includes('large') || m.includes('65536') || m.includes('65,536') || m.includes('64 k')) return 'too_large';
  if (m.includes('file')) return 'not_file';
  return 'other';
}

function fromCache(id: string): Theme | null {
  let entries: unknown[] = [];
  try {
    const cache = JSON.parse(localStorage.getItem(CACHE_KEY) ?? 'null');
    if (cache?.v === 1) entries = [cache.fixed, cache.light, cache.dark];
  } catch {
    return null;
  }
  const e = entries.find((x): x is CacheEntry => !!x && typeof x === 'object' && (x as CacheEntry).id === id);
  if (!e || !THEME_ID.test(e.id) || (e.base !== 'dark' && e.base !== 'light') || !Array.isArray(e.tokens)) return null;
  const tokens: Record<string, string> = {};
  for (const spec of TOKENS) {
    const pair = e.tokens.find((p) => Array.isArray(p) && p[0] === spec.name);
    if (!pair) continue;
    const v = spec.kind === 'color' ? parseColor(pair[1])?.css : parseLength(pair[1], spec.range!);
    if (v) tokens[spec.name] = v;
  }
  return { id, name: { en: id, id }, base: e.base, author: null, tokens, glass: e.glass === true ? {} : null, source: 'community', file: null };
}

class ThemesStore {
  community = $state.raw<ThemeCard[]>([]);
  dir = $state<string | null>(null);
  loaded = $state(false);
  missing = $state<string | null>(null);
  current = $state.raw<Theme>(utsuwa(false));
  reveal = $state<string | null>(null);
  #onChange: (() => void) | null = null;
  #listing: Promise<void> | null = null;

  get cards(): ThemeCard[] {
    const collator = new Intl.Collator(getLocale(), { sensitivity: 'base', numeric: true });
    const byLabel = (a: ThemeCard, b: ThemeCard) => collator.compare(cardLabel(a), cardLabel(b)) || collator.compare(a.file ?? '', b.file ?? '');
    const usable = this.community.filter((c) => c.theme).sort(byLabel);
    const unusable = this.community.filter((c) => !c.theme).sort(byLabel);
    return [...BUILTIN_CARDS, ...usable, ...unusable];
  }

  get available(): Theme[] {
    return this.cards.flatMap((c) => (c.theme ? [c.theme] : []));
  }

  find(id: string): Theme | null {
    return builtinTheme(id) ?? this.community.find((c) => c.theme?.id === id)?.theme ?? null;
  }

  onChange(fn: () => void): void {
    this.#onChange = fn;
  }

  #pick(id: string, systemLight: boolean): { theme: Theme; missing: string | null } {
    const found = this.find(id);
    if (found) return { theme: found, missing: null };
    const cached = this.loaded ? null : fromCache(id);
    if (cached) return { theme: cached, missing: null };
    return { theme: utsuwa(systemLight), missing: this.loaded ? id : null };
  }

  resolve(choice: ThemeChoice, systemLight: boolean): { theme: Theme; missing: string | null } {
    const id = choice.theme === 'auto' ? (systemLight ? choice.themeLight : choice.themeDark) : choice.theme;
    return this.#pick(id, systemLight);
  }

  apply(choice: ThemeChoice, systemLight: boolean): Theme {
    const { theme, missing } = this.resolve(choice, systemLight);
    this.missing = missing;
    this.current = theme;
    const plan = {
      follow: choice.theme === 'auto',
      light: this.#pick(choice.themeLight, true).theme,
      dark: this.#pick(choice.themeDark, false).theme,
    };
    applyTheme(theme, plan);
    return theme;
  }

  #setListing(listing: ThemesListing): void {
    this.dir = listing.dir;
    this.community = communityCards(listing.files);
  }

  load(): Promise<void> {
    this.#listing ??= (async () => {
      try {
        this.#setListing(await ipc.themesList());
      } catch {
        this.community = [];
      } finally {
        this.loaded = true;
        this.#listing = null;
      }
      this.#onChange?.();
    })();
    return this.#listing;
  }

  async add(): Promise<void> {
    let picked: string | string[] | null;
    try {
      picked = await open({ multiple: false, directory: false, filters: [{ name: t('settings.themeFileFilter'), extensions: ['json'] }] });
    } catch (e) {
      ui.report(e);
      return;
    }
    if (typeof picked !== 'string') return;
    await this.#import(picked, false);
  }

  async #import(path: string, replace: boolean): Promise<void> {
    let added: ThemeFile;
    try {
      added = await ipc.themeImport(path, replace);
    } catch (e) {
      if (!replace && e instanceof KalemError && e.kind === 'already_exists') {
        this.#confirmReplace(path);
        return;
      }
      ui.toast(t('toast.themeAddFailed', { reason: t(`theme.why.${whyCode(e)}` as MessageKey) }), 'error', { key: 'theme-add' });
      return;
    }
    await this.load();
    const card = this.community.find((c) => c.file === added.file);
    if (!card) {
      ui.toast(t('toast.themeAdded', { name: added.file }), 'info', { key: 'theme-add' });
      return;
    }
    if (card.state === 'unusable') {
      const reason = card.problems[0] ? problemText(card.problems[0]) : '';
      ui.toast(t('toast.themeAddedUnusable', { file: added.file, reason }), 'warn', { key: 'theme-add' });
    } else if (card.state === 'notes') {
      ui.toast(t('toast.themeAddedNotes', { name: cardLabel(card), n: card.problems.length }), 'info', { key: 'theme-add' });
    } else {
      ui.toast(t('toast.themeAdded', { name: cardLabel(card) }), 'info', { key: 'theme-add' });
    }
    this.reveal = card.key;
  }

  #confirmReplace(path: string): void {
    const file = themeFileName(baseName(path));
    const old = this.community.find((c) => c.file === file);
    ui.confirm = {
      title: t('confirm.themeReplaceTitle', { file }),
      items: [{ id: file, kind: 'file', title: old ? cardLabel(old) : file, icon: 'doc', tint: 'ai', detail: old?.theme ? file : undefined }],
      more: 0,
      note: t('confirm.themeReplaceNote', { file }),
      ok: t('confirm.themeReplaceOk'),
      run: () => this.#import(path, true),
      afterRun: () => {},
    };
  }

  confirmRemove(card: ThemeCard, afterRun: () => void): void {
    const file = card.file;
    if (!file) return;
    ui.confirm = {
      title: t('confirm.themeRemoveTitle', { name: cardLabel(card) }),
      items: [{ id: file, kind: 'file', title: cardLabel(card), icon: 'doc', tint: 'ai', detail: card.theme ? file : undefined }],
      more: 0,
      note: t('confirm.themeRemoveNote', { file }),
      ok: t('confirm.themeRemoveOk'),
      run: () => this.remove(file),
      afterRun,
    };
  }

  async remove(file: string): Promise<void> {
    try {
      this.#setListing(await ipc.themeRemove(file));
    } catch (e) {
      ui.report(e);
      return;
    }
    this.#onChange?.();
  }

  reset(): void {
    this.community = [];
    this.dir = null;
    this.loaded = false;
    this.missing = null;
    this.reveal = null;
    this.#listing = null;
  }
}

export const themes = new ThemesStore();
