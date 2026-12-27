import { ipc } from '../ipc';

const MAX_FONT_BYTES = 8 * 1024 * 1024;

function importedAlias(id: string): string {
  return `kalem-imported-${id}`;
}

export async function readImportedFace(id: string): Promise<FontFace> {
  const data = await ipc.fontRead(id);
  const bytes = Uint8Array.from(atob(data), (c) => c.charCodeAt(0));
  return new FontFace(importedAlias(id), bytes).load();
}

export async function importFontFile(file: File) {
  if (file.size < 12 || file.size > MAX_FONT_BYTES || !/\.(ttf|otf)$/i.test(file.name)) {
    throw new Error('Choose a single TTF/OTF file up to 8 MiB');
  }
  await new FontFace('kalem-font-probe', await file.arrayBuffer()).load();
  const data = await new Promise<string>((resolve, reject) => {
    const reader = new FileReader();
    reader.onerror = () => reject(reader.error);
    reader.onload = () => resolve(String(reader.result).split(',', 2)[1] ?? '');
    reader.readAsDataURL(file);
  });
  return ipc.fontImport(data);
}
