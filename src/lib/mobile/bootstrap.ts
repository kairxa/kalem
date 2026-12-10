import './mobile.css';
import './styles/chrome.css';
import './styles/codex.css';
import './styles/rooms-writing.css';
import './styles/rooms-structure.css';
import './styles/storyboard.css';
import { mobile } from './hooks.svelte';
import { installImeBridge } from './ime';
import { installHideFlush } from './lifecycle';
import MobileFocusBar from './MobileFocusBar.svelte';
import MobileShell from './MobileShell.svelte';

let initialized = false;

export function initAndroidMobile(): void {
  if (initialized) return;
  initialized = true;
  mobile.active = true;
  mobile.syncViewport();
  mobile.Shell = MobileShell;
  mobile.FocusBar = MobileFocusBar;

  installImeBridge();
  installHideFlush();

  const onResize = (): void => {
    mobile.syncViewport();
  };
  window.addEventListener('resize', onResize);
  window.addEventListener('orientationchange', onResize);
}
