import { ipc, type SystemFont } from '../ipc';
import type { EditorFont, Typography } from '../stores/settings.svelte';
import { setParagraphStyle } from './setup';

const SANS_FALLBACK = "'Segoe UI', system-ui, -apple-system, 'Noto Sans', sans-serif";

export const BUNDLED_STACKS: Record<Exclude<EditorFont, `system:${string}`>, string> = {
  literata: 'var(--serif)',
  'plex-sans': `'IBM Plex Sans', ${SANS_FALLBACK}`,
  'plex-mono': "'IBM Plex Mono', ui-monospace, 'Cascadia Mono', monospace",
  atkinson: `'Atkinson Hyperlegible', ${SANS_FALLBACK}`,
};

export function quoteFamily(family: string): string {
  return `"${family.replace(/[\\"]/g, (c) => `\\${c}`).replace(/[\n\r\f]/g, ' ')}"`;
}

export function systemFamily(font: EditorFont): string | null {
  return font.startsWith('system:') ? font.slice('system:'.length) : null;
}

export function fontStack(font: EditorFont): string {
  const family = systemFamily(font);
  if (family === null) return BUNDLED_STACKS[font as keyof typeof BUNDLED_STACKS] ?? BUNDLED_STACKS.literata;
  return `${quoteFamily(family)}, var(--serif)`;
}

export function typographyVars(t: Typography, missing = false): Record<string, string> {
  const size = t.editorSize;
  const focusSize = size + 2;
  return {
    '--prose-font': missing ? BUNDLED_STACKS.literata : fontStack(t.editorFont),
    '--prose-size': `${size}px`,
    '--prose-leading': String(t.editorLeading),
    '--prose-opsz': `'opsz' ${size}`,
    '--text-w': `${t.editorWidth}px`,
    '--focus-w': `${t.editorWidth - 40}px`,
    '--focus-prose-size': `${focusSize}px`,
    '--focus-prose-leading': String(Math.round((t.editorLeading + 0.06) * 100) / 100),
    '--focus-prose-opsz': `'opsz' ${focusSize}`,
  };
}

let fontsPromise: Promise<SystemFont[]> | null = null;
let fonts: SystemFont[] | null = null;
let lastApplied: Typography | null = null;
let missing: string | null = null;
const listeners = new Set<() => void>();

export function systemFonts(): Promise<SystemFont[]> {
  fontsPromise ??= ipc.fontsList().then(
    (list) => (fonts = list),
    (e) => {
      console.warn('[kalem] fonts_list', e);
      fontsPromise = null;
      return [];
    },
  );
  return fontsPromise;
}

export function loadedSystemFonts(): SystemFont[] | null {
  return fonts;
}

export function missingFont(): string | null {
  return missing;
}

export function onMissingFontChange(fn: () => void): () => void {
  listeners.add(fn);
  return () => listeners.delete(fn);
}

function setMissing(family: string | null): void {
  if (missing === family) return;
  missing = family;
  for (const fn of listeners) fn();
}

const isInstalled = (list: SystemFont[], family: string) => {
  const want = family.toLowerCase();
  return list.some((f) => f.family.toLowerCase() === want);
};

function writeVars(t: Typography): void {
  if (typeof document === 'undefined') return;
  const style = document.documentElement.style;
  for (const [name, value] of Object.entries(typographyVars(t, missing !== null))) style.setProperty(name, value);
}

export function applyTypography(typography: Typography): void {
  lastApplied = typography;
  const family = systemFamily(typography.editorFont);
  if (family === null) {
    setMissing(null);
  } else if (fonts) {
    setMissing(isInstalled(fonts, family) ? null : family);
  } else {
    setMissing(null);
    void systemFonts().then((list) => {
      if (lastApplied !== typography) return;
      setMissing(fonts && !isInstalled(list, family) ? family : null);
      writeVars(typography);
    });
  }
  writeVars(typography);
  setParagraphStyle(typography.paragraphStyle);
}

export function resetTypographyState(): void {
  fontsPromise = null;
  fonts = null;
  lastApplied = null;
  missing = null;
  listeners.clear();
}
