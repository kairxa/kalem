import { ipc, type VibrancyResult } from '../ipc';

export type GlassReason = 'unsupported' | 'reduced' | 'transparency_off' | 'failed';

export interface GlassState {
  wanted: boolean;
  live: boolean;
  reason: GlassReason | null;
}

export const glass: GlassState = $state({ wanted: false, live: false, reason: null });

const REDUCED = '(prefers-reduced-transparency: reduce)';
export const REFRACT_ID = 'kalem-refract';

export function engineOf(ua: string): 'chromium' | 'webkit' {
  return /Chrome\/|Edg\//.test(ua) ? 'chromium' : 'webkit';
}

if (typeof document !== 'undefined' && typeof navigator !== 'undefined') {
  document.documentElement.dataset.engine = engineOf(navigator.userAgent);
}

let answer: VibrancyResult | null = null;
let askedDark: boolean | null = null;
let seq = 0;
let media: MediaQueryList | null = null;

function reduced(): boolean {
  try {
    return media?.matches ?? false;
  } catch {
    return false;
  }
}

function reasonOf(r: VibrancyResult): GlassReason {
  if (r.reason === 'transparency_off' || r.reason === 'unsupported') return r.reason;
  return r.reason?.startsWith('failed') ? 'failed' : 'unsupported';
}

function paint(): void {
  const root = typeof document !== 'undefined' ? document.documentElement : null;
  if (!glass.wanted) {
    glass.live = false;
    glass.reason = null;
    if (root) delete root.dataset.glass;
    return;
  }
  const shown = !!answer && answer.applied !== 'none';
  glass.live = shown && !reduced();
  glass.reason = glass.live ? null : !answer ? null : !shown ? reasonOf(answer) : 'reduced';
  if (!root) return;
  if (glass.live && root.dataset.engine === 'chromium') injectFilter();
  root.dataset.glass = glass.live ? 'on' : 'off';
}

function watchReduced(): void {
  if (media || typeof matchMedia !== 'function') return;
  try {
    media = matchMedia(REDUCED);
    media.addEventListener?.('change', paint);
  } catch {
    media = null;
  }
}

async function ask(effect: 'mica' | 'none', dark: boolean): Promise<VibrancyResult> {
  try {
    return await ipc.windowVibrancySet(effect, dark);
  } catch (e) {
    return { applied: 'none', reason: `failed: ${e instanceof Error ? e.message : String(e)}` };
  }
}

export async function syncGlass(want: boolean, dark: boolean): Promise<void> {
  try {
    watchReduced();
    const was = glass.wanted;
    glass.wanted = want;
    if (!want) {
      paint();
      if (!was) return;
      answer = null;
      askedDark = null;
      seq++;
      await ask('none', dark);
      return;
    }
    if (was && askedDark === dark) return paint();
    askedDark = dark;
    answer = null;
    paint();
    const mine = ++seq;
    const r = await ask('mica', dark);
    if (mine !== seq) return;
    answer = r;
    paint();
  } catch {
  }
}

function injectFilter(): void {
  if (typeof document === 'undefined' || document.getElementById(REFRACT_ID)) return;
  const ns = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(ns, 'svg');
  svg.setAttribute('aria-hidden', 'true');
  svg.setAttribute('width', '0');
  svg.setAttribute('height', '0');
  svg.setAttribute('focusable', 'false');
  svg.style.cssText = 'position:absolute;width:0;height:0;overflow:hidden;pointer-events:none';
  svg.innerHTML =
    `<filter id="${REFRACT_ID}" x="0" y="0" width="100%" height="100%" color-interpolation-filters="sRGB">` +
    '<feTurbulence type="fractalNoise" baseFrequency="0.012 0.018" numOctaves="2" seed="7" result="noise"/>' +
    '<feGaussianBlur in="noise" stdDeviation="2" result="soft"/>' +
    '<feDisplacementMap in="SourceGraphic" in2="soft" scale="10" xChannelSelector="R" yChannelSelector="G"/>' +
    '</filter>';
  document.body.append(svg);
}

export function resetGlassForTests(): void {
  answer = null;
  askedDark = null;
  seq = 0;
  if (media) media.removeEventListener?.('change', paint);
  media = null;
  glass.wanted = false;
  glass.live = false;
  glass.reason = null;
  if (typeof document !== 'undefined') {
    delete document.documentElement.dataset.glass;
    document.getElementById(REFRACT_ID)?.closest('svg')?.remove();
  }
}
