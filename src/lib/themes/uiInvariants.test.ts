import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join, relative } from 'node:path';
import { describe, expect, it } from 'vitest';

const SRC = join(process.cwd(), 'src');

function walk(dir: string, out: string[] = []): string[] {
  for (const name of readdirSync(dir)) {
    const full = join(dir, name);
    const st = statSync(full);
    if (st.isDirectory()) walk(full, out);
    else if (full.endsWith('.svelte') || full.endsWith('.css')) out.push(full);
  }
  return out;
}

function extractCss(file: string, text: string): string {
  if (file.endsWith('.css')) return text;
  const styles: string[] = [];
  for (const m of text.matchAll(/<style\b[^>]*>([\s\S]*?)<\/style>/gi)) styles.push(m[1]);
  return styles.join('\n');
}

interface RuleBlock {
  selector: string;
  body: string;
}

function parseBlocks(css: string): RuleBlock[] {
  const clean = css.replace(/\/\*[\s\S]*?\*\//g, '');
  const blocks: RuleBlock[] = [];
  const stack: { sel: string; start: number }[] = [];
  let tokenStart = 0;
  for (let i = 0; i < clean.length; i++) {
    const ch = clean[i];
    if (ch === '{') {
      const sel = clean.slice(tokenStart, i).trim();
      stack.push({ sel, start: i + 1 });
      tokenStart = i + 1;
    } else if (ch === '}') {
      const top = stack.pop();
      if (top && !top.sel.startsWith('@')) {
        blocks.push({ selector: top.sel, body: clean.slice(top.start, i) });
      }
      tokenStart = i + 1;
    } else if (ch === ';' && stack.length > 0) {
      tokenStart = i + 1;
    }
  }
  return blocks;
}

function baseClasses(selector: string): string[] {
  const hits: string[] = [];
  for (const part of selector.split(',')) {
    const last = part.trim().split(/[\s>+~]+/).pop() ?? '';
    const m = last.match(/\.([A-Za-z_-][A-Za-z0-9_-]*)/g);
    if (m) hits.push(...m);
  }
  return hits;
}

function hasOneSidedInsetShadow(body: string): string | null {
  for (const m of body.matchAll(/box-shadow\s*:\s*([^;]+)/gi)) {
    const value = m[1].replace(/\s+/g, ' ').trim();
    const layers = value.split(/,(?![^()]*\))/);
    for (const layer of layers) {
      if (!/\binset\b/i.test(layer)) continue;
      const withoutInset = layer.replace(/\binset\b/gi, '').replace(/var\([^)]*\)|color-mix\([^)]*(?:\([^)]*\)[^)]*)*\)|oklch\([^)]*\)|rgba?\([^)]*\)|#[0-9a-f]{3,8}/gi, '').trim();
      const lengths = [...withoutInset.matchAll(/-?\d+(?:\.\d+)?(?:px|rem|em)?/g)].map((x) => parseFloat(x[0]));
      if (lengths.length >= 2) {
        const [ox, oy] = lengths;
        const blur = lengths[2] ?? 0;
        if ((ox !== 0 || oy !== 0) && Math.abs(blur) <= 1) {
          if (/(?:white|var\(--shadow\)|oklch\(\s*1\s+0\s+0\b)/i.test(layer) && Math.abs(ox) <= 1 && Math.abs(oy) <= 1) continue;
          return layer.trim();
        }
      }
    }
  }
  return null;
}

function maxRadiusPx(body: string): number {
  let max = 0;
  for (const m of body.matchAll(/border-(?:(?:top|bottom)-(?:left|right)-)?radius\s*:\s*([^;]+)/gi)) {
    const val = m[1].trim();
    if (/^0(?:px|rem|em|%)?$/.test(val)) continue;
    if (/var\(--radius-sheet\)/.test(val)) max = Math.max(max, 16);
    else if (/var\(--radius-sheet-float\)/.test(val)) max = Math.max(max, 14);
    else if (/var\(--radius-(?:btn|lg|pill)\)/.test(val)) max = Math.max(max, 6);
    else if (/var\(--radius-sm\)/.test(val)) max = Math.max(max, 4);
    else if (/var\(--radius-card\)/.test(val)) max = Math.max(max, 3);
    else if (/var\(--radius-/.test(val)) max = Math.max(max, 4);
    for (const n of val.matchAll(/(\d+(?:\.\d+)?)(px|rem|em|%)/g)) {
      const v = parseFloat(n[1]);
      max = Math.max(max, n[2] === 'rem' || n[2] === 'em' ? v * 16 : v);
    }
  }
  return max;
}

function hasThickOneSidedBorder(selector: string, body: string, radius: number): string | null {
  if (/::(?:before|after)\b/.test(selector) && /\bwidth\s*:\s*0\b/.test(body)) return null;
  for (const m of body.matchAll(/border-(left|right|top|bottom)(?:-width)?\s*:\s*([^;]+)/gi)) {
    const side = m[1].toLowerCase();
    const val = m[2].trim();
    const px = val.match(/^(\d+(?:\.\d+)?)px\b/);
    if (!px || parseFloat(px[1]) < 2 || /\btransparent\b/i.test(val)) continue;
    if (side === 'bottom' && /\bkbd\b/i.test(selector)) continue;
    if (side === 'top' && radius < 4) continue;
    return m[0].trim();
  }
  return null;
}

describe('UI mechanical invariants', () => {
  it('never applies a one-sided inset accent bar or thick curved side/bottom/top border to a rounded element', () => {
    const offenders: string[] = [];
    for (const file of walk(SRC)) {
      const css = extractCss(file, readFileSync(file, 'utf8'));
      const blocks = parseBlocks(css);
      const classRadius = new Map<string, number>();
      for (const b of blocks) {
        const r = maxRadiusPx(b.body);
        if (r >= 2) {
          for (const cls of baseClasses(b.selector)) {
            classRadius.set(cls, Math.max(classRadius.get(cls) ?? 0, r));
          }
        }
      }
      for (const b of blocks) {
        const inherited = Math.max(0, ...baseClasses(b.selector).map((cls) => classRadius.get(cls) ?? 0));
        const radius = Math.max(maxRadiusPx(b.body), inherited);
        if (radius < 2) continue;
        const hit = hasOneSidedInsetShadow(b.body) ?? hasThickOneSidedBorder(b.selector, b.body, radius);
        if (hit) offenders.push(`${relative(process.cwd(), file)} :: ${b.selector} (r=${radius}px) -> ${hit}`);
      }
    }
    expect(offenders, 'Rounded elements must never use one-sided inset accent shadows or thick curved one-sided borders').toEqual([]);
  });

  it('keeps room header kicker rows and primary toolbars left-anchored instead of space-between across wide monitors', () => {
    const targets: [string, RegExp][] = [
      ['src/lib/components/codex/CodexRoomHead.svelte', /\.kicker-row\s*\{[^}]*justify-content\s*:\s*space-between/s],
      ['src/lib/components/codex/CodexRoomHead.svelte', /\.title-row\s*\{[^}]*justify-content\s*:\s*space-between/s],
      ['src/views/Codex.svelte', /\.toolbar\s*\{[^}]*justify-content\s*:\s*space-between/s],
      ['src/lib/components/codex/family/FamilyTreeToolbar.svelte', /\.ft-bar\s*\{[^}]*justify-content\s*:\s*space-between/s],
      ['src/lib/components/codex/pinboard/PinBoardToolbar.svelte', /\.pb-bar\s*\{[^}]*justify-content\s*:\s*space-between/s],
      ['src/views/Plot.svelte', /\.kicker-row\s*\{[^}]*justify-content\s*:\s*space-between/s],
      ['src/lib/components/plot/grid/Toolbar.svelte', /\.tools\s*\{[^}]*justify-content\s*:\s*space-between/s],
      ['src/views/Plan.svelte', /\.top\s*\{[^}]*justify-content\s*:\s*space-between/s],
      ['src/views/Timeline.svelte', /\.tl-top\s*\{[^}]*justify-content\s*:\s*space-between/s],
      ['src/views/History.svelte', /\.hhead\s*\{[^}]*justify-content\s*:\s*space-between/s],
      ['src/lib/components/board/BoardHeader.svelte', /\.bhead\s*\{[^}]*justify-content\s*:\s*space-between/s],
      ['src/lib/components/plot/PhonePlot.svelte', /\.p-top\s*\{[^}]*justify-content\s*:\s*space-between/s],
    ];
    const offenders: string[] = [];
    for (const [rel, pattern] of targets) {
      const text = readFileSync(join(process.cwd(), rel), 'utf8');
      if (pattern.test(text)) offenders.push(`${rel} matched ${pattern}`);
    }
    expect(offenders).toEqual([]);
  });

  it('scanner catches rounded inset accent bars and curved borders while allowing achromatic 1px bevels and crisp <=3px top dye slips', () => {
    expect(hasOneSidedInsetShadow('box-shadow: inset 0 -1.5px 0 var(--akari);')).not.toBeNull();
    expect(hasOneSidedInsetShadow('box-shadow: inset 2px 0 0 var(--akari);')).not.toBeNull();
    expect(hasOneSidedInsetShadow('box-shadow: inset 0 1px 0 var(--akari);')).not.toBeNull();
    expect(hasOneSidedInsetShadow('box-shadow: inset 0 1px 0 oklch(1 0 0 / 0.04);')).toBeNull();
    expect(hasOneSidedInsetShadow('box-shadow: inset 0 0 0 1px var(--line);')).toBeNull();
    expect(hasThickOneSidedBorder('.card', 'border-left: 3px solid var(--akari);', 3)).not.toBeNull();
    expect(hasThickOneSidedBorder('.btn', 'border-bottom: 2px solid var(--akari);', 4)).not.toBeNull();
    expect(hasThickOneSidedBorder('.pop', 'border-top: 2px solid var(--akari);', 6)).not.toBeNull();
    expect(hasThickOneSidedBorder('.card', 'border-top: 2px solid var(--c);', 3)).toBeNull();
    expect(hasThickOneSidedBorder('kbd', 'border-bottom-width: 2px;', 4)).toBeNull();
  });
});
