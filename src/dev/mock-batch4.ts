import type { BinderNode } from '../lib/ipc/types/BinderNode';
import type { BinderTree } from '../lib/ipc/types/BinderTree';
import type { CuttingCreateRequest } from '../lib/ipc/types/CuttingCreateRequest';
import type { CuttingDetail } from '../lib/ipc/types/CuttingDetail';
import type { CuttingItem } from '../lib/ipc/types/CuttingItem';
import type { CuttingsListing } from '../lib/ipc/types/CuttingsListing';
import type { IpcError } from '../lib/ipc/types/IpcError';
import type { JsonValue } from '../lib/ipc/types/serde_json/JsonValue';
import type { MergeCompileChoice } from '../lib/ipc/types/MergeCompileChoice';
import type { MergePreviewItem } from '../lib/ipc/types/MergePreviewItem';
import type { MergeSeparator } from '../lib/ipc/types/MergeSeparator';
import type { SceneSplitResult } from '../lib/ipc/types/SceneSplitResult';
import type { SceneUndoResult } from '../lib/ipc/types/SceneUndoResult';
import type { ScenesMergePreview } from '../lib/ipc/types/ScenesMergePreview';
import type { ScenesMergeResult } from '../lib/ipc/types/ScenesMergeResult';
import { countBody } from './mock-counts';
import type { MockNode, MockProject } from './mock-backend';

export interface MockCuttingStore {
  items: Map<string, CuttingDetail>;
  seq: number;
}

export interface MockSceneUndo {
  token: string;
  kind: 'split' | 'merge';
  originalId: string;
  originalBody: string;
  originalSynopsis: string | null;
  originalKeywords: string[];
  originalExtra: [string, JsonValue][] | undefined;
  newId?: string;
  parentId?: string;
  parentChildren?: string[];
  sources?: {
    id: string;
    body: string;
    parent: string | null;
    parentChildren: string[];
  }[];
}

const err = (kind: IpcError['kind'], message: string): IpcError => ({ kind, message });

function previewOf(body: string): string {
  const one = body.trim().replace(/\s+/g, ' ');
  return one.length > 140 ? `${one.slice(0, 140)}…` : one;
}

function defaultTitle(body: string): string {
  const words = body.trim().split(/\s+/).filter(Boolean).slice(0, 7).join(' ');
  return words ? (words.length > 60 ? `${words.slice(0, 60)}…` : words) : 'Untitled cutting';
}

function compileIncluded(node: MockNode): boolean {
  const entry = node.extra?.find(([k]) => k === 'compile');
  return entry ? entry[1] !== false : true;
}

function folderExcluded(p: MockProject, id: string): boolean {
  let cur = p.nodes.get(id)?.parent ?? null;
  while (cur) {
    const n = p.nodes.get(cur);
    if (!n) break;
    if (!compileIncluded(n)) return true;
    if (cur === p.rootId) break;
    cur = n.parent;
  }
  return false;
}

function manuscriptOrder(p: MockProject): Map<string, number> {
  const order = new Map<string, number>();
  const walk = (id: string) => {
    const n = p.nodes.get(id);
    if (!n) return;
    if (n.kind === 'doc') {
      order.set(id, order.size);
    } else {
      for (const c of n.children) walk(c);
    }
  };
  walk(p.rootId);
  return order;
}

function findBinderNode(root: BinderNode, id: string): BinderNode | null {
  if (root.id === id) return root;
  for (const c of root.children) {
    const found = findBinderNode(c, id);
    if (found) return found;
  }
  return null;
}

export function mockCuttingsList(store: MockCuttingStore): CuttingsListing {
  const items = [...store.items.values()]
    .map((d) => ({ ...d.item }))
    .sort((a, b) => b.created_at.localeCompare(a.created_at) || b.id.localeCompare(a.id));
  const cuttingCount = items.filter((i) => i.kind === 'cutting').length;
  return {
    items,
    skipped_invalid: 0,
    skipped_unreadable: 0,
    scan_truncated: false,
    quota_exceeded: cuttingCount >= 500,
  };
}

export function mockCuttingRead(store: MockCuttingStore, id: string): CuttingDetail {
  const found = store.items.get(id);
  if (!found) throw err('not_found', id);
  return { item: { ...found.item }, body: found.body };
}

export function mockCuttingCreate(store: MockCuttingStore, req: CuttingCreateRequest): CuttingItem {
  if (!req.body.trim()) throw err('invalid', 'cutting_body_empty');
  const cuttingCount = [...store.items.values()].filter((d) => d.item.kind === 'cutting').length;
  if (cuttingCount >= 500) throw err('invalid', 'cuttings_quota_exceeded');
  const seq = (++store.seq).toString(36).padStart(8, '0').slice(-8);
  const id = `cut_${seq}`;
  const title = (req.title?.trim() || defaultTitle(req.body)).slice(0, 160);
  const item: CuttingItem = {
    id,
    kind: req.kind ?? 'cutting',
    title,
    source_scene_id: req.source_scene_id ?? null,
    source_title: req.source_title?.trim() || null,
    created_at: new Date().toISOString().replace(/\.\d{3}Z$/, 'Z'),
    words: countBody(req.body).words,
    preview: previewOf(req.body),
    file_bytes: req.body.length + 120,
    durability_warning: false,
  };
  store.items.set(id, { item, body: req.body });
  return { ...item };
}

export function mockCuttingRename(store: MockCuttingStore, id: string, title: string): CuttingItem {
  const found = store.items.get(id);
  if (!found) throw err('not_found', id);
  const clean = title.trim();
  if (!clean || clean.length > 160) throw err('invalid', 'invalid_cutting_title');
  found.item = { ...found.item, title: clean };
  return { ...found.item };
}

export function mockCuttingDelete(store: MockCuttingStore, id: string): CuttingDetail {
  const found = store.items.get(id);
  if (!found) throw err('not_found', id);
  store.items.delete(id);
  return { item: { ...found.item }, body: found.body };
}

export function mockCuttingRestore(store: MockCuttingStore, detail: CuttingDetail): CuttingItem {
  if (store.items.has(detail.item.id)) throw err('conflict', 'cutting_already_exists');
  const copy: CuttingDetail = { item: { ...detail.item }, body: detail.body };
  store.items.set(copy.item.id, copy);
  return { ...copy.item };
}

export function mockScenesMergePreview(
  p: MockProject,
  ids: string[],
  hashBody: (body: string) => string,
  hashFile: (node: MockNode) => string,
): ScenesMergePreview {
  const unique = [...new Set(ids)];
  if (unique.length < 2) throw err('invalid', 'merge_needs_two_scenes');
  const order = manuscriptOrder(p);
  for (const id of unique) {
    const n = p.nodes.get(id);
    if (!n || n.kind !== 'doc' || p.trash.includes(id) || (n.type && n.type !== 'prose')) {
      throw err('invalid', 'merge_requires_prose_scenes');
    }
  }
  const orderedIds = [...unique].sort((a, b) => (order.get(a) ?? 1e9) - (order.get(b) ?? 1e9));
  const items: MergePreviewItem[] = orderedIds.map((id) => {
    const n = p.nodes.get(id)!;
    const fExcl = folderExcluded(p, id);
    return {
      id,
      title: n.title,
      parent_title: n.parent ? (p.nodes.get(n.parent)?.title ?? null) : null,
      words: countBody(n.body).words,
      body_hash: hashBody(n.body),
      file_hash: hashFile(n),
      compile_effective: compileIncluded(n) && !fExcl,
      folder_excluded: fExcl,
    };
  });
  const firstParent = p.nodes.get(orderedIds[0])?.parent ?? null;
  const siblings = firstParent ? (p.nodes.get(firstParent)?.children ?? []) : [];
  const positions = orderedIds.map((id) => siblings.indexOf(id));
  const nonAdjacent =
    orderedIds.some((id) => p.nodes.get(id)?.parent !== firstParent) ||
    positions.some((pos) => pos < 0) ||
    positions.some((pos, i) => i > 0 && pos !== positions[i - 1] + 1);
  const first = p.nodes.get(orderedIds[0])!;
  const diffs: string[] = [];
  if (orderedIds.slice(1).some((id) => p.nodes.get(id)?.status !== first.status)) diffs.push('status');
  if (orderedIds.slice(1).some((id) => p.nodes.get(id)?.label !== first.label)) diffs.push('label');
  if (orderedIds.slice(1).some((id) => p.nodes.get(id)?.target !== first.target)) diffs.push('target');
  for (const k of ['pov', 'story_date', 'beat']) {
    if (orderedIds.slice(1).some((id) => JSON.stringify(p.nodes.get(id)?.meta[k]) !== JSON.stringify(first.meta[k]))) {
      diffs.push(k);
    }
  }
  const totalBytes = orderedIds.reduce((sum, id) => sum + (p.nodes.get(id)?.body.length ?? 0), 0);
  return {
    ordered_ids: orderedIds,
    items,
    mixed_compile: items.some((i) => i.compile_effective) && items.some((i) => !i.compile_effective),
    target_folder_excluded: items[0]?.folder_excluded ?? false,
    non_adjacent: nonAdjacent,
    metadata_diffs: diffs,
    total_bytes: totalBytes,
    exceeded_cap: totalBytes > 16 * 1024 * 1024,
  };
}

export function mockSceneSplit(
  p: MockProject,
  id: string,
  splitUtf16: number,
  newTitle: string,
  expectedBodyHash: string,
  hashBody: (body: string) => string,
  createDoc: (parent: string, title: string, index: number, body: string, orig: MockNode) => MockNode,
  buildTree: () => BinderTree,
): { result: SceneSplitResult; undo: MockSceneUndo } {
  const node = p.nodes.get(id);
  if (!node || node.kind !== 'doc' || !node.parent) throw err('invalid', 'split_requires_prose_scene');
  if (node.type && node.type !== 'prose') throw err('invalid', 'split_requires_prose_scene');
  if (expectedBodyHash && hashBody(node.body) !== expectedBodyHash) throw err('conflict', 'scene_changed');
  if (splitUtf16 <= 0 || splitUtf16 >= node.body.length) throw err('invalid', 'invalid_split_offset');
  const lineStart = node.body.lastIndexOf('\n', splitUtf16 - 1) + 1;
  const lineEndIdx = node.body.indexOf('\n', splitUtf16);
  const lineEnd = lineEndIdx === -1 ? node.body.length : lineEndIdx;
  const curLine = node.body.slice(lineStart, lineEnd);
  if (/^ {0,3}(?:#{1,6} |>|[-*+] |\d+\. )/.test(curLine) && splitUtf16 > lineStart && splitUtf16 < lineEnd) {
    throw err('invalid', 'split_inside_markup');
  }
  const firstBody = node.body.slice(0, splitUtf16).replace(/(?:\r?\n)+$/, '');
  const secondBody = node.body.slice(splitUtf16).replace(/^(?:\r?\n)+/, '');
  if (!firstBody.trim() || !secondBody.trim()) throw err('invalid', 'split_empty_half');
  const parent = p.nodes.get(node.parent)!;
  const origChildren = [...parent.children];
  const origBody = node.body;
  const idx = parent.children.indexOf(id) + 1;
  node.body = firstBody;
  const created = createDoc(node.parent, newTitle.trim() || `${node.title} (2)`, idx, secondBody, node);
  const tree = buildTree();
  const newNode = findBinderNode(tree.manuscript, created.id);
  if (!newNode) throw err('not_found', created.id);
  const token = `undo_${Date.now().toString(36)}`;
  return {
    result: {
      original_id: id,
      new_node: newNode,
      original_body: firstBody,
      original_hash: hashBody(firstBody),
      new_body: secondBody,
      new_hash: hashBody(secondBody),
      tree,
      undo_token: token,
      durability_warnings: [],
    },
    undo: {
      token,
      kind: 'split',
      originalId: id,
      originalBody: origBody,
      originalSynopsis: node.synopsis,
      originalKeywords: [...node.keywords],
      originalExtra: node.extra ? [...node.extra] : undefined,
      newId: created.id,
      parentId: node.parent,
      parentChildren: origChildren,
    },
  };
}

export function mockScenesMerge(
  p: MockProject,
  ids: string[],
  separator: MergeSeparator,
  compileChoice: MergeCompileChoice | null,
  hashBody: (body: string) => string,
  hashFile: (node: MockNode) => string,
  trashNode: (id: string) => void,
  buildTree: () => BinderTree,
  expectedBodyHashes?: Record<string, string>,
  expectedFileHashes?: Record<string, string>,
): { result: ScenesMergeResult; undo: MockSceneUndo } {
  const preview = mockScenesMergePreview(p, ids, hashBody, hashFile);
  if (expectedBodyHashes) {
    for (const item of preview.items) {
      if (expectedBodyHashes[item.id] && expectedBodyHashes[item.id] !== item.body_hash) {
        throw err('conflict', 'scene_changed');
      }
    }
  }
  if (expectedFileHashes) {
    for (const item of preview.items) {
      if (expectedFileHashes[item.id] && expectedFileHashes[item.id] !== item.file_hash) {
        throw err('conflict', 'scene_changed');
      }
    }
  }
  if (preview.target_folder_excluded && compileChoice === 'include') {
    throw err('invalid', 'merge_target_folder_excluded');
  }
  if (preview.mixed_compile && !compileChoice) throw err('invalid', 'merge_mixed_compile');
  const ordered = preview.ordered_ids;
  const target = p.nodes.get(ordered[0])!;
  const origTargetBody = target.body;
  const origSynopsis = target.synopsis;
  const origKeywords = [...target.keywords];
  const origExtra = target.extra ? [...target.extra] : undefined;
  const sources = ordered.slice(1).map((sid) => {
    const n = p.nodes.get(sid)!;
    return {
      id: sid,
      body: n.body,
      parent: n.parent,
      parentChildren: n.parent ? [...(p.nodes.get(n.parent)?.children ?? [])] : [],
    };
  });
  const sep = separator === 'scene_break' ? '\n\n* * *\n\n' : '\n\n';
  const joined = ordered
    .map((id) => p.nodes.get(id)!.body.replace(/^(?:\r?\n)+|(?:\r?\n)+$/g, ''))
    .filter((s) => s.trim().length > 0)
    .join(sep);
  target.body = joined;
  if (compileChoice === 'exclude') {
    target.extra = [...(target.extra ?? []).filter(([k]) => k !== 'compile'), ['compile', false]];
  } else if (compileChoice === 'include') {
    target.extra = (target.extra ?? []).filter(([k]) => k !== 'compile');
  }
  const trashedIds: string[] = [];
  for (const s of sources) {
    trashNode(s.id);
    trashedIds.push(s.id);
  }
  const token = `undo_${Date.now().toString(36)}`;
  return {
    result: {
      target_id: target.id,
      target_body: joined,
      target_hash: hashBody(joined),
      trashed_ids: trashedIds,
      remaining_ids: [],
      collections_failed: false,
      renamed_footnotes: 0,
      tree: buildTree(),
      undo_token: token,
      durability_warnings: [],
    },
    undo: {
      token,
      kind: 'merge',
      originalId: target.id,
      originalBody: origTargetBody,
      originalSynopsis: origSynopsis,
      originalKeywords: origKeywords,
      originalExtra: origExtra,
      sources,
    },
  };
}

export function mockSceneUndoLast(
  p: MockProject,
  undo: MockSceneUndo | null,
  token: string,
  hashBody: (body: string) => string,
  buildTree: () => BinderTree,
): SceneUndoResult {
  if (!undo || undo.token !== token) throw err('conflict', 'undo_expired');
  if (undo.kind === 'split') {
    const orig = p.nodes.get(undo.originalId);
    if (!orig) throw err('conflict', 'scene_changed_since_operation');
    orig.body = undo.originalBody;
    if (undo.newId) p.nodes.delete(undo.newId);
    if (undo.parentId && undo.parentChildren) {
      const parent = p.nodes.get(undo.parentId);
      if (parent) parent.children = [...undo.parentChildren];
    }
    return {
      restored_ids: [orig.id],
      removed_ids: undo.newId ? [undo.newId] : [],
      bodies: [{ id: orig.id, body: orig.body, hash: hashBody(orig.body) }],
      tree: buildTree(),
      partial_failures: [],
      durability_warnings: [],
    };
  }
  const target = p.nodes.get(undo.originalId);
  if (!target) throw err('conflict', 'scene_changed_since_operation');
  target.body = undo.originalBody;
  target.synopsis = undo.originalSynopsis;
  target.keywords = [...undo.originalKeywords];
  target.extra = undo.originalExtra ? [...undo.originalExtra] : undefined;
  const restoredIds = [target.id];
  const bodies = [{ id: target.id, body: target.body, hash: hashBody(target.body) }];
  for (const s of undo.sources ?? []) {
    const node = p.nodes.get(s.id);
    if (node) {
      node.body = s.body;
      node.trashed_from = null;
      node.parent = s.parent;
      p.trash = p.trash.filter((tid) => tid !== s.id);
      if (s.parent) {
        const parent = p.nodes.get(s.parent);
        if (parent) parent.children = [...s.parentChildren];
      }
      restoredIds.push(s.id);
      bodies.push({ id: s.id, body: s.body, hash: hashBody(s.body) });
    }
  }
  return {
    restored_ids: restoredIds,
    removed_ids: [],
    bodies,
    tree: buildTree(),
    partial_failures: [],
    durability_warnings: [],
  };
}
