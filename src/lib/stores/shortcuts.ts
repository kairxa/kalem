export function isAppShortcut(e: KeyboardEvent): boolean {
  if (!(e.ctrlKey || e.metaKey) || e.altKey) return false;
  if (e.shiftKey && (e.key === 'f' || e.key === 'F' || e.code === 'KeyF')) return true;
  return ['1', '2', '3', '4', '5', '.', '\\', ',', 's', 'S'].includes(e.key) || ['Digit1', 'Digit2', 'Digit3', 'Digit4', 'Digit5', 'Period', 'Backslash', 'Comma', 'KeyS'].includes(e.code);
}
