const EDGE = 8;
const GAP = 8;
let shared: HTMLDivElement | null = null;
let owner: HTMLElement | null = null;

function bubble(): HTMLDivElement {
  if (shared?.isConnected) return shared;
  shared = document.createElement('div');
  shared.className = 'tl-tip';
  shared.id = 'tl-tip';
  shared.setAttribute('role', 'tooltip');
  shared.hidden = true;
  document.body.append(shared);
  return shared;
}

export function placeTip(rect: DOMRect, w: number, h: number, vw: number, vh: number): { left: number; top: number } {
  const left = Math.max(EDGE, Math.min(vw - w - EDGE, rect.left + rect.width / 2 - w / 2));
  let top = rect.top - h - GAP;
  if (top < EDGE) top = Math.min(vh - h - EDGE, rect.bottom + GAP);
  return { left, top: Math.max(EDGE, top) };
}

function hide(node: HTMLElement): void {
  if (owner !== node) return;
  owner = null;
  node.removeAttribute('aria-describedby');
  if (shared) shared.hidden = true;
}

export function tip(node: HTMLElement, text: string | null | undefined) {
  let current = text ?? '';
  const show = () => {
    if (!current || !node.isConnected) return;
    const el = bubble();
    owner = node;
    el.textContent = current;
    el.hidden = false;
    el.style.left = '0px';
    el.style.top = '0px';
    const r = el.getBoundingClientRect();
    const at = placeTip(node.getBoundingClientRect(), r.width, r.height, window.innerWidth, window.innerHeight);
    el.style.left = `${at.left}px`;
    el.style.top = `${at.top}px`;
    node.setAttribute('aria-describedby', 'tl-tip');
  };
  const focused = () => {
    if (node.matches(':focus-visible')) show();
  };
  const off = () => hide(node);
  const key = (e: KeyboardEvent) => {
    if (e.key === 'Escape') off();
  };
  node.addEventListener('pointerenter', show);
  node.addEventListener('pointerleave', off);
  node.addEventListener('focusin', focused);
  node.addEventListener('focusout', off);
  node.addEventListener('pointerdown', off);
  node.addEventListener('keydown', key);
  return {
    update(next: string | null | undefined) {
      current = next ?? '';
      if (owner === node) {
        if (current) show();
        else off();
      }
    },
    destroy() {
      off();
      node.removeEventListener('pointerenter', show);
      node.removeEventListener('pointerleave', off);
      node.removeEventListener('focusin', focused);
      node.removeEventListener('focusout', off);
      node.removeEventListener('pointerdown', off);
      node.removeEventListener('keydown', key);
    },
  };
}
