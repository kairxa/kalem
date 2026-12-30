<script lang="ts">
  import { tick } from 'svelte';
  import { t } from '../../i18n';
  import { binder } from '../../stores/binder.svelte';
  import { project } from '../../stores/project.svelte';
  import { sceneOps } from '../../stores/sceneOps.svelte';
  import { eligibleBatchTargets, validMoveDestinations } from '../../stores/selection';
  import { tagName } from '../../stores/tags';
  import {
    batchMoveToFolder,
    batchSetCompile,
    batchSetMeta,
    batchState,
  } from '../../app/batchOps.svelte';
  import { confirmBatchTrash } from '../../app/batchTrash';
  import RowMenu, { type MenuChoice, type MenuCloseReason, type MenuGroup, type MenuItem } from './RowMenu.svelte';
  import Icon from '../ui/Icon.svelte';

  type OpenMenu = 'actions' | 'status' | 'label' | 'compile' | 'move' | null;

  let {
    variant,
    ids,
    onClear,
    onSingleOutliner,
  }: {
    variant: 'binder' | 'outliner';
    ids: string[];
    onClear: () => void;
    onSingleOutliner?: (id: string) => void;
  } = $props();

  let openMenu = $state<OpenMenu>(null);
  let barEl = $state<HTMLDivElement | null>(null);

  const targets = $derived(
    binder.tree ? eligibleBatchTargets(ids, binder.tree) : { all: [], docs: [], folders: [], topLevel: [] },
  );
  const proseDocs = $derived(
    targets.docs.filter((id) => {
      const n = binder.find(id)?.node;
      return !!n && (!n.doc_type || n.doc_type === 'prose');
    }),
  );

  function sharedValue(targetIds: readonly string[], read: (id: string) => string | null): string | null | undefined {
    if (targetIds.length === 0) return undefined;
    const first = read(targetIds[0]);
    for (let i = 1; i < targetIds.length; i++) {
      if (read(targetIds[i]) !== first) return undefined;
    }
    return first;
  }

  function sharedCompile(targetIds: readonly string[]): boolean | undefined {
    if (targetIds.length === 0) return undefined;
    const first = binder.find(targetIds[0])?.node.compile ?? true;
    for (let i = 1; i < targetIds.length; i++) {
      if ((binder.find(targetIds[i])?.node.compile ?? true) !== first) return undefined;
    }
    return first;
  }

  function buildTagChoices(kind: 'status' | 'label'): MenuChoice[] {
    const targetIds = kind === 'status' ? targets.docs : targets.all;
    const defs = (kind === 'status' ? project.info?.statuses : project.info?.labels) ?? [];
    const current = sharedValue(targetIds, (id) => {
      const n = binder.find(id)?.node;
      return kind === 'status' ? (n?.status ?? null) : (n?.label ?? null);
    });
    const listedIds = new Set(defs.map((d) => d.id));
    const unlisted: string[] = [];
    for (const id of targetIds) {
      const n = binder.find(id)?.node;
      const val = kind === 'status' ? (n?.status ?? null) : (n?.label ?? null);
      if (val && !listedIds.has(val) && !unlisted.includes(val)) unlisted.push(val);
    }
    const choices: MenuChoice[] = [
      {
        id: 'none',
        label: t(kind === 'status' ? 'status.none' : 'label.none'),
        checked: current === null,
        run: () => void batchSetMeta(ids, kind === 'status' ? { status: null } : { label: null }, kind, onSingleOutliner),
      },
      ...defs.map((def) => ({
        id: def.id,
        label: tagName(def, kind),
        tint: def.color,
        checked: current === def.id,
        run: () => void batchSetMeta(ids, kind === 'status' ? { status: def.id } : { label: def.id }, kind, onSingleOutliner),
      })),
      ...unlisted.map((val) => ({
        id: val,
        label: val,
        checked: current === val,
        run: () => void batchSetMeta(ids, kind === 'status' ? { status: val } : { label: val }, kind, onSingleOutliner),
      })),
    ];
    return choices;
  }

  function statusGroup(): MenuGroup {
    return {
      kind: 'group',
      id: 'batch-status',
      label: t('binder.status'),
      swatch: 'dot',
      choices: buildTagChoices('status'),
    };
  }

  function labelGroup(): MenuGroup {
    return {
      kind: 'group',
      id: 'batch-label',
      label: t('binder.label'),
      swatch: 'square',
      choices: buildTagChoices('label'),
    };
  }

  function compileItems(): MenuItem[] {
    const cur = sharedCompile(targets.all);
    return [
      {
        id: 'compile-include',
        label: t('batch.compileInclude'),
        checked: cur === true,
        testid: 'batch-compile-include',
        run: () => void batchSetCompile(ids, true, onSingleOutliner),
      },
      {
        id: 'compile-exclude',
        label: t('batch.compileExclude'),
        checked: cur === false,
        testid: 'batch-compile-exclude',
        run: () => void batchSetCompile(ids, false, onSingleOutliner),
      },
    ];
  }

  function moveItems(): MenuItem[] {
    if (!binder.tree) return [];
    const dests = validMoveDestinations(targets.topLevel, binder.tree, t('binder.manuscript'));
    return dests.map((d) => ({
      id: `move-${d.id}`,
      label: `${'\u00A0\u00A0'.repeat(d.depth)}${d.title}`,
      disabled: d.disabled,
      testid: `batch-move-dest-${d.id}`,
      run: () => void batchMoveToFolder(ids, d.id, onSingleOutliner),
    }));
  }

  function binderActionsItems(): MenuItem[] {
    const items: MenuItem[] = [];
    if (targets.docs.length > 0) items.push(statusGroup());
    items.push(labelGroup());
    items.push({
      kind: 'group',
      id: 'batch-compile',
      label: t('batch.compile'),
      separator: true,
      choices: [
        {
          id: 'include',
          label: t('batch.compileInclude'),
          checked: sharedCompile(targets.all) === true,
          run: () => void batchSetCompile(ids, true, onSingleOutliner),
        },
        {
          id: 'exclude',
          label: t('batch.compileExclude'),
          checked: sharedCompile(targets.all) === false,
          run: () => void batchSetCompile(ids, false, onSingleOutliner),
        },
      ],
    });
    if (binder.tree) {
      const dests = validMoveDestinations(targets.topLevel, binder.tree, t('binder.manuscript'));
      const choices = dests
        .filter((d) => !d.disabled)
        .map((d) => ({
          id: d.id,
          label: `${'\u00A0\u00A0'.repeat(d.depth)}${d.title}`,
          checked: false,
          run: () => void batchMoveToFolder(ids, d.id, onSingleOutliner),
        }));
      if (choices.length > 0) {
        items.push({
          kind: 'group',
          id: 'batch-move',
          label: t('batch.moveTo'),
          separator: true,
          choices,
        });
      }
    }
    if (proseDocs.length >= 2) {
      items.push({
        id: 'batch-merge',
        label: t('sceneOps.mergeAction'),
        testid: 'batch-merge-scenes',
        separator: true,
        run: () => void sceneOps.openMergeModal(proseDocs),
      });
    }
    return items;
  }

  function closeMenuAndFocus(btnTestId: string, reason?: MenuCloseReason) {
    openMenu = null;
    if (reason !== 'scroll') {
      void tick().then(() => {
        barEl?.querySelector<HTMLButtonElement>(`[data-testid="${btnTestId}"]`)?.focus();
      });
    }
  }

  function onToolbarKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape' && !openMenu) {
      e.preventDefault();
      e.stopPropagation();
      onClear();
      return;
    }
    if (!['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(e.key)) return;
    const buttons = [...(barEl?.querySelectorAll<HTMLButtonElement>('button.tb:not(:disabled)') ?? [])];
    if (buttons.length === 0) return;
    const idx = buttons.indexOf(document.activeElement as HTMLButtonElement);
    if (idx < 0) return;
    e.preventDefault();
    let next = idx;
    if (e.key === 'ArrowRight') next = (idx + 1) % buttons.length;
    else if (e.key === 'ArrowLeft') next = (idx - 1 + buttons.length) % buttons.length;
    else if (e.key === 'Home') next = 0;
    else if (e.key === 'End') next = buttons.length - 1;
    buttons[next]?.focus();
  }
</script>

<div
  class="batch-bar"
  class:is-binder={variant === 'binder'}
  class:is-outliner={variant === 'outliner'}
  role="toolbar"
  tabindex="-1"
  aria-label={t('batch.toolbar')}
  data-testid="batch-bar"
  data-variant={variant}
  bind:this={barEl}
  onkeydown={onToolbarKeydown}
>
  <span class="count" data-testid="batch-count">{t('batch.selected', { count: ids.length })}</span>

  {#if variant === 'binder'}
    <span class="menu-wrap">
      <button
        type="button"
        class="tb"
        data-testid="batch-actions"
        aria-haspopup="menu"
        aria-expanded={openMenu === 'actions'}
        disabled={batchState.busy}
        onclick={() => (openMenu = openMenu === 'actions' ? null : 'actions')}
      >
        {t('batch.actions')}
      </button>
      {#if openMenu === 'actions'}
        <RowMenu
          label={t('batch.actions')}
          testid="batch-actions-menu"
          align="left"
          items={binderActionsItems()}
          onclose={(r) => closeMenuAndFocus('batch-actions', r)}
        />
      {/if}
    </span>
  {:else}
    <span class="menu-wrap">
      <button
        type="button"
        class="tb"
        data-testid="batch-status"
        aria-haspopup="menu"
        aria-expanded={openMenu === 'status'}
        disabled={batchState.busy || targets.docs.length === 0}
        onclick={() => (openMenu = openMenu === 'status' ? null : 'status')}
      >
        {t('binder.status')}
      </button>
      {#if openMenu === 'status'}
        <RowMenu
          label={t('binder.status')}
          testid="batch-status-menu"
          align="left"
          open="batch-status"
          items={[statusGroup()]}
          onclose={(r) => closeMenuAndFocus('batch-status', r)}
        />
      {/if}
    </span>

    <span class="menu-wrap">
      <button
        type="button"
        class="tb"
        data-testid="batch-label"
        aria-haspopup="menu"
        aria-expanded={openMenu === 'label'}
        disabled={batchState.busy}
        onclick={() => (openMenu = openMenu === 'label' ? null : 'label')}
      >
        {t('binder.label')}
      </button>
      {#if openMenu === 'label'}
        <RowMenu
          label={t('binder.label')}
          testid="batch-label-menu"
          align="left"
          open="batch-label"
          items={[labelGroup()]}
          onclose={(r) => closeMenuAndFocus('batch-label', r)}
        />
      {/if}
    </span>

    <span class="menu-wrap">
      <button
        type="button"
        class="tb"
        data-testid="batch-compile"
        aria-haspopup="menu"
        aria-expanded={openMenu === 'compile'}
        disabled={batchState.busy}
        onclick={() => (openMenu = openMenu === 'compile' ? null : 'compile')}
      >
        {t('batch.compile')}
      </button>
      {#if openMenu === 'compile'}
        <RowMenu
          label={t('batch.compile')}
          testid="batch-compile-menu"
          align="left"
          items={compileItems()}
          onclose={(r) => closeMenuAndFocus('batch-compile', r)}
        />
      {/if}
    </span>

    <span class="menu-wrap">
      <button
        type="button"
        class="tb"
        data-testid="batch-move"
        aria-haspopup="menu"
        aria-expanded={openMenu === 'move'}
        disabled={batchState.busy}
        onclick={() => (openMenu = openMenu === 'move' ? null : 'move')}
      >
        {t('batch.moveTo')}
      </button>
      {#if openMenu === 'move'}
        <RowMenu
          label={t('batch.moveTo')}
          testid="batch-move-menu"
          align="left"
          items={moveItems()}
          onclose={(r) => closeMenuAndFocus('batch-move', r)}
        />
      {/if}
    </span>

    {#if proseDocs.length >= 2}
      <button
        type="button"
        class="tb"
        data-testid="batch-merge-scenes"
        disabled={batchState.busy}
        onclick={() => void sceneOps.openMergeModal(proseDocs)}
      >
        {t('sceneOps.mergeAction')}
      </button>
    {/if}
  {/if}

  <button
    type="button"
    class="tb danger"
    data-testid="batch-trash"
    aria-label={t('batch.trash')}
    title={t('batch.trash')}
    disabled={batchState.busy}
    onclick={(e) => void confirmBatchTrash(ids, e.currentTarget, onSingleOutliner)}
  >
    <Icon name="trash" size={13} />
    {#if variant === 'outliner'}<span>{t('batch.trash')}</span>{/if}
  </button>

  <button
    type="button"
    class="tb clear"
    data-testid="batch-clear"
    aria-label={t('batch.clear')}
    title={t('batch.clear')}
    disabled={batchState.busy}
    onclick={onClear}
  >
    <Icon name="close" size={12} />
  </button>
</div>

<style>
  .batch-bar {
    position: sticky;
    bottom: 0;
    z-index: 3;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    padding: 6px 8px;
    background: var(--bg-raise);
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    box-shadow: 0 14px 30px -18px var(--shadow);
  }
  .batch-bar.is-binder {
    margin: 6px 2px 2px;
    flex-wrap: nowrap;
    gap: 4px;
    padding: 5px 6px;
  }
  .batch-bar.is-outliner {
    margin: 10px 0 0;
  }
  .count {
    font-size: var(--ui-small);
    color: var(--ink-2);
    white-space: nowrap;
    padding: 0 4px;
    margin-right: auto;
  }
  .menu-wrap {
    position: relative;
    display: inline-flex;
  }
  .tb {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 24px;
    padding: 0 8px;
    border: 1px solid var(--line-soft);
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--ink);
    font-family: var(--sans);
    font-size: var(--ui-small);
    white-space: nowrap;
    cursor: pointer;
  }
  .tb:hover:not(:disabled) {
    background: var(--bg-hover);
  }
  .tb:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .tb.danger {
    color: var(--shu);
  }
  .tb.clear {
    padding: 0 6px;
    color: var(--ink-2);
  }
</style>
