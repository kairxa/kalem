import { t } from '../i18n';
import { ipc, KalemError } from '../ipc';
import { save } from '../ipc/dialog';
import { isMobileOs } from '../platform';
import { ui } from '../stores/ui.svelte';

function slugOf(bookTitle: string): string {
  const cleaned = bookTitle
    .normalize('NFKD')
    .replace(/[\u0300-\u036f]/g, '')
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .slice(0, 48);
  return cleaned || 'kalem';
}

export async function canvasToPngBlob(canvas: HTMLCanvasElement): Promise<Blob> {
  return await new Promise<Blob>((resolve, reject) => {
    canvas.toBlob((blob) => {
      if (!blob) reject(new Error(t('quoteCard.errEncode')));
      else resolve(blob);
    }, 'image/png');
  });
}

async function blobToBase64(blob: Blob): Promise<string> {
  const bytes = new Uint8Array(await blob.arrayBuffer());
  let binary = '';
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    binary += String.fromCharCode(...bytes.subarray(i, i + chunk));
  }
  return btoa(binary);
}

export async function copyQuoteCardImage(canvas: HTMLCanvasElement): Promise<boolean> {
  try {
    const blob = await canvasToPngBlob(canvas);
    if (typeof navigator === 'undefined' || !navigator.clipboard?.write || typeof ClipboardItem === 'undefined') {
      ui.toast(t('quoteCard.copyUnavailable'), 'info', { key: 'quote-card-copy' });
      return false;
    }
    await navigator.clipboard.write([new ClipboardItem({ 'image/png': blob })]);
    ui.toast(t('quoteCard.copied'), 'info', { key: 'quote-card-copy' });
    return true;
  } catch {
    ui.toast(t('quoteCard.copyUnavailable'), 'info', { key: 'quote-card-copy' });
    return false;
  }
}

export async function saveOrShareQuoteCard(canvas: HTMLCanvasElement, bookTitle: string): Promise<boolean> {
  const fileName = `${slugOf(bookTitle)}-quote.png`;
  try {
    const blob = await canvasToPngBlob(canvas);
    const pngBase64 = await blobToBase64(blob);
    if (isMobileOs()) {
      await ipc.quoteCardShare(fileName, pngBase64);
      return true;
    }
    const target = await save({
      defaultPath: fileName,
      filters: [{ name: 'PNG', extensions: ['png'] }],
    });
    if (!target) return false;
    await ipc.quoteCardSave(target, pngBase64);
    ui.toast(t('quoteCard.saved'), 'info', { key: 'quote-card-save' });
    return true;
  } catch (e) {
    if (e instanceof KalemError && e.kind === 'already_exists') {
      ui.toast(t('quoteCard.errExists'), 'warn', { key: 'quote-card-save' });
      return false;
    }
    ui.report(e);
    return false;
  }
}
