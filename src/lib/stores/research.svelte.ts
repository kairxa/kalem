import { isMobileOs } from '../platform';
import { open as openDialog } from '../ipc/dialog';
import { tick } from 'svelte';
import { toBase64 } from '../editor/insertImage';
import { intlTag, t, type MessageKey } from '../i18n';
import { ipc, KalemError, type ClipFailure, type ResearchAdded, type ResearchItem, type ResearchKind, type ResearchRefusal, type WebClipResult } from '../ipc';
import type { IconName } from '../components/ui/icons';
import { editorSession } from './editorSession.svelte';
import { history } from './history.svelte';
import { mobile } from '../mobile/hooks.svelte';
import { project } from './project.svelte';
import { ui } from './ui.svelte';

export const MAX_ADD_BYTES = 100 * 1024 * 1024;
export const DIALOG_EXTS = ['pdf', 'png', 'jpg', 'jpeg', 'gif', 'webp', 'md', 'markdown', 'txt'];

export function iconOf(item: Pick<ResearchItem, 'kind' | 'source'>): IconName {
  if (item.kind === 'note') return item.source ? 'link' : 'note';
  return item.kind === 'image' ? 'image' : 'doc';
}

export function tagOf(item: Pick<ResearchItem, 'kind' | 'path'>): string | null {
  if (item.kind === 'note') return null;
  const ext = item.path.split('/').pop()?.match(/\.([^.]+)$/)?.[1];
  return ext ? ext.toUpperCase() : null;
}

export const fileName = (path: string) => path.split('/').pop() ?? path;

export function sizeText(bytes: number): string {
  const n = (v: number, digits: number) => v.toLocaleString(intlTag(), { maximumFractionDigits: digits });
  if (bytes < 1024) return t('research.bytes', { n: n(bytes, 0) });
  if (bytes < 1024 * 1024) return t('research.kb', { n: n(bytes / 1024, 0) });
  return t('research.mb', { n: n(bytes / (1024 * 1024), 1) });
}

export const KIND_NAME: Record<ResearchKind, MessageKey> = {
  note: 'research.kind.note',
  pdf: 'research.kind.pdf',
  image: 'research.kind.image',
  other: 'research.kind.other',
};

export function addedText(res: Pick<ResearchAdded, 'added' | 'skipped'>): string {
  const parts: string[] = [];
  if (res.added.length) parts.push(t('research.added', { n: res.added.length }));
  const byReason = new Map<ResearchRefusal, number>();
  for (const s of res.skipped) byReason.set(s.reason, (byReason.get(s.reason) ?? 0) + 1);
  for (const [reason, n] of byReason) parts.push(t('research.skipped', { n, reason: t(`research.why.${reason}` as MessageKey) }));
  for (const item of res.added) if (item.large) parts.push(t('research.largeAdded', { name: fileName(item.path) }));
  return parts.join(' ');
}

interface PdfPlace {
  fit: boolean;
  zoom: number;
  top: number;
}

class ResearchStore {
  items = $state.raw<ResearchItem[]>([]);
  current = $state<string | null>(null);
  renamingId = $state<string | null>(null);
  focus = $state.raw<{ path: string; seq: number } | null>(null);
  dragging = $state(false);
  readonly pdfPlaces = new Map<string, PdfPlace>();
  #epoch = 0;
  #seq = 0;
  #cancelPicker: (() => void) | null = null;

  find(path: string | null | undefined): ResearchItem | null {
    return (path && this.items.find((i) => i.path === path)) || null;
  }

  note(id: string | null | undefined): ResearchItem | null {
    return (id && this.items.find((i) => i.id === id)) || null;
  }

  isNote(id: string | null | undefined): boolean {
    return !!this.note(id);
  }

  get currentItem(): ResearchItem | null {
    return this.find(this.current);
  }

  async load(): Promise<void> {
    const epoch = this.#epoch;
    try {
      const listing = await ipc.researchList();
      if (epoch === this.#epoch) this.replace(listing.items);
    } catch (e) {
      console.warn('[kalem] research_list', e);
    }
  }

  replace(items: ResearchItem[]): void {
    const gone = this.items.filter((old) => !items.some((i) => i.path === old.path || (old.id && i.id === old.id)));
    this.items = items;
    for (const item of gone) if (item.id && editorSession.isOpen(item.id)) editorSession.close(item.id);
    if (this.current && !this.find(this.current)) this.current = null;
  }

  async open(item: ResearchItem, { focus = true } = {}): Promise<void> {
    if (focus) {
      ui.closeNarrowContents();
      if (mobile.contentsOpen) mobile.closeContents();
    }
    if (mobile.notYetView) mobile.closeNotYet();
    if (item.kind === 'note' && item.id) {
      if (ui.view !== 'write') ui.view = 'write';
      await editorSession.open(item.id);
      if (!focus) return;
      await tick();
      editorSession.focus();
      return;
    }
    this.current = item.path;
    ui.view = 'research';
  }

  #focusRow(path: string): void {
    this.focus = { path, seq: ++this.#seq };
  }

  #took(res: ResearchAdded): void {
    this.replace(res.listing.items);
    if (res.added[0]) this.#focusRow(res.added[0].path);
    const text = addedText(res);
    if (text) ui.toast(text, res.skipped.length ? 'warn' : 'info', { key: 'research-add' });
  }

  async addFiles(): Promise<void> {
    if (isMobileOs() && typeof document !== 'undefined') {
      this.#cancelPicker?.();
      const epoch = this.#epoch;
      const instance = project.openContext?.instance;
      const input = document.createElement('input');
      input.type = 'file';
      input.multiple = true;
      input.accept = [...DIALOG_EXTS.map((ext) => `.${ext}`), 'text/markdown', 'text/plain'].join(',');
      input.style.display = 'none';
      document.body.append(input);
      const picked = await new Promise<File[]>((resolve) => {
        let done = false;
        const finish = (files: File[]) => {
          if (done) return;
          done = true;
          if (this.#cancelPicker === cancel) this.#cancelPicker = null;
          input.remove();
          resolve(files);
        };
        const cancel = () => finish([]);
        this.#cancelPicker = cancel;
        input.addEventListener('change', () => finish(input.files ? [...input.files] : []), { once: true });
        input.addEventListener('cancel', cancel, { once: true });
        input.click();
      });
      if (epoch === this.#epoch && picked.length) await this.drop(picked, instance);
      return;
    }
    let picked: string | string[] | null;
    try {
      picked = await openDialog({ multiple: true, directory: false, filters: [{ name: t('research.title'), extensions: DIALOG_EXTS }] });
    } catch (e) {
      ui.report(e);
      return;
    }
    const paths = picked === null ? [] : Array.isArray(picked) ? picked : [picked];
    if (!paths.length) return;
    try {
      this.#took(await ipc.researchImport(paths));
    } catch (e) {
      ui.report(e);
    }
  }

  get epoch(): number {
    return this.#epoch;
  }

  async drop(files: readonly File[], instance = project.openContext?.instance): Promise<void> {
    if (!files.length) return;
    const epoch = this.#epoch;
    const all: ResearchAdded = { added: [], skipped: [], listing: { items: this.items } };
    for (const file of files) {
      if (file.size > MAX_ADD_BYTES) {
        all.skipped.push({ name: file.name, reason: 'too_large' });
        continue;
      }
      try {
        const data = toBase64(new Uint8Array(await file.arrayBuffer()));
        if (epoch !== this.#epoch) return;
        const res = await ipc.researchAdd(file.name, data, instance);
        if (epoch !== this.#epoch) return;
        all.added.push(...res.added);
        all.skipped.push(...res.skipped);
        all.listing = res.listing;
      } catch (e) {
        if (epoch !== this.#epoch) return;
        if (e instanceof KalemError && e.kind === 'no_project' && instance !== undefined) return;
        ui.report(e);
      }
    }
    if (epoch === this.#epoch) this.#took(all);
  }

  async newNote(): Promise<void> {
    let id: string;
    try {
      const res = await ipc.researchNoteCreate(t('research.untitledNote'));
      this.replace(res.listing.items);
      id = res.id;
    } catch (e) {
      ui.report(e);
      return;
    }
    const item = this.note(id);
    if (!item) return;
    this.renamingId = id;
    await this.open(item, { focus: false });
  }

  async rename(id: string, title: string): Promise<void> {
    this.renamingId = null;
    const item = this.note(id);
    const clean = title.replace(/\s*\n\s*/g, ' ').trim();
    if (!item || !clean || clean === item.title) return;
    try {
      await ipc.nodeRename(id, clean);
    } catch (e) {
      ui.report(e);
      return;
    }
    this.items = this.items.map((i) => (i.id === id ? { ...i, title: clean } : i));
    editorSession.setTitle(id, clean);
    void this.load();
  }

  async confirmRemove(item: ResearchItem): Promise<void> {
    const enabled = await history.checkEnabled();
    const note = enabled === false ? t('confirm.noteNoHistory') : item.large ? t('research.removeLarge') : t('research.removeNote');
    ui.confirm = {
      title: t('research.removeTitle', { title: item.title }),
      items: [{ id: item.path, kind: 'file', title: item.title, icon: iconOf(item), tint: 'research', detail: tagOf(item) ?? undefined }],
      more: 0,
      note,
      ok: t('research.removeOk'),
      run: () => this.remove(item),
    };
  }

  async remove(item: ResearchItem): Promise<boolean> {
    if (item.id && editorSession.isOpen(item.id)) await editorSession.secure([item.id]);
    let res;
    try {
      res = await ipc.researchRemove(item.path);
    } catch (e) {
      ui.report(e);
      return false;
    }
    if (item.id) editorSession.close(item.id, { discard: true });
    if (this.current === item.path) this.current = null;
    this.replace(res.listing.items);
    ui.toast(t('research.removed'), 'info', { key: 'research-remove' });
    return true;
  }

  reset(): void {
    this.#epoch++;
    this.#cancelPicker?.();
    this.items = [];
    this.current = null;
    this.renamingId = null;
    this.focus = null;
    this.dragging = false;
    this.pdfPlaces.clear();
    clip.reset();
  }
}

export const research = new ResearchStore();

export function urlOf(text: string | null | undefined): string | null {
  const lines = (text ?? '')
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter((l) => l && !l.startsWith('#'));
  if (lines.length !== 1) return null;
  return /^https?:\/\/\S+$/i.test(lines[0]) ? lines[0] : null;
}

export function retryable(error: { reason: ClipFailure; detail: string | null } | null): boolean {
  if (!error) return false;
  if (error.reason === 'offline' || error.reason === 'timeout') return true;
  return error.reason === 'http' && /^5\d\d$/.test(error.detail ?? '');
}

export const runnable = (url: string) => /^https?:\/\/\S+/i.test(url.trim());

function hostOf(url: string): string {
  try {
    return new URL(url.trim()).hostname;
  } catch {
    return '';
  }
}

class ClipStore {
  open = $state(false);
  url = $state('');
  images = $state(true);
  running = $state(false);
  error = $state.raw<{ reason: ClipFailure; detail: string | null } | null>(null);
  fallback = $state(false);
  title = $state('');
  text = $state('');
  #job = 0;
  #cancelled = false;

  show(url = '', start = false): void {
    if (isMobileOs()) return;
    const draft = !this.running && !!this.text.trim() && (!url.trim() || url.trim() === this.url.trim());
    if (draft) {
      this.open = true;
      if (start && runnable(this.url)) void this.run();
      return;
    }
    if (this.running) void ipc.webClipCancel(this.#job).catch(() => {});
    this.reset();
    this.url = url;
    this.open = true;
    if (start && runnable(url)) void this.run();
  }

  async run(): Promise<void> {
    if (this.running || !runnable(this.url)) return;
    const job = ++this.#job;
    const epoch = research.epoch;
    this.#cancelled = false;
    this.running = true;
    this.error = null;
    this.fallback = false;
    let res: WebClipResult;
    try {
      res = await ipc.webClip(this.url.trim(), this.images, job);
    } catch (e) {
      if (job === this.#job) this.running = false;
      ui.report(e);
      return;
    }
    if (job !== this.#job) {
      if (res.kind === 'saved' && epoch === research.epoch) void research.load();
      return;
    }
    this.running = false;
    if (res.kind === 'failed') {
      if (res.reason === 'cancelled' && this.#cancelled) return;
      this.error = { reason: res.reason, detail: res.detail };
      if (res.reason !== 'bad_url') this.#toFallback();
      return;
    }
    await this.#saved(res);
  }

  async cancel(): Promise<void> {
    if (!this.running) return;
    this.#cancelled = true;
    try {
      await ipc.webClipCancel(this.#job);
    } catch (e) {
      console.warn('[kalem] web_clip_cancel', e);
    }
  }

  offline(): void {
    if (this.running) return;
    this.error = null;
    this.#toFallback();
  }

  backToUrl(): void {
    if (this.running) return;
    this.fallback = false;
    this.error = null;
  }

  #toFallback(): void {
    this.fallback = true;
    if (!this.title) this.title = hostOf(this.url);
  }

  async saveText(): Promise<void> {
    if (this.running || !this.text.trim()) return;
    this.running = true;
    let res: WebClipResult;
    try {
      res = await ipc.webClipText(runnable(this.url) ? this.url.trim() : '', this.title.trim(), this.text);
    } catch (e) {
      this.running = false;
      ui.report(e);
      return;
    }
    this.running = false;
    if (res.kind === 'failed') {
      this.error = { reason: res.reason, detail: res.detail };
      return;
    }
    await this.#saved(res);
  }

  async #saved(res: Extract<WebClipResult, { kind: 'saved' }>): Promise<void> {
    research.replace(res.listing.items);
    this.reset();
    const item = res.item;
    if (item.kind === 'note') {
      const parts = [t('clip.done', { title: item.title })];
      if (res.images) parts.push(t('clip.pictures', { n: res.images }));
      if (res.images_skipped) parts.push(t('clip.picturesSkipped', { n: res.images_skipped }));
      ui.toast(parts.join(' · '), 'info', { key: 'clip' });
    } else {
      ui.toast(t('clip.savedFile', { name: fileName(item.path) }), 'info', { key: 'clip' });
    }
    await research.open(item);
  }

  close(): void {
    if (this.running) return;
    this.open = false;
  }

  reset(): void {
    this.#job++;
    this.#cancelled = false;
    this.open = false;
    this.url = '';
    this.images = true;
    this.running = false;
    this.error = null;
    this.fallback = false;
    this.title = '';
    this.text = '';
  }
}

export const clip = new ClipStore();

export { openable } from '../research/opens';
