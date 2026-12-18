import { findQuoteCardTheme, type QuoteCardAspect, type QuoteCardTheme } from '../themes/quoteCards';

const QUOTE_CARD_DIMS: Record<QuoteCardAspect, readonly [number, number]> = {
  square: [1080, 1080],
  portrait: [1080, 1350],
  wide: [1600, 900],
};

export const QUOTE_CARD_SOFT_LIMIT = 600;
const QUOTE_CARD_TITLE_MAX = 120;
const QUOTE_CARD_AUTHOR_MAX = 80;

interface QuoteCardRenderInput {
  quote: string;
  bookTitle: string;
  author: string;
  themeId: string;
  aspect: QuoteCardAspect;
  showColophon: boolean;
}

export interface QuoteCardRenderOptions {
  isStale?: () => boolean;
  scale?: number;
}

const SERIF_FAMILY = '"Literata Variable", "Literata", Georgia, serif';
const MONO_FAMILY = '"IBM Plex Mono", ui-monospace, monospace';
const SANS_FAMILY = '"IBM Plex Sans", system-ui, sans-serif';
const graphemeSegmenter = typeof Intl !== 'undefined' && 'Segmenter' in Intl ? new Intl.Segmenter(undefined, { granularity: 'grapheme' }) : null;

function graphemesOf(text: string): string[] {
  if (graphemeSegmenter) return [...graphemeSegmenter.segment(text)].map((s) => s.segment);
  return Array.from(text);
}

const loadedFontKinds = new Set<string>();

async function loadQuoteCardFonts(theme: QuoteCardTheme, sample: string): Promise<void> {
  if (typeof document === 'undefined' || !document.fonts?.load) return;
  if (loadedFontKinds.has(theme.font)) return;
  const text = sample.slice(0, 120) || 'Aa';
  const primary = theme.font === 'mono' ? `400 36px ${MONO_FAMILY}` : `400 40px ${SERIF_FAMILY}`;
  await Promise.allSettled([
    document.fonts.load(primary, text),
    document.fonts.load(`italic 400 28px ${SERIF_FAMILY}`, text),
    document.fonts.load(`400 24px ${SANS_FAMILY}`, text),
  ]);
  await document.fonts.ready;
  loadedFontKinds.add(theme.font);
}

function splitLongWord(
  word: string,
  maxWidth: number,
  measure: (segment: string) => number,
  out: string[],
): string {
  let chunk = '';
  for (const ch of graphemesOf(word)) {
    if (chunk && measure(chunk + ch) > maxWidth) {
      out.push(chunk);
      chunk = ch;
    } else {
      chunk += ch;
    }
  }
  return chunk;
}

function wrapSoftLine(
  soft: string,
  maxWidth: number,
  measure: (segment: string) => number,
  out: string[],
): void {
  const words = soft.trim().split(/\s+/).filter(Boolean);
  if (!words.length) return;
  let current = '';
  for (const word of words) {
    const candidate = current ? `${current} ${word}` : word;
    if (measure(candidate) <= maxWidth) {
      current = candidate;
      continue;
    }
    if (current) {
      out.push(current);
      current = '';
    }
    current = measure(word) <= maxWidth ? word : splitLongWord(word, maxWidth, measure, out);
  }
  if (current) out.push(current);
}

export function wrapQuoteLines(
  text: string,
  maxWidth: number,
  measure: (segment: string) => number,
): string[] {
  const cleaned = text.replace(/\r\n/g, '\n').trim();
  if (!cleaned) return [];
  const paragraphs = cleaned.split(/\n{2,}/);
  const out: string[] = [];
  for (let pIdx = 0; pIdx < paragraphs.length; pIdx++) {
    if (pIdx > 0) out.push('');
    for (const soft of paragraphs[pIdx]!.split('\n')) {
      wrapSoftLine(soft, maxWidth, measure, out);
    }
  }
  return out;
}

function truncateToWidth(text: string, maxWidth: number, measure: (s: string) => number): string {
  const trimmed = text.trim();
  if (!trimmed || measure(trimmed) <= maxWidth) return trimmed;
  const chars = graphemesOf(trimmed);
  let lo = 0;
  let hi = chars.length;
  while (lo < hi) {
    const mid = Math.ceil((lo + hi) / 2);
    if (measure(`${chars.slice(0, mid).join('')}…`) <= maxWidth) lo = mid;
    else hi = mid - 1;
  }
  return lo > 0 ? `${chars.slice(0, lo).join('')}…` : '…';
}

function drawRoundedRect(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number,
): void {
  ctx.beginPath();
  ctx.moveTo(x + r, y);
  ctx.arcTo(x + w, y, x + w, y + h, r);
  ctx.arcTo(x + w, y + h, x, y + h, r);
  ctx.arcTo(x, y + h, x, y, r);
  ctx.arcTo(x, y, x + w, y, r);
  ctx.closePath();
}

function paintMatteBackdrop(
  ctx: CanvasRenderingContext2D,
  w: number,
  h: number,
  theme: QuoteCardTheme,
): void {
  ctx.fillStyle = theme.matteBase ?? theme.bg;
  ctx.fillRect(0, 0, w, h);
  const maxDim = Math.max(w, h);
  for (const stop of theme.matteStops ?? []) {
    const cx = stop.x * w;
    const cy = stop.y * h;
    const rad = stop.r * maxDim;
    const grad = ctx.createRadialGradient(cx, cy, 0, cx, cy, rad);
    grad.addColorStop(0, stop.color);
    grad.addColorStop(1, `${stop.color}00`);
    ctx.fillStyle = grad;
    ctx.fillRect(0, 0, w, h);
  }
}

function paintPaperGrain(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  amount: number,
  ink: string,
): void {
  if (amount <= 0) return;
  ctx.save();
  ctx.fillStyle = ink;
  ctx.globalAlpha = amount;
  ctx.beginPath();
  let seed = 2166136261;
  const count = Math.min(2600, Math.round((w * h) / 480));
  for (let i = 0; i < count; i++) {
    seed = Math.imul(seed ^ (i + 1), 16777619) >>> 0;
    const px = x + ((seed & 0xffff) / 0xffff) * w;
    seed = Math.imul(seed ^ 0x9e3779b9, 16777619) >>> 0;
    const py = y + ((seed & 0xffff) / 0xffff) * h;
    ctx.rect(px, py, 1.4, 1.4);
  }
  ctx.fill();
  ctx.restore();
}

interface CardBox {
  x: number;
  y: number;
  w: number;
  h: number;
}

function drawCardSurface(
  ctx: CanvasRenderingContext2D,
  w: number,
  h: number,
  card: CardBox,
  theme: QuoteCardTheme,
): void {
  ctx.clearRect(0, 0, w, h);
  if (theme.frameStyle === 'matted') {
    paintMatteBackdrop(ctx, w, h, theme);
    ctx.save();
    ctx.shadowColor = `${theme.ink}40`;
    ctx.shadowBlur = 44;
    ctx.shadowOffsetY = 18;
    drawRoundedRect(ctx, card.x, card.y, card.w, card.h, 28);
    ctx.fillStyle = theme.bg;
    ctx.fill();
    ctx.restore();
    ctx.save();
    drawRoundedRect(ctx, card.x, card.y, card.w, card.h, 28);
    ctx.clip();
    paintPaperGrain(ctx, card.x, card.y, card.w, card.h, theme.paperGrain, theme.ink);
    ctx.restore();
    ctx.strokeStyle = theme.rule;
    ctx.lineWidth = 2;
    drawRoundedRect(ctx, card.x + 1, card.y + 1, card.w - 2, card.h - 2, 28);
    ctx.stroke();
    return;
  }
  ctx.fillStyle = theme.bg;
  ctx.fillRect(0, 0, w, h);
  paintPaperGrain(ctx, 0, 0, w, h, theme.paperGrain, theme.ink);
  if (theme.frameStyle !== 'single-frame' && theme.frameStyle !== 'double-frame') return;
  const inset = Math.round(Math.min(w, h) * 0.04);
  ctx.strokeStyle = theme.rule;
  ctx.lineWidth = 2;
  ctx.strokeRect(inset, inset, w - inset * 2, h - inset * 2);
  if (theme.frameStyle === 'double-frame') {
    const inner = inset + 12;
    ctx.lineWidth = 1;
    ctx.strokeRect(inner, inner, w - inner * 2, h - inner * 2);
  }
}

function fitQuoteLines(
  ctx: CanvasRenderingContext2D,
  quoteText: string,
  innerW: number,
  availH: number,
  theme: QuoteCardTheme,
): { size: number; lineHeight: number; lines: string[]; fontFace: string } {
  const fontFace = theme.font === 'mono' ? MONO_FAMILY : SERIF_FAMILY;
  const sizes = theme.font === 'mono' ? [40, 34, 30, 26, 22, 19] : [52, 46, 40, 34, 29, 25, 22];
  let size = sizes[sizes.length - 1]!;
  let lines: string[] = [];
  let lineHeight = Math.round(size * 1.62);
  for (const candidate of sizes) {
    ctx.font = `400 ${candidate}px ${fontFace}`;
    const lh = Math.round(candidate * (theme.font === 'mono' ? 1.68 : 1.6));
    const wrapped = wrapQuoteLines(quoteText, innerW, (s) => ctx.measureText(s).width);
    size = candidate;
    lines = wrapped;
    lineHeight = lh;
    if (wrapped.length * lh <= availH) break;
  }
  const maxLines = Math.max(1, Math.floor(availH / lineHeight));
  if (lines.length > maxLines) {
    lines = lines.slice(0, maxLines);
    ctx.font = `400 ${size}px ${fontFace}`;
    lines[maxLines - 1] = truncateToWidth(`${lines[maxLines - 1]}…`, innerW, (s) => ctx.measureText(s).width);
  }
  return { size, lineHeight, lines, fontFace };
}

function drawCardFooter(
  ctx: CanvasRenderingContext2D,
  card: CardBox,
  innerX: number,
  innerW: number,
  padBot: number,
  footerH: number,
  titleText: string,
  authorText: string,
  showColophon: boolean,
  theme: QuoteCardTheme,
): void {
  const footY = card.y + card.h - padBot - footerH + 20;
  ctx.strokeStyle = theme.rule;
  ctx.lineWidth = 1.5;
  ctx.beginPath();
  ctx.moveTo(innerX, footY);
  ctx.lineTo(innerX + innerW, footY);
  ctx.stroke();

  const colophonText = showColophon ? 'kalem.ink' : '';
  ctx.font = `400 22px ${SANS_FAMILY}`;
  const colophonW = colophonText ? ctx.measureText(colophonText).width + 28 : 0;
  const attrMaxW = Math.max(120, innerW - colophonW);

  let attrY = footY + 24;
  if (titleText) {
    ctx.font = `italic 400 28px ${SERIF_FAMILY}`;
    ctx.fillStyle = theme.ink;
    ctx.fillText(truncateToWidth(titleText, attrMaxW, (s) => ctx.measureText(s).width), innerX, attrY);
    attrY += 36;
  }
  if (authorText) {
    ctx.font = `400 22px ${SANS_FAMILY}`;
    ctx.fillStyle = theme.inkSecondary;
    ctx.fillText(truncateToWidth(authorText, attrMaxW, (s) => ctx.measureText(s).width), innerX, attrY);
  }
  if (colophonText) {
    ctx.font = `400 22px ${SANS_FAMILY}`;
    ctx.fillStyle = theme.colophon;
    ctx.fillText(colophonText, innerX + innerW - ctx.measureText(colophonText).width, footY + 28);
  }
}

export async function renderQuoteCardCanvas(
  canvas: HTMLCanvasElement,
  input: QuoteCardRenderInput,
  options: QuoteCardRenderOptions = {},
): Promise<boolean> {
  const theme = findQuoteCardTheme(input.themeId);
  const [w, h] = QUOTE_CARD_DIMS[input.aspect];
  const scale = options.scale ?? 1;
  const quoteText = input.quote.trim();
  const titleText = input.bookTitle.trim().slice(0, QUOTE_CARD_TITLE_MAX);
  const authorText = input.author.trim().slice(0, QUOTE_CARD_AUTHOR_MAX);

  await loadQuoteCardFonts(theme, `${quoteText} ${titleText} ${authorText}`);
  if (options.isStale?.()) return false;

  const targetW = Math.max(1, Math.round(w * scale));
  const targetH = Math.max(1, Math.round(h * scale));
  if (canvas.width !== targetW) canvas.width = targetW;
  if (canvas.height !== targetH) canvas.height = targetH;
  const ctx = canvas.getContext('2d');
  if (!ctx) throw new Error('2D canvas context unavailable');
  ctx.save();
  if (scale !== 1) ctx.scale(scale, scale);

  const isMatted = theme.frameStyle === 'matted';
  const mattePadX = isMatted ? Math.round(w * 0.085) : 0;
  const mattePadY = isMatted ? Math.round(h * 0.09) : 0;
  const card: CardBox = { x: mattePadX, y: mattePadY, w: w - mattePadX * 2, h: h - mattePadY * 2 };
  drawCardSurface(ctx, w, h, card, theme);

  const padX = Math.round(card.w * (input.aspect === 'wide' ? 0.1 : 0.11));
  const padTop = Math.round(card.h * 0.11);
  const padBot = Math.round(card.h * 0.09);
  const innerX = card.x + padX;
  const innerW = card.w - padX * 2;
  const hasFooter = Boolean(titleText || authorText || input.showColophon);
  const footerH = hasFooter ? 104 : 0;
  const ruleH = 42;
  const availH = card.h - padTop - padBot - footerH - ruleH;

  const fitted = fitQuoteLines(ctx, quoteText, innerW, availH, theme);
  const blockH = ruleH + fitted.lines.length * fitted.lineHeight;
  const startY = card.y + padTop + Math.max(0, Math.round((availH + ruleH - blockH) * 0.42));

  ctx.fillStyle = theme.accent;
  ctx.fillRect(innerX, startY, 56, 3);
  ctx.font = `400 ${fitted.size}px ${fitted.fontFace}`;
  ctx.fillStyle = theme.ink;
  ctx.textBaseline = 'top';
  let y = startY + ruleH;
  for (const line of fitted.lines) {
    if (line) ctx.fillText(line, innerX, y);
    y += fitted.lineHeight;
  }

  if (hasFooter) {
    drawCardFooter(ctx, card, innerX, innerW, padBot, footerH, titleText, authorText, input.showColophon, theme);
  }
  ctx.restore();
  return true;
}
