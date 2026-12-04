import { getLocale } from '../i18n';
import { ipc, recentErrorKinds, type ReportDetails, type ReportFailure } from '../ipc';
import type { Shot } from './screenshot';
import { readReportSyncStates } from './syncStates';

type ReportPhase = { kind: 'editing' } | { kind: 'sending' } | { kind: 'sent'; id: string } | { kind: 'failed'; failure: ReportFailure };

export function emailOk(e: string): boolean {
  const v = e.trim();
  if (!v) return true;
  const at = v.indexOf('@');
  if (at <= 0 || v.length > 254 || /\s/.test(v)) return false;
  const host = v.slice(at + 1);
  return host.includes('.') && !host.startsWith('.') && !host.endsWith('.') && !host.includes('@');
}

class ReportStore {
  story = $state('');
  email = $state('');
  noAi = $state(false);
  includeCrashLog = $state(false);
  shot = $state.raw<Shot | null>(null);
  phase = $state.raw<ReportPhase>({ kind: 'editing' });
  details = $state.raw<ReportDetails | null>(null);

  window = $state('');
  errors = $state.raw<string[]>([]);
  syncStates = $state.raw<string[]>([]);
  #sheetOpen: boolean | null = null;
  #outcomeSeen = true;

  get draftValid(): boolean {
    return this.story.trim().length > 0 && this.story.trim().length <= 10_000 && emailOk(this.email);
  }

  get canSend(): boolean {
    return this.draftValid && this.phase.kind !== 'sending';
  }

  setSheetOpen(open: boolean): void {
    this.#sheetOpen = open;
  }

  async opened(): Promise<void> {
    if (this.phase.kind === 'sending') return;
    if ((this.phase.kind === 'sent' || this.phase.kind === 'failed') && !this.#outcomeSeen) {
      this.#outcomeSeen = true;
      return;
    }
    if (this.phase.kind === 'sent') this.clear();
    if (this.phase.kind === 'failed') this.phase = { kind: 'editing' };
    this.#outcomeSeen = true;
    this.window = `${Math.round(window.innerWidth)}x${Math.round(window.innerHeight)}`;
    this.errors = recentErrorKinds();
    this.syncStates = readReportSyncStates();
    try {
      this.details = await ipc.reportDetails();
      if (!this.details.crash_log) this.includeCrashLog = false;
    } catch (e) {
      console.warn('[kalem] report_details', e);
    }
  }

  clear(): void {
    this.story = '';
    this.email = '';
    this.noAi = false;
    this.includeCrashLog = false;
    this.shot = null;
    this.#outcomeSeen = true;
    this.phase = { kind: 'editing' };
  }

  async send(): Promise<void> {
    if (!this.canSend) return;
    this.#outcomeSeen = false;
    this.phase = { kind: 'sending' };
    try {
      const crashLog = this.includeCrashLog ? this.details?.crash_log : undefined;
      const r = await ipc.reportSend({
        story: this.story,
        ...(this.email.trim() ? { email: this.email.trim() } : {}),
        ...(this.shot ? { screenshot: { media_type: this.shot.media_type, data: this.shot.data } } : {}),
        no_ai: this.noAi,
        locale: getLocale(),
        ...(/^\d{2,5}x\d{2,5}$/.test(this.window) ? { window: this.window } : {}),
        recent_errors: this.errors,
        ...(this.syncStates.length ? { sync_states: this.syncStates } : {}),
        ...(crashLog ? { crash_log: crashLog } : {}),
      });
      this.#outcomeSeen = this.#sheetOpen !== false;
      this.phase = r.kind === 'sent' ? { kind: 'sent', id: r.id } : { kind: 'failed', failure: r.failure };
      if (r.kind === 'sent') {
        this.story = '';
        this.email = '';
        this.shot = null;
        this.noAi = false;
        this.includeCrashLog = false;
      }
    } catch (e) {
      console.warn('[kalem] report_send', e);
      this.#outcomeSeen = this.#sheetOpen !== false;
      this.phase = { kind: 'failed', failure: 'rejected' };
    }
  }

  text(labels: {
    version: string;
    edition: string;
    system: string;
    language: string;
    window: string;
    errors: string;
    syncStates?: string;
    crashLog?: string;
    install: string;
    email: string;
  }): string {
    const d = this.details;
    const lines = [this.story.trim(), ''];
    if (this.email.trim()) lines.push(`${labels.email}: ${this.email.trim()}`);
    if (d) {
      lines.push(`${labels.version}: ${d.version}`, `${labels.edition}: ${d.edition}`, `${labels.system}: ${d.os} ${d.os_version} (${d.arch})`);
    }
    lines.push(`${labels.language}: ${getLocale()}`, `${labels.window}: ${this.window}`);
    if (this.errors.length) lines.push(`${labels.errors}: ${this.errors.join(' ')}`);
    if (this.syncStates.length && labels.syncStates) lines.push(`${labels.syncStates}: ${this.syncStates.join(' ')}`);
    if (d) lines.push(`${labels.install}: ${d.install_id}`);
    if (this.includeCrashLog && d?.crash_log && labels.crashLog) {
      lines.push('', `${labels.crashLog}:`, d.crash_log);
    }
    return lines.join('\n');
  }
}

export const report = new ReportStore();
