// adr:frontend-and-tooling-quirks
const MOD = /\bCtrl((?:[ +](?:Shift|Alt))*)[ +]([^\s)]+)/g;

export function macShortcuts(text: string): string {
  if (!text.includes('Ctrl')) return text;
  return text.replace(MOD, (_, mods: string, key: string) => {
    const alt = /Alt/.test(mods) ? '⌥' : '';
    const shift = /Shift/.test(mods) ? '⇧' : '';
    return `${alt}${shift}⌘${key.length === 1 ? key.toUpperCase() : key}`;
  });
}
