import type { BinderNode, BinderTree, CodexEntry, ResearchItem } from '../ipc';
import type { RecentTarget, SwitcherMode } from '../stores/ui.svelte';

type SwitcherKind = 'scene' | 'folder' | 'codex' | 'research' | 'command';

export type SwitcherCommandId =
  | 'view:write'
  | 'view:corkboard'
  | 'view:outliner'
  | 'view:plot'
  | 'view:plan'
  | 'view:timeline'
  | 'view:codex'
  | 'view:family'
  | 'view:pinboard'
  | 'view:series'
  | 'view:names'
  | 'view:history'
  | 'view:research'
  | 'action:new-scene'
  | 'action:new-comic-chapter'
  | 'action:new-chapter'
  | 'action:snapshot'
  | 'action:compile'
  | 'action:publish'
  | 'action:settings'
  | 'action:focus'
  | 'action:veil'
  | 'action:typewriter'
  | 'action:sprint'
  | 'action:quote-card'
  | 'action:contents'
  | 'action:scene-find'
  | 'action:keep-beside-current'
  | 'action:keep-beside-swap'
  | 'action:keep-beside-close'
  | 'action:lens-dialogue'
  | 'action:lens-repeats'
  | 'action:lens-words'
  | 'action:lens-off'
  | 'action:cuttings'
  | 'action:split-scene'
  | 'action:chapter-flow'
  | 'action:read-aloud'
  | 'action:search'
  | 'action:series'
  | 'action:help';

export interface SwitcherItem {
  uid: string;
  kind: SwitcherKind;
  id: string;
  title: string;
  subtitle: string;
  aliases: string[];
  shortcut?: string;
  ink?: string;
  docType?: string | null;
  commandId?: SwitcherCommandId;
  seriesBookPath?: string;
  researchItem?: ResearchItem;
  order: number;
}

export interface SwitcherCatalogInput {
  tree: BinderTree | null;
  codexEntries: readonly CodexEntry[];
  codexKindLabel: (entry: CodexEntry) => string;
  codexInk: (entry: CodexEntry) => string;
  researchItems: readonly ResearchItem[];
  commands: readonly {
    id: SwitcherCommandId;
    title: string;
    subtitle: string;
    aliases?: string[];
    shortcut?: string;
  }[];
  seriesBooks?: readonly { project_id: string; path: string; title: string; book_number?: string; seriesTitle: string }[];
}

const MAX_RESULTS = 40;
const MAX_RECENTS = 6;

export function foldQuery(input: string): string {
  return input
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .trim()
    .replace(/\s+/g, ' ')
    .toLowerCase();
}

export function buildSwitcherCatalog(input: SwitcherCatalogInput): SwitcherItem[] {
  const items: SwitcherItem[] = [];
  let order = 0;

  if (input.tree) {
    const walk = (nodes: readonly BinderNode[], crumbs: readonly string[]) => {
      for (const node of nodes) {
        const subtitle = crumbs.join(' › ');
        if (node.kind === 'doc') {
          items.push({
            uid: `scene:${node.id}`,
            kind: 'scene',
            id: node.id,
            title: node.title,
            subtitle,
            aliases: [],
            docType: node.doc_type,
            order: order++,
          });
        } else {
          items.push({
            uid: `folder:${node.id}`,
            kind: 'folder',
            id: node.id,
            title: node.title,
            subtitle,
            aliases: [],
            order: order++,
          });
          if (node.children.length) walk(node.children, [...crumbs, node.title]);
        }
      }
    };
    walk(input.tree.manuscript.children, []);
  }

  for (const entry of input.codexEntries) {
    const enabledAliases = entry.aliases.filter((a) => !a.disabled).map((a) => a.text);
    items.push({
      uid: `codex:${entry.id}`,
      kind: 'codex',
      id: entry.id,
      title: entry.title,
      subtitle: input.codexKindLabel(entry),
      aliases: enabledAliases,
      ink: input.codexInk(entry),
      order: order++,
    });
  }

  for (const item of input.researchItems) {
    const key = item.id ?? item.path;
    items.push({
      uid: `research:${key}`,
      kind: 'research',
      id: key,
      title: item.title,
      subtitle: item.path,
      aliases: [item.path],
      researchItem: item,
      order: order++,
    });
  }

  for (const cmd of input.commands) {
    items.push({
      uid: `cmd:${cmd.id}`,
      kind: 'command',
      id: cmd.id,
      title: cmd.title,
      subtitle: cmd.subtitle,
      aliases: cmd.aliases ?? [],
      shortcut: cmd.shortcut,
      commandId: cmd.id,
      order: order++,
    });
  }

  for (const book of input.seriesBooks ?? []) {
    items.push({
      uid: `series-book:${book.project_id}`,
      kind: 'command',
      id: `series-book:${book.project_id}`,
      title: book.book_number ? `${book.book_number}. ${book.title}` : book.title,
      subtitle: book.seriesTitle,
      aliases: [book.title, book.seriesTitle],
      seriesBookPath: book.path,
      order: order++,
    });
  }

  return items;
}

function isSubsequence(needle: string, haystack: string): boolean {
  let j = 0;
  for (let i = 0; i < haystack.length && j < needle.length; i++) {
    if (haystack[i] === needle[j]) j++;
  }
  return j === needle.length;
}

function scoreField(q: string, raw: string): number {
  const f = foldQuery(raw);
  if (!f) return 0;
  if (f === q) return 1000;
  if (f.startsWith(q)) return 800;
  const words = f.split(/[\s/\-_›]+/);
  if (words.some((w) => w.startsWith(q))) return 650;
  if (f.includes(q)) return 500;
  if (isSubsequence(q, f)) return 300;
  return 0;
}

function scoreItem(q: string, item: SwitcherItem): number {
  const titleScore = scoreField(q, item.title);
  let best = titleScore;
  for (const alias of item.aliases) {
    const s = scoreField(q, alias);
    if (s > 0) best = Math.max(best, Math.floor(s * 0.85));
  }
  if (item.subtitle) {
    const s = scoreField(q, item.subtitle);
    if (s > 0) best = Math.max(best, Math.floor(s * 0.6));
  }
  return best;
}

function recentUid(target: RecentTarget): string {
  return `${target.kind}:${target.key}`;
}

export function filterSwitcherItems(
  catalog: readonly SwitcherItem[],
  rawQuery: string,
  mode: SwitcherMode,
  recents: readonly RecentTarget[],
): SwitcherItem[] {
  const trimmed = rawQuery.trimStart();
  const commandPrefix = trimmed.startsWith('>');
  const commandsOnly = mode === 'commands' || commandPrefix;
  const query = foldQuery(commandPrefix ? trimmed.slice(1) : trimmed);
  const pool = commandsOnly ? catalog.filter((item) => item.kind === 'command') : catalog;

  if (!query) {
    if (commandsOnly) return pool.slice(0, MAX_RESULTS);
    const byUid = new Map(pool.map((item) => [item.uid, item]));
    const out: SwitcherItem[] = [];
    const seen = new Set<string>();
    for (const r of recents) {
      const uid = recentUid(r);
      const hit = byUid.get(uid);
      if (hit && !seen.has(uid)) {
        seen.add(uid);
        out.push(hit);
        if (out.length >= MAX_RECENTS) break;
      }
    }
    for (const item of pool) {
      if (out.length >= MAX_RESULTS) break;
      if (seen.has(item.uid)) continue;
      seen.add(item.uid);
      out.push(item);
    }
    return out;
  }

  const recentRank = new Map<string, number>();
  recents.forEach((r, i) => recentRank.set(recentUid(r), i));

  const scored: { item: SwitcherItem; score: number; recent: number }[] = [];
  for (const item of pool) {
    const score = scoreItem(query, item);
    if (score <= 0) continue;
    scored.push({
      item,
      score,
      recent: recentRank.get(item.uid) ?? Number.MAX_SAFE_INTEGER,
    });
  }
  scored.sort(
    (a, b) =>
      b.score - a.score ||
      a.recent - b.recent ||
      a.item.order - b.item.order ||
      a.item.uid.localeCompare(b.item.uid),
  );
  return scored.slice(0, MAX_RESULTS).map((s) => s.item);
}

export function buildWriteExtraCommands(opts: {
  inWriteDoc: boolean;
  inProseDoc: boolean;
  inLiveProseScene?: boolean;
  hasActiveDoc: boolean;
  isCompact: boolean;
  isMobileOs?: boolean;
  keepBesideActive: boolean;
  keepBesideCanSwap: boolean;
  lensActive: boolean;
  modLabel: string;
  subtitle: string;
  labels: {
    find: string;
    lensDialogue: string;
    lensRepeats: string;
    lensWords: string;
    lensOff: string;
    keepCurrent: string;
    keepSwap: string;
    keepClose: string;
    cuttings?: string;
    splitScene?: string;
    chapterFlow?: string;
    readAloud?: string;
  };
}): { id: SwitcherCommandId; title: string; subtitle: string; shortcut?: string }[] {
  const out: { id: SwitcherCommandId; title: string; subtitle: string; shortcut?: string }[] = [];
  if (opts.inWriteDoc) {
    out.push({ id: 'action:scene-find', title: opts.labels.find, subtitle: opts.subtitle, shortcut: `${opts.modLabel}F` });
  }
  if (opts.inProseDoc) {
    out.push(
      { id: 'action:lens-dialogue', title: opts.labels.lensDialogue, subtitle: opts.subtitle },
      { id: 'action:lens-repeats', title: opts.labels.lensRepeats, subtitle: opts.subtitle },
      { id: 'action:lens-words', title: opts.labels.lensWords, subtitle: opts.subtitle },
    );
    if (opts.lensActive) {
      out.push({ id: 'action:lens-off', title: opts.labels.lensOff, subtitle: opts.subtitle });
    }
  }
  const canSceneOp = opts.inLiveProseScene ?? opts.inProseDoc;
  if (canSceneOp) {
    if (opts.labels.splitScene) {
      out.push({ id: 'action:split-scene', title: opts.labels.splitScene, subtitle: opts.subtitle });
    }
    if (!opts.isMobileOs && opts.labels.readAloud) {
      out.push({ id: 'action:read-aloud', title: opts.labels.readAloud, subtitle: opts.subtitle });
    }
  }
  if (opts.labels.cuttings) {
    out.push({ id: 'action:cuttings', title: opts.labels.cuttings, subtitle: opts.subtitle });
  }
  if (opts.labels.chapterFlow) {
    out.push({ id: 'action:chapter-flow', title: opts.labels.chapterFlow, subtitle: opts.subtitle });
  }
  if (!opts.isCompact && opts.hasActiveDoc) {
    out.push({ id: 'action:keep-beside-current', title: opts.labels.keepCurrent, subtitle: opts.subtitle });
  }
  if (!opts.isCompact && opts.keepBesideActive) {
    if (opts.keepBesideCanSwap) {
      out.push({ id: 'action:keep-beside-swap', title: opts.labels.keepSwap, subtitle: opts.subtitle });
    }
    out.push({ id: 'action:keep-beside-close', title: opts.labels.keepClose, subtitle: opts.subtitle });
  }
  return out;
}
