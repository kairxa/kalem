import type { SketchColor } from '../ipc/types/SketchColor';
import type { SketchSize } from '../ipc/types/SketchSize';

type SketchToolKind = 'pen' | 'eraser' | 'box' | 'knife';

export interface SketchShortcutHandlers {
  setTool: (tool: SketchToolKind) => void;
  setColor: (color: SketchColor) => void;
  stepSize: (delta: -1 | 1) => void;
  toggleLayer: () => void;
  toggleGuides: () => void;
  toggleDimPaper: () => void;
  toggleHelp: () => void;
  zoomIn: () => void;
  zoomOut: () => void;
  zoomFit: () => void;
  undo: () => void;
  redo: () => void;
  setSpaceDown: (down: boolean) => void;
  onEscape: () => void;
}

const TOOL_KEYS: Record<string, SketchToolKind> = {
  p: 'pen',
  e: 'eraser',
  b: 'box',
  k: 'knife',
};

const COLOR_KEYS: Record<string, SketchColor> = {
  '1': 'black',
  '2': 'blue',
  '3': 'gray',
  '4': 'red',
};

function isEditableTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  const tag = target.tagName;
  return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || target.isContentEditable;
}

export function stepSketchSize(current: SketchSize, delta: -1 | 1): SketchSize {
  const order: readonly SketchSize[] = ['fine', 'med', 'bold'];
  const idx = order.indexOf(current);
  const next = Math.max(0, Math.min(order.length - 1, idx + delta));
  return order[next];
}

function handleSingleKeyShortcut(key: string, handlers: SketchShortcutHandlers): boolean {
  const tool = TOOL_KEYS[key];
  if (tool) {
    handlers.setTool(tool);
    return true;
  }
  const color = COLOR_KEYS[key];
  if (color) {
    handlers.setColor(color);
    return true;
  }
  const actions: Record<string, () => void> = {
    '[': () => handlers.stepSize(-1),
    ']': () => handlers.stepSize(1),
    l: () => handlers.toggleLayer(),
    g: () => handlers.toggleGuides(),
    d: () => handlers.toggleDimPaper(),
    '?': () => handlers.toggleHelp(),
    '=': () => handlers.zoomIn(),
    '+': () => handlers.zoomIn(),
    '-': () => handlers.zoomOut(),
    '0': () => handlers.zoomFit(),
  };
  const fn = actions[key];
  if (!fn) return false;
  fn();
  return true;
}

export function handleSketchKeydown(e: KeyboardEvent, handlers: SketchShortcutHandlers): void {
  e.stopPropagation();
  const mod = e.metaKey || e.ctrlKey;
  const key = e.key.toLowerCase();
  if (e.code === 'Space') {
    const tag = (e.target as HTMLElement | null)?.tagName;
    if (tag !== 'INPUT' && tag !== 'TEXTAREA' && tag !== 'BUTTON') {
      e.preventDefault();
      handlers.setSpaceDown(true);
    }
    return;
  }
  if (key === 'escape') {
    e.preventDefault();
    handlers.onEscape();
    return;
  }
  if (mod && key === 'z') {
    e.preventDefault();
    if (e.shiftKey) handlers.redo();
    else handlers.undo();
    return;
  }
  if (mod && key === 'y') {
    e.preventDefault();
    handlers.redo();
    return;
  }
  if (mod || e.altKey || isEditableTarget(e.target)) return;
  if (handleSingleKeyShortcut(key, handlers)) {
    e.preventDefault();
  }
}
