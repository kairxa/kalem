import { mount } from 'svelte';
import './lib/styles/fonts.css';
import './lib/styles/tokens.css';
import './lib/styles/typography.css';
import './lib/styles/glass.css';
import './lib/styles/glow.css';
import './lib/styles/motion.css';
import App from './App.svelte';
import { t } from './lib/i18n';
import { ui } from './lib/stores/ui.svelte';
import { settings } from './lib/stores/settings.svelte';
import { isMobileOs, markPlatform, needsAndroidWebViewUpdate, os, setShortcutRewrite, usesMacShortcuts } from './lib/platform';
import { aiHooks } from '$kalem-ai';
import { syncHooks } from './lib/sync/hooks';
import { publishHooks } from './lib/publish/hooks';

async function start() {
  if (import.meta.env.MODE === 'mock') {
    await import('./dev/mock-ipc');
  }
  if (usesMacShortcuts()) {
    const { macShortcuts } = await import('./lib/platform-mac');
    setShortcutRewrite(macShortcuts);
  }
  await settings.init();
  await syncHooks.start();
  await publishHooks.start();
  document.documentElement.dataset.flavour = aiHooks.flavour;
  markPlatform();
  if (isMobileOs()) {
    const { initAndroidMobile } = await import('./lib/mobile/bootstrap');
    initAndroidMobile();
  }
  mount(App, { target: document.getElementById('app')! });
  if (os === 'android' && needsAndroidWebViewUpdate(navigator.userAgent)) {
    ui.toast(t('startup.androidWebViewUpdate'), 'warn', { key: 'android-webview', ms: 10_000 });
  }
  aiHooks.start();
}

void start();
