import { binder } from './binder.svelte';
import { defaultScope, liveDoc, liveFolder, sameScope, scopeHas, scopeKey, type Scope } from './board';
import { collections } from './collections.svelte';
import { editorSession } from './editorSession.svelte';
import { project } from './project.svelte';
import { settings } from './settings.svelte';
import { ui, type BoardView } from './ui.svelte';

export const isBoardView = (v: string): v is BoardView => v === 'corkboard' || v === 'outliner';

class BoardStore {
  scope = $state.raw<Scope | null>(null);
  focusId = $state<string | null>(null);
  revealSeq = $state(0);
  revealDone = 0;
  showSeq = $state(0);

  get current(): Scope | null {
    const tree = binder.tree;
    if (!tree) return null;
    if (this.#valid(this.scope)) return this.scope;
    return { kind: 'folder', id: tree.manuscript.id };
  }

  viewOf(scope: Scope, fallback: BoardView = 'corkboard'): BoardView {
    const id = project.info?.id;
    return (id && settings.boardView(id, scopeKey(scope))) || fallback;
  }

  show(view: BoardView): void {
    const tree = binder.tree;
    if (!tree || !project.info) return;
    const scope = this.#pick();
    this.#setScope(scope);
    settings.setBoardView(project.info.id, scopeKey(scope), view);
    ui.view = view;
    this.showSeq++;
  }

  open(scope: Scope): void {
    if (!binder.tree || !this.#valid(scope)) return;
    this.#setScope(scope);
    const fallback: BoardView = ui.view === 'outliner' ? 'outliner' : 'corkboard';
    ui.view = this.viewOf(scope, fallback);
  }

  openDefault(): void {
    if (!binder.tree || !project.info) return;
    const scope = this.#valid(this.scope) ? this.scope : this.#pick();
    this.open(scope);
    this.showSeq++;
  }

  reveal(id: string): void {
    const tree = binder.tree;
    const scope = this.current;
    if (!tree || !scope || !liveDoc(tree, id)) return;
    if (!scopeHas(tree, scope, id, collections.ids)) this.open(defaultScope(tree, null, id));
    this.focusId = id;
    this.revealSeq++;
  }

  reset(): void {
    this.scope = null;
    this.focusId = null;
    this.revealSeq = 0;
    this.revealDone = 0;
  }

  #pick(): Scope {
    const tree = binder.tree!;
    const selected = binder.selectedId;
    const openId = editorSession.openingId ?? editorSession.activeId;
    const onBoard = ui.view === 'corkboard' || ui.view === 'outliner';
    if (!onBoard && selected && liveFolder(tree, selected) && !sameScope(this.scope, { kind: 'folder', id: selected })) {
      return { kind: 'folder', id: selected };
    }
    if (this.scope && this.#valid(this.scope) && (onBoard || !openId || scopeHas(tree, this.scope, openId, collections.ids))) return this.scope;
    return defaultScope(tree, selected, openId);
  }

  #setScope(scope: Scope): void {
    if (!sameScope(scope, this.scope)) this.scope = scope;
    void collections.show(scope.kind === 'collection' ? scope.id : null);
  }

  #valid(scope: Scope | null): scope is Scope {
    const tree = binder.tree;
    if (!scope || !tree) return false;
    return scope.kind === 'folder' ? !!liveFolder(tree, scope.id) : !!collections.find(scope.id);
  }
}

export const board = new BoardStore();
