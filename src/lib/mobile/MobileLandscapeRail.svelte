<script lang="ts">
  import type { Component } from 'svelte';
  import { itemLabel, type FormatItem } from '../editor/formatItems';
  import { t } from '../i18n';
  import { editorSession, SAVE_HINT } from '../stores/editorSession.svelte';
  import { notes } from '../stores/notes.svelte';
  import { project } from '../stores/project.svelte';
  import { settings } from '../stores/settings.svelte';
  import type { Room } from '../stores/spine';
  import { stats } from '../stores/stats.svelte';
  import { ui } from '../stores/ui.svelte';
  import Icon from '../components/ui/Icon.svelte';
  import Glyph from '../components/format/Glyph.svelte';
  import MobileSessionPill from './MobileSessionPill.svelte';
  import IconTile from '../components/ui/IconTile.svelte';
  import { collapseEditorSelection } from './editorHistory';
  import { mobile } from './hooks.svelte';
  import MobileFormatButton from './MobileFormatButton.svelte';
  import { isActiveFormatItem, isEnabledFormatItem, ROOM_META, runSpineFormat, SAVE_LABEL } from './spineFormat';

  let {
    syncPill = null,
    room,
    spineInert,
    sheetOpen,
    turned,
    landItems,
    thesaurusItem,
    extraOverflowItems = [],
    formatTick,
    progressPct,
    marginDisabled,
    typingProse,
    canUndo,
    canRedo,
    onundo,
    onredo,
    onfocus,
    onroom,
    ontoggleMargin,
    ontick,
  }: {
    syncPill?: Component | null;
    room: Room | null;
    spineInert: boolean;
    sheetOpen: boolean;
    turned: boolean;
    landItems: readonly FormatItem[];
    thesaurusItem?: FormatItem;
    extraOverflowItems?: readonly FormatItem[];
    formatTick: number;
    progressPct: number;
    marginDisabled: boolean;
    typingProse: boolean;
    canUndo: boolean;
    canRedo: boolean;
    onundo: () => void;
    onredo: () => void;
    onfocus: () => void;
    onroom: (room: Room) => void;
    ontoggleMargin: () => void;
    ontick: () => void;
  } = $props();

  const overflowItems = $derived<FormatItem[]>([
    ...(thesaurusItem ? [thesaurusItem] : []),
    ...extraOverflowItems,
  ]);

  $effect(() => {
    if (!turned || !inWrite || spineInert) mobile.formatMoreOpen = false;
  });

  const active = $derived(editorSession.active);
  const hasComment = $derived(notes.comments.length > 0);
  const inWrite = $derived(ui.view === 'write');
  const inTimeline = $derived(ui.view === 'timeline');
  const timelinePermMargin = $derived(inTimeline && mobile.viewportWidth > 1080);
  const showRightCluster = $derived(inWrite || (inTimeline && !timelinePermMargin));
  const activeRoomMeta = $derived(room ? ROOM_META[room] : { icon: 'research' as const, label: 'research.title' as const });

  function toggleRoomMenu(): void {
    if (ui.hasViewModal) return;
    if (mobile.roomMenuOpen) mobile.closeRoomMenu();
    else mobile.openRoomMenu();
  }

  function returnToWrite(): void {
    if (ui.hasViewModal) return;
    mobile.closeLayers();
    onroom('write');
  }
</script>

{#if project.info}
  <nav class="m-rail" aria-label={t('nav.rooms')} data-testid="mobile-spine" data-mode="rail" inert={spineInert}>
    <div class="m-rail-title">{project.info.title}</div>
    <button
      type="button"
      class="m-btn labeled"
      class:on={mobile.contentsOpen}
      tabindex={sheetOpen ? -1 : undefined}
      aria-label={t('binder.contents')}
      aria-expanded={mobile.contentsOpen}
      aria-controls="contents"
      data-testid="contents-toggle"
      onclick={() => (mobile.contentsOpen ? mobile.closeContents() : mobile.openContents('manuscript'))}
    >
      <Icon name="binder" size={16} />
      <span class="m-lbl" aria-hidden="true">{t('nav.contents')}</span>
    </button>
    <button
      type="button"
      class="m-btn labeled"
      class:on={mobile.roomMenuOpen}
      class:room-here={!mobile.notYetView}
      tabindex={sheetOpen ? -1 : undefined}
      aria-label={`${t(activeRoomMeta.label)} — ${t('mobile.roomSwitch')}`}
      aria-haspopup="dialog"
      aria-expanded={mobile.roomMenuOpen}
      data-testid="mobile-room-toggle"
      onclick={toggleRoomMenu}
    >
      <Icon name={activeRoomMeta.icon} size={16} />
      <span class="m-lbl" aria-hidden="true">{t(activeRoomMeta.label)}</span>
    </button>
    <div class="m-rule"></div>
    {#if inWrite}
      <button
        type="button"
        class="m-btn labeled"
        tabindex={sheetOpen ? -1 : undefined}
        aria-label={t('focus.label')}
        aria-pressed={ui.focus}
        data-testid="focus-toggle"
        onclick={onfocus}
      >
        <Icon name="focus" size={16} />
        <span class="m-lbl" aria-hidden="true">{t('nav.focus')}</span>
      </button>
    {:else}
      <button
        type="button"
        class="m-btn labeled"
        tabindex={sheetOpen ? -1 : undefined}
        aria-label={t('mobile.returnWrite')}
        data-testid="mobile-return-write"
        onclick={returnToWrite}
      >
        <Icon name="pen" size={16} />
        <span class="m-lbl" aria-hidden="true">{t('mobile.returnWrite')}</span>
      </button>
    {/if}
    {#if !showRightCluster && (active || syncPill)}
      <div class="m-rail-save" data-testid="mobile-rail-save">
        {#if active}
          {#if active.save === 'unsaved' && !active.orphan}
            {@const hint = `${t(SAVE_LABEL.unsaved)} — ${t(SAVE_HINT[active.error ?? 'locked'])} ${t('save.retry')}`}
            <button
              type="button"
              class="m-save m-save-retry"
              data-state="unsaved"
              data-testid="save-state"
              data-error={active.error ?? undefined}
              tabindex={sheetOpen ? -1 : undefined}
              title={hint}
              aria-label={hint}
              onclick={() => void editorSession.flushAll()}
            >
              <i></i><span>{t(SAVE_LABEL.unsaved)}</span>
            </button>
          {:else}
            <span
              class="m-save"
              data-state={active.save}
              data-testid="save-state"
              data-error={active.error ?? undefined}
              title={active.save === 'unsaved' ? t(SAVE_HINT[active.error ?? 'locked']) : undefined}
            >
              <i></i><span>{t(SAVE_LABEL[active.save])}</span>
            </span>
          {/if}
        {/if}
        {#if syncPill}
          {@const Pill = syncPill}
          <Pill modal={false} />
        {/if}
      </div>
    {/if}
  </nav>

  {#if showRightCluster}
    <aside class="m-rcluster" aria-label={t('mobile.statusAndTools')} data-testid="mobile-right-cluster" inert={spineInert}>
      {#if turned && inWrite}
        <div class="m-pad" role="toolbar" aria-label={t('format.bubble')} data-testid="mobile-format-bar">
          {#each landItems as item (item.id)}
            <MobileFormatButton
              {item}
              active={isActiveFormatItem(item, formatTick)}
              enabled={isEnabledFormatItem(item, formatTick)}
              onrun={() => {
                mobile.formatMoreOpen = false;
                runSpineFormat(item, { onTick: ontick });
              }}
            />
          {/each}
          <button
            type="button"
            class="m-btn"
            class:on={mobile.formatMoreOpen}
            aria-label={t('mobile.formatMore')}
            aria-haspopup="menu"
            aria-expanded={mobile.formatMoreOpen}
            data-testid="mobile-fmt-more"
            onpointerdown={(e) => e.preventDefault()}
            onmousedown={(e) => e.preventDefault()}
            onclick={() => (mobile.formatMoreOpen = !mobile.formatMoreOpen)}
          >
            <Icon name="more" size={16} />
          </button>
          <button
            type="button"
            class="m-btn m-pad-dismiss"
            aria-label={t('mobile.dismissFormat')}
            data-testid="mobile-fmt-dismiss"
            onpointerdown={(e) => e.preventDefault()}
            onmousedown={(e) => e.preventDefault()}
            onclick={() => {
              mobile.formatMoreOpen = false;
              collapseEditorSelection();
            }}
          >
            <Icon name="close" size={16} />
          </button>
        </div>
      {:else}
        <div class="m-mid">
          {#if active}
            {#if active.save === 'unsaved' && !active.orphan}
              {@const hint = `${t(SAVE_LABEL.unsaved)} — ${t(SAVE_HINT[active.error ?? 'locked'])} ${t('save.retry')}`}
              <button
                type="button"
                class="m-save m-save-retry"
                data-state="unsaved"
                data-testid="save-state"
                data-error={active.error ?? undefined}
                tabindex={sheetOpen ? -1 : undefined}
                title={hint}
                aria-label={hint}
                onclick={() => void editorSession.flushAll()}
              >
                <i></i><span>{t(SAVE_LABEL.unsaved)}</span>
              </button>
            {:else}
              <span
                class="m-save"
                data-state={active.save}
                data-testid="save-state"
                data-error={active.error ?? undefined}
                title={active.save === 'unsaved' ? t(SAVE_HINT[active.error ?? 'locked']) : undefined}
              >
                <i></i><span>{t(SAVE_LABEL[active.save])}</span>
              </span>
            {/if}
          {/if}
          {#if syncPill}
            {@const Pill = syncPill}
            <Pill modal={false} />
          {/if}
          {#if settings.showTargets && inWrite}
            <MobileSessionPill sessionDisplay={stats.mobileSessionText} {progressPct} showBar disabled={sheetOpen} />
          {/if}
        </div>
        {#if typingProse}
          <div class="m-land-hist" role="group" aria-label="{t('mobile.undo')} / {t('mobile.redo')}">
            <button
              type="button"
              class="m-btn m-hist-btn"
              disabled={!canUndo}
              tabindex={sheetOpen ? -1 : undefined}
              aria-label={t('mobile.undo')}
              data-testid="mobile-undo"
              onpointerdown={(e) => e.preventDefault()}
              onmousedown={(e) => e.preventDefault()}
              onclick={onundo}
            >
              <Icon name="undo" size={16} />
            </button>
            <button
              type="button"
              class="m-btn m-hist-btn"
              disabled={!canRedo}
              tabindex={sheetOpen ? -1 : undefined}
              aria-label={t('mobile.redo')}
              data-testid="mobile-redo"
              onpointerdown={(e) => e.preventDefault()}
              onmousedown={(e) => e.preventDefault()}
              onclick={onredo}
            >
              <Icon name="redo" size={16} />
            </button>
          </div>
        {/if}
        <button
          type="button"
          class="m-btn"
          class:on={inTimeline ? ui.timelineSheet : mobile.marginOpen}
          disabled={marginDisabled}
          tabindex={sheetOpen ? -1 : undefined}
          aria-label={inTimeline ? t('margin.details') : t('margin.header')}
          aria-expanded={inTimeline ? ui.timelineSheet : mobile.marginOpen}
          data-testid="mobile-margin-toggle"
          onclick={ontoggleMargin}
        >
          <IconTile icon="aside" tint="aside" size="spine" />
          {#if hasComment && inWrite && !marginDisabled}
            <span class="m-dot" aria-hidden="true" data-testid="mobile-margin-dot"></span>
          {/if}
        </button>
      {/if}
    </aside>
  {/if}
  {#if showRightCluster && turned && inWrite && mobile.formatMoreOpen && !spineInert}
    <div
      class="m-land-scrim"
      role="presentation"
      onpointerdown={(e) => e.preventDefault()}
      onclick={() => (mobile.formatMoreOpen = false)}
    ></div>
    <div class="m-land-pop" role="menu" aria-label={t('mobile.formatMore')} data-testid="mobile-fmt-overflow">
      {#each overflowItems as item (item.id)}
        <button
          type="button"
          role="menuitem"
          class="m-land-item"
          disabled={!isEnabledFormatItem(item, formatTick)}
          data-testid="mobile-fmt-{item.id}"
          onpointerdown={(e) => e.preventDefault()}
          onmousedown={(e) => e.preventDefault()}
          onclick={() => {
            mobile.formatMoreOpen = false;
            runSpineFormat(item, { onTick: ontick });
          }}
        >
          {#if item.icon}
            <Icon name={item.icon} size={16} />
          {:else if item.glyph}
            <Glyph name={item.glyph} size={16} />
          {/if}
          <span>{itemLabel(item)}</span>
        </button>
      {/each}
      <button
        type="button"
        role="menuitem"
        class="m-land-item"
        disabled={!canUndo}
        data-testid="mobile-fmt-undo"
        onpointerdown={(e) => e.preventDefault()}
        onmousedown={(e) => e.preventDefault()}
        onclick={() => {
          mobile.formatMoreOpen = false;
          editorSession.focus();
          onundo();
        }}
      >
        <Icon name="undo" size={16} />
        <span>{t('mobile.undo')}</span>
      </button>
      <button
        type="button"
        role="menuitem"
        class="m-land-item"
        disabled={!canRedo}
        data-testid="mobile-fmt-redo"
        onpointerdown={(e) => e.preventDefault()}
        onmousedown={(e) => e.preventDefault()}
        onclick={() => {
          mobile.formatMoreOpen = false;
          editorSession.focus();
          onredo();
        }}
      >
        <Icon name="redo" size={16} />
        <span>{t('mobile.redo')}</span>
      </button>
    </div>
  {/if}
{/if}

<style>
  .m-rail {
    position: fixed;
    left: 0;
    top: 0;
    bottom: var(--kb, 0px);
    width: calc(72px + var(--safe-left, 0px));
    box-sizing: border-box;
    z-index: 26;
    background: var(--bg-rail);
    border-right: 1px solid var(--line-soft);
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: flex-start;
    gap: 6px;
    padding: calc(12px + var(--safe-top, 0px)) 0 calc(12px + var(--safe-bottom-eff, 0px)) var(--safe-left, 0px);
    overflow-y: auto;
    scrollbar-width: none;
    user-select: none;
  }
  .m-rail::-webkit-scrollbar {
    display: none;
  }
  .m-rail-title {
    flex: 0 1 auto;
    min-height: 0;
    margin-bottom: auto;
    writing-mode: vertical-rl;
    transform: rotate(180deg);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-family: var(--serif);
    font-size: 13px;
    color: var(--ink-2);
    mask-image: linear-gradient(to top, transparent, #000 18px);
    -webkit-mask-image: linear-gradient(to top, transparent, #000 18px);
  }
  .m-btn {
    min-width: 44px;
    min-height: 44px;
    border-radius: var(--radius-lg);
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 2px;
    padding: 2px 3px;
    position: relative;
    color: var(--ink-2);
    flex: none;
    -webkit-tap-highlight-color: transparent;
  }
  .m-btn.labeled {
    width: 58px;
    min-height: 48px;
  }
  .m-lbl {
    font-size: 11px;
    line-height: 1.05;
    color: var(--ink-3);
    white-space: nowrap;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .m-btn:disabled {
    opacity: 0.36;
  }
  .m-btn.on {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .m-btn.room-here {
    color: var(--ink);
  }
  .m-btn.room-here .m-lbl {
    color: var(--ink);
  }
  .m-btn.room-here::before {
    content: '';
    position: absolute;
    left: -7px;
    top: 10px;
    bottom: 10px;
    width: 2px;
    border-radius: 0 2px 2px 0;
    background: var(--akari);
  }
  .m-rail-save {
    margin-top: auto;
    padding: 4px 4px 0;
    max-width: 64px;
  }
  .m-rail-save .m-save {
    font-size: 11px;
    max-width: 100%;
  }
  .m-rail-save .m-save span {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .m-land-hist {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 2px;
    border-radius: var(--radius-lg);
    background: var(--bg-rail);
    border: 1px solid var(--line-soft);
  }
  .m-hist-btn {
    min-width: 44px;
    min-height: 44px;
  }
  .m-dot {
    position: absolute;
    top: 8px;
    right: 8px;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--shu);
  }
  .m-rule {
    width: 24px;
    height: 1px;
    background: var(--line);
    margin: 4px 0;
  }
  .m-rcluster {
    position: fixed;
    right: calc(12px + var(--safe-right, 0px));
    bottom: calc(var(--kb, 0px) + var(--safe-bottom-eff, 0px) + 12px);
    z-index: 22;
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 8px;
    max-width: 170px;
  }
  .m-rcluster:has(.m-pad) {
    max-width: none;
  }
  .m-mid {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    text-align: right;
    gap: 2px;
    min-width: 0;
  }
  .m-save {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 12px;
    line-height: 18px;
    height: 18px;
    color: var(--ink-2);
    white-space: nowrap;
  }
  .m-save i {
    width: 5px;
    height: 5px;
    border-radius: 50%;
    display: none;
  }
  .m-save[data-state='dirty'] i {
    display: inline-block;
    background: var(--ink-3);
  }
  .m-save[data-state='saving'] i {
    display: inline-block;
    background: var(--akari);
  }
  .m-save[data-state='unsaved'] {
    color: var(--shu);
  }
  .m-save[data-state='unsaved'] i {
    display: inline-block;
    background: var(--shu);
  }
  .m-save-retry {
    position: relative;
    min-height: 0;
    cursor: pointer;
    border-radius: var(--radius-sm);
    text-decoration: underline dotted color-mix(in oklch, var(--shu) 60%, transparent) 1px;
    text-underline-offset: 2px;
  }
  .m-save-retry::after {
    content: '';
    position: absolute;
    inset: -13px -8px;
  }
  .m-save-retry:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  .m-pad {
    display: grid;
    grid-template-columns: repeat(4, 44px);
    gap: 4px;
    padding: 6px;
    max-height: calc(100dvh - var(--kb, 0px) - var(--safe-top, 0px) - var(--safe-bottom-eff, 0px) - 24px);
    overflow-y: auto;
    scrollbar-width: none;
    border-radius: var(--radius-sheet-float);
    background: var(--bg-rail);
    border: 1px solid var(--line-soft);
  }
  .m-pad::-webkit-scrollbar {
    display: none;
  }
  .m-land-scrim {
    position: fixed;
    inset: 0;
    z-index: 31;
  }
  .m-land-pop {
    position: fixed;
    right: calc(var(--safe-right, 0px) + 220px);
    bottom: calc(var(--kb, 0px) + var(--safe-bottom-eff, 0px) + 12px);
    z-index: 32;
    min-width: 210px;
    max-width: calc(100vw - var(--safe-left, 0px) - var(--safe-right, 0px) - 300px);
    max-height: calc(100dvh - var(--kb, 0px) - var(--safe-top, 0px) - var(--safe-bottom-eff, 0px) - 24px);
    overflow-y: auto;
    padding: 4px;
    background: var(--bg-raise);
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    box-shadow: 0 14px 30px -18px var(--shadow);
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .m-land-item {
    min-height: 44px;
    padding: 0 12px;
    border-radius: var(--radius-sm);
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 13px;
    color: var(--ink);
    text-align: left;
  }
  .m-land-item:disabled {
    opacity: 0.4;
  }
  .m-land-item:active:not(:disabled) {
    background: var(--bg-hover);
  }
  @media (max-width: 680px) {
    .m-pad {
      grid-template-columns: repeat(3, 44px);
    }
    .m-land-pop {
      right: calc(var(--safe-right, 0px) + 168px);
      max-width: calc(100vw - var(--safe-left, 0px) - var(--safe-right, 0px) - 248px);
    }
  }
  @media (max-height: 420px) {
    .m-rail-title {
      display: none;
    }
    .m-rail {
      justify-content: safe center;
    }
  }
  @media (max-height: 260px) {
    .m-rail-save {
      display: none;
    }
  }
  :global(html[data-kb='open']) .m-rail {
    justify-content: safe center;
    gap: 2px;
    padding: calc(2px + var(--safe-top, 0px)) 0 2px var(--safe-left, 0px);
  }
  :global(html[data-kb='open']) .m-rail .m-btn.labeled {
    min-height: 44px;
    height: 44px;
  }
  :global(html[data-kb='open']) .m-rail-title,
  :global(html[data-kb='open']) .m-rail .m-rule,
  :global(html[data-kb='open']) .m-rail-save {
    display: none;
  }
  @media (max-height: 380px) {
    :global(html[data-kb='open']) .m-rcluster {
      bottom: calc(var(--kb, 0px) + 4px);
    }
    :global(html[data-kb='open']) .m-rcluster .m-mid {
      display: none;
    }
  }
</style>
