import { contrast, over, parseColor, type Rgb } from './color';
import { BASE_TOKENS, type Theme } from './validate';

export interface Check {
  rule: string;
  what: string;
  ratio: number;
  min: number;
}

const GROUNDS = ['bg', 'bg-rail', 'bg-drawer', 'bg-raise', 'bg-hover'];
const INKS = ['akari', 'shu', 'kaki', 'koke', 'ai', 'fuji', 'kuchiba', 'nezumi', 'seiji'];

export const DERIVED: Record<string, { from: string; pct: Record<'dark' | 'light', number> }> = {
  selection: { from: 'akari', pct: { dark: 26, light: 26 } },
  'focus-ring': { from: 'akari', pct: { dark: 70, light: 75 } },
  'ins-bg': { from: 'koke', pct: { dark: 16, light: 16 } },
  'ins-line': { from: 'koke', pct: { dark: 100, light: 100 } },
  'del-ink': { from: 'nezumi', pct: { dark: 100, light: 100 } },
  'rev-1': { from: 'ai', pct: { dark: 100, light: 100 } },
  'rev-2': { from: 'fuji', pct: { dark: 100, light: 100 } },
  'rev-3': { from: 'kuchiba', pct: { dark: 100, light: 100 } },
  'rev-4': { from: 'kaki', pct: { dark: 100, light: 100 } },
};

const REV_TOKENS = ['rev-1', 'rev-2', 'rev-3', 'rev-4'];

interface Paint {
  rgb: Rgb;
  alpha: number;
}

function resolve(theme: Pick<Theme, 'base' | 'tokens'>): (name: string) => Paint {
  const values: Record<string, string> = { ...BASE_TOKENS[theme.base], ...theme.tokens };
  const paint = (css: string): Paint => {
    const c = parseColor(css);
    if (!c) throw new Error(`unresolvable ${css}`);
    return { rgb: c.rgb, alpha: c.alpha };
  };
  return (name) => {
    if (values[name]) return paint(values[name]);
    const d = DERIVED[name];
    if (!d) throw new Error(`no value for ${name}`);
    return { rgb: paint(values[d.from]).rgb, alpha: d.pct[theme.base] / 100 };
  };
}

type CheckPush = (rule: string, what: string, a: Rgb, b: Rgb, min: number) => void;

function appendHighContrastChecks(theme: Theme, rgb: (n: string) => Rgb, ring: Rgb, check: CheckPush, out: Check[]) {
  for (const g of GROUNDS) check('HC', `ink on ${g}`, rgb('ink'), rgb(g), 7);
  for (const g of ['bg', 'bg-drawer']) check('HC', `ink-2 on ${g}`, rgb('ink-2'), rgb(g), 7);
  for (const n of ['ink-3', 'ink-dim', ...INKS]) for (const g of GROUNDS) check('HC', `${n} on ${g}`, rgb(n), rgb(g), 4.5);
  const width = parseFloat(theme.tokens['focus-ring-width'] ?? '1px');
  out.push({ rule: 'HC', what: 'focus-ring-width ≥ 2px', ratio: width, min: 2 });
  check('HC', 'focus-ring against bg (AA text)', ring, rgb('bg'), 4.5);
  check('HC', 'line against bg', rgb('line'), rgb('bg'), 3);
  check('HC', 'line against bg-raise', rgb('line'), rgb('bg-raise'), 3);
}

function appendGlassChecks(glassTokens: Record<string, string>, rgb: (n: string) => Rgb, check: CheckPush) {
  const behind: [string, Rgb][] = [
    ['black', [0, 0, 0]],
    ['white', [1, 1, 1]],
    ['bg', rgb('bg')],
  ];
  for (const g of ['bg-rail', 'bg-drawer', 'bg-raise']) {
    const glass = parseColor(glassTokens[g] ?? '');
    if (!glass) continue;
    for (const [label, under] of behind) {
      const ground = over(glass.rgb, glass.alpha, under);
      for (const n of ['ink', 'ink-2', 'ink-3', 'akari']) check('Glass', `${n} on glass.${g} over ${label}`, rgb(n), ground, 4.5);
    }
  }
}

export function contrastChecks(theme: Theme): Check[] {
  const get = resolve(theme);
  const rgb = (n: string) => get(n).rgb;
  const wash = (n: string, ground: Rgb, alpha = 1) => over(get(n).rgb, get(n).alpha * alpha, ground);
  const out: Check[] = [];
  const check: CheckPush = (rule, what, a, b, min) => {
    out.push({ rule, what, ratio: contrast(a, b), min });
  };

  for (const ink of ['ink', 'ink-2', 'ink-3']) for (const g of GROUNDS) check('C1', `${ink} on ${g}`, rgb(ink), rgb(g), 4.5);
  for (const g of ['bg', 'bg-drawer']) check('C2', `ink-dim on ${g}`, rgb('ink-dim'), rgb(g), 4.5);
  for (const ink of INKS) for (const g of ['bg', 'bg-drawer']) check('C3', `${ink} on ${g}`, rgb(ink), rgb(g), 4.5);
  for (const ink of INKS) {
    for (const g of ['bg', 'bg-drawer', 'bg-rail']) check('C4', `${ink} on its 15% tile over ${g}`, rgb(ink), over(rgb(ink), 0.15, rgb(g)), 3);
  }
  for (const g of ['bg', 'bg-drawer', 'bg-hover']) check('C5', `akari on ${g}`, rgb('akari'), rgb(g), 4.5);
  for (const g of ['bg', 'bg-drawer']) {
    const ins = wash('ins-bg', rgb(g));
    check('C6', `ink on ins-bg over ${g}`, rgb('ink'), ins, 4.5);
    check('C6', `ink-2 on ins-bg over ${g}`, rgb('ink-2'), ins, 4.5);
    check('C6', `del-ink on ${g}`, wash('del-ink', rgb(g)), rgb(g), 4.5);
  }
  for (const n of ['chart-ink', 'chart-neg']) {
    check('C7', `${n} on bg`, rgb(n), rgb('bg'), 3);
    out.push({ rule: 'C7', what: `${n} quieter than ink-2`, ratio: contrast(rgb('ink-2'), rgb('bg')) - contrast(rgb(n), rgb('bg')), min: 0.0001 });
  }
  for (const n of ['ai', 'nezumi', 'shu']) check('C7', `${n} on bg`, rgb(n), rgb('bg'), 3);
  for (const g of ['bg', 'bg-raise']) check('C8', `ink on selection over ${g}`, rgb('ink'), wash('selection', rgb(g)), 4.5);
  const ring = wash('focus-ring', rgb('bg'));
  check('C9', 'focus-ring against bg', ring, rgb('bg'), 3);
  check('C9', 'focus-ring against bg-raise', ring, rgb('bg-raise'), 3);
  for (const ink of INKS) check('C10', `ink on ${ink}'s 14% wash over bg`, rgb('ink'), over(rgb(ink), 0.14, rgb('bg')), 4.5);
  for (const rev of REV_TOKENS) {
    const r = wash(rev, rgb('bg'));
    check('C11', `${rev} on bg`, r, rgb('bg'), 4.5);
    check('C11', `${rev} on selection over bg`, r, wash('selection', rgb('bg')), 3);
    check('C11', `${rev} on ins-bg over bg`, r, wash('ins-bg', rgb('bg')), 3);
  }

  if (theme.id === 'high-contrast') appendHighContrastChecks(theme, rgb, ring, check, out);
  if (theme.glass) appendGlassChecks(theme.glass, rgb, check);
  return out;
}

export const failures = (checks: Check[]) => checks.filter((c) => !(c.ratio >= c.min));
