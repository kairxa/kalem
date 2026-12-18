import { ChangeSet, type EditorState, type TransactionSpec } from '@codemirror/state';
import type { EditorView } from '@codemirror/view';
import { editorView } from '../editor/codemirror';
import { t } from '../i18n';
import { editorSession } from '../stores/editorSession.svelte';
import { project } from '../stores/project.svelte';
import { ui } from '../stores/ui.svelte';
import { parseStoryboard } from './index';
import { blockMutationBlocked, buildAddBlockSpec } from './mutations';
import { buildAddPanelSpec } from './mutationsPanel';
import { storyboardStore } from './store.svelte';
import { blockIndexAtCaret, rawOffsetToCmPos } from './storeOps';

const IME_WAIT_MS = 120;

function toastBlockedReason(reason: 'conflict' | 'unterminated' | 'critic'): void {
  if (reason === 'conflict') ui.toast(t('storyboard.conflictNotice'), 'warn');
  else if (reason === 'unterminated') ui.toast(t('storyboard.unterminatedCommentNotice'), 'warn');
  else ui.toast(t('storyboard.criticBoundaryNotice'), 'warn');
}

export function waitForCompositionEnd(view: EditorView): Promise<void> {
  if (!view.composing) return Promise.resolve();
  return new Promise((resolve) => {
    const dom = view.contentDOM;
    let done = false;
    const finish = () => {
      if (done) return;
      done = true;
      clearTimeout(timer);
      dom.removeEventListener('compositionend', finish);
      resolve();
    };
    const timer = setTimeout(finish, IME_WAIT_MS);
    dom.addEventListener('compositionend', finish, { once: true });
    dom.blur();
  });
}

function finalizeSpecWithPanelCaret(
  state: EditorState,
  baseSpec: TransactionSpec,
  candSrc: string,
  panelFrom: number,
): TransactionSpec {
  const headEnd = candSrc.indexOf('\n', panelFrom);
  if (headEnd === -1 && baseSpec.changes) {
    const base = state.changes(baseSpec.changes);
    const changes = base.compose(ChangeSet.of({ from: base.newLength, insert: '\n' }, base.newLength));
    return { ...baseSpec, changes, selection: { anchor: changes.newLength }, scrollIntoView: true };
  }
  const anchor = headEnd === -1 ? state.doc.length : rawOffsetToCmPos(candSrc, headEnd + 1);
  return { ...baseSpec, selection: { anchor }, scrollIntoView: true };
}

export function buildScriptInsertPageSpec(
  state: EditorState,
  anchorIdx: number | null,
  onSwallowed?: () => void,
): TransactionSpec | null {
  const preParsed = parseStoryboard(state.sliceDoc());
  const baseSpec = buildAddBlockSpec(state, 'page', anchorIdx, false);
  if (!baseSpec) return null;
  const candSrc = state.update(baseSpec).state.sliceDoc();
  const postParsed = parseStoryboard(candSrc);
  const insertAt =
    anchorIdx === null ? preParsed.blocks.length : Math.max(0, Math.min(anchorIdx + 1, preParsed.blocks.length));
  const newBlock = postParsed.blocks[insertAt];
  if (postParsed.blocks.length !== preParsed.blocks.length + 1 || !newBlock || newBlock.panels.length === 0) {
    onSwallowed?.();
    return null;
  }
  return finalizeSpecWithPanelCaret(state, baseSpec, candSrc, newBlock.panels[0].from);
}

export function buildScriptInsertPanelSpec(
  state: EditorState,
  targetIdx: number,
  onSwallowed?: () => void,
): TransactionSpec | null {
  const preParsed = parseStoryboard(state.sliceDoc());
  const preBlock = preParsed.blocks[targetIdx];
  if (!preBlock || preBlock.kind === 'blank') return null;
  if (blockMutationBlocked(preParsed, [targetIdx])) return null;
  const baseSpec = buildAddPanelSpec(state, targetIdx);
  if (!baseSpec) {
    onSwallowed?.();
    return null;
  }
  const candSrc = state.update(baseSpec).state.sliceDoc();
  const postParsed = parseStoryboard(candSrc);
  const postBlock = postParsed.blocks[targetIdx];
  if (!postBlock || postBlock.panels.length !== preBlock.panels.length + 1) {
    onSwallowed?.();
    return null;
  }
  const addedPanel = postBlock.panels[postBlock.panels.length - 1];
  return finalizeSpecWithPanelCaret(state, baseSpec, candSrc, addedPanel.from);
}

export async function insertPageFromScript(docId: string): Promise<boolean> {
  const session = project.session;
  const openSeq = editorSession.openSeq;
  const view = editorView();
  if (!view || editorSession.activeId !== docId) return false;
  await waitForCompositionEnd(view);
  if (
    project.session !== session ||
    editorSession.openSeq !== openSeq ||
    editorSession.activeId !== docId ||
    view.state.readOnly
  ) {
    return false;
  }
  const liveRaw = view.state.sliceDoc();
  const liveParsed = parseStoryboard(liveRaw);
  const rawPos = view.state.sliceDoc(0, view.state.selection.main.head).length;
  const anchorIdx = blockIndexAtCaret(liveParsed, rawPos);
  const blocked = blockMutationBlocked(liveParsed, anchorIdx === null ? [] : [anchorIdx]);
  if (blocked) {
    toastBlockedReason(blocked);
    return false;
  }
  const insertAt =
    anchorIdx === null ? liveParsed.blocks.length : Math.max(0, Math.min(anchorIdx + 1, liveParsed.blocks.length));
  let swallowed = false;
  const ok = await editorSession.edit(
    docId,
    (state) => buildScriptInsertPageSpec(state, anchorIdx, () => (swallowed = true)),
    () => project.session === session && editorSession.openSeq === openSeq,
  );
  if (swallowed) {
    ui.toast(t('storyboard.errBodyUnclosed'), 'warn');
    return false;
  }
  if (!ok) return false;
  storyboardStore.remapHeldDrafts(docId, (i) => (i >= insertAt ? i + 1 : i));
  storyboardStore.selectedBlock = insertAt;
  view.focus();
  return true;
}

export async function insertPanelFromScript(docId: string): Promise<boolean> {
  const session = project.session;
  const openSeq = editorSession.openSeq;
  const view = editorView();
  if (!view || editorSession.activeId !== docId) return false;
  await waitForCompositionEnd(view);
  if (
    project.session !== session ||
    editorSession.openSeq !== openSeq ||
    editorSession.activeId !== docId ||
    view.state.readOnly
  ) {
    return false;
  }
  const liveRaw = view.state.sliceDoc();
  const liveParsed = parseStoryboard(liveRaw);
  const rawPos = view.state.sliceDoc(0, view.state.selection.main.head).length;
  const targetIdx = blockIndexAtCaret(liveParsed, rawPos);
  if (targetIdx === null || liveParsed.blocks[targetIdx]?.kind === 'blank') return false;
  const blocked = blockMutationBlocked(liveParsed, [targetIdx]);
  if (blocked) {
    toastBlockedReason(blocked);
    return false;
  }
  let swallowed = false;
  const ok = await editorSession.edit(
    docId,
    (state) => buildScriptInsertPanelSpec(state, targetIdx, () => (swallowed = true)),
    () => project.session === session && editorSession.openSeq === openSeq,
  );
  if (swallowed) {
    ui.toast(t('storyboard.errBodyUnclosed'), 'warn');
    return false;
  }
  if (!ok) return false;
  view.focus();
  return true;
}
