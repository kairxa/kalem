import type { CaretMention } from '../../editor/extensions/codex';

export const HOVER_INTENT_MS = 150;

export interface HoverIntent {
  mention: CaretMention;
  cancel: () => void;
}

export function startHoverIntent(m: CaretMention, onRest: (m: CaretMention) => void): HoverIntent {
  const timer = setTimeout(() => onRest(m), HOVER_INTENT_MS);
  return { mention: m, cancel: () => clearTimeout(timer) };
}
