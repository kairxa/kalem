import type { BinderNode } from '../lib/ipc/types/BinderNode';
import type { BinderTree } from '../lib/ipc/types/BinderTree';
import type { Ink } from '../lib/ipc/types/Ink';
import type { ImportIssue } from '../lib/ipc/types/ImportIssue';
import type { ImportIssueKind } from '../lib/ipc/types/ImportIssueKind';
import type { ImportKind } from '../lib/ipc/types/ImportKind';
import type { ImportReport } from '../lib/ipc/types/ImportReport';

export const MOCK_SCRIV_SOURCE = '/mock/sources/Bintang.scriv';
export const MOCK_MD_SOURCE = '/mock/sources/Hujan';
export const MOCK_DOCX_SOURCE = '/mock/sources/Naskah.docx';
export const IMPORT_REPORT_PATH = '.kalem/import-report.md';

export interface OutlineNode {
  kind: 'doc' | 'folder';
  title: string;
  label?: string | null;
  status?: string | null;
  synopsis?: string | null;
  keywords?: string[];
  compile?: boolean;
  body_contains?: string[];
  children?: OutlineNode[];
}

export interface Outline {
  title: string;
  labels?: string[];
  statuses?: string[];
  manuscript: OutlineNode[];
  trash: OutlineNode[];
  research_files: string[];
  assets: number;
  report: {
    docs: number;
    folders: number;
    images: number;
    trashed: number;
    research_files: number;
    collections?: number;
    custom_fields?: number;
    snapshots?: number;
    issue_kinds: string[];
    issues: ImportIssue[];
  };
}

export interface ImportContract {
  scrivener: Outline;
  markdown: Outline;
  docx: Outline;
}

export function mockSourceKind(source: string): ImportKind | null {
  return source === MOCK_SCRIV_SOURCE
    ? 'scrivener'
    : source === MOCK_MD_SOURCE
      ? 'markdown'
      : source === MOCK_DOCX_SOURCE
        ? 'docx'
        : null;
}

export function outlineNodes(o: Outline): number {
  const n = (list: OutlineNode[]): number => list.reduce((sum, x) => sum + 1 + n(x.children ?? []), 0);
  return n(o.manuscript) + n(o.trash);
}

const COLORS: Ink[] = ['nezumi', 'kuchiba', 'kaki', 'ai', 'fuji', 'koke', 'shu'];
export const tagsOf = (ids: string[]) => ids.map((id, i) => ({ id, name: null as string | null, color: COLORS[i % COLORS.length] }));

const KIND_TITLES: [ImportIssueKind, string, string][] = [
  ['skipped', 'Files not imported', 'File yang nggak diimpor'],
  ['unreadable', "Files that couldn't be read", 'File yang nggak bisa dibaca'],
  ['malformed', 'Text read only in part', 'Teks yang hanya terbaca sebagian'],
  ['encoding', 'Text in another encoding (converted)', 'Teks dengan pengodean lain (sudah dikonversi)'],
  ['image_missing', 'Images not found', 'Gambar yang nggak ditemukan'],
  ['image_unsupported', "Images Kalem can't use", 'Gambar yang nggak bisa dipakai Kalem'],
  ['too_large', 'Files too large to import', 'File yang terlalu besar untuk diimpor'],
  ['text_with_children', 'Texts with sub-documents (now a folder and a scene)', 'Teks dengan subdokumen (sekarang jadi folder dan adegan)'],
  ['wiki_links', 'Wiki links kept as text', 'Link wiki yang dibiarkan sebagai teks'],
  ['unsupported', "Features Kalem doesn't carry over", 'Fitur yang nggak dibawa Kalem'],
];

export const FEATURE_NAMES: Record<string, { en: string; id: string }> = {
  custom_metadata: { en: 'Custom metadata', id: 'Metadata khusus' },
  custom_metadata_partial: { en: 'Some custom fields', id: 'Sebagian kolom khusus' },
  project_targets: { en: 'Project targets', id: 'Target proyek' },
  session_target_unit: { en: 'Session target unit', id: 'Satuan target sesi' },
  collections: { en: 'Collections', id: 'Koleksi' },
  saved_search_collections: { en: 'Saved-search collections', id: 'Koleksi hasil pencarian' },
  snapshots: { en: 'Snapshots', id: 'Snapshot' },
  bookmarks: { en: 'Bookmarks', id: 'Bookmark' },
  tables: { en: 'Tables (imported as plain paragraphs)', id: 'Tabel (diimpor sebagai paragraf biasa)' },
  headers_footers: { en: 'Headers and footers', id: 'Header dan footer' },
  text_boxes_or_objects: { en: 'Text boxes, charts, or embedded objects', id: 'Kotak teks, grafik, atau objek tertanam' },
  underline_as_italic: { en: 'Underlined text (imported as italic)', id: 'Teks bergaris bawah (diimpor sebagai miring)' },
  resolved_comments: { en: 'Resolved comments (not imported)', id: 'Komentar terselesaikan (nggak diimpor)' },
  no_headings: {
    en: 'No Heading 1/2 styles found — imported as one scene; apply Heading 1 to chapter titles in Word to split automatically',
    id: 'Gaya Heading 1/2 nggak ditemukan — diimpor jadi satu adegan; pakai Heading 1 di judul bab Word agar otomatis terpisah',
  },
};

const itemText = (lang: string, i: ImportIssue) => (i.kind === 'unsupported' && FEATURE_NAMES[i.item] ? FEATURE_NAMES[i.item][lang === 'id' ? 'id' : 'en'] : i.item);

export function reportText(lang: string, r: ImportReport): string {
  const id = lang === 'id';
  const counted = (n: number, one: string, many: string, idw: string) => (id ? `${n} ${idw}` : `${n} ${n === 1 ? one : many}`);
  const kind =
    r.kind === 'scrivener'
      ? id
        ? 'Proyek Scrivener 3'
        : 'Scrivener 3 project'
      : r.kind === 'docx'
        ? id
          ? 'Dokumen Word (.docx)'
          : 'Word document (.docx)'
        : id
          ? 'Folder Markdown'
          : 'Markdown folder';
  let s = `# ${id ? 'Laporan impor' : 'Import report'}\n\n- ${id ? 'Diimpor dari' : 'Imported from'}: ${r.source} (${kind})\n- ${id ? 'Proyek baru' : 'New project'}: ${r.title}\n\n## ${id ? 'Yang terbawa' : 'What came across'}\n\n`;
  for (const l of [
    counted(r.docs, 'scene', 'scenes', 'adegan'),
    counted(r.folders, 'folder', 'folders', 'folder'),
    counted(r.images, 'image', 'images', 'gambar'),
    counted(r.trashed, 'in the trash', 'in the trash', 'di Sampah'),
    counted(r.research_files, 'research file', 'research files', 'file riset'),
  ])
    s += `- ${l}\n`;
  if (r.collections > 0) s += `- ${counted(r.collections, 'collection', 'collections', 'koleksi')}\n`;
  if (r.custom_fields > 0) s += `- ${counted(r.custom_fields, 'custom field', 'custom fields', 'kolom khusus')}\n`;
  if (r.snapshots > 0) s += `- ${counted(r.snapshots, 'Scrivener version', 'Scrivener versions', 'versi Scrivener')}\n`;
  s += `\n## ${id ? 'Yang perlu diperiksa' : 'What needs a look'}\n\n`;
  if (!r.issues.length) return s + (id ? 'Semuanya terbawa utuh.' : 'Everything came across.') + '\n';
  for (const [k, en, idt] of KIND_TITLES) {
    const list = r.issues.filter((i) => i.kind === k);
    if (!list.length) continue;
    s += `### ${id ? idt : en} (${list.length})\n\n`;
    for (const i of list.slice(0, 50)) s += i.detail ? `- ${itemText(lang, i)}: ${i.detail}\n` : `- ${itemText(lang, i)}\n`;
    if (list.length > 50) s += `- ${id ? `dan ${list.length - 50} lainnya` : `and ${list.length - 50} more`}\n`;
    s += '\n';
  }
  return s;
}

export function outlineProblems(tree: BinderTree, outline: Outline): string[] {
  const out: string[] = [];
  const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);
  const check = (at: string, node: BinderNode | undefined, want: OutlineNode) => {
    if (!node) return void out.push(`${at}: missing`);
    const here = `${at}/${want.title}`;
    if (node.title !== want.title) out.push(`${at}: title ${JSON.stringify(node.title)} != ${JSON.stringify(want.title)}`);
    if (node.kind !== want.kind) out.push(`${here}: kind ${node.kind} != ${want.kind}`);
    for (const k of ['label', 'status', 'synopsis'] as const) {
      if (k in want && (node[k] ?? null) !== (want[k] ?? null)) out.push(`${here}: ${k} ${JSON.stringify(node[k])} != ${JSON.stringify(want[k])}`);
    }
    if (want.keywords && !same(node.keywords, want.keywords)) out.push(`${here}: keywords ${JSON.stringify(node.keywords)} != ${JSON.stringify(want.keywords)}`);
    if (want.compile !== undefined && node.compile !== want.compile) out.push(`${here}: compile ${node.compile} != ${want.compile}`);
    if (want.children) list(here, node.children, want.children);
  };
  const list = (at: string, nodes: BinderNode[], want: OutlineNode[]) => {
    if (nodes.length !== want.length) out.push(`${at}: ${nodes.length} children [${nodes.map((n) => n.title)}] != ${want.length} [${want.map((n) => n.title)}]`);
    want.forEach((w, i) => check(at, nodes[i], w));
  };
  list('manuscript', tree.manuscript.children, outline.manuscript);
  list('trash', tree.trash, outline.trash);
  return out;
}

export function assertOutline(tree: BinderTree, outline: Outline): void {
  const problems = outlineProblems(tree, outline);
  if (problems.length) throw new Error(`outline mismatch:\n  ${problems.join('\n  ')}`);
}
