<script lang="ts">
  import { fileMatchesTitle } from '../../naming';
  import { tick, untrack } from 'svelte';
  import { sortable } from '../../actions/sortable';
  import { focusSelect } from '../../actions/focusSelect';
  import { longPress } from '../../actions/longPress';
  import { isImeKey } from '../../editor/ime';
  import { t, type MessageKey } from '../../i18n';
  import type { ContentsSection } from '../../stores/spine';
  import { revealSection } from './reveal';
  import type { IconName } from '../ui/icons';
  import { binder } from '../../stores/binder.svelte';
  import { isComicProject } from '../../stores/binderComic';
  import { codex } from '../../stores/codex.svelte';
  import { research } from '../../stores/research.svelte';
  import { trashedKind } from '../../codex/kinds';
  import { board, isBoardView } from '../../stores/board.svelte';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { project } from '../../stores/project.svelte';
  import { formatNumber, stats } from '../../stores/stats.svelte';
  import { findTag, tagName } from '../../stores/tags';
  import type { Row } from '../../stores/tree';
  import type { BinderNode } from '../../ipc';
  import { ui } from '../../stores/ui.svelte';
  import { publishHooks } from '../../publish/hooks';
  import { mobile } from '../../mobile/hooks.svelte';
  import { settings } from '../../stores/settings.svelte';
  import { isMobileOs } from '../../platform';
  import { isAppShortcut } from '../../stores/shortcuts';
  import CodexSection from '../codex/CodexSection.svelte';
  import CollectionsSection from '../collections/CollectionsSection.svelte';
  import ResearchSection from '../research/ResearchSection.svelte';
  import { collectionGroup } from '../collections/collectionMenu';
  import Icon from '../ui/Icon.svelte';
  import IconTile from '../ui/IconTile.svelte';
  import { chunkRows, type ChunkState } from './chunks';
  import { attachRenameCommit, canMultiSelect, commitBinderRename, handleBinderMultiClick, handleBinderMultiKey } from './binderSelection';
  import RowMenu, { type MenuCloseReason, type MenuItem } from './RowMenu.svelte';

  const loadBatchBar = () => import('./BatchBar.svelte');
  import { tagGroup } from './tagMenu';
  import { confirmTrashDelete } from './trashConfirm';
  import { confirmTrashFolder, trashBinderWithUndo } from '../../app/trashUndo';

  let { onopen }: { onopen?: (id: string) => void } = $props();
  const comicBook = $derived(isComicProject(project.info));

  let treeEl: HTMLDivElement;
  const uid = $props.id();
  let menuFor = $state<string | null>(null);
  let lpTimer: ReturnType<typeof setTimeout> | undefined;
  let lpFired = false;
  let lpStartX = 0;
  let lpStartY = 0;

  $effect(() => () => clearTimeout(lpTimer));

  function onRowPointerDown(e: PointerEvent, id: string): void {
    if (!isMobileOs() || e.pointerType !== 'touch') return;
    if ((e.target as Element).closest('[data-no-drag], [data-sortable-handle], input')) return;
    lpFired = false;
    lpStartX = e.clientX;
    lpStartY = e.clientY;
    clearTimeout(lpTimer);
    lpTimer = setTimeout(() => {
      lpFired = true;
      menuFor = id;
    }, 480);
  }

  function onRowPointerMove(e: PointerEvent): void {
    if (!lpTimer) return;
    if (Math.hypot(e.clientX - lpStartX, e.clientY - lpStartY) > 10) {
      clearTimeout(lpTimer);
      lpTimer = undefined;
    }
  }

  function clearLongPress(): void {
    clearTimeout(lpTimer);
    lpTimer = undefined;
  }
  let trashMenuFor = $state<string | null>(null);
  let trashList = $state<HTMLUListElement>();

  function trashItems(node: BinderNode): MenuItem[] {
    return [
      { id: 'restore', label: t('binder.restore'), run: () => void binder.restore(node.id) },
      { id: 'delete', label: t('trash.delete'), danger: true, run: () => void confirmTrashDelete(node.id) },
    ];
  }

  function closeTrashMenu(id: string, reason?: MenuCloseReason) {
    trashMenuFor = null;
    if (reason !== 'scroll') {
      trashList?.querySelector<HTMLElement>(`[data-node-id="${CSS.escape(id)}"] [data-testid="binder-trash-menu"]`)?.focus();
    }
  }

  const rows = $derived(binder.rows);
  const ROW_H = 26;
  const CHUNK = 64;
  let chunkState: ChunkState | null = null;
  const chunks = $derived.by(() => {
    const r = chunkRows(
      rows.map((row) => row.node.id),
      chunkState,
      CHUNK,
    );
    chunkState = r.state;
    return r.chunks.map((c) => ({ key: c.key, rows: rows.slice(c.start, c.end) }));
  });
  const trash = $derived(binder.tree?.trash ?? []);
  const leftByFolder = $derived.by(() => {
    const out = new Set<string>();
    const walk = (node: BinderNode, under: boolean) => {
      if (under) out.add(node.id);
      const below = under || (node.kind === 'folder' && node.compile === false);
      node.children.forEach((c) => walk(c, below));
    };
    if (binder.tree) binder.tree.manuscript.children.forEach((c) => walk(c, false));
    return out;
  });
  const leftOut = (id: string, node: BinderNode): 'own' | 'folder' | null => (node.compile === false ? 'own' : leftByFolder.has(id) ? 'folder' : null);
  const binderMulti = $derived(canMultiSelect() && binder.isMulti && binder.multiSurface === 'binder');
  const binderSelectedIds = $derived(binderMulti ? rows.map((r) => r.node.id).filter((id) => binder.multiIds.has(id)) : []);
  const focusId = $derived.by(() => {
    const first = rows[0]?.node.id ?? null;
    if (binderMulti && binder.selectionFocusId && rows.some((r) => r.node.id === binder.selectionFocusId)) {
      return binder.selectionFocusId;
    }
    return rows.some((r) => r.node.id === binder.selectedId) ? binder.selectedId : first;
  });

  $effect(() => {
    const visible = new Set(rows.map((r) => r.node.id));
    untrack(() => {
      if (binder.isMulti && binder.multiSurface === 'binder') binder.reconcileMulti('binder', visible);
    });
  });

  const statusOf = (id: string | null) => findTag(project.info?.statuses ?? [], id);
  const labelOf = (id: string | null) => findTag(project.info?.labels ?? [], id);
  const tint = (row: Row) => (row.node.kind === 'folder' ? 'folder' : (statusOf(row.node.status)?.color ?? 'doc'));
  function rowInfo(row: Row): string {
    const status = statusOf(row.node.status);
    const label = labelOf(row.node.label);
    const s = status && tagName(status, 'status');
    const l = label && tagName(label, 'label');
    const info = s && l ? t('binder.rowInfo', { status: s, label: l }) : (s ?? l);
    return info ? `${info}\n${row.node.path}` : row.node.path;
  }

  async function focusRow(id: string | null) {
    if (!id) return;
    await tick();
    treeEl?.querySelector<HTMLElement>(`[role="treeitem"][data-node-id="${CSS.escape(id)}"]`)?.focus();
  }

  async function chooseOnBoard(id: string, node: NonNullable<ReturnType<typeof binder.find>>['node'], open: boolean) {
    binder.selectedId = id;
    if (node.kind === 'folder') {
      ui.closeNarrowContents();
      return board.open({ kind: 'folder', id });
    }
    if (!open) return board.reveal(id);
    await binder.select(id, { holdInput: true });
    if (editorSession.activeId !== id && binder.selectedId !== id) return;
    board.focusId = id;
    ui.view = 'write';
    await tick();
    onopen?.(id);
  }

  const canSwitchToWrite = () => mobile.isCompact || ui.view !== 'history';

  async function choose(id: string, open = false) {
    const node = binder.find(id)?.node;
    if (isBoardView(ui.view) && node) return chooseOnBoard(id, node, open);
    await binder.select(id, { holdInput: !!onopen && canSwitchToWrite() && binder.renamingId !== id });
    if (editorSession.activeId !== id && binder.selectedId !== id) return;
    if (node?.kind === 'doc' && ui.view !== 'write' && canSwitchToWrite()) {
      ui.view = 'write';
      await tick();
    }
    if (node?.kind === 'doc' && binder.renamingId !== id) onopen?.(id);
  }

  async function selectRow(id: string) {
    if (!isBoardView(ui.view)) return binder.select(id);
    binder.selectedId = id;
    if (binder.find(id)?.node.kind === 'doc') board.reveal(id);
  }

  const iconOf = (row: Row) => (row.node.kind === 'folder' ? 'folder' : row.node.doc_type === 'vn' || row.node.doc_type === 'comic' ? 'script' : 'doc');

  function menuItems(row: Row): MenuItem[] {
    const id = row.node.id;
    const items: MenuItem[] = [];
    if (row.node.kind === 'doc') items.push(tagGroup(id, 'status', row.node.status));
    items.push(tagGroup(id, 'label', row.node.label));
    if (row.node.kind === 'doc') items.push(collectionGroup(id));
    const included = row.node.compile !== false;
    const byFolder = leftByFolder.has(id);
    items.push({
      id: 'compile',
      label: t('binder.compileInclude'),
      checked: included && !byFolder,
      disabled: byFolder,
      note: byFolder ? t('binder.compileByFolder') : undefined,
      run: () => void binder.setCompile(id, !included),
    });
    items.push({ id: 'rename', label: t('binder.rename'), run: () => binder.startRename(id) });
    if (row.node.kind === 'folder') {
      items.push(
        { id: 'new-scene', label: comicBook ? t('binder.newComicChapter') : t('binder.newScene'), run: () => void binder.create('doc', { parent: id, onopen }) },
        { id: comicBook ? 'new-prose-scene' : 'new-comic-chapter', testid: comicBook ? 'menu-new-prose-scene' : 'menu-new-comic-chapter', label: comicBook ? t('binder.newProseScene') : t('binder.newComicChapter'), run: () => void binder.create('doc', { docType: comicBook ? 'prose' : 'comic', parent: id, onopen }) },
        { id: 'new-from-template', testid: 'menu-new-from-template', label: t('template.newScene'), run: () => (ui.templatePicker = { for: 'scene', parent: id }) },
      );
    } else {
      items.push({ id: 'save-template', label: t('binder.saveTemplate'), run: () => void binder.saveTemplate(id) });
    }
    if ((row.node.kind === 'folder' || !settings.fileNamesFollowTitles) && !fileMatchesTitle(row.node)) items.push({ id: 'rename-file', label: t('binder.renameFile'), run: () => void binder.renameFile(id) });
    items.push(...publishHooks.binderMenuItems(row.node));
    items.push({
      id: 'trash',
      label: t('binder.moveToTrash'),
      run: () => {
        if (row.node.kind === 'folder' && row.node.children.length > 0) {
          const i = rows.findIndex((r) => r.node.id === id);
          const after = i >= 0 ? rows.slice(i + 1).find((r) => r.depth <= row.depth) : undefined;
          const land = after?.node.id ?? (i > 0 ? rows[i - 1]?.node.id : null) ?? null;
          treeEl?.querySelector<HTMLElement>(`[role="treeitem"][data-node-id="${CSS.escape(id)}"]`)?.focus();
          confirmTrashFolder(
            row.node,
            () => landAfterTrash(land),
            () => void focusRow(id),
          );
        } else {
          void trashBinderWithUndo(id);
        }
      },
      danger: true,
      separator: true,
    });
    return items;
  }

  function horizontalRowNav(key: 'ArrowRight' | 'ArrowLeft', row: Row, i: number): string | null {
    const id = row.node.id;
    const folder = row.node.kind === 'folder';
    if (key === 'ArrowRight') {
      if (folder && !row.expanded) {
        binder.toggle(id, true);
        return null;
      }
      return folder && rows[i + 1]?.depth > row.depth ? rows[i + 1].node.id : null;
    }
    if (folder && row.expanded) {
      binder.toggle(id, false);
      return null;
    }
    return row.depth > 0 ? row.parentId : null;
  }

  function navIdForRowKey(key: string, row: Row, i: number): string | null | undefined {
    if (key === 'ArrowDown') return rows[i + 1]?.node.id ?? null;
    if (key === 'ArrowUp') return rows[i - 1]?.node.id ?? null;
    if (key === 'Home') return rows[0]?.node.id ?? null;
    if (key === 'End') return rows.at(-1)?.node.id ?? null;
    if (key === 'ArrowRight' || key === 'ArrowLeft') return horizontalRowNav(key, row, i);
    return undefined;
  }

  function landAfterTrash(land: string | null) {
    if (land) {
      void selectRow(land);
      void focusRow(land);
      return;
    }
    treeEl?.parentElement?.querySelector<HTMLElement>('[data-testid="new-scene"]')?.focus();
  }

  async function trashRowFromKeyboard(row: Row, i: number): Promise<string | null> {
    const after = rows.slice(i + 1).find((r) => r.depth <= row.depth);
    const land = after?.node.id ?? rows[i - 1]?.node.id ?? null;
    if (row.node.kind === 'folder' && row.node.children.length > 0) {
      confirmTrashFolder(
        row.node,
        () => landAfterTrash(land),
        () => void focusRow(row.node.id),
      );
      return null;
    }
    return (await trashBinderWithUndo(row.node.id)) && land ? land : null;
  }

  async function moveRowBy(id: string, delta: -1 | 1) {
    await binder.moveBy(id, delta);
    await focusRow(id);
  }

  function handleRowModifierKey(e: KeyboardEvent, id: string): boolean {
    if (e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10')) {
      e.preventDefault();
      menuFor = id;
      return true;
    }
    if (e.altKey && (e.key === 'ArrowUp' || e.key === 'ArrowDown')) {
      e.preventDefault();
      void moveRowBy(id, e.key === 'ArrowUp' ? -1 : 1);
      return true;
    }
    return e.altKey || e.ctrlKey || e.metaKey;
  }

  async function onRowKey(e: KeyboardEvent, row: Row) {
    if (isImeKey(e) || e.target !== e.currentTarget) return;
    const id = row.node.id;
    if (handleBinderMultiKey(e, id, rows, focusRow)) return;
    if (handleRowModifierKey(e, id)) return;

    const i = rows.findIndex((r) => r.node.id === id);
    let next = navIdForRowKey(e.key, row, i);
    if (next === undefined) {
      if (e.key === 'Enter') {
        if (row.node.kind === 'folder' && !isBoardView(ui.view)) binder.toggle(id);
        else await choose(id, true);
        next = null;
      } else if (e.key === 'F2') {
        binder.startRename(id);
        next = null;
      } else if (e.key === 'Delete') {
        next = await trashRowFromKeyboard(row, i);
      } else {
        return;
      }
    }
    e.preventDefault();
    if (next) {
      if (binderMulti) binder.selectionFocusId = next;
      else await selectRow(next);
      await focusRow(next);
    }
  }

  function onRenameKey(e: KeyboardEvent, id: string) {
    if (isImeKey(e)) return;
    const input = e.currentTarget as HTMLInputElement;
    if (e.key === 'Enter') {
      e.preventDefault();
      void commitBinderRename(id, input.value).then(() => focusRow(id));
    } else if (e.key === 'Escape') {
      e.preventDefault();
      binder.renamingId = null;
      void focusRow(id);
    }
    if (!isAppShortcut(e)) e.stopPropagation();
  }
  const JUMP_SECTIONS: readonly { id: ContentsSection; label: MessageKey; icon: IconName }[] = [
    { id: 'manuscript', label: 'binder.manuscript', icon: 'book' },
    { id: 'codex', label: 'codex.title', icon: 'codex' },
    { id: 'research', label: 'research.title', icon: 'paperclip' },
    { id: 'collections', label: 'collections.title', icon: 'collection' },
    { id: 'trash', label: 'binder.trash', icon: 'trash' },
  ];

  $effect(() => {
    void [editorSession.activeId, binder.selectedId, ui.view, board.current?.kind, board.current?.id];
    const active = editorSession.activeId;
    const shows: ContentsSection =
      isBoardView(ui.view) && board.current?.kind === 'collection'
        ? 'collections'
        : ui.view === 'codex' || ui.view === 'names' || (ui.view === 'write' && codex.isEntry(active))
          ? 'codex'
          : ui.view === 'research' || (ui.view === 'write' && research.isNote(active))
            ? 'research'
            : ui.view === 'write' && !!active && !!binder.find(active)?.inTrash
              ? 'trash'
              : 'manuscript';
    untrack(() => {
      if (ui.contentsPin && ui.contentsPin.section !== shows) ui.unpinSection();
    });
  });
  let jumpEl = $state<HTMLDivElement>();
  let jumpFadeL = $state(false);
  let jumpFadeR = $state(false);

  function syncJumpFade(): void {
    const el = jumpEl;
    if (!el) {
      jumpFadeL = false;
      jumpFadeR = false;
      return;
    }
    jumpFadeL = el.scrollLeft > 2;
    jumpFadeR = el.scrollLeft + el.clientWidth < el.scrollWidth - 2;
  }

  $effect(() => {
    const el = jumpEl;
    if (!el) return;
    syncJumpFade();
    const ro = typeof ResizeObserver !== 'undefined' ? new ResizeObserver(syncJumpFade) : null;
    ro?.observe(el);
    return () => ro?.disconnect();
  });

</script>

<div class="head">
  <h2>{t('binder.contents')}</h2>
  <kbd>{t('binder.shortcut')}</kbd>
</div>

<div
  class="sec-jump"
  class:fade-l={jumpFadeL}
  class:fade-r={jumpFadeR}
  bind:this={jumpEl}
  onscroll={syncJumpFade}
  role="group"
  aria-label={t('binder.jumpSections')}
  data-testid="contents-jump"
>
  {#each JUMP_SECTIONS as sec (sec.id)}
    <button
      type="button"
      class="jump-btn"
      title={t('spine.goTo', { section: t(sec.label) })}
      aria-label={t('spine.goTo', { section: t(sec.label) })}
      aria-current={ui.contentsSection === sec.id ? 'true' : undefined}
      data-testid="contents-jump-{sec.id}"
      onclick={() => void revealSection(sec.id)}
    >
      <Icon name={sec.icon} size={13} />
      <span class="jump-lbl" aria-hidden="true">{t(sec.label)}</span>
    </button>
  {/each}
</div>

<div class="manuscript-sec">
<div class="sec">
  <button
    type="button"
    class="sec-head"
    data-section-head="manuscript"
    onclick={() => {
      binder.clearMulti();
      binder.selectedId = null;
    }}
  >{t('binder.manuscript')}</button>
  {#if binder.tree}
    <span class="total" data-testid="binder-total">{formatNumber(stats.pick(binder.tree.manuscript.counts))}</span>
  {/if}
  <span class="tools">
    <button title={comicBook ? t('binder.newComicChapter') : t('binder.newScene')} aria-label={comicBook ? t('binder.newComicChapter') : t('binder.newScene')} data-testid="new-scene" onclick={() => void binder.create('doc', { onopen })}>
      <Icon name={comicBook ? 'script' : 'doc'} size={13} /><Icon name="plus" size={9} class="plus" />
    </button>
    <button title={comicBook ? t('binder.newProseScene') : t('binder.newComicChapter')} aria-label={comicBook ? t('binder.newProseScene') : t('binder.newComicChapter')} data-testid={comicBook ? 'binder-new-prose-scene' : 'binder-new-comic-chapter'} onclick={() => void binder.create('doc', { docType: comicBook ? 'prose' : 'comic', onopen })}>
      <Icon name={comicBook ? 'doc' : 'script'} size={13} /><Icon name="plus" size={9} class="plus" />
    </button>
    <button title={t('binder.newFolder')} aria-label={t('binder.newFolder')} data-testid="new-folder" onclick={() => binder.create('folder')}>
      <Icon name="folder" size={13} /><Icon name="plus" size={9} class="plus" />
    </button>
    <button
      title={t('template.newScene')}
      aria-label={t('template.newScene')}
      data-testid="new-from-template"
      onclick={() => {
        const parent = binder.insertionParent();
        if (parent) ui.templatePicker = { for: 'scene', parent };
      }}
    >
      <Icon name="copy" size={13} /><Icon name="plus" size={9} class="plus" />
    </button>
  </span>
</div>

<span class="visually-hidden" id="{uid}-excluded">{t('binder.compileExcluded')}</span>
<span class="visually-hidden" id="{uid}-excluded-folder">{t('binder.compileExcludedByFolder')}</span>
<div
  class="tree"
  role={chunks.length ? 'tree' : 'group'}
  aria-multiselectable={chunks.length && canMultiSelect() ? 'true' : undefined}
  aria-label={t('binder.manuscript')}
  data-testid="binder-tree"
  bind:this={treeEl}
  onclick={(e) => {
    if (!(e.target as Element).closest('.row')) {
      binder.clearMulti();
      binder.selectedId = null;
    }
  }}
  onkeydown={(e) => {
    if (e.key !== 'Escape' || e.defaultPrevented) return;
    if (binder.renamingId || menuFor || trashMenuFor) return;
    if (binderMulti) {
      binder.clearMulti();
      e.preventDefault();
      return;
    }
    if (ui.narrowContentsOpen || mobile.contentsOpen || !binder.selectedId) return;
    binder.selectedId = null;
    e.preventDefault();
  }}
  use:sortable={{
    onDrop: (id, target, pos) => void binder.drop(id, target, pos).then(() => focusRow(id)),
    canDrop: (id, target, pos) => binder.canDrop(id, target, pos),
    disabled: binder.renamingId !== null || binderMulti,
  }}
>
  {#each chunks as chunk (chunk.key)}
    <div
      class="chunk"
      role="none"
      class:menu-open={menuFor !== null && chunk.rows.some((r) => r.node.id === menuFor)}
      style:contain-intrinsic-size="auto {chunk.rows.length * ROW_H}px"
    >
      {#each chunk.rows as row (row.node.id)}
        {@const id = row.node.id}
        {@const folder = row.node.kind === 'folder'}
        {@const out = leftOut(id, row.node)}
        {@const info = rowInfo(row)}
        {@const count = formatNumber(stats.pick(row.node.counts))}
        <div
          class="wrap"
          role="none"
          data-sortable-id={id}
          data-drag-disabled={binderMulti ? 'true' : undefined}
          data-sortable-folder={folder || undefined}
          data-sortable-expanded={(folder && row.expanded && row.node.children.length > 0) || undefined}
          data-sortable-depth={row.depth}
        >
          <!-- svelte-ignore a11y_click_events_have_key_events (keys are handled by onRowKey) -->
          <div
            class="row"
            class:is-selected={binder.selectedId === id}
            class:is-multi-selected={binderMulti && binder.multiIds.has(id)}
            class:is-open={editorSession.activeId === id}
            class:menu-open={menuFor === id}
            class:strong={folder && row.depth === 0}
            class:excluded={!!out}
            data-menu-open={menuFor === id ? 'true' : undefined}
            role="treeitem"
            aria-level={row.depth + 1}
            aria-selected={binderMulti ? binder.multiIds.has(id) : binder.selectedId === id}
            aria-expanded={folder ? row.expanded : undefined}
            tabindex={focusId === id ? 0 : -1}
            style="--d:{row.depth}"
            data-testid="binder-node"
            data-node-id={id}
            data-kind={row.node.kind}
            data-status={row.node.status ?? undefined}
            data-label={row.node.label ?? undefined}
            data-path={row.node.path}
            data-compile={out === 'own' ? 'false' : (out ?? undefined)}
            aria-describedby={out === 'own' ? `${uid}-excluded` : out ? `${uid}-excluded-folder` : undefined}
            title={info}
            onpointerdown={(e) => onRowPointerDown(e, id)}
            onpointerup={clearLongPress}
            onpointercancel={clearLongPress}
            onpointermove={onRowPointerMove}
            onclick={(e) => {
              if (lpFired) {
                lpFired = false;
                return;
              }
              const el = e.target as Element;
              if (el.closest('[data-no-drag], [data-sortable-handle]')) return;
              if (el.closest('.chev')) return void binder.toggle(id);
              if (handleBinderMultiClick(e, id, rows)) return;
              binder.clearMulti();
              if (isMobileOs() && row.node.kind === 'folder') binder.toggle(id);
              else void choose(id, mobile.isCompact);
            }}
            ondblclick={(e) => {
              if (!(e.target as Element).closest('.chev, [data-no-drag]')) binder.startRename(id);
            }}
            onkeydown={(e) => onRowKey(e, row)}
            oncontextmenu={(e) => {
              if ((e.target as Element).closest('input, [role="menu"]')) return;
              e.preventDefault();
              menuFor = id;
            }}
            use:longPress={{ enabled: binder.renamingId !== id, onPress: () => (menuFor = id) }}
          >
            {#if isMobileOs()}
              <span
                class="drag-handle"
                data-sortable-handle
                data-testid="binder-drag-handle"
                role="img"
                aria-label={t('mobile.dragHandle', { title: row.node.title })}
              >
                <Icon name="grip" size={14} />
              </span>
            {/if}
            {#if folder}
              <span class="chev" class:open={row.expanded} aria-hidden="true"><Icon name="chev" size={10} /></span>
            {:else}
              <span class="chev-sp"></span>
            {/if}
            {#if binderMulti && binder.multiIds.has(id)}
              <span class="mcheck" aria-hidden="true">✓</span>
            {/if}
            <IconTile icon={iconOf(row)} tint={tint(row)} />
            {#if binder.renamingId === id}
              <input
                class="rename"
                data-no-drag
                data-testid="binder-rename-input"
                aria-label={t('binder.renameLabel')}
                value={row.node.title}
                use:focusSelect
                use:attachRenameCommit={id}
                onkeydown={(e) => onRenameKey(e, id)}
                onblur={(e) => {
                  if (binder.renamingId === id) void commitBinderRename(id, e.currentTarget.value);
                }}
                onclick={(e) => e.stopPropagation()}
              />
            {:else}
              <span class="lbl" data-testid="binder-node-title">{row.node.title}</span>
            {/if}
            {#if row.node.doc_type === 'comic'}
              <span class="comic-tag" data-testid="binder-comic-badge">{t('storyboard.comicBadge')}</span>
            {/if}
            {#if publishHooks.isLinked}
              {@const pubCue = publishHooks.nodeCue(id)}
              {#if pubCue}
                <span class="pub-cue pub-cue-{pubCue}" data-testid="binder-publish-cue" data-cue={pubCue} aria-hidden="true">
                  {#if pubCue === 'studio'}
                    <svg width="9" height="9" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M4 3h5v5"/><path d="M9 3L3 9"/></svg>
                  {/if}
                </span>
              {/if}
            {/if}
            {#if row.node.label}
              {@const label = labelOf(row.node.label)!}
              <span class="lmark c-{label.color}" data-testid="binder-label-mark" data-label={label.id} title={tagName(label, 'label')}></span>
            {/if}
            {#if editorSession.docs[id]?.save === 'unsaved'}
              <span class="unsaved" data-testid="binder-unsaved" title={t('binder.unsaved')} aria-label={t('binder.unsaved')} role="img"></span>
            {/if}
            <span class="wcount" data-testid="binder-count">{count}</span>
            <button
              class="more"
              class:shown={menuFor === id}
              data-no-drag
              data-no-longpress
              data-testid="binder-node-menu"
              tabindex="-1"
              aria-label={t('binder.actions', { title: row.node.title })}
              aria-haspopup="menu"
              aria-expanded={menuFor === id}
              onclick={() => (menuFor = menuFor === id ? null : id)}
            >
              <Icon name="more" size={14} class="dots" />
            </button>
            {#if menuFor === id}
              <RowMenu
                label={t('binder.actions', { title: row.node.title })}
                items={menuItems(row)}
                onclose={(reason) => {
                  menuFor = null;
                  // the menu closes before its item runs; "Rename" then keeps the keys in the rename box
                  if (reason !== 'scroll') {
                    void tick().then(() => {
                      if (binder.renamingId !== id && !ui.confirm) void focusRow(id);
                    });
                  }
                }}
              />
            {/if}
          </div>
        </div>
      {/each}
    </div>
  {:else}
    <p class="empty">{t('binder.empty')}</p>
  {/each}
</div>
{#if binderMulti && binderSelectedIds.length >= 2}
  {#await loadBatchBar() then mod}
    <mod.default
      variant="binder"
      ids={binderSelectedIds}
      onClear={() => {
        const target = focusId;
        binder.clearMulti();
        void focusRow(target);
      }}
    />
  {/await}
{/if}
</div>

<CodexSection />
<ResearchSection />

<CollectionsSection />

<div class="sec trash-head" id="contents-trash">
  <span data-section-head="trash" tabindex="-1">{t('binder.trash')}</span>
  <span class="trash-tools">
    {#if trash.length}
      <button class="empty-trash" data-testid="trash-empty" onclick={() => void confirmTrashDelete(null)}>{t('trash.empty')}</button>
    {/if}
    <span>{trash.length || ''}</span>
  </span>
</div>
<ul class="trash" data-testid="binder-trash" tabindex="-1" bind:this={trashList}>
  {#each trash as node (node.id)}
    {@const kind = trashedKind(node.trashed_from)}
    <li
      class="row trashed"
      data-testid="binder-trash-node"
      data-node-id={node.id}
      data-codex-kind={kind ?? undefined}
      oncontextmenu={(e) => {
        if ((e.target as Element).closest('[role="menu"]')) return;
        e.preventDefault();
        trashMenuFor = node.id;
      }}
      use:longPress={{ onPress: () => (trashMenuFor = node.id) }}
    >
      <IconTile icon={kind ? codex.iconFor(kind) : node.kind === 'folder' ? 'folder' : 'doc'} tint="trash" />
      <span class="lbl">{node.title}</span>
      <button
        class="restore"
        data-testid="binder-restore"
        title={t('binder.restore')}
        aria-label="{t('binder.restore')}: {node.title}"
        onclick={() => binder.restore(node.id)}
      >
        <Icon name="restore" size={13} />
      </button>
      <button
        class="trash-more"
        class:shown={trashMenuFor === node.id}
        data-testid="binder-trash-menu"
        aria-label={t('binder.actions', { title: node.title })}
        aria-haspopup="menu"
        aria-expanded={trashMenuFor === node.id}
        onclick={() => (trashMenuFor = trashMenuFor === node.id ? null : node.id)}
        onkeydown={(e) => {
          if (e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10')) {
            e.preventDefault();
            trashMenuFor = node.id;
          }
        }}
      >
        <Icon name="more" size={14} />
      </button>
      {#if trashMenuFor === node.id}
        <RowMenu label={t('binder.actions', { title: node.title })} items={trashItems(node)} onclose={(reason) => closeTrashMenu(node.id, reason)} />
      {/if}
    </li>
  {:else}
    <li class="empty">{t('binder.trashEmpty')}</li>
  {/each}
</ul>

<style>
  .head {
    padding: 4px 8px 8px;
    display: flex;
    align-items: baseline;
    justify-content: space-between;
  }
  .sec-jump {
    position: sticky;
    top: 0;
    z-index: 2;
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 4px 4px 6px;
    margin: 0 2px 4px;
    background: var(--bg-drawer);
    border-bottom: 1px solid var(--line-soft);
  }
  :global(#contents [data-sortable-scroll]) {
    scroll-padding-top: 44px;
  }
  :global(html:is([data-platform='android'], [data-platform='ios']) #contents [data-sortable-scroll]) {
    scroll-padding-top: 68px;
  }
  .jump-lbl {
    display: none;
  }
  :global(html:is([data-platform='android'], [data-platform='ios'])) .sec-jump {
    gap: 6px;
    margin: 0 -12px 6px;
    padding: 6px 12px;
    overflow-x: auto;
    scrollbar-width: none;
  }
  :global(html:is([data-platform='android'], [data-platform='ios'])) .sec-jump::-webkit-scrollbar {
    display: none;
  }
  :global(html:is([data-platform='android'], [data-platform='ios'])) .sec-jump.fade-r {
    mask-image: linear-gradient(90deg, var(--ink) calc(100% - 24px), transparent);
    -webkit-mask-image: linear-gradient(90deg, var(--ink) calc(100% - 24px), transparent);
  }
  :global(html:is([data-platform='android'], [data-platform='ios'])) .sec-jump.fade-l {
    mask-image: linear-gradient(90deg, transparent, var(--ink) 24px);
    -webkit-mask-image: linear-gradient(90deg, transparent, var(--ink) 24px);
  }
  :global(html:is([data-platform='android'], [data-platform='ios'])) .sec-jump.fade-l.fade-r {
    mask-image: linear-gradient(90deg, transparent, var(--ink) 24px, var(--ink) calc(100% - 24px), transparent);
    -webkit-mask-image: linear-gradient(90deg, transparent, var(--ink) 24px, var(--ink) calc(100% - 24px), transparent);
  }
  :global(html:is([data-platform='android'], [data-platform='ios'])) .jump-btn {
    flex: none;
    height: auto;
    min-height: 44px;
    padding: 0 10px;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    border-radius: var(--radius-btn);
    white-space: nowrap;
  }
  :global(html:is([data-platform='android'], [data-platform='ios'])) .jump-lbl {
    display: inline;
    font-size: 12px;
    line-height: 1;
  }
  .jump-btn {
    flex: 1;
    height: 28px;
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
    display: grid;
    place-items: center;
    color: var(--ink-3);
    transition:
      color 0.15s var(--ease),
      background-color 0.15s var(--ease),
      border-color 0.15s var(--ease);
  }
  .jump-btn:hover {
    color: var(--ink-2);
    background: var(--bg-raise);
  }
  .jump-btn[aria-current='true'] {
    color: var(--akari);
    background: var(--bg-raise);
    border-color: color-mix(in oklch, var(--akari) 34%, var(--line));
  }
  :global(#contents .sec[data-flash]) {
    border-radius: var(--radius-btn);
    animation: section-flash 0.5s ease-out;
  }
  @keyframes -global-section-flash {
    from {
      background-color: var(--selection);
    }
    to {
      background-color: transparent;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    :global(#contents .sec[data-flash]) {
      animation: none;
      background-color: var(--selection);
    }
  }
  h2 {
    margin: 0;
    font-family: var(--serif);
    font-weight: 400;
    font-size: 21px;
    letter-spacing: -0.005em;
    color: var(--ink);
  }
  .sec-head {
    font: inherit;
    letter-spacing: inherit;
    text-transform: inherit;
    color: inherit;
    background: none;
    border: 0;
    padding: 0;
    cursor: pointer;
    text-align: left;
  }
  .sec-head:hover {
    color: var(--ink-2);
  }
  .sec-head:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
    border-radius: 2px;
  }
  .sec {
    font-size: 12px;
    letter-spacing: 0.09em;
    text-transform: uppercase;
    color: var(--ink-3);
    padding: 11px 8px 4px;
    display: flex;
    justify-content: space-between;
    align-items: center;
  }
  .tools {
    display: flex;
    gap: 2px;
  }
  .tools button {
    position: relative;
    width: 26px;
    height: 22px;
    display: grid;
    place-items: center;
    border-radius: var(--radius-sm);
    color: var(--ink-3);
  }
  .tools button:hover {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .tools :global(.plus) {
    position: absolute;
    right: 2px;
    bottom: 2px;
    stroke-width: 2;
  }
  .tree {
    position: relative;
  }
  .wrap {
    position: relative;
  }
  .chunk {
    content-visibility: auto;
    overflow-clip-margin: 16px;
  }
  :global(html[data-platform='linux'][data-engine='webkit']) .chunk,
  .chunk.menu-open {
    content-visibility: visible;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 26px;
    padding: 0 8px 0 calc(8px + var(--d, 0) * 15px);
    border-radius: var(--radius-btn);
    color: var(--ink-2);
    font-size: 14px;
    white-space: nowrap;
    cursor: default;
    position: relative;
    user-select: none;
  }
  .row:hover {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .row:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: -1px;
  }
  .row.strong {
    color: var(--ink);
  }
  .row.is-selected {
    background: var(--bg-hover);
    color: var(--ink);
  }
  .row.is-multi-selected {
    background: color-mix(in oklch, var(--ink) 7%, transparent);
    box-shadow: inset 0 0 0 1px color-mix(in oklch, var(--ink) 22%, transparent);
    color: var(--ink);
  }
  .mcheck {
    font-size: 10px;
    line-height: 1;
    color: var(--ink-2);
    margin-right: 2px;
  }
  .row.menu-open {
    background: var(--bg-raise);
    box-shadow: inset 0 0 0 1px var(--line);
    color: var(--ink);
  }
  .row.is-open::before {
    content: '';
    position: absolute;
    left: -12px;
    top: 7px;
    bottom: 7px;
    width: 2px;
    background: var(--akari);
    border-radius: 2px;
  }
  .lbl {
    overflow: hidden;
    text-overflow: ellipsis;
    flex: 1;
  }
  .row.excluded .lbl {
    color: var(--ink-3);
    font-style: italic;
  }
  .row.excluded :global(.ico) {
    opacity: 0.45;
  }
  .unsaved {
    flex: none;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--shu);
  }
  .chev {
    display: grid;
    place-items: center;
    width: 12px;
    height: 12px;
    color: var(--ink-3);
    margin-right: -4px;
    transition: transform 0.2s;
    cursor: pointer;
  }
  .chev.open {
    transform: rotate(90deg);
  }
  .chev-sp {
    width: 8px;
    flex: none;
  }
  .comic-tag {
    font-size: 0.65rem;
    padding: 1px 5px;
    border-radius: 4px;
    border: 1px solid var(--line);
    color: var(--ink-2);
    flex-shrink: 0;
  }
  .wcount {
    flex: none;
    font-size: 12px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    transition:
      opacity 0.15s,
      margin-right 0.15s;
  }
  .row.is-selected .wcount {
    color: var(--akari);
  }
  .wrap:hover .row:not(.is-selected):not(.is-open) .wcount,
  .row:not(.is-selected):not(.is-open):has(.more.shown) .wcount,
  .row:not(.is-selected):not(.is-open):has(.more:focus-visible) .wcount {
    opacity: 0;
  }
  .wrap:hover .row:is(.is-selected, .is-open) .wcount,
  .row:is(.is-selected, .is-open):has(.more.shown) .wcount,
  .row:is(.is-selected, .is-open):has(.more:focus-visible) .wcount {
    margin-right: 22px;
  }
  .lmark {
    flex: none;
    width: 6px;
    height: 6px;
    border-radius: 2px;
    background: var(--c);
  }
  .pub-cue {
    flex: none;
    display: inline-grid;
    place-items: center;
    color: var(--akari);
  }
  .pub-cue-live {
    width: 6px;
    height: 6px;
    border-radius: var(--radius-pill);
    background: var(--akari);
  }
  .pub-cue-edited {
    width: 6px;
    height: 6px;
    border-radius: var(--radius-pill);
    border: 1px solid var(--akari);
  }
  .pub-cue-studio {
    width: 11px;
    height: 11px;
  }
  .total {
    margin-left: auto;
    margin-right: 8px;
    letter-spacing: 0;
    font-variant-numeric: tabular-nums;
  }
  .rename {
    flex: 1;
    min-width: 0;
    height: 22px;
    padding: 0 6px;
    margin-left: -6px;
    background: var(--bg);
    border: 1px solid color-mix(in oklch, var(--akari) 55%, transparent);
    box-shadow: 0 0 0 calc(var(--focus-ring-width, 1px) - 1px) var(--focus-ring);
    border-radius: 4px;
    outline: none;
    font-size: 14px;
  }
  .more {
    position: absolute;
    right: 4px;
    top: 3px;
    width: 22px;
    height: 20px;
    display: grid;
    place-items: center;
    border-radius: var(--radius-sm);
    color: var(--ink-3);
    opacity: 0;
  }
  .wrap:hover .more,
  .more.shown,
  .more:focus-visible {
    opacity: 1;
  }
  .more:hover {
    background: var(--bg-hover);
    color: var(--ink);
  }
  .empty {
    margin: 4px 8px;
    font-size: 13px;
    color: var(--ink-3);
    list-style: none;
  }
  .trash-head {
    margin-top: 10px;
  }
  .trash {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .row.trashed {
    padding-right: 6px;
    color: var(--ink-3);
  }
  .restore {
    width: 24px;
    height: 20px;
    display: grid;
    place-items: center;
    border-radius: var(--radius-sm);
    color: var(--ink-3);
  }
  .restore:hover {
    background: var(--bg-hover);
    color: var(--ink);
  }
  .trash-more {
    width: 22px;
    height: 20px;
    display: grid;
    place-items: center;
    border-radius: var(--radius-sm);
    color: var(--ink-3);
    opacity: 0;
  }
  .row.trashed:hover .trash-more,
  .trash-more.shown,
  .trash-more:focus-visible {
    opacity: 1;
  }
  .trash-more:hover {
    background: var(--bg-hover);
    color: var(--ink);
  }
  .trash-more:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: -1px;
  }
  .trash-tools {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .empty-trash {
    padding: 1px 6px;
    margin: -2px 0;
    border-radius: var(--radius-sm);
    font-size: 12px;
    letter-spacing: 0;
    text-transform: none;
    color: var(--ink-3);
  }
  .empty-trash:hover,
  .empty-trash:focus-visible {
    color: var(--ink);
    background: var(--bg-raise);
  }
  .tree :global(.sortable-source) {
    opacity: 0.4;
  }
  .tree :global(.sortable-indicator) {
    background: var(--akari);
    border-radius: 2px;
    z-index: 5;
  }
  .tree :global(.sortable-indicator[data-pos='inside']) {
    background: color-mix(in oklch, var(--akari) 12%, transparent);
    box-shadow: inset 0 0 0 1px color-mix(in oklch, var(--akari) 60%, transparent);
    border-radius: 6px;
  }
  :global(.sortable-ghost) {
    opacity: 0.94;
    background: var(--bg-hover);
    border-radius: 6px;
    box-shadow: 0 10px 24px -12px var(--shadow);
  }
  :global(body.is-sorting) {
    cursor: grabbing;
    user-select: none;
  }
</style>
