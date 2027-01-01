import { t } from '../i18n';
import { events, ipc, on, type UpdateRestart, type UpdateStatus } from '../ipc';
import { flushDrafts } from '../stores/backend';
import { lockBatchForTeardown } from '../stores/sketchFlush';
import { editorSession } from '../stores/editorSession.svelte';
import { editorialModals } from '../stores/editorialModals.svelte';
import { project } from '../stores/project.svelte';
import { settings } from '../stores/settings.svelte';
import { ui } from '../stores/ui.svelte';
import { later } from '../timers';

const FIRST_CHECK_MS = 10_000;
const CHECK_EVERY_MS = 3_600_000;

class UpdateStore {
  status = $state.raw<UpdateStatus | null>(null);
  restarting = $state(false);
  reopenTried = false;
  #toasted = new Set<string>();
  #warned = new Set<string>();
  #timers: (() => void)[] = [];
  #started = false;

  get version(): string | null {
    return this.status?.version ?? null;
  }
  get alpha(): boolean {
    return this.status?.channel === 'alpha';
  }
  get ready(): boolean {
    return this.status?.state === 'ready';
  }
  get disabled(): boolean {
    return this.status?.state === 'disabled';
  }

  async start(): Promise<void> {
    if (this.#started) return;
    this.#started = true;
    try {
      this.status = await ipc.updateStatus();
    } catch (e) {
      console.warn('[kalem] update_status', e);
      return;
    }
    void on<UpdateStatus>(events.UPDATE_CHANGED, (s) => this.#apply(s));
    if (this.disabled) return;
    try {
      const restart = await ipc.updateTakeRestart();
      if (restart) await this.#afterRestart(restart);
    } catch (e) {
      console.warn('[kalem] update_take_restart', e);
    }
    this.#timers.push(later('update.scheduler', FIRST_CHECK_MS, () => this.#tick()));
  }

  stop(): void {
    this.#timers.forEach((cancel) => cancel());
    this.#timers = [];
    this.#started = false;
  }

  #tick(): void {
    void this.check(false);
    this.#timers.push(later('update.scheduler', CHECK_EVERY_MS, () => this.#tick()));
  }

  #apply(s: UpdateStatus): void {
    const before = this.status;
    this.status = s;
    if (s.state === 'ready' && s.offer && before?.state !== 'ready') this.#announce(s.offer.version);
    if (s.state === 'failed' && s.failure === 'bad_signature' && s.offer && !this.#warned.has(s.offer.version)) {
      this.#warned.add(s.offer.version);
      ui.toast(t('update.badSignatureToast', { version: s.offer.version }), 'warn', { key: 'update-bad-signature' });
    }
  }

  #announce(version: string): void {
    if (this.#toasted.has(version)) return;
    const show = () => {
      if (ui.focus || ui.settingsOpen || ui.compileOpen || ui.importOpen || ui.snapshotOpen || ui.reportOpen || !!ui.confirm || editorialModals.anyOpen) {
        const id = setTimeout(show, 2000);
        this.#timers.push(() => clearTimeout(id));
        return;
      }
      if (this.#toasted.has(version) || !this.ready) return;
      this.#toasted.add(version);
      ui.toast(t('update.readyToast', { version }), 'info', { key: 'update-ready', ms: 12_000, action: { label: t('update.restartShort'), run: () => void this.restart() } });
    };
    show();
  }

  async check(manual: boolean): Promise<void> {
    if (this.disabled) return;
    try {
      this.status = await ipc.updateCheck(manual);
    } catch (e) {
      if (manual) ui.report(e);
    }
  }

  async setAuto(auto: boolean): Promise<void> {
    this.status = await ipc.updateSettingsSet({ auto });
  }

  async markNoteSeen(): Promise<void> {
    if (!this.status || this.status.settings.note_seen || (!this.alpha && this.disabled)) return;
    try {
      this.status = await ipc.updateSettingsSet({ note_seen: true });
    } catch (e) {
      console.warn('[kalem] update_settings_set', e);
    }
  }

  async restart(): Promise<void> {
    if (!this.ready || this.restarting) return;
    this.restarting = true;
    const open = project.info?.root ?? null;
    let release: (() => void) | null = null;
    try {
      release = await lockBatchForTeardown();
      if (!(await flushDrafts({ closing: true, allowDiscard: false }))) {
        ui.toast(t('update.restartRefused'), 'error', { key: 'update-restart-refused' });
        return;
      }
      if (!(await editorSession.closeAll({ allowDiscard: false }))) {
        ui.toast(t('update.restartRefused'), 'error', { key: 'update-restart-refused' });
        return;
      }
      await settings.flush();
      this.status = await ipc.updateInstall();
      if (this.status.failure === 'install') {
        if (open) await project.open(open);
        ui.toast(t('update.installFailedToast'), 'error', { key: 'update-install-failed' });
      }
    } catch (e) {
      ui.report(e);
      if (open && !project.info) await project.open(open);
    } finally {
      release?.();
      this.restarting = false;
    }
  }

  async #afterRestart(r: UpdateRestart): Promise<void> {
    if (r.ok) ui.toast(t('update.updatedToast', { version: r.to }), 'info', { key: 'update-updated' });
    else ui.toast(t('update.unfinishedToast', { version: r.to }), 'warn', { key: 'update-unfinished' });
    if (r.reopen) {
      this.reopenTried = true;
      await project.open(r.reopen, { quiet: true });
    }
  }
}

export const update = new UpdateStore();
