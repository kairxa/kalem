import { getCurrentWindow, type Window } from '@tauri-apps/api/window';

function hasWindowApi(): boolean {
  const internals = (globalThis as { __TAURI_INTERNALS__?: { metadata?: { currentWindow?: unknown } } }).__TAURI_INTERNALS__;
  return !!internals?.metadata?.currentWindow;
}

export function appWindow(): Window | null {
  return hasWindowApi() ? getCurrentWindow() : null;
}

export async function setFullscreen(on: boolean): Promise<void> {
  try {
    await appWindow()?.setFullscreen(on);
  } catch (e) {
    console.warn('[kalem] fullscreen', e);
  }
}
