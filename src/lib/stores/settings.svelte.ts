import { load, type Store } from '@tauri-apps/plugin-store';
import { detectLocale, setLocale, type Locale } from '../i18n';
import { isLocale } from '../i18n/locales';
import { applyTypography } from '../editor/typography';
import { smartDashes } from '../editor/extensions/dashes';
import { smartQuotes } from '../editor/extensions/quotes';
import { setFormattingMarks, setTypewriterScroll } from '../editor/setup';
import type { VeilScope } from '../editor/extensions/veil';
import { QUOTE_CARD_THEME_IDS, type QuoteCardAspect } from '../themes/quoteCardIds';
import type { Commonness, GenderFilter, SessionMode } from '../ipc';
import type { DrawingExportBackground } from '../ipc/types/DrawingExportBackground';
import type { DrawingExportFormat } from '../ipc/types/DrawingExportFormat';
import type { DrawingExportSize } from '../ipc/types/DrawingExportSize';
import { stats } from './stats.svelte';
import type { BoardView } from './ui.svelte';
import { THEME_ID } from '../themes/tokens';
import { themes } from './themes.svelte';

export type BoardViews = Record<string, Record<string, BoardView>>;
export type OutlinerColumns = Record<string, string[]>;
export type LastScenes = Record<string, string>;

export type ThemeSetting = 'auto' | (string & {});
export type Theme = 'dark' | 'light';
const NOT_THEME_IDS = ['auto', 'system', 'dark', 'light'];
const LEGACY_THEMES: Record<string, string> = { dark: 'utsuwa-dark', light: 'utsuwa-light' };
const isThemeId = (v: unknown): v is string => typeof v === 'string' && THEME_ID.test(v) && !NOT_THEME_IDS.includes(v);
export type ParagraphStyle = 'spaced' | 'book';
export type EditorFont = 'literata' | 'plex-sans' | 'plex-mono' | 'atkinson' | `system:${string}`;
const BUNDLED_FONTS = ['literata', 'plex-sans', 'plex-mono', 'atkinson'] as const;

export const TYPE_RANGES = {
  editorSize: { min: 14, max: 26, step: 1 },
  editorLeading: { min: 1.3, max: 2.1, step: 0.02 },
  editorWidth: { min: 520, max: 900, step: 10 },
} as const;

export interface NamesFilterSetting {
  cultures: string[];
  gender: GenderFilter;
  commonness: Commonness;
  mix: boolean;
}
export const DEFAULT_NAMES_FILTER: NamesFilterSetting = { cultures: [], gender: 'any', commonness: 'any', mix: false };

export interface DrawingExportPref {
  format: DrawingExportFormat;
  blue_pencil: boolean;
  include_guides: boolean;
  include_underlay: boolean;
  include_empty_pages: boolean;
  background: DrawingExportBackground;
  size: DrawingExportSize;
}

export const DEFAULT_DRAWING_EXPORT: DrawingExportPref = {
  format: 'psd',
  blue_pencil: true,
  include_guides: true,
  include_underlay: false,
  include_empty_pages: true,
  background: 'white_paper',
  size: 'print300',
};

export type FormattingMarks = 'active-line' | 'never';
export type GrammarDialect = 'american' | 'british' | 'canadian' | 'australian';
export type GrammarPreset = 'fiction' | 'standard';
export type Hint = 'bubble';
const HINTS: readonly Hint[] = ['bubble'];

export interface Settings {
  contentsOpen: boolean;
  locale: 'auto' | Locale;
  theme: ThemeSetting;
  themeLight: string;
  themeDark: string;
  sessionMode: SessionMode;
  showTargets: boolean;
  boardViews: BoardViews;
  outlinerColumns: OutlinerColumns;
  lastSceneByProject: LastScenes;
  detailsOpen: boolean;
  editorFont: EditorFont;
  editorSize: number;
  editorLeading: number;
  editorWidth: number;
  paragraphStyle: ParagraphStyle;
  namesFilter: NamesFilterSetting;
  drawingExport: DrawingExportPref;
  formattingMarks: FormattingMarks;
  hintsSeen: Hint[];
  smartDashes: boolean;
  smartQuotes: boolean;
  fileNamesFollowTitles: boolean;
  revisionMarks: boolean;
  plotOrders: PlotOrders;
  plotSynopses: boolean;
  contextOpen: boolean;
  reopenLast: boolean;
  notesInline: boolean;
  grammarEnabled: boolean;
  grammarDialect: GrammarDialect;
  grammarPreset: GrammarPreset;
  typewriterScroll: boolean;
  veilScope: VeilScope;
  quoteCardTheme: string;
  quoteCardAspect: QuoteCardAspect;
  quoteCardColophon: boolean;
  keepBesideWidth: number;
}

export type PlotOrder = 'manuscript' | 'story';
export type PlotOrders = Record<string, PlotOrder>;

export type Typography = Pick<Settings, 'editorFont' | 'editorSize' | 'editorLeading' | 'editorWidth' | 'paragraphStyle'>;
const TYPOGRAPHY_KEYS = ['editorFont', 'editorSize', 'editorLeading', 'editorWidth', 'paragraphStyle'] as const satisfies readonly (keyof Typography)[];
export const TYPOGRAPHY_DEFAULTS: Typography = {
  editorFont: 'literata',
  editorSize: 18,
  editorLeading: 1.66,
  editorWidth: 680,
  paragraphStyle: 'book',
};

const SETTINGS_FILE = 'settings.json';
export const DEFAULT_SETTINGS: Settings = {
  contentsOpen: true,
  locale: 'auto',
  theme: 'auto',
  themeLight: 'utsuwa-light',
  themeDark: 'utsuwa-dark',
  sessionMode: 'app_opened',
  showTargets: true,
  boardViews: {},
  outlinerColumns: {},
  lastSceneByProject: {},
  detailsOpen: false,
  ...TYPOGRAPHY_DEFAULTS,
  namesFilter: DEFAULT_NAMES_FILTER,
  drawingExport: DEFAULT_DRAWING_EXPORT,
  formattingMarks: 'never',
  hintsSeen: [],
  smartDashes: true,
  smartQuotes: true,
  fileNamesFollowTitles: true,
  revisionMarks: true,
  plotOrders: {},
  plotSynopses: false,
  contextOpen: false,
  reopenLast: true,
  notesInline: false,
  grammarEnabled: false,
  grammarDialect: 'american',
  grammarPreset: 'fiction',
  typewriterScroll: false,
  veilScope: 'line',
  quoteCardTheme: 'paper',
  quoteCardAspect: 'square',
  quoteCardColophon: false,
  keepBesideWidth: 380,
};

const isRecord = (v: unknown): v is Record<string, unknown> => !!v && typeof v === 'object' && !Array.isArray(v);
const isBoardViews = (v: unknown): v is BoardViews =>
  isRecord(v) && Object.values(v).every((m) => isRecord(m) && Object.values(m).every((x) => x === 'corkboard' || x === 'outliner'));
const inRange = (r: { min: number; max: number }) => (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v) && v >= r.min && v <= r.max;
const isEditorFont = (v: unknown): v is EditorFont =>
  typeof v === 'string' && ((BUNDLED_FONTS as readonly string[]).includes(v) || /^system:\S.{0,199}$/s.test(v));
const isColumns = (v: unknown): v is OutlinerColumns =>
  isRecord(v) && Object.values(v).every((cols) => Array.isArray(cols) && cols.every((c) => typeof c === 'string'));
const isLastScenes = (v: unknown): v is LastScenes =>
  isRecord(v) && Object.values(v).every((id) => typeof id === 'string' && id.length > 0);

const isNamesFilter = (v: unknown): v is NamesFilterSetting =>
  isRecord(v) &&
  Array.isArray(v.cultures) &&
  v.cultures.length <= 64 &&
  v.cultures.every((c) => typeof c === 'string' && /^[a-z]{2,3}$/.test(c)) &&
  (v.gender === 'any' || v.gender === 'm' || v.gender === 'f') &&
  (v.commonness === 'common' || v.commonness === 'any' || v.commonness === 'rare') &&
  typeof v.mix === 'boolean';

const isDrawingExportPref = (v: unknown): v is DrawingExportPref =>
  isRecord(v) &&
  (v.format === 'psd' || v.format === 'png') &&
  typeof v.blue_pencil === 'boolean' &&
  typeof v.include_guides === 'boolean' &&
  typeof v.include_underlay === 'boolean' &&
  typeof v.include_empty_pages === 'boolean' &&
  (v.background === 'transparent' || v.background === 'white_paper') &&
  (v.size === 'print300' || v.size === 'screen1600');

const VALID: { [K in keyof Settings]: (v: unknown) => v is Settings[K] } = {
  contentsOpen: (v): v is boolean => typeof v === 'boolean',
  locale: (v): v is Settings['locale'] => v === 'auto' || isLocale(v),
  theme: (v): v is ThemeSetting => v === 'auto' || (typeof v === 'string' && v in LEGACY_THEMES) || isThemeId(v),
  themeLight: isThemeId,
  themeDark: isThemeId,
  sessionMode: (v): v is SessionMode => v === 'app_opened' || v === 'midnight',
  showTargets: (v): v is boolean => typeof v === 'boolean',
  boardViews: isBoardViews,
  outlinerColumns: isColumns,
  lastSceneByProject: isLastScenes,
  detailsOpen: (v): v is boolean => typeof v === 'boolean',
  editorFont: isEditorFont,
  editorSize: inRange(TYPE_RANGES.editorSize),
  editorLeading: inRange(TYPE_RANGES.editorLeading),
  editorWidth: inRange(TYPE_RANGES.editorWidth),
  paragraphStyle: (v): v is ParagraphStyle => v === 'spaced' || v === 'book',
  namesFilter: isNamesFilter,
  drawingExport: isDrawingExportPref,
  formattingMarks: (v): v is FormattingMarks => v === 'active-line' || v === 'never',
  hintsSeen: (v): v is Hint[] => Array.isArray(v) && v.length <= 16 && v.every((h) => (HINTS as readonly unknown[]).includes(h)),
  smartDashes: (v): v is boolean => typeof v === 'boolean',
  smartQuotes: (v): v is boolean => typeof v === 'boolean',
  fileNamesFollowTitles: (v): v is boolean => typeof v === 'boolean',
  revisionMarks: (v): v is boolean => typeof v === 'boolean',
  plotOrders: (v): v is PlotOrders => isRecord(v) && Object.values(v).every((x) => x === 'manuscript' || x === 'story'),
  plotSynopses: (v): v is boolean => typeof v === 'boolean',
  contextOpen: (v): v is boolean => typeof v === 'boolean',
  reopenLast: (v): v is boolean => typeof v === 'boolean',
  notesInline: (v): v is boolean => typeof v === 'boolean',
  grammarEnabled: (v): v is boolean => typeof v === 'boolean',
  grammarDialect: (v): v is GrammarDialect => v === 'american' || v === 'british' || v === 'canadian' || v === 'australian',
  grammarPreset: (v): v is GrammarPreset => v === 'fiction' || v === 'standard',
  typewriterScroll: (v): v is boolean => typeof v === 'boolean',
  veilScope: (v): v is VeilScope => v === 'line' || v === 'paragraph' || v === 'full',
  quoteCardTheme: (v): v is string => typeof v === 'string' && QUOTE_CARD_THEME_IDS.includes(v),
  quoteCardAspect: (v): v is QuoteCardAspect => v === 'square' || v === 'portrait' || v === 'wide',
  quoteCardColophon: (v): v is boolean => typeof v === 'boolean',
  keepBesideWidth: (v): v is number => typeof v === 'number' && Number.isFinite(v) && v >= 320 && v <= 560,
};

const LIGHT_QUERY = '(prefers-color-scheme: light)';
const normaliseTheme = (v: string) => LEGACY_THEMES[v] ?? v;
const BOOTED = typeof document !== 'undefined' && document.documentElement.hasAttribute('data-theme-id');

export class SettingsStore {
  contentsOpen = $state(DEFAULT_SETTINGS.contentsOpen);
  locale = $state<Settings['locale']>(DEFAULT_SETTINGS.locale);
  theme = $state<ThemeSetting>(DEFAULT_SETTINGS.theme);
  themeLight = $state(DEFAULT_SETTINGS.themeLight);
  themeDark = $state(DEFAULT_SETTINGS.themeDark);
  sessionMode = $state<SessionMode>(DEFAULT_SETTINGS.sessionMode);
  showTargets = $state(DEFAULT_SETTINGS.showTargets);
  boardViews = $state.raw<BoardViews>(DEFAULT_SETTINGS.boardViews);
  outlinerColumns = $state.raw<OutlinerColumns>(DEFAULT_SETTINGS.outlinerColumns);
  lastSceneByProject = $state.raw<LastScenes>(DEFAULT_SETTINGS.lastSceneByProject);
  detailsOpen = $state(DEFAULT_SETTINGS.detailsOpen);
  editorFont = $state<EditorFont>(DEFAULT_SETTINGS.editorFont);
  editorSize = $state(DEFAULT_SETTINGS.editorSize);
  editorLeading = $state(DEFAULT_SETTINGS.editorLeading);
  editorWidth = $state(DEFAULT_SETTINGS.editorWidth);
  paragraphStyle = $state<ParagraphStyle>(DEFAULT_SETTINGS.paragraphStyle);
  namesFilter = $state.raw<NamesFilterSetting>(DEFAULT_SETTINGS.namesFilter);
  drawingExport = $state.raw<DrawingExportPref>(DEFAULT_SETTINGS.drawingExport);
  formattingMarks = $state<FormattingMarks>(DEFAULT_SETTINGS.formattingMarks);
  hintsSeen = $state.raw<Hint[]>(DEFAULT_SETTINGS.hintsSeen);
  smartDashes = $state(DEFAULT_SETTINGS.smartDashes);
  smartQuotes = $state(DEFAULT_SETTINGS.smartQuotes);
  fileNamesFollowTitles = $state(DEFAULT_SETTINGS.fileNamesFollowTitles);
  revisionMarks = $state(DEFAULT_SETTINGS.revisionMarks);
  plotOrders = $state.raw<PlotOrders>(DEFAULT_SETTINGS.plotOrders);
  plotSynopses = $state(DEFAULT_SETTINGS.plotSynopses);
  contextOpen = $state(DEFAULT_SETTINGS.contextOpen);
  reopenLast = $state(DEFAULT_SETTINGS.reopenLast);
  notesInline = $state(DEFAULT_SETTINGS.notesInline);
  grammarEnabled = $state(DEFAULT_SETTINGS.grammarEnabled);
  grammarDialect = $state<GrammarDialect>(DEFAULT_SETTINGS.grammarDialect);
  grammarPreset = $state<GrammarPreset>(DEFAULT_SETTINGS.grammarPreset);
  typewriterScroll = $state(DEFAULT_SETTINGS.typewriterScroll);
  veilScope = $state<VeilScope>(DEFAULT_SETTINGS.veilScope);
  quoteCardTheme = $state(DEFAULT_SETTINGS.quoteCardTheme);
  quoteCardAspect = $state<QuoteCardAspect>(DEFAULT_SETTINGS.quoteCardAspect);
  quoteCardColophon = $state(DEFAULT_SETTINGS.quoteCardColophon);
  keepBesideWidth = $state(DEFAULT_SETTINGS.keepBesideWidth);
  effectiveTheme = $state<Theme>('dark');
  systemLight = $state(false);
  #store: Store | null = null;

  constructor() {
    if (typeof window === 'undefined') return;
    const mq = typeof window.matchMedia === 'function' ? window.matchMedia(LIGHT_QUERY) : null;
    this.systemLight = !!mq?.matches;
    mq?.addEventListener('change', (e) => {
      this.systemLight = e.matches;
      this.#applyTheme();
    });
    themes.onChange(() => this.#applyTheme());
    window.addEventListener('languagechange', () => {
      if (this.locale === 'auto') this.#applyLocale();
    });
    if (BOOTED) this.effectiveTheme = document.documentElement.dataset.theme === 'light' ? 'light' : 'dark';
    else this.#applyTheme();
  }

  async init(): Promise<void> {
    try {
      const store = await load(SETTINGS_FILE, { defaults: { ...DEFAULT_SETTINGS }, autoSave: 300 });
      for (const key of Object.keys(DEFAULT_SETTINGS) as (keyof Settings)[]) {
        const value = await store.get(key);
        if (VALID[key](value)) (this as unknown as Settings)[key] = (key === 'theme' ? normaliseTheme(value as string) : value) as never;
      }
      this.#store = store;
    } catch {
      this.#store = null;
    }
    this.#applyLocale();
    this.#applyTheme();
    applyTypography(this.typography);
    setFormattingMarks(this.formattingMarks);
    setTypewriterScroll(this.typewriterScroll);
    smartDashes.on = this.smartDashes;
    smartQuotes.on = this.smartQuotes;
  }

  async flush(): Promise<void> {
    await this.#store?.save().catch(() => {});
  }

  hold<K extends keyof Settings>(key: K, value: Settings[K]): void {
    if (VALID[key](value)) (this as unknown as Settings)[key] = value;
  }

  set<K extends keyof Settings>(key: K, value: Settings[K]): void {
    if (!VALID[key](value)) return;
    if (key === 'theme') value = normaliseTheme(value as string) as Settings[K];
    const changed = (this as unknown as Settings)[key] !== value;
    (this as unknown as Settings)[key] = value;
    this.#store?.set(key, value).catch(() => {});
    if (!changed) return;
    if (key === 'locale') this.#applyLocale();
    if (key === 'theme' || key === 'themeLight' || key === 'themeDark') this.#applyTheme();
    if (key === 'sessionMode') void stats.refresh();
    if ((TYPOGRAPHY_KEYS as readonly string[]).includes(key)) applyTypography(this.typography);
    if (key === 'formattingMarks') setFormattingMarks(this.formattingMarks);
    if (key === 'typewriterScroll') setTypewriterScroll(this.typewriterScroll);
    if (key === 'smartDashes') smartDashes.on = this.smartDashes;
    if (key === 'smartQuotes') smartQuotes.on = this.smartQuotes;
  }

  markHintSeen(hint: Hint): void {
    if (!this.hintsSeen.includes(hint)) this.set('hintsSeen', [...this.hintsSeen, hint]);
  }

  get typography(): Typography {
    const { editorFont, editorSize, editorLeading, editorWidth, paragraphStyle } = this;
    return { editorFont, editorSize, editorLeading, editorWidth, paragraphStyle };
  }

  resetTypography(): void {
    for (const key of TYPOGRAPHY_KEYS) this.set(key, TYPOGRAPHY_DEFAULTS[key]);
  }

  restoreTypography(prev: Typography): void {
    for (const key of TYPOGRAPHY_KEYS) this.set(key, prev[key]);
  }

  boardView(projectId: string, scope: string): BoardView | null {
    return this.boardViews[projectId]?.[scope] ?? null;
  }

  setBoardView(projectId: string, scope: string, view: BoardView): void {
    if (this.boardView(projectId, scope) === view) return;
    const forProject = { ...this.boardViews[projectId], [scope]: view };
    this.set('boardViews', { ...this.boardViews, [projectId]: forProject });
  }

  columnsFor(projectId: string): string[] | null {
    return this.outlinerColumns[projectId] ?? null;
  }

  setColumns(projectId: string, columns: string[]): void {
    this.set('outlinerColumns', { ...this.outlinerColumns, [projectId]: [...columns] });
  }

  lastScene(projectId: string): string | null {
    return this.lastSceneByProject[projectId] ?? null;
  }

  setLastScene(projectId: string, sceneId: string): void {
    if (this.lastScene(projectId) === sceneId) return;
    this.set('lastSceneByProject', { ...this.lastSceneByProject, [projectId]: sceneId });
  }

  toggleContents(): void {
    this.set('contentsOpen', !this.contentsOpen);
  }

  get resolvedLocale(): Locale {
    return this.locale === 'auto' ? detectLocale() : this.locale;
  }

  #applyLocale(): void {
    setLocale(this.resolvedLocale);
  }

  get themeChoice(): { theme: string; themeLight: string; themeDark: string } {
    return { theme: this.theme, themeLight: this.themeLight, themeDark: this.themeDark };
  }

  #applyTheme(): void {
    this.effectiveTheme = themes.apply(this.themeChoice, this.systemLight).base;
  }
}

export const settings = new SettingsStore();
