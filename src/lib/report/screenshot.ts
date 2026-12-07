import type { ReportScreenshot } from '../ipc';

const SCREENSHOT_MAX = 2 * 1024 * 1024;

export interface Shot extends ReportScreenshot {
  url: string;
  bytes: number;
}

const toDataUrl = (blob: Blob): Promise<string> =>
  new Promise((resolve, reject) => {
    const r = new FileReader();
    r.onload = () => {
      if (typeof r.result === 'string') resolve(r.result);
      else reject(new Error('unreadable'));
    };
    r.onerror = () => reject(r.error ?? new Error('unreadable'));
    r.readAsDataURL(blob);
  });

function shotOf(url: string, type: 'image/png' | 'image/jpeg', bytes: number): Shot {
  return { media_type: type, data: url.slice(url.indexOf(',') + 1), url, bytes };
}

async function load(blob: Blob): Promise<HTMLImageElement> {
  const url = URL.createObjectURL(blob);
  try {
    const img = new Image();
    img.src = url;
    await img.decode();
    return img;
  } finally {
    URL.revokeObjectURL(url);
  }
}

function draw(img: HTMLImageElement, maxWidth: number, type: string, quality?: number): Promise<Blob | null> {
  const scale = Math.min(1, maxWidth / img.naturalWidth);
  const canvas = document.createElement('canvas');
  canvas.width = Math.max(1, Math.round(img.naturalWidth * scale));
  canvas.height = Math.max(1, Math.round(img.naturalHeight * scale));
  const ctx = canvas.getContext('2d');
  if (!ctx) return Promise.resolve(null);
  if (type === 'image/jpeg') {
    ctx.fillStyle = '#fff';
    ctx.fillRect(0, 0, canvas.width, canvas.height);
  }
  ctx.drawImage(img, 0, 0, canvas.width, canvas.height);
  return new Promise((resolve) => canvas.toBlob(resolve, type, quality));
}

export async function prepareShot(blob: Blob): Promise<Shot | null> {
  if ((blob.type === 'image/png' || blob.type === 'image/jpeg') && blob.size <= SCREENSHOT_MAX) {
    return shotOf(await toDataUrl(blob), blob.type, blob.size);
  }
  let img: HTMLImageElement;
  try {
    img = await load(blob);
  } catch {
    return null;
  }
  const tries: [number, 'image/png' | 'image/jpeg', number?][] = [
    [1920, 'image/png'],
    [1920, 'image/jpeg', 0.85],
    [1280, 'image/jpeg', 0.7],
  ];
  for (const [width, type, q] of tries) {
    const out = await draw(img, width, type, q);
    if (out && out.size <= SCREENSHOT_MAX) return shotOf(await toDataUrl(out), type, out.size);
  }
  return null;
}

export function imageOf(e: ClipboardEvent): File | null {
  for (const f of e.clipboardData?.files ?? []) if (f.type.startsWith('image/')) return f;
  return null;
}
