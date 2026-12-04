import { convertFileSrc } from '@tauri-apps/api/core';
import { refusalCode } from '../assets';
import { fileNameOf, isImageFile, toBase64 } from '../editor/insertImage';
import { t } from '../i18n';
import { ipc, KalemError, type AssetAdded, type CodexEntry } from '../ipc';
import { open } from '../ipc/dialog';
import { assets } from '../stores/assets.svelte';
import { codex } from '../stores/codex.svelte';
import { ui } from '../stores/ui.svelte';

export const DEFAULT_PORTRAIT_FOCUS: readonly [number, number] = [0.5, 0.22];

const IMAGE_DIALOG_EXTS = ['png', 'jpg', 'jpeg', 'gif', 'webp', 'bmp', 'tif', 'tiff'];
const CJK_RE = /[\u3040-\u30ff\u3400-\u9fff\uac00-\ud7af]/;

export function portraitSrc(path: string | null | undefined, version?: number): string | null {
  void version;
  if (!path || !assets.has(path)) return null;
  return convertFileSrc(path, 'kalem-asset');
}

export function portraitPosition(focus: readonly [number, number] | null | undefined): string {
  const [x, y] = focus ?? DEFAULT_PORTRAIT_FOCUS;
  const cx = Math.round(Math.min(1, Math.max(0, x)) * 100);
  const cy = Math.round(Math.min(1, Math.max(0, y)) * 100);
  return `${cx}% ${cy}%`;
}

export function portraitMonogram(entry: Pick<CodexEntry, 'title' | 'name'>): { glyph: string; cjk: boolean } {
  const native = entry.name?.native?.trim();
  if (native && CJK_RE.test(native)) {
    const parts = native.split(/\s+/).filter(Boolean);
    const chosen = parts.length > 1 ? parts[parts.length - 1] : parts[0];
    const chars = [...chosen].filter((c) => CJK_RE.test(c));
    if (chars.length) return { glyph: chars[0], cjk: true };
  }
  const title = entry.title.trim();
  if (CJK_RE.test(title)) {
    const chars = [...title].filter((c) => CJK_RE.test(c));
    if (chars.length) return { glyph: chars[0], cjk: true };
  }
  const rawWords = title.split(/\s+/).filter(Boolean);
  if (!rawWords.length) return { glyph: '·', cjk: false };
  const stripped = rawWords.length > 2 && /^(?:the|a|an)$/i.test(rawWords[0]) ? rawWords.slice(1) : rawWords;
  const first = [...stripped[0]][0] ?? '';
  const second = stripped.length > 1 ? ([...stripped[stripped.length - 1]][0] ?? '') : '';
  return { glyph: `${first}${second}`.toUpperCase(), cjk: false };
}

function reportAssetError(e: unknown): void {
  if (e instanceof KalemError && e.kind === 'invalid') {
    const message = e.message.startsWith(`${e.cmd}: `) ? e.message.slice(e.cmd.length + 2) : e.message;
    const code = refusalCode(message);
    ui.toast(t('image.unsupported', { reason: t(code ? `image.reason.${code}` : 'image.reason.other') }), 'error', { key: 'image-invalid' });
  } else {
    ui.report(e);
  }
}

function adoptAsset(added: AssetAdded, name: string): string {
  assets.upsert(added.asset);
  if (added.large) ui.toast(t('image.large', { file: name }), 'info', { key: `image-large:${added.asset.path}` });
  return added.asset.path;
}

export async function importPortraitFile(entryId: string, file: File): Promise<boolean> {
  if (!isImageFile(file)) {
    ui.toast(t('image.unsupported', { reason: t('image.reason.format') }), 'error', { key: 'image-invalid' });
    return false;
  }
  const name = fileNameOf(file);
  try {
    const data = toBase64(new Uint8Array(await file.arrayBuffer()));
    const path = adoptAsset(await ipc.assetAdd(name, data), name);
    return await codex.set(entryId, { portrait: path, portrait_focus: [...DEFAULT_PORTRAIT_FOCUS] });
  } catch (e) {
    reportAssetError(e);
    return false;
  }
}

export async function pickPortraitDialog(entryId: string): Promise<boolean> {
  let picked: string | string[] | null;
  try {
    picked = await open({
      multiple: false,
      directory: false,
      filters: [{ name: t('image.filterName'), extensions: IMAGE_DIALOG_EXTS }],
    });
  } catch (e) {
    ui.report(e);
    return false;
  }
  if (typeof picked !== 'string') return false;
  try {
    const name = picked.split(/[\\/]/).pop() ?? picked;
    const path = adoptAsset(await ipc.assetImport(picked), name);
    return await codex.set(entryId, { portrait: path, portrait_focus: [...DEFAULT_PORTRAIT_FOCUS] });
  } catch (e) {
    reportAssetError(e);
    return false;
  }
}

export async function setPortraitFocus(entryId: string, x: number, y: number): Promise<boolean> {
  const cx = Math.round(Math.min(1, Math.max(0, x)) * 100) / 100;
  const cy = Math.round(Math.min(1, Math.max(0, y)) * 100) / 100;
  return await codex.set(entryId, { portrait_focus: [cx, cy] });
}

export async function removePortrait(entryId: string): Promise<boolean> {
  return await codex.set(entryId, { portrait: null });
}
