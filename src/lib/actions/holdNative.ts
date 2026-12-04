export function holdNative(): () => void {
  const stop = (e: Event) => e.preventDefault();
  document.addEventListener('selectstart', stop, true);
  document.addEventListener('dragstart', stop, true);
  return () => {
    document.removeEventListener('selectstart', stop, true);
    document.removeEventListener('dragstart', stop, true);
  };
}

export function clearSelectionIn(area: Element): void {
  const sel = document.getSelection();
  if (!sel) return;
  for (let i = 0; i < sel.rangeCount; i++) {
    if (sel.getRangeAt(i).intersectsNode(area)) return void sel.removeAllRanges();
  }
}
