import { open } from '../ipc/dialog';
import { getLocale, t, type MessageKey } from '../i18n';
import { onImportProgress, KalemError, type ImportIssue, type ImportIssueKind, type ImportKind, type ImportProgress, type ImportReport } from '../ipc';
import { importRefusalCode, type ImportRefusalCode } from '../importRefusals';
import { folderName, joinPath } from '../paths';
import { project } from './project.svelte';
import { ui } from './ui.svelte';
import { update } from '../update/update.svelte';

const ISSUE_KINDS: readonly ImportIssueKind[] = [
  'skipped',
  'unreadable',
  'malformed',
  'encoding',
  'image_missing',
  'image_unsupported',
  'too_large',
  'text_with_children',
  'wiki_links',
  'unsupported',
];

const ERRORS: Partial<Record<string, MessageKey>> = {
  not_found: 'import.err.not_found',
  invalid: 'import.err.invalid',
  already_exists: 'import.err.already_exists',
  format: 'import.err.format',
  io: 'import.err.io',
};

export function titleFrom(path: string): string {
  const name = path.replace(/[\\/]+$/, '').split(/[\\/]/).pop() ?? '';
  return name.replace(/\.(scriv|docx)$/i, '');
}

export function countsText(
  r: Pick<ImportReport, 'docs' | 'folders' | 'images' | 'trashed'> &
    Partial<Pick<ImportReport, 'collections' | 'custom_fields' | 'snapshots'>>,
): string {
  const part = (n: number, one: MessageKey, many: MessageKey) => (n === 1 ? t(one) : t(many, { n }));
  const parts = [part(r.docs, 'import.count.scenes1', 'import.count.scenes')];
  if (r.folders) parts.push(part(r.folders, 'import.count.folders1', 'import.count.folders'));
  if (r.images) parts.push(part(r.images, 'import.count.images1', 'import.count.images'));
  if (r.collections) parts.push(part(r.collections, 'import.count.collections1', 'import.count.collections'));
  if (r.custom_fields) parts.push(part(r.custom_fields, 'import.count.fields1', 'import.count.fields'));
  if (r.snapshots) parts.push(part(r.snapshots, 'import.count.snapshots1', 'import.count.snapshots'));
  if (r.trashed) parts.push(t('import.count.trashed', { n: r.trashed }));
  return parts.join(' · ');
}

export function issueGroups(issues: readonly ImportIssue[]): { kind: ImportIssueKind; issues: ImportIssue[] }[] {
  const kinds = [...ISSUE_KINDS, ...new Set(issues.map((i) => i.kind).filter((k) => !ISSUE_KINDS.includes(k)))];
  return kinds.map((kind) => ({ kind, issues: issues.filter((i) => i.kind === kind) })).filter((g) => g.issues.length);
}

export function importErrorOf(e: unknown, kind?: ImportKind): { text: string; detail: string | null } {
  if (!(e instanceof KalemError)) return { text: t('import.err.other'), detail: e instanceof Error ? e.message : String(e) };
  const message = e.message.startsWith(`${e.cmd}: `) ? e.message.slice(e.cmd.length + 2) : e.message;
  const code = e.kind === 'invalid' ? importRefusalCode(message) : null;
  if (code) return { text: t('import.err.invalid'), detail: t(`import.why.${code}`) };
  if (e.kind === 'format' && kind === 'docx') {
    return { text: t('import.err.formatDocx'), detail: message || null };
  }
  const key = ERRORS[e.kind];
  return { text: t(key ?? 'import.err.other'), detail: message || null };
}

class ImportStore {
  kind = $state<ImportKind>('scrivener');
  source = $state<string | null>(null);
  title = $state('');
  running = $state(false);
  progress = $state.raw<ImportProgress | null>(null);
  error = $state.raw<{ text: string; detail: string | null } | null>(null);
  errorKind = $state<string | null>(null);
  errorCode = $state<ImportRefusalCode | null>(null);
  errorTranslated = $state(false);
  report = $state.raw<ImportReport | null>(null);
  #autoTitle = '';

  setKind(next: ImportKind): void {
    if (this.running || this.kind === next) return;
    const prevWasDocx = this.kind === 'docx';
    const nextIsDocx = next === 'docx';
    this.kind = next;
    this.clearError();
    if (prevWasDocx !== nextIsDocx) {
      this.source = null;
      if (this.title === this.#autoTitle) {
        this.title = '';
        this.#autoTitle = '';
      }
    }
  }

  get canRun(): boolean {
    return !this.running && !!this.source && !!this.title.trim();
  }

  clearError(): void {
    this.error = null;
    this.errorKind = null;
    this.errorCode = null;
    this.errorTranslated = false;
  }

  async choose(): Promise<void> {
    if (this.running) return;
    let picked: string | string[] | null;
    try {
      picked =
        this.kind === 'docx'
          ? await open({
              directory: false,
              multiple: false,
              title: t('import.pickSourceDocx'),
              filters: [{ name: 'Word (.docx)', extensions: ['docx'] }],
            })
          : await open({ directory: true, multiple: false, title: t('import.pickSource') });
    } catch (e) {
      ui.report(e);
      return;
    }
    if (typeof picked !== 'string') return;
    this.source = picked;
    const derived = titleFrom(picked);
    if (!this.title.trim() || this.title === this.#autoTitle) {
      this.title = derived;
      this.#autoTitle = derived;
    }
    this.clearError();
  }

  async run(): Promise<boolean> {
    if (!this.canRun || !this.source) return false;
    let parent: string | string[] | null;
    try {
      parent = await open({ directory: true, multiple: false, title: t('import.pickParent') });
    } catch (e) {
      ui.report(e);
      return false;
    }
    if (typeof parent !== 'string' || this.running) return false;
    const title = this.title.trim();
    const dest = joinPath(parent, folderName(title));
    this.running = true;
    this.clearError();
    this.progress = null;
    let unlisten: (() => void) | null = null;
    try {
      let asked = false;
      let job: number | null = null;
      unlisten = await onImportProgress((p) => {
        if (!asked) return;
        if (job === null) {
          if (p.stage !== 'reading' || p.done !== 0) return;
          job = p.job;
        }
        if (p.job === job) this.progress = p;
      });
      asked = true;
      const result = await project.importProject(this.kind, this.source, dest, getLocale());
      if (!result) return false;
      void update.markNoteSeen();
      this.report = result.report;
      return true;
    } catch (e) {
      console.warn('[kalem] import', e);
      this.error = importErrorOf(e, this.kind);
      this.errorKind = e instanceof KalemError ? e.kind : 'other';
      const msg = e instanceof KalemError ? (e.message.startsWith(`${e.cmd}: `) ? e.message.slice(e.cmd.length + 2) : e.message) : '';
      this.errorCode = e instanceof KalemError && e.kind === 'invalid' ? importRefusalCode(msg) : null;
      this.errorTranslated = !!this.errorCode;
      return false;
    } finally {
      unlisten?.();
      this.running = false;
      this.progress = null;
    }
  }

  reset(): void {
    if (this.running) return;
    this.kind = 'scrivener';
    this.source = null;
    this.title = '';
    this.#autoTitle = '';
    this.clearError();
    this.report = null;
    this.progress = null;
  }
}

export const importer = new ImportStore();
