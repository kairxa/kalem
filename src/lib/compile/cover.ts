import { convertFileSrc } from '@tauri-apps/api/core';
import { refusalCode } from '../assets';
import { fileNameOf, isImageFile, toBase64 } from '../editor/insertImage';
import { t } from '../i18n';
import { ipc, KalemError, type AssetAdded } from '../ipc';
import { open } from '../ipc/dialog';
import { assets } from '../stores/assets.svelte';
import { ui } from '../stores/ui.svelte';
import { normalizeCoverPath } from './coverPath';

const COVER_DIALOG_EXTS = ['png', 'jpg', 'jpeg', 'gif', 'webp', 'bmp', 'tif', 'tiff'];

export function coverSrc(path: string | null | undefined, version?: number): string | null {
  void version;
  const norm = normalizeCoverPath(path);
  if (!norm) return null;
  if (norm.startsWith('_assets/') && !assets.has(norm)) return null;
  return convertFileSrc(norm, 'kalem-asset');
}

function reportCoverError(e: unknown): void {
  if (e instanceof KalemError && e.kind === 'invalid') {
    const message = e.message.startsWith(`${e.cmd}: `) ? e.message.slice(e.cmd.length + 2) : e.message;
    const code = refusalCode(message);
    ui.toast(t('image.unsupported', { reason: t(code ? `image.reason.${code}` : 'image.reason.other') }), 'error', { key: 'image-invalid' });
  } else {
    ui.report(e);
  }
}

function adoptCover(added: AssetAdded, name: string, isCurrent?: () => boolean): string | null {
  if (isCurrent && !isCurrent()) return null;
  assets.upsert(added.asset);
  if (added.large) ui.toast(t('image.large', { file: name }), 'info', { key: `image-large:${added.asset.path}` });
  return added.asset.path;
}

export async function importCoverFile(file: File, isCurrent?: () => boolean): Promise<string | null> {
  if (!isImageFile(file)) {
    ui.toast(t('image.unsupported', { reason: t('image.reason.format') }), 'error', { key: 'image-invalid' });
    return null;
  }
  const name = fileNameOf(file);
  try {
    const data = toBase64(new Uint8Array(await file.arrayBuffer()));
    if (isCurrent && !isCurrent()) return null;
    return adoptCover(await ipc.assetAdd(name, data), name, isCurrent);
  } catch (e) {
    if (!isCurrent || isCurrent()) reportCoverError(e);
    return null;
  }
}

export async function pickCoverDialog(isCurrent?: () => boolean): Promise<string | null> {
  let picked: string | string[] | null;
  try {
    picked = await open({
      multiple: false,
      directory: false,
      filters: [{ name: t('image.filterName'), extensions: COVER_DIALOG_EXTS }],
    });
  } catch (e) {
    if (!isCurrent || isCurrent()) ui.report(e);
    return null;
  }
  if (typeof picked !== 'string' || (isCurrent && !isCurrent())) return null;
  try {
    const name = picked.split(/[\\/]/).pop() ?? picked;
    return adoptCover(await ipc.assetImport(picked), name, isCurrent);
  } catch (e) {
    if (!isCurrent || isCurrent()) reportCoverError(e);
    return null;
  }
}
