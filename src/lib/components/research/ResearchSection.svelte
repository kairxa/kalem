<script lang="ts">
  import { tick } from 'svelte';
  import { focusSelect } from '../../actions/focusSelect';
  import { longPress } from '../../actions/longPress';
  import { isImeKey } from '../../editor/ime';
  import { t } from '../../i18n';
  import type { ResearchItem } from '../../ipc';
  import { isMobileOs } from '../../platform';
  import { mobile } from '../../mobile/hooks.svelte';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { keepBeside } from '../../stores/keepBeside.svelte';
  import { clip, iconOf, research, tagOf, urlOf } from '../../stores/research.svelte';
  import { formatNumber } from '../../stores/stats.svelte';
  import { ui } from '../../stores/ui.svelte';
  import RowMenu, { type MenuItem } from '../binder/RowMenu.svelte';
  import Icon from '../ui/Icon.svelte';
  import IconTile from '../ui/IconTile.svelte';
  import { dragKind, droppedUrl } from './drop';

  const uid = $props.id();
  let listEl = $state<HTMLElement>();
  let menuFor = $state<string | null>(null);
  let addMenu = $state(false);
  let addButton = $state<HTMLButtonElement>();
  let over = $state(false);

  const isOpen = (item: ResearchItem) =>
    item.kind === 'note' ? ui.view === 'write' && !!item.id && editorSession.activeId === item.id : ui.view === 'research' && research.current === item.path;

  async function focusRow(path: string) {
    await tick();
    listEl?.querySelector<HTMLElement>(`[data-testid="research-row"][data-path="${CSS.escape(path)}"]`)?.focus();
  }

  $effect(() => {
    const f = research.focus;
    if (f) void focusRow(f.path);
  });

  function openResearchRoom() {
    if (ui.view !== 'research') editorSession.cancelHeldInput();
    if (!research.currentItem) {
      const firstFile = research.items.find((i) => i.kind !== 'note');
      if (firstFile) research.current = firstFile.path;
    }
    mobile.closeContents();
    mobile.closeNotYet();
    ui.view = 'research';
  }

  function addItems(): MenuItem[] {
    const items: MenuItem[] = [
      { id: 'files', label: t('research.addFiles'), testid: 'research-add-files', run: () => void research.addFiles() },
      { id: 'note', label: t('research.addNote'), testid: 'research-add-note', run: () => void research.newNote() },
    ];
    if (!isMobileOs()) items.push({ id: 'clip', label: t('research.addClip'), testid: 'research-add-clip', run: () => clip.show() });
    return items;
  }

  function rowItems(item: ResearchItem): MenuItem[] {
    const out: MenuItem[] = [{ id: 'open', label: t('research.open'), testid: 'research-menu-open', run: () => void research.open(item) }];
    if (!mobile.isCompact) {
      out.push({
        id: 'keep-beside',
        label: t('keepBeside.action'),
        testid: 'research-menu-keep-beside',
        run: () => keepBeside.pinResearch(item, { fromRoom: true }),
      });
    }
    if (item.kind === 'note') out.push({ id: 'rename', label: t('research.rename'), testid: 'research-menu-rename', run: () => (research.renamingId = item.id) });
    out.push({ id: 'remove', label: t('research.remove'), testid: 'research-menu-remove', danger: true, run: () => void research.confirmRemove(item) });
    return out;
  }

  function onRenameKey(e: KeyboardEvent, item: ResearchItem) {
    if (isImeKey(e)) return;
    const input = e.currentTarget as HTMLInputElement;
    if (e.key === 'Enter') {
      e.preventDefault();
      void research.rename(item.id!, input.value).then(() => focusRow(item.path));
    } else if (e.key === 'Escape') {
      e.preventDefault();
      research.renamingId = null;
      void focusRow(item.path);
    }
    e.stopPropagation();
  }

  function onRowKey(e: KeyboardEvent, item: ResearchItem) {
    if (isImeKey(e)) return;
    const rows = [...(listEl?.querySelectorAll<HTMLElement>('[data-testid="research-row"]') ?? [])];
    const i = rows.indexOf(e.currentTarget as HTMLElement);
    if (e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10')) menuFor = item.path;
    else if (e.key === 'F2' && item.kind === 'note') research.renamingId = item.id;
    else if (e.key === 'Delete') void research.confirmRemove(item);
    else if (e.key === 'ArrowDown') rows[i + 1]?.focus();
    else if (e.key === 'ArrowUp') rows[i - 1]?.focus();
    else return;
    e.preventDefault();
  }

  function ondragover(e: DragEvent) {
    const kind = dragKind(e.dataTransfer);
    if (!kind) return;
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = kind === 'files' ? 'copy' : 'link';
    over = true;
  }

  function ondragleave(e: DragEvent) {
    const next = e.relatedTarget as Node | null;
    if (!next || !(e.currentTarget as HTMLElement).contains(next)) over = false;
  }

  function ondrop(e: DragEvent) {
    const kind = dragKind(e.dataTransfer);
    over = false;
    if (!kind) return;
    e.preventDefault();
    e.stopPropagation();
    if (kind === 'files') void research.drop([...(e.dataTransfer?.files ?? [])]);
    else {
      const url = droppedUrl(e.dataTransfer);
      if (url) clip.show(url, true);
    }
  }

  function onpaste(e: ClipboardEvent) {
    if ((e.target as Element | null)?.closest?.('input, textarea')) return;
    const url = urlOf(e.clipboardData?.getData('text/plain'));
    if (!url || isMobileOs()) return;
    e.preventDefault();
    clip.show(url, true);
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions (drop and paste: conveniences; the + menu is the keyboard path) -->
<section
  class="research"
  id="contents-research"
  data-testid="research-section"
  aria-labelledby="{uid}-h"
  data-drop={over ? 'true' : undefined}
  data-research-drop
  {ondragover}
  {ondragleave}
  {ondrop}
  {onpaste}
>
  <div class="sec">
    <span class="heading" id="{uid}-h" data-section-head="research" tabindex="-1"
      ><span>{t('research.title')}</span>{#if research.items.length}<span
          class="total"
          data-testid="research-count"
          aria-label={t('research.count', { n: formatNumber(research.items.length) })}>{formatNumber(research.items.length)}</span
        >{/if}</span
    >
    <span class="tools">
      {#if mobile.isCompact}
        <button
          type="button"
          title={t('research.openRoom')}
          aria-label={t('research.openRoom')}
          aria-current={ui.view === 'research' ? 'page' : undefined}
          data-testid="research-open"
          onclick={openResearchRoom}
        >
          <Icon name="arrow" size={13} />
        </button>
      {/if}
      <button
        bind:this={addButton}
        title={t('research.add')}
        aria-label={t('research.add')}
        aria-haspopup="menu"
        aria-expanded={addMenu}
        data-testid="research-add"
        onclick={() => (addMenu = !addMenu)}
      >
        <Icon name="plus" size={12} />
      </button>
      {#if addMenu}
        <RowMenu
          label={t('research.add')}
          testid="research-add-menu"
          items={addItems()}
          onclose={(reason) => {
            addMenu = false;
            // the item runs after this: a dialog, a new note's title or the clip sheet takes the keys
            if (reason !== 'scroll') addButton?.focus();
          }}
        />
      {/if}
    </span>
  </div>

  <ul class="list" bind:this={listEl}>
    {#each research.items as item (item.path)}
      {@const tag = tagOf(item)}
      {@const open = isOpen(item)}
      <li class="item" class:is-open={open}>
        {#if item.id && research.renamingId === item.id}
          <span class="row">
            <IconTile icon={iconOf(item)} tint="research" />
            <input
              class="rename"
              data-testid="research-rename-input"
              aria-label={t('research.renameLabel')}
              value={item.title}
              use:focusSelect
              onkeydown={(e) => onRenameKey(e, item)}
              onblur={(e) => {
                if (research.renamingId === item.id) void research.rename(item.id!, e.currentTarget.value);
              }}
            />
          </span>
        {:else}
          <button
            class="row"
            data-testid="research-row"
            data-path={item.path}
            data-kind={item.kind}
            data-id={item.id ?? undefined}
            data-clip={item.kind === 'note' && item.source ? 'true' : undefined}
            aria-current={open ? 'true' : undefined}
            title={item.path}
            onclick={() => void research.open(item)}
            ondblclick={() => {
              if (item.kind === 'note') research.renamingId = item.id;
            }}
            onkeydown={(e) => onRowKey(e, item)}
            oncontextmenu={(e) => {
              e.preventDefault();
              menuFor = item.path;
            }}
            use:longPress={{ enabled: !item.id || research.renamingId !== item.id, onPress: () => (menuFor = item.path) }}
          >
            <IconTile icon={iconOf(item)} tint="research" />
            <span class="lbl" data-testid="research-row-title">{item.title}</span>
            {#if tag}<span class="tag" data-testid="research-row-tag">{tag}</span>{/if}
          </button>
          <button
            class="more"
            class:shown={menuFor === item.path}
            tabindex="-1"
            data-testid="research-row-menu"
            aria-label={t('research.actions', { title: item.title })}
            aria-haspopup="menu"
            aria-expanded={menuFor === item.path}
            onclick={() => (menuFor = menuFor === item.path ? null : item.path)}
          >
            <Icon name="more" size={14} />
          </button>
          {#if menuFor === item.path}
            <RowMenu
              label={t('research.actions', { title: item.title })}
              testid="research-menu"
              items={rowItems(item)}
              onclose={(reason) => {
                menuFor = null;
                // "Rename" keeps the keys in the rename box (the item runs after this)
                if (reason !== 'scroll') {
                  void tick().then(() => {
                    const renaming = !!item.id && research.renamingId === item.id;
                    if (!renaming && research.find(item.path)) void focusRow(item.path);
                  });
                }
              }}
            />
          {/if}
        {/if}
      </li>
    {:else}
      <li><p class="empty" data-testid="research-empty">{t(isMobileOs() ? 'mobile.researchEmpty' : 'research.empty')}</p></li>
    {/each}
  </ul>
</section>

<style>
  .research {
    margin-top: 10px;
    border-radius: 8px;
  }
  .research[data-drop='true'] {
    outline: 1px dashed color-mix(in oklch, var(--ai) 70%, transparent);
    outline-offset: 2px;
    background: color-mix(in oklch, var(--ai) 6%, transparent);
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
  .heading {
    flex: 1;
    display: flex;
    align-items: center;
  }
  .total {
    margin-left: auto;
    margin-right: 8px;
    letter-spacing: 0;
    font-variant-numeric: tabular-nums;
  }
  .tools {
    position: relative;
    display: flex;
    gap: 2px;
  }
  .tools button {
    width: 26px;
    height: 22px;
    display: grid;
    place-items: center;
    border-radius: var(--radius-sm);
    color: var(--ink-3);
  }
  .tools button:hover,
  .tools button[aria-expanded='true'] {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .tools :global(.menu) {
    right: 0;
  }
  .list {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .item {
    position: relative;
  }
  .row {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 8px;
    height: 26px;
    padding: 0 30px 0 8px;
    border-radius: var(--radius-btn);
    color: var(--ink-2);
    font-size: 14px;
    white-space: nowrap;
    text-align: left;
    cursor: default;
  }
  button.row:hover {
    background: var(--bg-raise);
    color: var(--ink);
  }
  button.row:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: -1px;
  }
  .is-open .row {
    background: var(--bg-hover);
    color: var(--ink);
  }
  .is-open .row::before {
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
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .tag {
    font-size: 12px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    letter-spacing: 0.02em;
  }
  .is-open .tag {
    color: var(--akari);
  }
  .rename {
    flex: 1;
    min-width: 0;
    height: 22px;
    padding: 0 6px;
    margin-left: -6px;
    background: var(--bg);
    border: 1px solid color-mix(in oklch, var(--akari) 55%, transparent);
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
  .item:hover .more,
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
    line-height: 1.45;
    color: var(--ink-3);
  }
</style>
