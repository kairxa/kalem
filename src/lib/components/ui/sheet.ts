import { ui } from '../../stores/ui.svelte';

export function portal(node: HTMLElement): () => void {
  document.body.append(node);
  return () => node.remove();
}

export function viewModal(_node: HTMLElement): () => void {
  return ui.acquireViewModal();
}

export function focusDialog(node: HTMLElement): () => void {
  const opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  queueMicrotask(() => {
    if (!node.isConnected) return;
    const first = sheetTabbables(node)[0];
    (first ?? node).focus();
  });
  return () => {
    const lost = !document.activeElement || document.activeElement === document.body;
    if (lost && opener?.isConnected) opener.focus();
  };
}

function isVisible(el: HTMLElement, root: HTMLElement): boolean {
  if (el.closest('[inert], [hidden]')) return false;
  for (let cur: HTMLElement | null = el; cur && cur !== root; cur = cur.parentElement) {
    const style = getComputedStyle(cur);
    if (style.display === 'none' || style.visibility === 'hidden') return false;
  }
  return true;
}

export function sheetTabbables(
  root: HTMLElement | null,
  selector = 'button, input, select, textarea, a[href], summary, [role="combobox"], [tabindex]',
): HTMLElement[] {
  if (!root) return [];
  const all = root.querySelectorAll<HTMLElement>(selector);
  return [...all].filter((el) => {
    if (el.matches(':disabled') || el.tabIndex < 0) return false;
    if (!isVisible(el, root)) return false;
    if (el instanceof HTMLInputElement && el.type === 'radio') {
      const group = [...root.querySelectorAll<HTMLInputElement>(`input[type="radio"][name="${CSS.escape(el.name)}"]`)].filter(
        (r) => !r.matches(':disabled') && r.tabIndex >= 0 && isVisible(r, root),
      );
      const checked = group.find((r) => r.checked);
      return checked ? el === checked : el === group[0];
    }
    return true;
  });
}

export function trapSheetTab(e: KeyboardEvent, root: HTMLElement | null, list: HTMLElement[] = sheetTabbables(root)): void {
  if (!root) return;
  if (!list.length) {
    e.preventDefault();
    root.focus();
    return;
  }
  const first = list[0];
  const last = list[list.length - 1];
  const active = document.activeElement;
  if (e.shiftKey && (active === first || active === root || !root.contains(active))) {
    e.preventDefault();
    last.focus();
  } else if (!e.shiftKey && (active === last || active === root || !root.contains(active))) {
    e.preventDefault();
    first.focus();
  }
}

const settingsHolds = new WeakMap<HTMLElement, { count: number; wasInert: boolean }>();

export function inertSettingsBeneath(): () => void {
  const root = document.querySelector<HTMLElement>('[data-testid="settings-sheet"]');
  if (!root) return () => {};
  const hold = settingsHolds.get(root) ?? { count: 0, wasInert: root.inert };
  hold.count++;
  settingsHolds.set(root, hold);
  root.inert = true;
  return () => {
    hold.count--;
    if (hold.count === 0) {
      root.inert = hold.wasInert;
      settingsHolds.delete(root);
    }
  };
}

export function sheetKeys(e: KeyboardEvent, root: HTMLElement | null, close: () => void): void {
  e.stopPropagation();
  if (e.isComposing || e.keyCode === 229 || !root) return;
  if (e.key === 'Escape') {
    if (e.defaultPrevented) return;
    e.preventDefault();
    close();
    return;
  }
  if (e.key !== 'Tab') return;
  trapSheetTab(e, root);
}
