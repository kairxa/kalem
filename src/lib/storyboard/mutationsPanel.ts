import type { EditorState, TransactionSpec } from '@codemirror/state';
import { parsePanelHeader } from './classify';
import { parseStoryboard, type PageBlock, type StoryboardDoc } from './index';
import { buildMask, splitLines } from './mask';
import {
  blockMutationBlocked,
  bodyTextIssue,
  buildUpdateBlockSpec,
  containsUnmaskedPanelHeader,
  extractBlockBodyText,
  splitChapterEndTail,
  type UpdateBlockOutcome,
} from './mutations';
import { stripHeadingAndRoughLines } from './mutationsBlock';

export type PanelTextIssue = 'block_header' | 'panel_header' | 'unclosed_block';

export function panelTextIssue(text: string, rejectChapterTail = false): PanelTextIssue | null {
  const base = bodyTextIssue(text);
  if (base) return base;
  const normalized = text.replace(/\r\n|\r/g, '\n');
  if (containsUnmaskedPanelHeader(normalized)) return 'panel_header';
  if (rejectChapterTail && splitChapterEndTail(`### Panel\n${normalized}`).suffix.length > 0) {
    return 'block_header';
  }
  return null;
}

export function blockSiblingAnchor(
  src: string,
  parsed: StoryboardDoc,
  blockIndex: number,
  panelKey: number | 'leading',
): string {
  const block = parsed.blocks[blockIndex];
  if (!block) return '';
  const lead = panelKey === 'leading' ? '' : extractLeadingNotesText(src, parsed, blockIndex);
  const siblings = block.panels.map((p, idx) =>
    idx === panelKey ? p.raw_header : `${p.raw_header}\u0000${extractPanelBodyText(src, parsed, blockIndex, idx)}`,
  );
  return JSON.stringify([block.kind, block.label ?? '', block.panels.length, lead, siblings]);
}

function editableBlockSlice(src: string, parsed: StoryboardDoc, blockIndex: number): {
  block: PageBlock;
  editable: string;
  editableEnd: number;
  isLast: boolean;
} | null {
  const block = parsed.blocks[blockIndex];
  if (!block) return null;
  const isLast = blockIndex === parsed.blocks.length - 1;
  const raw = src.slice(block.from, block.to);
  const editable = isLast ? splitChapterEndTail(raw).editable : raw;
  return { block, editable, editableEnd: block.from + editable.length, isLast };
}

export function extractLeadingNotesText(
  src: string,
  parsed: StoryboardDoc,
  blockIndex: number,
): string {
  const info = editableBlockSlice(src, parsed, blockIndex);
  if (!info || info.block.kind === 'blank') return '';
  const { restLines } = stripHeadingAndRoughLines(info.editable);
  if (!restLines.length) return '';
  const joined = restLines.join('\n');
  const lines = splitLines(joined, 0);
  const mask = buildMask(joined, lines, 0);
  const preLines: string[] = [];
  for (const ln of lines) {
    const masked = ln.from < mask.masked.length && mask.masked[ln.from] === 1;
    if (!masked && parsePanelHeader(ln.text) !== null) break;
    preLines.push(ln.text);
  }
  return preLines.join('\n').trimEnd();
}

export function extractPanelBodyText(
  src: string,
  parsed: StoryboardDoc,
  blockIndex: number,
  panelIndex: number,
): string {
  const info = editableBlockSlice(src, parsed, blockIndex);
  if (!info) return '';
  const panel = info.block.panels[panelIndex];
  if (!panel) return '';
  const sliceEnd = Math.min(panel.to, info.editableEnd);
  const rawPanel = src.slice(panel.from, sliceEnd);
  const headerLen = panel.raw_header.length + panel.header_eol.length;
  const body = rawPanel.length >= headerLen ? rawPanel.slice(headerLen) : '';
  return body.replace(/\r\n|\r/g, '\n').replace(/\n+$/, '');
}

function extractAllPanels(
  src: string,
  parsed: StoryboardDoc,
  blockIndex: number,
): { header: string; body: string }[] {
  const block = parsed.blocks[blockIndex];
  if (!block) return [];
  return block.panels.map((p, idx) => ({
    header: p.raw_header,
    body: extractPanelBodyText(src, parsed, blockIndex, idx),
  }));
}

function composeBlockBody(leadingNotes: string, panels: readonly { header: string; body: string }[]): string {
  const parts: string[] = [];
  const lead = leadingNotes.replace(/\r\n|\r/g, '\n').trimEnd();
  if (lead.trim().length > 0) parts.push(lead);
  for (const p of panels) {
    const body = p.body.replace(/\r\n|\r/g, '\n').replace(/\n+$/, '');
    parts.push(body.length > 0 ? `${p.header}\n${body}` : p.header);
  }
  return parts.join('\n\n');
}

export interface UpdatePanelOpts {
  bodyText: string;
  expectedBodyText?: string;
  onOutcome?: (outcome: UpdateBlockOutcome, savedBody?: string) => void;
}

export function buildUpdatePanelSpec(
  state: EditorState,
  blockIndex: number,
  panelIndex: number,
  opts: UpdatePanelOpts,
): TransactionSpec | null {
  const report = (o: UpdateBlockOutcome, saved?: string) => {
    opts.onOutcome?.(o, saved);
    return null;
  };
  const src = state.sliceDoc();
  const parsed = parseStoryboard(src);
  const block = parsed.blocks[blockIndex];
  if (!block || block.kind === 'blank' || !block.panels[panelIndex]) return report('stale');
  if (blockMutationBlocked(parsed, [blockIndex])) return report('blocked');

  const liveBody = extractPanelBodyText(src, parsed, blockIndex, panelIndex);
  if (opts.expectedBodyText !== undefined && liveBody !== opts.expectedBodyText) {
    return report('stale');
  }
  const isLast = blockIndex === parsed.blocks.length - 1;
  const isTailSlot = isLast && panelIndex === block.panels.length - 1;
  const normalized = opts.bodyText.replace(/\r\n|\r/g, '\n').replace(/\n+$/, '');
  if (panelTextIssue(normalized, isTailSlot) !== null) return report('invalid');
  if (normalized === liveBody) return report('noop', liveBody);

  const leading = extractLeadingNotesText(src, parsed, blockIndex);
  const panels = extractAllPanels(src, parsed, blockIndex);
  panels[panelIndex] = { ...panels[panelIndex], body: normalized };
  const nextBody = composeBlockBody(leading, panels);
  const expectedBlockBody = extractBlockBodyText(src, block, '\n', isLast);

  return buildUpdateBlockSpec(state, blockIndex, {
    bodyText: nextBody,
    expectedBodyText: expectedBlockBody,
    expectedPanelCount: panels.length,
    userEvent: 'kalem.panel.edit',
    onOutcome: (o) => opts.onOutcome?.(o, o === 'applied' || o === 'noop' ? normalized : undefined),
  });
}

export function buildUpdateLeadingNotesSpec(
  state: EditorState,
  blockIndex: number,
  opts: UpdatePanelOpts,
): TransactionSpec | null {
  const report = (o: UpdateBlockOutcome, saved?: string) => {
    opts.onOutcome?.(o, saved);
    return null;
  };
  const src = state.sliceDoc();
  const parsed = parseStoryboard(src);
  const block = parsed.blocks[blockIndex];
  if (!block || block.kind === 'blank') return report('stale');
  if (blockMutationBlocked(parsed, [blockIndex])) return report('blocked');

  const liveLead = extractLeadingNotesText(src, parsed, blockIndex);
  if (opts.expectedBodyText !== undefined && liveLead !== opts.expectedBodyText) {
    return report('stale');
  }
  const isLast = blockIndex === parsed.blocks.length - 1;
  const isTailSlot = isLast && block.panels.length === 0;
  const normalized = opts.bodyText.replace(/\r\n|\r/g, '\n').trimEnd();
  if (panelTextIssue(normalized, isTailSlot) !== null) return report('invalid');
  if (normalized === liveLead) return report('noop', liveLead);

  const panels = extractAllPanels(src, parsed, blockIndex);
  const nextBody = composeBlockBody(normalized, panels);
  const expectedBlockBody = extractBlockBodyText(src, block, '\n', isLast);

  return buildUpdateBlockSpec(state, blockIndex, {
    bodyText: nextBody,
    expectedBodyText: expectedBlockBody,
    expectedPanelCount: panels.length,
    userEvent: 'kalem.panel.edit',
    onOutcome: (o) => opts.onOutcome?.(o, o === 'applied' || o === 'noop' ? normalized : undefined),
  });
}

export function buildAddPanelSpec(state: EditorState, blockIndex: number): TransactionSpec | null {
  const src = state.sliceDoc();
  const parsed = parseStoryboard(src);
  const block = parsed.blocks[blockIndex];
  if (!block || block.kind === 'blank') return null;
  if (blockMutationBlocked(parsed, [blockIndex])) return null;
  const isLast = blockIndex === parsed.blocks.length - 1;
  const leading = extractLeadingNotesText(src, parsed, blockIndex);
  const panels = extractAllPanels(src, parsed, blockIndex);
  panels.push({ header: '### Panel', body: '' });
  return buildUpdateBlockSpec(state, blockIndex, {
    bodyText: composeBlockBody(leading, panels),
    expectedBodyText: extractBlockBodyText(src, block, '\n', isLast),
    expectedPanelCount: panels.length,
    userEvent: 'kalem.panel.struct',
  });
}

export function buildDeletePanelSpec(
  state: EditorState,
  blockIndex: number,
  panelIndex: number,
): TransactionSpec | null {
  const src = state.sliceDoc();
  const parsed = parseStoryboard(src);
  const block = parsed.blocks[blockIndex];
  if (!block || block.kind === 'blank' || !block.panels[panelIndex]) return null;
  if (blockMutationBlocked(parsed, [blockIndex])) return null;
  const isLast = blockIndex === parsed.blocks.length - 1;
  const leading = extractLeadingNotesText(src, parsed, blockIndex);
  const panels = extractAllPanels(src, parsed, blockIndex);
  panels.splice(panelIndex, 1);
  return buildUpdateBlockSpec(state, blockIndex, {
    bodyText: composeBlockBody(leading, panels),
    expectedBodyText: extractBlockBodyText(src, block, '\n', isLast),
    expectedPanelCount: panels.length,
    userEvent: 'kalem.panel.struct',
  });
}

export function buildReorderPanelSpec(
  state: EditorState,
  blockIndex: number,
  fromPanel: number,
  toPanel: number,
): TransactionSpec | null {
  const src = state.sliceDoc();
  const parsed = parseStoryboard(src);
  const block = parsed.blocks[blockIndex];
  if (!block || block.kind === 'blank') return null;
  if (
    fromPanel < 0 ||
    toPanel < 0 ||
    fromPanel >= block.panels.length ||
    toPanel >= block.panels.length ||
    fromPanel === toPanel
  ) {
    return null;
  }
  if (blockMutationBlocked(parsed, [blockIndex])) return null;
  const isLast = blockIndex === parsed.blocks.length - 1;
  const leading = extractLeadingNotesText(src, parsed, blockIndex);
  const panels = extractAllPanels(src, parsed, blockIndex);
  const [moved] = panels.splice(fromPanel, 1);
  panels.splice(toPanel, 0, moved);
  return buildUpdateBlockSpec(state, blockIndex, {
    bodyText: composeBlockBody(leading, panels),
    expectedBodyText: extractBlockBodyText(src, block, '\n', isLast),
    expectedPanelCount: panels.length,
    userEvent: 'kalem.panel.struct',
  });
}
