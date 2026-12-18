export function isAppShortcut(e: KeyboardEvent): boolean {
  if (!(e.ctrlKey || e.metaKey) || e.altKey) return false;
  if (e.shiftKey && ['f', 'F', 'p', 'P'].includes(e.key)) return true;
  if (e.shiftKey && ['KeyF', 'KeyP'].includes(e.code)) return true;
  return (
    ['1', '2', '3', '4', '5', '.', '\\', ',', 's', 'S', 'p', 'P'].includes(e.key) ||
    ['Digit1', 'Digit2', 'Digit3', 'Digit4', 'Digit5', 'Period', 'Backslash', 'Comma', 'KeyS', 'KeyP'].includes(e.code)
  );
}
