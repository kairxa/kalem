export function focusSelect(input: HTMLInputElement): void {
  queueMicrotask(() => {
    input.focus();
    input.select();
  });
}
