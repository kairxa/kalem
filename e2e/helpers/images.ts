import { expect, type Locator, type Page } from '@playwright/test';

import { MOCK_IMAGES, type MockImageKey } from '../../src/dev/mock-images';
import { ILLUSTRATED_CAPTION, LANTERNS_ASSET, MISSING_ASSET } from '../../src/dev/mock-backend';

export { ILLUSTRATED_CAPTION, LANTERNS_ASSET, MISSING_ASSET, MOCK_IMAGES };
export type { MockImageKey };

export interface FileSpec {
  name: string;
  b64: string;
  type: string;
}

const TYPES: Record<string, string> = { png: 'image/png', jpg: 'image/jpeg', webp: 'image/webp', bmp: 'image/bmp', svg: 'image/svg+xml', txt: 'text/plain' };

export function fileOf(key: MockImageKey, over: { name?: string; type?: string } = {}): FileSpec {
  const img = MOCK_IMAGES[key];
  const ext = img.file.split('.').pop()!;
  return { name: over.name ?? img.file, b64: img.b64, type: over.type ?? TYPES[ext] ?? 'application/octet-stream' };
}

const MAKE_DT = `(specs) => {
  const dt = new DataTransfer();
  for (const s of specs) {
    const bin = atob(s.b64);
    const bytes = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
    dt.items.add(new File([bytes], s.name, { type: s.type }));
  }
  return dt;
}`;

export async function pasteFiles(page: Page, files: FileSpec[], data: Record<string, string> = {}): Promise<boolean> {
  return page.evaluate(
    ([specs, mk, extra]) => {
      const dt = (0, eval)(mk)(specs) as DataTransfer;
      for (const [k, v] of Object.entries(extra)) dt.setData(k, v);
      const target = document.querySelector('[data-testid="editor-host"] .cm-content') as HTMLElement;
      const ev = new ClipboardEvent('paste', { clipboardData: dt, bubbles: true, cancelable: true });
      target.dispatchEvent(ev);
      return ev.defaultPrevented;
    },
    [files, MAKE_DT, data] as const,
  );
}

export async function pasteText(page: Page, text: string): Promise<void> {
  await page.evaluate((t) => {
    const dt = new DataTransfer();
    dt.setData('text/plain', t);
    const target = document.querySelector('[data-testid="editor-host"] .cm-content') as HTMLElement;
    target.dispatchEvent(new ClipboardEvent('paste', { clipboardData: dt, bubbles: true, cancelable: true }));
  }, text);
}

export interface DragPoint {
  x: number;
  y: number;
}

export async function dragOverFiles(page: Page, files: FileSpec[], at: DragPoint): Promise<void> {
  await page.evaluate(
    ([specs, mk, p]) => {
      const dt = (0, eval)(mk)(specs) as DataTransfer;
      const target = document.elementFromPoint(p.x, p.y) ?? document.body;
      for (const type of ['dragenter', 'dragover']) {
        target.dispatchEvent(new DragEvent(type, { dataTransfer: dt, bubbles: true, cancelable: true, clientX: p.x, clientY: p.y }));
      }
    },
    [files, MAKE_DT, at] as const,
  );
}

export async function dropFiles(page: Page, files: FileSpec[], at: DragPoint, opts: { cancelable?: boolean } = {}): Promise<boolean> {
  return page.evaluate(
    ([specs, mk, p, cancelable]) => {
      const dt = (0, eval)(mk)(specs) as DataTransfer;
      const target = document.elementFromPoint(p.x, p.y) ?? document.body;
      for (const type of ['dragenter', 'dragover']) {
        target.dispatchEvent(new DragEvent(type, { dataTransfer: dt, bubbles: true, cancelable: true, clientX: p.x, clientY: p.y }));
      }
      const drop = new DragEvent('drop', { dataTransfer: dt, bubbles: true, cancelable, clientX: p.x, clientY: p.y });
      target.dispatchEvent(drop);
      return drop.defaultPrevented;
    },
    [files, MAKE_DT, at, opts.cancelable ?? true] as const,
  );
}

type CmLineView = {
  state: { doc: { lineAt(pos: number): { text: string; number: number } }; selection: { main: { head: number } }; sliceDoc(): string };
};

export async function caretLineText(page: Page): Promise<string> {
  return page.evaluate(() => {
    const el = document.querySelector('[data-testid="editor-host"] .cm-content') as (HTMLElement & { cmTile?: { root?: { view?: CmLineView } } }) | null;
    const view = el?.cmTile?.root?.view;
    if (!view) throw new Error('no editor view');
    return view.state.doc.lineAt(view.state.selection.main.head).text;
  });
}

export interface Rect {
  top: number;
  bottom: number;
  left: number;
  right: number;
  width: number;
  height: number;
}

export async function rectOf(loc: Locator): Promise<Rect> {
  const b = await loc.boundingBox();
  if (!b) throw new Error('not visible');
  return { top: b.y, bottom: b.y + b.height, left: b.x, right: b.x + b.width, width: b.width, height: b.height };
}

export async function columnWidth(page: Page): Promise<number> {
  return page.evaluate(() => {
    const line = [...document.querySelectorAll('[data-testid="editor-host"] .cm-line')].find((l) => (l.textContent ?? '').trim().length > 40 && !l.closest('[data-testid="editor-image"]')) as HTMLElement;
    const cs = getComputedStyle(line);
    return line.getBoundingClientRect().width - parseFloat(cs.paddingLeft) - parseFloat(cs.paddingRight);
  });
}

export async function contentLineHeight(page: Page): Promise<number> {
  return page.evaluate(() => parseFloat(getComputedStyle(document.querySelector('[data-testid="editor-host"] .cm-content')!).lineHeight));
}

export function paragraphAt(body: string, n: number): { start: number; end: number } {
  let start = 0;
  const parts = body.split('\n\n');
  for (let i = 0; i < n; i++) start += parts[i].length + 2;
  return { start, end: start + parts[n].length };
}

export async function sceneBody(page: Page, title: string): Promise<string> {
  const body = await page.evaluate((t) => {
    const m = window.__kalemMock!;
    const id = m.findId(t);
    return id ? (m.backend.open!.nodes.get(id)?.body ?? null) : null;
  }, title);
  expect(body, `scene ${title}`).not.toBeNull();
  return body!;
}

export { relativeAsset } from '../../src/lib/assets';
