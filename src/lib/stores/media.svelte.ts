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
export const wideHeader = new MediaState('(min-width: 760px)', true);
export const SETTINGS_SIDE = 380;

export const TEXT_MIN = 420;
