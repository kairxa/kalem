import type { BinderTree } from '../lib/ipc/types/BinderTree';
import type { CompilePreset } from '../lib/ipc/types/CompilePreset';
import type { DocxReviewApplyRequest } from '../lib/ipc/types/DocxReviewApplyRequest';
import type { DocxReviewApplyResult } from '../lib/ipc/types/DocxReviewApplyResult';
import type { DocxReviewPlan } from '../lib/ipc/types/DocxReviewPlan';
import type { PdfPreviewResult } from '../lib/ipc/types/PdfPreviewResult';
import type { WebCopyRequest } from '../lib/ipc/types/WebCopyRequest';
import type { WebCopyResult } from '../lib/ipc/types/WebCopyResult';
import type { IpcError } from '../lib/ipc/types/IpcError';
import { countBody } from './mock-counts';
import { FERRY_PDF } from './mock-research-files';
import { hashBody, type MockNode, type MockProject } from './mock-backend';

const AUTHOR_NOTE_MAX_CHARS = 4000;

export function extraStringOf(n: MockNode, key: string): string | null {
  const hit = n.extra?.find(([k]) => k === key)?.[1];
  return typeof hit === 'string' && hit.trim() ? hit : null;
}

export function validateAuthorNote(val: string | null | undefined, isFolder: boolean): string | null | undefined {
  if (val === undefined) return undefined;
  if (isFolder && val !== null && val.trim()) {
    throw { kind: 'invalid', message: "author's notes are only available on scenes" } satisfies IpcError;
  }
  if (val === null) return null;
  const trimmed = val.trim();
  if (!trimmed) return null;
  if ([...trimmed].length > AUTHOR_NOTE_MAX_CHARS) {
    throw { kind: 'invalid', message: `author's note cannot exceed ${AUTHOR_NOTE_MAX_CHARS} characters` } satisfies IpcError;
  }
  return trimmed;
}

function escapeHtml(s: string): string {
  return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
}

function stripCriticForWeb(body: string): { text: string; pendingSuggestions: number } {
  let pending = 0;
  let out = body.replace(/\{==([\s\S]*?)==\}\{>>[\s\S]*?<<\}/g, '$1');
  out = out.replace(/\{>>[\s\S]*?<<\}/g, '');
  out = out.replace(/\{\+\+([\s\S]*?)\+\+\}/g, (_, inner: string) => {
    pending += 1;
    return inner;
  });
  out = out.replace(/\{--([\s\S]*?)--\}/g, () => {
    pending += 1;
    return '';
  });
  out = out.replace(/\{~~[\s\S]*?~>([\s\S]*?)~~\}/g, (_, after: string) => {
    pending += 1;
    return after;
  });
  return { text: out, pendingSuggestions: pending };
}

function renderInlineHtml(text: string): string {
  let out = escapeHtml(text);
  out = out.replace(/\*\*([^*]+)\*\*/g, '<strong>$1</strong>');
  out = out.replace(/\*([^*]+)\*/g, '<em>$1</em>');
  return out;
}

function isIncludedDoc(p: MockProject, n: MockNode): boolean {
  if (n.kind !== 'doc' || n.codex || n.research) return false;
  if (n.type?.trim() === 'comic') return false;
  let cur: MockNode | undefined = n;
  while (cur) {
    if (p.trash.includes(cur.id)) return false;
    if (cur.extra?.some(([k, v]) => k === 'compile' && v === false)) return false;
    if (!cur.parent) break;
    cur = p.nodes.get(cur.parent);
  }
  return true;
}

function collectFolderDocs(p: MockProject, folderId: string): { docs: MockNode[]; excluded: number } {
  const docs: MockNode[] = [];
  let excluded = 0;
  const walk = (id: string, skipped: boolean) => {
    const n = p.nodes.get(id);
    if (!n) return;
    const skip = skipped || !!n.extra?.some(([k, v]) => k === 'compile' && v === false);
    if (n.kind === 'folder') {
      for (const c of n.children) walk(c, skip);
    } else if (!n.codex && !n.research) {
      if (skip || n.type?.trim() === 'comic') excluded += 1;
      else docs.push(n);
    }
  };
  const root = p.nodes.get(folderId);
  if (!root || root.kind !== 'folder') {
    throw { kind: 'not_found', message: `no folder ${folderId}` } satisfies IpcError;
  }
  for (const c of root.children) walk(c, false);
  return { docs, excluded };
}

export function mockWebCopyRender(p: MockProject, req: WebCopyRequest): WebCopyResult {
  let docs: MockNode[] = [];
  let excluded = 0;
  let titleText = p.info.title;

  if (req.scope.kind === 'scene') {
    const n = p.nodes.get(req.scope.id);
    if (!n || n.kind !== 'doc' || n.codex || n.research) {
      throw { kind: 'not_found', message: `no scene ${req.scope.id}` } satisfies IpcError;
    }
    if (n.type?.trim() === 'comic') {
      throw { kind: 'invalid', message: 'copy for web is only available for prose scenes' } satisfies IpcError;
    }
    docs = [n];
    const parent = n.parent && n.parent !== p.rootId ? p.nodes.get(n.parent) : null;
    titleText = parent?.title ?? n.title;
  } else if (req.scope.kind === 'folder') {
    const f = p.nodes.get(req.scope.id);
    if (!f || f.kind !== 'folder') throw { kind: 'not_found', message: `no folder ${req.scope.id}` } satisfies IpcError;
    titleText = f.title;
    const collected = collectFolderDocs(p, f.id);
    docs = collected.docs;
    excluded = collected.excluded;
  } else {
    const collected = collectFolderDocs(p, p.rootId);
    docs = collected.docs;
    excluded = collected.excluded;
  }

  const sepHtml =
    req.break_style === 'asterism'
      ? '<p align="center">&#8258;</p>'
      : req.break_style === 'rule'
        ? '<hr>'
        : '<p align="center">* * *</p>';
  const sepMd = req.break_style === 'asterism' ? '⁂' : req.break_style === 'rule' ? '---' : '* * *';

  const htmlParts: string[] = [];
  const mdParts: string[] = [];
  const plainParts: string[] = [];
  const beforeNotes: string[] = [];
  const afterNotes: string[] = [];
  let imagesOmitted = 0;
  let pendingSuggestions = 0;
  let words = 0;

  if (req.include_title && titleText) {
    htmlParts.push(`<h1>${escapeHtml(titleText)}</h1>`);
    mdParts.push(`# ${titleText}`);
    plainParts.push(titleText);
  }

  for (const d of docs) {
    const b = extraStringOf(d, 'author_note_before');
    const a = extraStringOf(d, 'author_note_after');
    if (b) beforeNotes.push(b);
    if (a) afterNotes.push(a);
  }

  const joinedBefore = beforeNotes.length ? beforeNotes.join('\n\n') : undefined;
  const joinedAfter = afterNotes.length ? afterNotes.join('\n\n') : undefined;

  if (req.include_author_notes && joinedBefore) {
    htmlParts.push(`<blockquote><p>${renderInlineHtml(joinedBefore)}</p></blockquote><hr>`);
    mdParts.push(`> ${joinedBefore}\n\n---`);
    plainParts.push(joinedBefore);
  }

  docs.forEach((doc, idx) => {
    if (idx > 0) {
      htmlParts.push(sepHtml);
      mdParts.push(sepMd);
      plainParts.push(sepMd);
    }
    const { text: stripped, pendingSuggestions: ps } = stripCriticForWeb(doc.body);
    pendingSuggestions += ps;
    const noImgs = stripped.replace(/!\[[^\]]*\]\([^)]*\)/g, () => {
      imagesOmitted += 1;
      return '';
    });
    const c = countBody(noImgs);
    words += c.words;
    const paras = noImgs
      .split(/\n{2,}/)
      .map((x) => x.trim())
      .filter(Boolean);
    for (const para of paras) {
      htmlParts.push(`<p>${renderInlineHtml(para)}</p>`);
      mdParts.push(para);
      plainParts.push(para.replace(/\*\*|\*/g, ''));
    }
  });

  if (req.include_author_notes && joinedAfter) {
    htmlParts.push(`<hr><blockquote><p>${renderInlineHtml(joinedAfter)}</p></blockquote>`);
    mdParts.push(`---\n\n> ${joinedAfter}`);
    plainParts.push(joinedAfter);
  }

  return {
    title: titleText,
    html: htmlParts.join('\n'),
    markdown: mdParts.join('\n\n'),
    plain: plainParts.join('\n\n'),
    ...(joinedBefore
      ? {
          note_before_html: `<p>${renderInlineHtml(joinedBefore)}</p>`,
          note_before_md: joinedBefore,
          note_before_plain: joinedBefore,
        }
      : {}),
    ...(joinedAfter
      ? {
          note_after_html: `<p>${renderInlineHtml(joinedAfter)}</p>`,
          note_after_md: joinedAfter,
          note_after_plain: joinedAfter,
        }
      : {}),
    notes_joined_before: beforeNotes.length,
    notes_joined_after: afterNotes.length,
    words,
    scenes: docs.length,
    excluded_scenes: excluded,
    images_omitted: imagesOmitted,
    footnotes_count: 0,
    pending_suggestions: pendingSuggestions,
  };
}

export interface StoredMockReview {
  token: string;
  projectId: string;
  instance: string;
  plan: DocxReviewPlan;
  targetSceneId: string | null;
  replacementBody: string | null;
}

function firstIncludedDoc(p: MockProject): MockNode | null {
  const walk = (id: string): MockNode | null => {
    const n = p.nodes.get(id);
    if (!n) return null;
    if (n.kind === 'doc') return isIncludedDoc(p, n) ? n : null;
    if (n.extra?.some(([k, v]) => k === 'compile' && v === false)) return null;
    for (const c of n.children) {
      const hit = walk(c);
      if (hit) return hit;
    }
    return null;
  };
  return walk(p.rootId);
}

export function mockDocxReviewInspect(
  p: MockProject,
  instance: string,
  path: string,
  token: string,
): StoredMockReview {
  if (!path.trim().toLowerCase().endsWith('.docx')) {
    throw { kind: 'invalid', message: 'not a Word document (a .docx file)' } satisfies IpcError;
  }
  const sourceName = path.split(/[\\/]/).pop() ?? path;
  const firstDoc = firstIncludedDoc(p);
  const oldLine = firstDoc?.body.split(/\n{2,}/)[0]?.trim() || 'Opening paragraph.';
  const editedLine = `${oldLine} (edited)`;
  const plan: DocxReviewPlan = {
    review_token: token,
    project_instance: instance,
    source_name: sourceName,
    manifest_found: true,
    project_mismatch: false,
    history_enabled: true,
    exported_at: '2026-12-30T09:00:00Z',
    scenes: firstDoc
      ? [
          {
            key: `scene:${firstDoc.id}`,
            scene_id: firstDoc.id,
            title: firstDoc.title,
            source_title: firstDoc.title,
            match_kind: 'anchored',
            default_mode: 'apply_direct',
            can_apply_direct: true,
            live_changed_since_export: false,
            has_conflicts: false,
            changes: [
              {
                id: 'c1',
                kind: 'tracked_substitute',
                author: 'Editor',
                date: '2026-12-30T10:00:00Z',
                before: oldLine,
                after: editedLine,
                context_before: '',
                context_after: '',
                replies: [],
                lossy: false,
                structural: false,
                advisory_only: false,
                default_included: true,
              },
              {
                id: 'c2',
                kind: 'comment',
                author: 'Editor',
                date: '2026-12-30T10:05:00Z',
                before: oldLine,
                after: 'Tighten the pacing here.',
                context_before: '',
                context_after: '',
                replies: [],
                lossy: false,
                structural: false,
                advisory_only: false,
                default_included: true,
              },
            ],
          },
        ]
      : [],
    chapter_renames: [],
    order_advisories: [],
    warnings: [],
    resolved_comments_skipped: 0,
  };
  return {
    token,
    projectId: p.info.id,
    instance,
    plan,
    targetSceneId: firstDoc?.id ?? null,
    replacementBody: firstDoc
      ? `{--${oldLine}--}{++${editedLine}++}{>>Editor: Tighten the pacing here.<<}`
      : null,
  };
}

export function mockDocxReviewApply(
  p: MockProject,
  stored: StoredMockReview,
  req: DocxReviewApplyRequest,
  buildTree: () => BinderTree,
): DocxReviewApplyResult {
  if (stored.projectId !== p.info.id || req.expected_instance !== stored.instance) {
    throw { kind: 'invalid', message: 'this review belongs to a different project' } satisfies IpcError;
  }
  const changed = [];
  let appliedScenes = 0;
  let appliedChanges = 0;
  let appliedComments = 0;
  for (const dec of req.decisions) {
    if (dec.key === `scene:${stored.targetSceneId}` && stored.targetSceneId && dec.included_changes.length) {
      const node = p.nodes.get(stored.targetSceneId);
      if (node && stored.replacementBody) {
        const nextBody =
          dec.mode === 'apply_direct'
            ? stored.replacementBody.replace(/\{--[\s\S]*?--\}\{\+\+([\s\S]*?)\+\+\}/g, '$1')
            : stored.replacementBody;
        node.body = nextBody;
        appliedScenes += 1;
        if (dec.included_changes.includes('c1')) appliedChanges += 1;
        if (dec.included_changes.includes('c2')) appliedComments += 1;
        changed.push({
          id: node.id,
          body: nextBody,
          hash: hashBody(nextBody),
          counts: countBody(nextBody),
        });
      }
    }
  }
  return {
    applied_scenes: appliedScenes,
    applied_changes: appliedChanges,
    applied_comments: appliedComments,
    renamed_chapters: 0,
    created_scenes: [],
    skipped_stale: [],
    skipped_cyclic_moves: [],
    not_attempted: [],
    failed_scenes: [],
    partial_moves: [],
    durability_warnings: [],
    checkpoint: null,
    version: null,
    changed,
    tree: buildTree(),
  };
}

export function mockPdfPreview(preset: CompilePreset): PdfPreviewResult {
  if (preset.format !== 'pdf') {
    throw { kind: 'invalid', message: 'PDF preview requires a PDF preset' } satisfies IpcError;
  }
  return {
    pdf_base64: FERRY_PDF,
    pages: 3,
    total_pages_estimated: 3,
    truncated: false,
    warnings: [],
    superseded: false,
    ms: 12,
  };
}
