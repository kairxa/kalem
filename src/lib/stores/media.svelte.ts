import { mobile } from '../mobile/hooks.svelte';

class MediaState {
  matches = $state(false);

  constructor(query: string, fallback: boolean) {
    this.matches = fallback;
    if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') return;
    const mq = window.matchMedia(query);
    this.matches = mq.matches;
    mq.addEventListener?.('change', (e) => (this.matches = e.matches));
  }
}

const wideDesk = new MediaState('(min-width: 1181px)', true);

export function hasWideMargin(): boolean {
  return mobile.active ? mobile.isTabletLandscape : wideDesk.matches;
}

export const deskRoom = $state<{ tight: boolean; column: number | null; settingsDocked: boolean }>({
  tight: false,
  column: null,
  settingsDocked: false,
});

export const besideRoom = new MediaState('(min-width: 900px)', true);
export const aiDockedRoom = new MediaState('(min-width: 1020px)', true);
export const settingsRailRoom = new MediaState('(min-width: 1400px)', false);
export const wideHeader = new MediaState('(min-width: 760px)', true);
const SETTINGS_SIDE = 380;
const SETTINGS_WIDE = 560;

export function settingsSideWidth(winW: number): number {
  if (mobile.isCompact || winW <= 480) return winW;
  return winW >= 1400 ? SETTINGS_WIDE : SETTINGS_SIDE;
}

export const TEXT_MIN = 420;
