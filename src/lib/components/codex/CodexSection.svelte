<script lang="ts">
  import { tick } from 'svelte';
  import { focusSelect } from '../../actions/focusSelect';
  import { longPress } from '../../actions/longPress';
  import { isImeKey } from '../../editor/ime';
  import { t, type MessageKey } from '../../i18n';
  import type { CodexEntry, Ink } from '../../ipc';
  import { customId, entryKey, isBuiltin, KIND_INKS, type KindKey } from '../../codex/kinds';
  import { assets } from '../../stores/assets.svelte';
  import { trashCodexWithUndo } from '../../app/trashUndo';
  import { codex } from '../../stores/codex.svelte';
  import { keepBeside } from '../../stores/keepBeside.svelte';
  import { project } from '../../stores/project.svelte';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { formatNumber } from '../../stores/stats.svelte';
  import { isMobileOs } from '../../platform';
  import { ui } from '../../stores/ui.svelte';
  import { mobile } from '../../mobile/hooks.svelte';
  import RowMenu, { type MenuItem } from '../binder/RowMenu.svelte';
  import Icon from '../ui/Icon.svelte';
  import IconTile from '../ui/IconTile.svelte';
  import CodexPortrait from './CodexPortrait.svelte';
  import { openEntry } from './open';

  const uid = $props.id();
  let listEl = $state<HTMLElement>();
  let menuFor = $state<string | null>(null);
  let newMenu = $state(false);
  let newButton = $state<HTMLButtonElement>();

  const NEW: Record<string, MessageKey> = { character: 'codex.newCharacter', place: 'codex.newPlace', item: 'codex.newItem', lore: 'codex.newLore' };

  const allGroups = $derived(
    codex
      .allKeys()
      .map((kind) => ({ kind, entries: codex.ofKind(kind), custom: !isBuiltin(kind) }))
      .filter((g) => g.entries.length || (g.custom && codex.def(g.kind)?.listed)),
  );
  const filter = $derived(allGroups.some((g) => g.kind === codex.filter) ? codex.filter : null);
  const groups = $derived(filter ? allGroups.filter((g) => g.kind === filter) : allGroups);
  let kindMenuFor = $state<KindKey | null>(null);

  function toggleFilter(kind: KindKey) {
    codex.filter = filter === kind ? null : kind;
  }
  $effect(() => {
    const e = codex.find(codex.renamingId);
    if (e) codex.reveal(entryKey(e));
  });
  const tileTint = (e: CodexEntry) => e.tint ?? (isBuiltin(entryKey(e)) ? codex.iconFor(entryKey(e)) : codex.inkFor(entryKey(e)));
  const activeId = $derived(ui.view === 'write' ? editorSession.activeId : null);

  function aside(e: CodexEntry): string | null {
    const words = new Set(e.title.toLowerCase().split(/\s+/));
    const first = e.aliases.find((a) => !a.disabled);
    if (!first) return null;
    return first.text.toLowerCase().split(/\s+/).some((w) => words.has(w)) ? null : first.text;
  }

  async function focusRow(id: string) {
    await tick();
    listEl?.querySelector<HTMLElement>(`[data-testid="codex-row"][data-entry-id="${CSS.escape(id)}"]`)?.focus();
  }

  async function create(kind: KindKey) {
    const title = isBuiltin(kind) ? t(NEW[kind]) : t('codexKind.newOf', { kind: codex.labelFor(kind) });
    const id = await codex.create(kind, title, [], null);
    if (!id) return;
    codex.renamingId = id;
    void openEntry(id, { focus: false });
  }

  function newItems(): MenuItem[] {
    return [
      ...codex.allKeys().map((kind) => ({
        id: kind,
        label: codex.labelFor(kind),
        testid: 'codex-new-kind',
        data: { kind },
        run: () => void create(kind),
      })),
      {
        id: 'custom',
        label: t('codexKind.custom'),
        testid: 'codex-new-custom',
        separator: true,
        run: () => (ui.codexKindSheet = { mode: 'new', opener: newButton ?? null, then: (key) => void create(key) }),
      },
      { id: 'template', label: t('codex.newFromTemplate'), testid: 'codex-new-template', run: () => (ui.templatePicker = { for: 'entry' }) },
    ];
  }

  function kindItems(kind: KindKey): MenuItem[] {
    const def = codex.def(kind);
    const id = customId(kind)!;
    const opener = () => document.querySelector<HTMLElement>(`[data-testid="codex-group-menu"][data-kind="${CSS.escape(kind)}"]`);
    return [
      { id: 'rename', label: t('codexKind.rename'), testid: 'codex-kind-rename', run: () => (ui.codexKindSheet = { mode: 'rename', id, opener: opener() }) },
      {
        kind: 'group',
        id: 'colour',
        label: t('codexKind.colour'),
        swatch: 'dot',
        choices: KIND_INKS.map((ink: Ink) => ({
          id: ink,
          label: t(`ink.${ink}`),
          checked: def?.color === ink,
          tint: ink,
          data: { ink },
          run: () => void project.setKind(id, { color: ink }),
        })),
      },
      { id: 'delete', label: t('codexKind.delete'), testid: 'codex-kind-delete', danger: true, run: () => (ui.codexKindSheet = { mode: 'delete', id, opener: opener() }) },
    ];
  }

  function rowItems(e: CodexEntry): MenuItem[] {
    const out: MenuItem[] = [{ id: 'open', label: t('codex.open'), run: () => void openEntry(e.id) }];
    if (!mobile.isCompact) {
      out.push({
        id: 'keep-beside',
        label: t('keepBeside.action'),
        testid: 'codex-row-keep-beside',
        run: () => keepBeside.pinCodex(e.id, { fromRoom: true }),
      });
    }
    out.push(
      { id: 'rename', label: t('codex.rename'), run: () => (codex.renamingId = e.id) },
      {
        kind: 'group',
        id: 'kind',
        label: t('codex.kind'),
        value: codex.labelFor(entryKey(e)),
        swatch: 'dot',
        choices: codex.allKeys().map((kind) => ({
          id: kind,
          label: codex.labelFor(kind),
          checked: kind === entryKey(e),
          tint: isBuiltin(kind) ? codex.iconFor(kind) : codex.inkFor(kind),
          data: { kind },
          run: () => {
            if (kind !== entryKey(e)) void codex.set(e.id, kindPatch(kind));
          },
        })),
      },
      { id: 'trash', label: t('codex.trash'), run: () => void trashCodexWithUndo(e.id), danger: true, separator: true },
    );
    return out;
  }

  function kindPatch(kind: KindKey) {
    const id = customId(kind);
    return id === null ? { kind: kind as Exclude<CodexEntry['kind'], 'custom'> } : { kind: 'custom' as const, custom_kind: id };
  }

  function onRenameKey(e: KeyboardEvent, id: string) {
    if (isImeKey(e)) return;
    const input = e.currentTarget as HTMLInputElement;
    if (e.key === 'Enter') {
      e.preventDefault();
      void codex.rename(id, input.value).then(() => focusRow(id));
    } else if (e.key === 'Escape') {
      e.preventDefault();
      codex.renamingId = null;
      void focusRow(id);
    }
    e.stopPropagation();
  }

  function onRowKey(e: KeyboardEvent, entry: CodexEntry) {
    if (isImeKey(e)) return;
    const rows = [...(listEl?.querySelectorAll<HTMLElement>('[data-testid="codex-row"], [data-testid="names-open"]') ?? [])];
    const i = rows.indexOf(e.currentTarget as HTMLElement);
    if (e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10')) menuFor = entry.id;
    else if (e.key === 'F2') codex.renamingId = entry.id;
    else if (e.key === 'Delete') void trashCodexWithUndo(entry.id);
    else if (e.key === 'ArrowDown') rows[i + 1]?.focus();
    else if (e.key === 'ArrowUp') rows[i - 1]?.focus();
    else return;
    e.preventDefault();
  }
</script>

<section class="codex" id="contents-codex" data-testid="codex-section" aria-label={t('codex.outlineRegion')}>
  <div class="sec">
    <span id="{uid}-h" data-section-head="codex" tabindex="-1">{t('codex.title')}</span>
    {#if codex.entries.length}
      <span class="total" data-testid="codex-count" aria-label={t('codex.entryCount', { n: formatNumber(codex.entries.length) })}>{formatNumber(codex.entries.length)}</span>
    {/if}
    <span class="tools">
      {#if filter}
        <button class="all" data-testid="codex-filter-all" onclick={() => (codex.filter = null)}>{t('codex.filterAll')}</button>
      {/if}
      <button
        title={t('codex.browseHint')}
        aria-label={t('codex.browseHint')}
        aria-current={ui.view === 'codex' ? 'page' : undefined}
        data-testid="codex-browse"
        onclick={() => {
          ui.view = 'codex';
          ui.closeNarrowContents();
          if (mobile.contentsOpen) mobile.closeContents();
        }}
      >
        <Icon name="grid" size={13} />
      </button>
      <button
        bind:this={newButton}
        title={t('codex.new')}
        aria-label={t('codex.new')}
        aria-haspopup="menu"
        aria-expanded={newMenu}
        data-testid="codex-new"
        onclick={() => (newMenu = !newMenu)}
      >
        <Icon name="codex" size={13} /><Icon name="plus" size={9} class="plus" />
      </button>
      {#if newMenu}
        <RowMenu
          label={t('codex.new')}
          testid="codex-new-menu"
          items={newItems()}
          onclose={(reason) => {
            newMenu = false;
            // the item runs after this: a new entry's rename box takes the keys from here
            if (reason !== 'scroll') newButton?.focus();
          }}
        />
      {/if}
    </span>
  </div>

  <div class="list" bind:this={listEl}>
    {#each groups as group (group.kind)}
      <div class="group" role="group" aria-labelledby="{uid}-{group.kind}" data-testid="codex-group" data-kind={group.kind} data-kind-custom={group.custom ? '' : undefined}>
        <div class="subrow">
          <button
            class="sub"
            id="{uid}-{group.kind}"
            data-testid="codex-filter"
            data-kind={group.kind}
            aria-pressed={filter === group.kind}
            title={filter === group.kind ? t('codex.filterAll') : t('codex.filter', { group: codex.groupFor(group.kind) })}
            onclick={() => toggleFilter(group.kind)}>{codex.groupFor(group.kind)}</button
          >
          {#if group.custom}
            <button
              class="kmore"
              class:shown={kindMenuFor === group.kind}
              data-testid="codex-group-menu"
              data-kind={group.kind}
              aria-label={t('codexKind.menu', { kind: codex.groupFor(group.kind) })}
              aria-haspopup="menu"
              aria-expanded={kindMenuFor === group.kind}
              onclick={() => (kindMenuFor = kindMenuFor === group.kind ? null : group.kind)}
            >
              <Icon name="more" size={12} />
            </button>
            {#if kindMenuFor === group.kind}
              <RowMenu
                label={t('codexKind.menu', { kind: codex.groupFor(group.kind) })}
                testid="codex-kind-menu"
                items={kindItems(group.kind)}
                onclose={(reason) => {
                  const kind = kindMenuFor;
                  kindMenuFor = null;
                  if (reason !== 'scroll') {
                    void tick().then(() => {
                      if (!ui.codexKindSheet && kind) listEl?.querySelector<HTMLElement>(`[data-testid="codex-group-menu"][data-kind="${CSS.escape(kind)}"]`)?.focus();
                    });
                  }
                }}
              />
            {/if}
          {/if}
        </div>
        {#if !group.entries.length}
          <p class="kempty" data-testid="codex-kind-empty">{t('codexKind.empty')}</p>
        {/if}
        <ul>
          {#each group.entries as entry (entry.id)}
            {@const other = aside(entry)}
            <li class="item" class:is-open={activeId === entry.id}>
              {#if codex.renamingId === entry.id}
                <span class="row">
                  <IconTile icon={codex.iconFor(entryKey(entry))} tint={tileTint(entry)} />
                  <input
                    class="rename"
                    data-testid="codex-rename-input"
                    aria-label={t('codex.renameLabel')}
                    value={entry.title}
                    use:focusSelect
                    onkeydown={(e) => onRenameKey(e, entry.id)}
                    onblur={(e) => {
                      if (codex.renamingId === entry.id) void codex.rename(entry.id, e.currentTarget.value);
                    }}
                  />
                </span>
              {:else}
                <button
                  class="row"
                  data-testid="codex-row"
                  data-entry-id={entry.id}
                  data-kind={entryKey(entry)}
                  aria-current={activeId === entry.id ? 'true' : undefined}
                  title={entry.path}
                  onclick={() => void openEntry(entry.id)}
                  ondblclick={() => (codex.renamingId = entry.id)}
                  onkeydown={(e) => onRowKey(e, entry)}
                  oncontextmenu={(e) => {
                    e.preventDefault();
                    menuFor = entry.id;
                  }}
                  use:longPress={{ enabled: codex.renamingId !== entry.id, onPress: () => (menuFor = entry.id) }}
                >
                  {#if entry.portrait && assets.has(entry.portrait)}
                    <CodexPortrait {entry} size="xs" decorative />
                  {:else}
                    <IconTile icon={codex.iconFor(entryKey(entry))} tint={tileTint(entry)} />
                  {/if}
                  <span class="lbl" data-testid="codex-row-title"
                    >{entry.title}{#if other}<span class="aside">{` · ${other}`}</span>{/if}</span
                  >
                </button>
                <button
                  class="more"
                  class:shown={menuFor === entry.id}
                  tabindex="-1"
                  data-testid="codex-row-menu"
                  aria-label={t('codex.actions', { title: entry.title })}
                  aria-haspopup="menu"
                  aria-expanded={menuFor === entry.id}
                  onclick={() => (menuFor = menuFor === entry.id ? null : entry.id)}
                >
                  <Icon name="more" size={14} />
                </button>
                {#if menuFor === entry.id}
                  <RowMenu
                    label={t('codex.actions', { title: entry.title })}
                    testid="codex-menu"
                    items={rowItems(entry)}
                    onclose={(reason) => {
                      menuFor = null;
                      // "Rename" keeps the keys in the rename box (the item runs after this)
                      if (reason !== 'scroll') {
                        void tick().then(() => {
                          if (codex.renamingId !== entry.id && codex.find(entry.id)) void focusRow(entry.id);
                        });
                      }
                    }}
                  />
                {/if}
              {/if}
            </li>
          {/each}
        </ul>
      </div>
    {:else}
      {#if isMobileOs()}
        <p class="empty">{t('codex.emptyMobile')}</p>
      {:else}
        {@const emptyHint = t('codex.empty')}
        {@const keyText = t('codex.createKey')}
        {@const keyAt = emptyHint.indexOf(keyText)}
        {#if keyAt >= 0}
          <p class="empty">{emptyHint.slice(0, keyAt)}<kbd class="key">{keyText}</kbd>{emptyHint.slice(keyAt + keyText.length)}</p>
        {:else}
          <p class="empty">{emptyHint}</p>
        {/if}
      {/if}
    {/each}
    <button
      class="row names"
      class:is-on={ui.view === 'names'}
      data-testid="names-open"
      aria-current={ui.view === 'names' ? 'page' : undefined}
      onclick={() => {
        ui.closeNarrowContents();
        if (mobile.contentsOpen) mobile.closeContents();
        if (mobile.notYetView) mobile.closeNotYet();
        ui.view = 'names';
      }}
    >
      <IconTile icon="dice" tint="codex" />
      <span class="lbl">{t('codex.namesOpen')}</span>
    </button>
  </div>
</section>

<style>
  .codex {
    margin-top: 10px;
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
    position: relative;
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
  .tools button[aria-current='page'] {
    background: var(--bg-hover);
    color: var(--akari);
  }
  .tools :global(.plus) {
    position: absolute;
    right: 2px;
    bottom: 2px;
    stroke-width: 2;
  }
  .tools :global(.menu) {
    right: 0;
  }
  .sub {
    display: block;
    width: 100%;
    text-align: left;
    font-size: 12px;
    color: var(--ink-3);
    padding: 3px 8px 2px 36px;
    letter-spacing: 0.02em;
    border-radius: var(--radius-btn);
    cursor: default;
  }
  .sub:hover {
    color: var(--ink-2);
  }
  .subrow {
    position: relative;
  }
  .kmore {
    position: absolute;
    right: 4px;
    top: 1px;
    width: 22px;
    height: 18px;
    display: grid;
    place-items: center;
    border-radius: var(--radius-sm);
    color: var(--ink-3);
    opacity: 0;
  }
  .subrow:hover .kmore,
  .kmore.shown,
  .kmore:focus-visible {
    opacity: 1;
  }
  .kmore:hover {
    background: var(--bg-hover);
    color: var(--ink);
  }
  .kempty {
    margin: 2px 8px 6px 36px;
    font-size: 12px;
    color: var(--ink-3);
  }
  .sub[aria-pressed='true'] {
    color: var(--ink);
  }
  .sub:focus-visible,
  .all:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: -1px;
  }
  .tools .all {
    width: auto;
    padding: 0 8px;
    font-size: 12px;
    letter-spacing: 0.02em;
    text-transform: none;
  }
  ul {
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
  .is-open .row,
  .row.is-on {
    background: var(--bg-hover);
    color: var(--ink);
  }
  .is-open .row::before,
  .row.is-on::before {
    content: '';
    position: absolute;
    left: -12px;
    top: 7px;
    bottom: 7px;
    width: 2px;
    background: var(--akari);
    border-radius: 2px;
  }
  .names {
    position: relative;
    margin-top: 4px;
  }
  .lbl {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .aside {
    color: var(--ink-3);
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
    line-height: 1.5;
    color: var(--ink-3);
  }
  .empty .key {
    white-space: nowrap;
    font-family: var(--sans);
    font-size: 11px;
    padding: 1px 5px;
    border: 1px solid var(--line);
    border-radius: 4px;
    color: var(--ink-2);
  }
</style>
