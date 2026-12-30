export type ImportRefusalCode =
  | 'not_absolute'
  | 'nested'
  | 'not_scrivener'
  | 'not_folder'
  | 'not_docx'
  | 'legacy_or_encrypted_doc'
  | 'scrivener_2'
  | 'no_scrivx';

export const IMPORT_REFUSALS: Record<ImportRefusalCode, string> = {
  not_absolute: "the source and the new project's folder must be absolute paths",
  nested: "the new project can't go inside the source, or the source inside it",
  not_scrivener: 'not a Scrivener project (a .scriv folder)',
  not_folder: 'not a folder',
  not_docx: 'not a Word document (a .docx file)',
  legacy_or_encrypted_doc: 'Open it in Word and save it as .docx without a password.',
  scrivener_2: 'This is a Scrivener 2 project. Open it once in Scrivener 3, then import it.',
  no_scrivx: 'not a Scrivener 3 project: no single .scrivx file in this folder',
};

export function importRefusalCode(message: string): ImportRefusalCode | null {
  const hit = (Object.entries(IMPORT_REFUSALS) as [ImportRefusalCode, string][]).find(([, m]) => m === message);
  return hit ? hit[0] : null;
}

export function isDestinationRefusal(code: ImportRefusalCode | null): boolean {
  return code === 'nested';
}
