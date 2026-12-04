import type { PDFDocumentProxy, PDFPageProxy, RenderTask } from 'pdfjs-dist';

type PdfJs = typeof import('pdfjs-dist');
type Loaded = { lib: PdfJs; worker: InstanceType<PdfJs['PDFWorker']> };

let loading: Promise<Loaded> | null = null;

function pdfjs(): Promise<Loaded> {
  loading ??= (async () => {
    const [lib, url] = await Promise.all([import('pdfjs-dist'), import('pdfjs-dist/build/pdf.worker.min.mjs?url')]);
    lib.GlobalWorkerOptions.workerSrc = url.default;
    return { lib, worker: new lib.PDFWorker({ verbosity: lib.VerbosityLevel.ERRORS }) };
  })();
  loading.catch(() => (loading = null));
  return loading;
}

const STANDARD_FONTS = `${import.meta.env.BASE_URL ?? '/'}pdfjs/standard_fonts/`.replace(/\/{2,}/g, '/');

export async function openPdf(data: Uint8Array): Promise<PDFDocumentProxy> {
  const { lib, worker } = await pdfjs();
  const params = {
    data,
    worker,
    isEvalSupported: false,
    verbosity: lib.VerbosityLevel.ERRORS,
    standardFontDataUrl: STANDARD_FONTS,
    useWasm: false,
  } as Parameters<PdfJs['getDocument']>[0];
  return lib.getDocument(params).promise;
}

export async function closePdf(doc: PDFDocumentProxy): Promise<void> {
  await doc.loadingTask.destroy().catch(() => {});
}

const PT_TO_PX = 96 / 72;

export interface PageSize {
  width: number;
  height: number;
}

export async function pageSizes(doc: PDFDocumentProxy): Promise<PageSize[]> {
  const out: PageSize[] = [];
  for (let n = 1; n <= doc.numPages; n++) {
    const page = await doc.getPage(n);
    const vp = page.getViewport({ scale: PT_TO_PX });
    out.push({ width: vp.width, height: vp.height });
  }
  return out;
}

export function drawPage(page: PDFPageProxy, canvas: HTMLCanvasElement, zoom: number, dpr: number): RenderTask {
  const viewport = page.getViewport({ scale: zoom * PT_TO_PX * dpr });
  canvas.width = Math.max(1, Math.floor(viewport.width));
  canvas.height = Math.max(1, Math.floor(viewport.height));
  return page.render({ canvas, viewport });
}

export const ZOOM_STEPS = [50, 67, 75, 90, 100, 110, 125, 150, 175, 200, 250, 300] as const;
export const ZOOM_MIN = ZOOM_STEPS[0];
export const ZOOM_MAX = ZOOM_STEPS[ZOOM_STEPS.length - 1];

export function zoomIn(percent: number): number {
  return ZOOM_STEPS.find((s) => s > percent + 0.5) ?? ZOOM_MAX;
}

export function zoomOut(percent: number): number {
  for (let i = ZOOM_STEPS.length - 1; i >= 0; i--) if (ZOOM_STEPS[i] < percent - 0.5) return ZOOM_STEPS[i];
  return ZOOM_MIN;
}

export function fitZoom(sizes: readonly PageSize[], column: number): number {
  const widest = Math.max(1, ...sizes.map((s) => s.width));
  return (column / widest) * 100;
}

export function layout(sizes: readonly PageSize[], percent: number, gap: number): { tops: number[]; heights: number[]; total: number } {
  const tops: number[] = [];
  const heights: number[] = [];
  let y = 0;
  for (const s of sizes) {
    const h = (s.height * percent) / 100;
    tops.push(y);
    heights.push(h);
    y += h + gap;
  }
  return { tops, heights, total: Math.max(0, y - gap) };
}

export function pageAt(tops: readonly number[], y: number): number {
  let lo = 0;
  let hi = tops.length - 1;
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1;
    if (tops[mid] <= y + 0.5) lo = mid;
    else hi = mid - 1;
  }
  return Math.max(0, lo);
}

export function visiblePages(tops: readonly number[], heights: readonly number[], top: number, height: number, margin: number, max = 6): number[] {
  const from = top - margin;
  const to = top + height + margin;
  const near: number[] = [];
  for (let i = pageAt(tops, Math.max(0, from)); i < tops.length && tops[i] < to; i++) {
    if (tops[i] + heights[i] > from) near.push(i);
  }
  if (near.length <= max) return near;
  const mid = top + height / 2;
  const dist = (i: number) => Math.abs(tops[i] + heights[i] / 2 - mid);
  return near
    .sort((a, b) => dist(a) - dist(b))
    .slice(0, max)
    .sort((a, b) => a - b);
}

export function keepInView(before: { tops: readonly number[]; heights: readonly number[] }, after: { tops: readonly number[]; heights: readonly number[] }, scrollTop: number): number {
  if (!before.tops.length) return 0;
  const i = pageAt(before.tops, scrollTop);
  const frac = before.heights[i] ? Math.min(1, Math.max(0, (scrollTop - before.tops[i]) / before.heights[i])) : 0;
  return after.tops[i] + frac * after.heights[i];
}
