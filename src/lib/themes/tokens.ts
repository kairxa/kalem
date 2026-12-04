type TokenKind = 'color' | 'length';
type TokenFallback = 'base' | 'derived';

export interface TokenSpec {
  name: string;
  kind: TokenKind;
  required: boolean;
  alpha: boolean;
  fallback: TokenFallback;
  range?: { min: number; max: number };
  meaning: string;
}

const c = (name: string, required: boolean, meaning: string, alpha = false, fallback: TokenFallback = 'base'): TokenSpec => ({
  name,
  kind: 'color',
  required,
  alpha,
  fallback,
  meaning,
});

export const TOKENS: readonly TokenSpec[] = [
  c('bg', true, 'The page and the desk: the ground of every view.'),
  c('bg-rail', true, 'The title bar and the spine.'),
  c('bg-drawer', true, 'The Contents sheet.'),
  c('bg-raise', true, 'Cards, menus, sheets and popovers.'),
  c('bg-hover', true, 'Hovered and selected rows.'),
  c('line', true, 'Borders and rules.'),
  c('line-soft', true, 'Quiet dividers.'),
  c('ink', true, 'Prose and primary text.'),
  c('ink-2', true, 'Secondary text.'),
  c('ink-3', true, 'Labels and meta text.'),
  c('ink-dim', true, 'Focus mode: the paragraphs that recede (still readable).'),
  c('akari', true, 'Lantern: the caret, the open scene, progress; selection and focus ring by default.'),
  c('shu', true, 'Red pencil: comments, errors, conflicts.'),
  c('kaki', true, 'People (Codex).'),
  c('koke', true, 'Places (Codex), Done, insertions.'),
  c('ai', true, 'Draft, research, the Writing chart.'),
  c('fuji', true, 'Revised, collections, revision marks (rev-2 by default).'),
  c('kuchiba', true, 'Folders.'),
  c('nezumi', true, 'To Do, the trash, deletions.'),
  c('seiji', false, 'Items (Codex): celadon.'),
  c('chart-ink', false, 'The Writing chart bars (quieter than the prose).'),
  c('chart-neg', false, 'The Writing chart: days with fewer words.'),
  c('close-hover', false, 'The window close button on hover.'),
  c('shadow', false, 'The shadow under sheets and cards.', true),
  c('glow', false, 'Lantern light pooled behind the text column.', true),
  c('glow-focus', false, 'The same light in focus mode.', true),
  c('glow-welcome', false, 'The same light on the Welcome screen.', true),
  c('selection', false, 'The selection wash (default: akari at 26 %).', true, 'derived'),
  c('focus-ring', false, 'The keyboard focus ring (default: akari at 70 %).', true, 'derived'),
  c('ins-bg', false, 'Compare: the wash under inserted text (default: koke at 16 %).', true, 'derived'),
  c('ins-line', false, 'Compare: the underline of inserted text (default: koke).', false, 'derived'),
  c('del-ink', false, 'Compare: deleted text (default: nezumi).', false, 'derived'),
  c('rev-1', false, 'Revision marks: text added in rounds 1, 5, 9… (default: ai).', false, 'derived'),
  c('rev-2', false, 'Revision marks: text added in rounds 2, 6, 10… (default: fuji).', false, 'derived'),
  c('rev-3', false, 'Revision marks: text added in rounds 3, 7, 11… (default: kuchiba).', false, 'derived'),
  c('rev-4', false, 'Revision marks: text added in rounds 4, 8, 12… (default: kaki).', false, 'derived'),
  { name: 'focus-ring-width', kind: 'length', required: false, alpha: false, fallback: 'base', range: { min: 1, max: 3 }, meaning: 'The focus ring width in px.' },
];

export const GLASS_TOKENS: readonly TokenSpec[] = [
  { ...c('bg-rail', false, 'Frosted title bar and spine.', true), required: false },
  { ...c('bg-drawer', false, 'Frosted Contents sheet.', true), required: false },
  { ...c('bg-raise', false, 'Frosted menus, sheets, popovers and toasts.', true), required: false },
  { name: 'blur', kind: 'length', required: false, alpha: false, fallback: 'base', range: { min: 0, max: 48 }, meaning: 'The backdrop blur radius in px.' },
  c('edge', false, 'The hairline edge of frosted surfaces (the refraction rim on Chromium).', true),
];

export const GLASS_MIN_ALPHA = 0.5;

export const REQUIRED_TOKENS = TOKENS.filter((t) => t.required).map((t) => t.name);
export const TOKEN_NAMES = TOKENS.map((t) => t.name);

export const BUILTIN_THEME_IDS = ['utsuwa-dark', 'utsuwa-light', 'paper', 'high-contrast', 'glass'] as const;
export const RESERVED_THEME_IDS: readonly string[] = [...BUILTIN_THEME_IDS, 'auto', 'system', 'dark', 'light'];
export const THEME_ID = /^[a-z0-9][a-z0-9-]{0,39}$/;
export const THEME_MAX_BYTES = 65_536;
