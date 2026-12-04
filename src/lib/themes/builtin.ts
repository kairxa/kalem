import { BUILTIN_THEME_IDS } from './tokens';
import { parseTheme, type Theme, type ThemeProblem } from './validate';

const files = import.meta.glob<string>('./builtin/*.json', { eager: true, query: '?raw', import: 'default' });

export interface BuiltinEntry {
  theme: Theme;
  problems: ThemeProblem[];
}

function load(): BuiltinEntry[] {
  const out: BuiltinEntry[] = [];
  for (const id of BUILTIN_THEME_IDS) {
    const text = files[`./builtin/${id}.json`];
    if (text === undefined) continue;
    const { theme, problems } = parseTheme(text, { source: 'builtin' });
    if (theme && theme.id === id) out.push({ theme, problems });
    else console.warn(`[kalem] built-in theme ${id} is unusable`, problems);
  }
  return out;
}

export const BUILTIN: readonly BuiltinEntry[] = load();
export const BUILTIN_THEMES: readonly Theme[] = BUILTIN.map((b) => b.theme);

export const PAINTED_BY_CSS: readonly string[] = ['utsuwa-dark', 'utsuwa-light'];

export function builtinTheme(id: string): Theme | null {
  return BUILTIN_THEMES.find((t) => t.id === id) ?? null;
}

export function utsuwa(light: boolean): Theme {
  return builtinTheme(light ? 'utsuwa-light' : 'utsuwa-dark')!;
}
