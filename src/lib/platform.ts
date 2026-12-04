export type Os = 'mac' | 'win' | 'linux' | 'android' | 'ios';

export function osOf(platform: string, ua = '', maxTouchPoints = 0): Os {
  const s = `${platform} ${ua}`.toLowerCase();
  if (/android/i.test(ua)) return 'android';
  if (/iphone|ipad|ipod/.test(s)) return 'ios';
  if (/mac/.test(s) && maxTouchPoints > 1) return 'ios';
  return /mac/.test(s) ? 'mac' : /win/.test(s) ? 'win' : 'linux';
}

export function isMobileOs(target: Os = os): boolean {
  return target === 'android' || target === 'ios';
}

export function usesMacShortcuts(target: Os = os): boolean {
  return target === 'mac' || target === 'ios';
}

export function needsAndroidWebViewUpdate(userAgent: string): boolean {
  const major = /\bChrome\/(\d+)\./.exec(userAgent)?.[1];
  return major !== undefined && Number(major) < 126;
}

const g = globalThis as { __KALEM_OS?: Os; navigator?: Navigator };
export const os: Os =
  g.__KALEM_OS ?? osOf(g.navigator?.platform ?? '', g.navigator?.userAgent ?? '', g.navigator?.maxTouchPoints ?? 0);

export function markPlatform(root: HTMLElement = document.documentElement): void {
  root.dataset.platform = os;
}

let rewrite: (text: string) => string = (text) => text;
export function setShortcutRewrite(fn: (text: string) => string): void {
  rewrite = fn;
}
export function shortcutsFor(text: string): string {
  return rewrite(text);
}

export function ariaKeys(aria: string): string {
  return usesMacShortcuts() ? aria.replace(/\bControl\+/g, 'Meta+') : aria;
}
