import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { render, screen } from '@testing-library/svelte';
import { flushSync } from 'svelte';
import { clearMocks } from '@tauri-apps/api/mocks';
import { TestBackend } from '../../test/mock-adapter';
import { binder } from '../../stores/binder.svelte';
import { editorSession } from '../../stores/editorSession.svelte';
import { project } from '../../stores/project.svelte';
import { settings } from '../../stores/settings.svelte';
import { stats } from '../../stores/stats.svelte';
import { setLocale } from '../../i18n';
import { ipc } from '../../ipc';
import { themes } from '../../stores/themes.svelte';
import { ui } from '../../stores/ui.svelte';
import { resetApplied } from '../../themes/apply';
import SettingsSheet from './SettingsSheet.svelte';

vi.mock('./HelpPage.svelte', () => {
  throw new Error('chunk gone');
});

let backend: TestBackend;
let opener: HTMLButtonElement;

beforeEach(async () => {
  backend = new TestBackend().install();
  vi.spyOn(ipc, 'fontsList').mockResolvedValue([{ family: 'DejaVu Sans', monospace: false }]);
  await project.open('/home/me/lantern');
  await vi.waitFor(() => expect(stats.status).not.toBeNull());
  opener = document.createElement('button');
  document.body.append(opener);
  backend.calls.length = 0;
});

afterEach(() => {
  opener.remove();
  editorSession.reset();
  binder.reset();
  stats.reset();
  project.info = null;
  settings.set('theme', 'auto');
  settings.set('themeLight', 'utsuwa-light');
  settings.set('themeDark', 'utsuwa-dark');
  themes.reset();
  ui.confirm = null;
  ui.settingsPage = 'general';
  resetApplied();
  settings.locale = 'auto';
  setLocale('en');
  clearMocks();
  vi.restoreAllMocks();
});

describe('settings sheet: Help page load failure', () => {
  it('a rejected Help chunk shows a load-error line and toasts once', async () => {
    const toasts = ui.toasts;
    try {
      ui.settingsPage = 'help';
      opener.focus();
      render(SettingsSheet, { open: true, onclose: () => {} });
      flushSync();
      await vi.waitFor(() =>
        expect(screen.getByTestId('settings-help-error').textContent).toBe(
          "Help couldn't be loaded. Try opening Settings again.",
        ),
      );
      expect(ui.toasts.length).toBe(toasts.length + 1);
      expect(ui.toasts.at(-1)!.kind).toBe('error');
    } finally {
      ui.toasts = toasts;
    }
  });
});
