<script lang="ts">
  import type { Component } from 'svelte';
  import { t } from '../i18n';
  import { editorSession, SAVE_HINT } from '../stores/editorSession.svelte';
  import { notes } from '../stores/notes.svelte';
  import { settings } from '../stores/settings.svelte';
  import type { Room } from '../stores/spine';
  import { stats } from '../stores/stats.svelte';
  import { ui } from '../stores/ui.svelte';
  import Icon from '../components/ui/Icon.svelte';
  import { mobile } from './hooks.svelte';
  import { ROOM_META, SAVE_LABEL, TABLET_VIEWS, computeViewsFade } from './spineFormat';

  let {
    syncPill = null,
    room,
    isTablet,
    spineInert,
    sheetOpen,
    timelineDetailOnly,
    duoKbBar,
    duoKbTight,
    progressPct,
    marginDisabled,
    typingProse,
    editorFocused,
    canUndo,
    canRedo,
    onundo,
    onredo,
    onfocus,
    onroom,
    ontoggleMargin,
  }: {
    syncPill?: Component | null;
    room: Room | null;
    isTablet: boolean;
    spineInert: boolean;
    sheetOpen: boolean;
    timelineDetailOnly: boolean;
    duoKbBar: boolean;
    duoKbTight: boolean;
    progressPct: number;
    marginDisabled: boolean;
    typingProse: boolean;
    editorFocused: boolean;
    canUndo: boolean;
    canRedo: boolean;
    onundo: () => void;
    onredo: () => void;
    onfocus: () => void;
    onroom: (room: Room) => void;
    ontoggleMargin: () => void;
  } = $props();

  const active = $derived(editorSession.active);
  const hasComment = $derived(notes.comments.length > 0);
  const inWrite = $derived(ui.view === 'write');
  const inTimeline = $derived(ui.view === 'timeline');
  const timelinePermMargin = $derived(inTimeline && mobile.viewportWidth > 1080);
  const showMarginBtn = $derived(inWrite || (inTimeline && !timelinePermMargin));
  const showTypingBar = $derived(!isTablet && typingProse && !duoKbBar);
  const activeRoomMeta = $derived(room ? ROOM_META[room] : { icon: 'research' as const, label: 'research.title' as const });
  const sessionDisplay = $derived(stats.mobileSessionText);
  let viewsEl = $state<HTMLDivElement>();
  let viewsFadeL = $state(false);
  let viewsFadeR = $state(false);

  function syncViewsFade(): void {
    const el = viewsEl;
    if (!el) {
      viewsFadeL = false;
      viewsFadeR = false;
      return;
    }
    const fade = computeViewsFade(el.scrollWidth, el.clientWidth, el.scrollLeft);
    viewsFadeL = fade.left;
    viewsFadeR = fade.right;
  }

  $effect(() => {
    const el = viewsEl;
    if (!el) return;
    syncViewsFade();
    const ro = typeof ResizeObserver !== 'undefined' ? new ResizeObserver(syncViewsFade) : null;
    ro?.observe(el);
    return () => ro?.disconnect();
  });

  $effect(() => {
    void room;
    const el = viewsEl;
    if (!el) return;
    el.querySelector<HTMLElement>('.m-vw.on')?.scrollIntoView({ inline: 'nearest', block: 'nearest' });
    syncViewsFade();
  });

  function preserveEditorOnDockedToggle(e: Event): void {
    if (mobile.marginDocked && mobile.kbOpen && document.activeElement?.closest('.cm-content')) {
      e.preventDefault();
    }
  }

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

  function selectTabletRoom(id: Room): void {
    if (ui.hasViewModal) return;
    mobile.closeLayers();
    onroom(id);
  }
</script>

{#snippet saveSyncStatus()}
  {#if active}
    {#if active.save === 'unsaved' && !active.orphan}
      {@const hint = `${t(SAVE_LABEL.unsaved)} — ${t(SAVE_HINT[active.error ?? 'locked'])} ${t('save.retry')}`}
      <button
        type="button"
        class="m-save m-save-retry"
        data-state="unsaved"
        data-testid="save-state"
        data-error={active.error ?? undefined}
        tabindex={sheetOpen || timelineDetailOnly ? -1 : undefined}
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
{/snippet}

<nav class="m-spine" class:tablet={isTablet} class:typing={showTypingBar} class:duo-kb-tight={duoKbTight} aria-label={t('nav.rooms')} data-testid="mobile-spine" data-mode="bar" inert={spineInert}>
  <div class="m-grp" inert={timelineDetailOnly}>
    <button
      type="button"
      class="m-btn labeled"
      class:on={mobile.contentsOpen}
      tabindex={sheetOpen || timelineDetailOnly ? -1 : undefined}
      aria-label={t('binder.contents')}
      aria-expanded={mobile.contentsOpen}
      aria-controls="contents"
      data-testid="contents-toggle"
      onclick={() => {
        if (ui.hasViewModal) return;
        if (mobile.contentsOpen) mobile.closeContents();
        else mobile.openContents('manuscript');
      }}
    >
      <Icon name="binder" size={16} />
      <span class="m-lbl" aria-hidden="true">{t('nav.contents')}</span>
    </button>
    {#if !isTablet && !showTypingBar}
      <button
        type="button"
        class="m-btn labeled m-room-btn"
        class:on={mobile.roomMenuOpen}
        class:room-here={!mobile.notYetView && !duoKbBar}
        tabindex={sheetOpen || timelineDetailOnly ? -1 : undefined}
        aria-label={`${t(activeRoomMeta.label)} — ${t('mobile.roomSwitch')}`}
        aria-haspopup="dialog"
        aria-expanded={mobile.roomMenuOpen}
        data-testid="mobile-room-toggle"
        onclick={toggleRoomMenu}
      >
        <Icon name={activeRoomMeta.icon} size={16} />
        <span class="m-lbl m-room-lbl" aria-hidden="true">
          <span class="m-lbl-txt">{t(activeRoomMeta.label)}</span>
          <Icon name="chev" size={8} />
        </span>
      </button>
    {/if}
  </div>

  {#if isTablet}
    <div
      class="m-views"
      class:fade-l={viewsFadeL}
      class:fade-r={viewsFadeR}
      bind:this={viewsEl}
      onscroll={syncViewsFade}
      role="group"
      aria-label={t('view.switch')}
      data-testid="tablet-spine-views"
      inert={timelineDetailOnly}
    >
      {#each TABLET_VIEWS as v (v.id)}
        <button
          type="button"
          class="m-vw"
          class:on={room === v.id && !mobile.notYetView}
          tabindex={sheetOpen || timelineDetailOnly ? -1 : undefined}
          aria-current={room === v.id && !mobile.notYetView ? 'page' : undefined}
          data-testid="view-tab-{v.id}"
          onclick={() => selectTabletRoom(v.id)}
        >
          {t(v.label)}
        </button>
      {/each}
    </div>
  {/if}

  {#if !duoKbBar}
    <div class="m-mid" inert={sheetOpen || timelineDetailOnly}>
      <div class="m-status-row">
        {@render saveSyncStatus()}
      </div>
      {#if settings.showTargets && inWrite}
        {@const when = stats.sessionWhen}
        {@const idx = when ? sessionDisplay.lastIndexOf(when) : -1}
        <div class="m-bar" aria-hidden="true"><span style:width="{progressPct}%"></span></div>
        <span class="m-sess" data-testid="mobile-session-count">
          {#if idx > 0}
            <span class="m-sess-num">{sessionDisplay.slice(0, idx)}</span><span class="m-sess-when">{when}</span>
          {:else}
            {sessionDisplay}
          {/if}
        </span>
      {/if}
    </div>
  {/if}

  <div class="m-grp">
    {#if showTypingBar || (isTablet && typingProse)}
      <button
        type="button"
        class="m-btn labeled"
        disabled={!canUndo}
        tabindex={sheetOpen || timelineDetailOnly ? -1 : undefined}
        aria-label={t('mobile.undo')}
        data-testid="mobile-undo"
        onpointerdown={(e) => e.preventDefault()}
        onmousedown={(e) => e.preventDefault()}
        onclick={onundo}
      >
        <Icon name="undo" size={16} />
        <span class="m-lbl" aria-hidden="true">{t('mobile.undo')}</span>
      </button>
      <button
        type="button"
        class="m-btn labeled"
        disabled={!canRedo}
        tabindex={sheetOpen || timelineDetailOnly ? -1 : undefined}
        aria-label={t('mobile.redo')}
        data-testid="mobile-redo"
        onpointerdown={(e) => e.preventDefault()}
        onmousedown={(e) => e.preventDefault()}
        onclick={onredo}
      >
        <Icon name="redo" size={16} />
        <span class="m-lbl" aria-hidden="true">{t('mobile.redo')}</span>
      </button>
    {:else if inWrite}
      <button
        type="button"
        class="m-btn labeled"
        inert={timelineDetailOnly}
        tabindex={sheetOpen || timelineDetailOnly ? -1 : undefined}
        aria-label={t('focus.label')}
        aria-pressed={ui.focus}
        data-testid="focus-toggle"
        onclick={() => !ui.hasViewModal && onfocus()}
      >
        <Icon name="focus" size={16} />
        <span class="m-lbl" aria-hidden="true">{t('nav.focus')}</span>
      </button>
    {:else if !isTablet}
      <button
        type="button"
        class="m-btn labeled"
        inert={timelineDetailOnly}
        tabindex={sheetOpen || timelineDetailOnly ? -1 : undefined}
        aria-label={t('mobile.returnWrite')}
        data-testid="mobile-return-write"
        onclick={returnToWrite}
      >
        <Icon name="pen" size={16} />
        <span class="m-lbl" aria-hidden="true">{t('mobile.returnWrite')}</span>
      </button>
    {/if}
    {#if showMarginBtn}
      <button
        type="button"
        class="m-btn labeled"
        class:on={inTimeline ? ui.timelineSheet : mobile.marginOpen}
        disabled={marginDisabled}
        tabindex={sheetOpen ? -1 : undefined}
        aria-label={inTimeline ? t('margin.details') : t('margin.header')}
        aria-expanded={inTimeline ? ui.timelineSheet : mobile.marginOpen}
        data-testid="mobile-margin-toggle"
        onpointerdown={preserveEditorOnDockedToggle}
        onmousedown={preserveEditorOnDockedToggle}
        onclick={ontoggleMargin}
      >
        <Icon name="aside" size={16} />
        <span class="m-lbl" aria-hidden="true">{inTimeline ? t('margin.details') : t('margin.header')}</span>
        {#if hasComment && !marginDisabled && inWrite}
          <span class="m-dot" aria-hidden="true" data-testid="mobile-margin-dot"></span>
        {/if}
      </button>
    {/if}
  </div>
</nav>

{#if duoKbBar}
  <div class="m-duo-kb-bar" class:tight={duoKbTight} inert={spineInert || sheetOpen || timelineDetailOnly} data-testid="duo-kb-status">
    <div class="m-duo-kb-meta">
      <div class="m-status-row">
        {@render saveSyncStatus()}
      </div>
      {#if duoKbTight && settings.showTargets && inWrite}
        <span class="m-sess" data-testid="mobile-session-count">{sessionDisplay}</span>
      {/if}
    </div>
    {#if duoKbTight}
      <div class="m-duo-kb-acts">
        <button
          type="button"
          class="m-btn"
          tabindex={sheetOpen || timelineDetailOnly ? -1 : undefined}
          aria-label={t('focus.label')}
          aria-pressed={ui.focus}
          data-testid="duo-kb-focus-toggle"
          onclick={() => !ui.hasViewModal && onfocus()}
        >
          <Icon name="focus" size={18} />
        </button>
      </div>
    {:else if editorFocused && inWrite}
      <div class="m-duo-kb-acts">
        <button
          type="button"
          class="m-btn"
          disabled={!canUndo}
          tabindex={sheetOpen || timelineDetailOnly ? -1 : undefined}
          aria-label={t('mobile.undo')}
          data-testid="mobile-undo"
          onpointerdown={(e) => e.preventDefault()}
          onclick={onundo}
        >
          <Icon name="undo" size={16} />
        </button>
        <button
          type="button"
          class="m-btn"
          disabled={!canRedo}
          tabindex={sheetOpen || timelineDetailOnly ? -1 : undefined}
          aria-label={t('mobile.redo')}
          data-testid="mobile-redo"
          onpointerdown={(e) => e.preventDefault()}
          onclick={onredo}
        >
          <Icon name="redo" size={16} />
        </button>
      </div>
    {:else if settings.showTargets && inWrite}
      <span class="m-sess" data-testid="mobile-session-count">{sessionDisplay}</span>
    {/if}
  </div>
{/if}

<style>
  .m-spine {
    position: fixed;
    left: 0;
    right: 0;
    bottom: var(--kb, 0px);
    height: calc(var(--mobile-spine-h, 56px) + var(--safe-bottom-eff, 0px));
    box-sizing: border-box;
    z-index: 26;
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    align-items: center;
    gap: 6px;
    padding: 0 calc(6px + var(--safe-right, 0px)) var(--safe-bottom-eff, 0px) calc(6px + var(--safe-left, 0px));
    background: var(--bg-rail);
    border-top: 0;
    box-shadow: inset 0 1px 0 var(--line-soft);
    user-select: none;
  }
  .m-spine > .m-grp:first-child {
    justify-self: start;
  }
  .m-spine > .m-mid {
    justify-self: center;
    max-width: 100%;
  }
  .m-spine > .m-grp:last-child {
    justify-self: end;
  }
  .m-spine.tablet {
    display: flex;
    justify-content: space-between;
    height: calc(var(--mobile-spine-h, 64px) + var(--safe-bottom-eff, 0px));
    padding: 0 calc(14px + var(--safe-right, 0px)) var(--safe-bottom-eff, 0px) calc(14px + var(--safe-left, 0px));
    gap: 10px;
  }
  .m-grp {
    display: flex;
    align-items: center;
    gap: 2px;
    flex: none;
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
    padding: 2px 4px;
    position: relative;
    color: var(--ink-2);
    flex: none;
    -webkit-tap-highlight-color: transparent;
  }
  .m-btn.labeled {
    width: 52px;
    height: 52px;
    padding: 2px 2px;
  }
  .m-spine.tablet .m-btn.labeled {
    width: auto;
    min-width: 48px;
    padding: 2px 5px;
  }
  .m-btn:disabled {
    opacity: 0.36;
  }
  .m-lbl {
    font-size: 11px;
    line-height: 1.05;
    letter-spacing: 0.005em;
    color: var(--ink-3);
    white-space: nowrap;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .m-room-lbl {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 1px;
  }
  .m-lbl-txt {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .m-room-lbl :global(svg) {
    transform: rotate(-90deg);
    flex: none;
    opacity: 0.7;
  }
  .m-btn.room-here {
    color: var(--ink);
  }
  .m-btn.room-here .m-lbl {
    color: var(--ink);
  }
  .m-btn.on {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .m-btn.on .m-lbl {
    color: var(--ink-2);
  }
  .m-spine .m-btn.on::after,
  .m-spine .m-btn.room-here::after {
    content: '';
    position: absolute;
    left: 10px;
    right: 10px;
    top: 1px;
    height: 2px;
    border-radius: 0 0 2px 2px;
    background: var(--akari);
  }
  .m-spine.tablet .m-btn.labeled.on::after {
    top: calc((var(--mobile-spine-h, 64px) - 52px) / -2 + 1px);
  }
  .m-spine:has(.m-btn.room-here) .m-btn.on:not(.room-here)::after,
  .m-spine.tablet:has(.m-vw.on) .m-btn.on::after {
    display: none;
  }
  .m-dot {
    position: absolute;
    top: 7px;
    right: 7px;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--shu);
  }
  .m-mid {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 2px;
    overflow: visible;
  }
  .m-spine.tablet .m-mid {
    flex: 0 0 auto;
    min-width: max-content;
    align-items: flex-end;
    padding-right: 4px;
  }
  .m-status-row {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    min-width: 0;
    max-width: 100%;
    height: 18px;
    min-height: 18px;
  }
  .m-status-row :global([data-testid='sync-state']) {
    position: relative;
    z-index: 2;
    margin-left: 0;
    min-width: 0;
    max-width: 100%;
    padding: 0;
    gap: 4px;
    font-size: 12px;
    line-height: 18px;
    min-height: 18px;
    height: 18px;
    display: inline-flex;
    align-items: center;
    overflow: visible;
  }
  .m-status-row :global([data-testid='sync-state'] span) {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .m-status-row :global([data-testid='sync-state'][data-kind='synced'] i) {
    display: none;
  }
  .m-status-row :global([data-testid='sync-state'][data-kind='synced'])::before {
    content: '·';
    color: var(--ink-3);
    margin-right: 1px;
    line-height: 18px;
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
    min-width: 0;
    max-width: 100%;
    overflow: hidden;
  }
  .m-save span {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .m-save i {
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: transparent;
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
    overflow: visible;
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
  .m-bar {
    width: 104px;
    max-width: 100%;
    height: 1px;
    border-radius: 2px;
    background: color-mix(in oklch, var(--ink-3) 40%, transparent);
    overflow: visible;
    position: relative;
    pointer-events: none;
  }
  .m-bar span {
    display: block;
    height: 2px;
    margin-top: -0.5px;
    border-radius: 2px;
    background: var(--akari);
  }
  .m-sess {
    font-size: 12px;
    color: var(--ink-3);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 100%;
    font-variant-numeric: tabular-nums;
    pointer-events: none;
  }
  .m-views {
    display: flex;
    align-items: center;
    align-self: stretch;
    gap: 4px;
    flex: 1 1 0;
    min-width: 0;
    overflow-x: auto;
    scrollbar-width: none;
  }
  .m-views::-webkit-scrollbar {
    display: none;
  }
  .m-views.fade-r {
    mask-image: linear-gradient(90deg, #000 calc(100% - 20px), transparent);
    -webkit-mask-image: linear-gradient(90deg, #000 calc(100% - 20px), transparent);
  }
  .m-views.fade-l {
    mask-image: linear-gradient(90deg, transparent, #000 20px);
    -webkit-mask-image: linear-gradient(90deg, transparent, #000 20px);
  }
  .m-views.fade-l.fade-r {
    mask-image: linear-gradient(90deg, transparent, #000 20px, #000 calc(100% - 20px), transparent);
    -webkit-mask-image: linear-gradient(90deg, transparent, #000 20px, #000 calc(100% - 20px), transparent);
  }
  .m-vw {
    flex: none;
    height: 100%;
    min-width: 44px;
    min-height: 44px;
    padding: 0 10px;
    border-radius: var(--radius-lg);
    font-size: 14px;
    color: var(--ink-3);
    position: relative;
    white-space: nowrap;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }
  .m-vw.on {
    color: var(--ink);
  }
  .m-vw.on::after {
    content: '';
    position: absolute;
    left: 10px;
    right: 10px;
    top: 2px;
    height: 2px;
    border-radius: 2px;
    background: var(--akari);
  }
  @media (max-width: 400px) {
    .m-spine {
      gap: 4px;
      padding: 0 calc(4px + var(--safe-right, 0px)) var(--safe-bottom-eff, 0px) calc(4px + var(--safe-left, 0px));
    }
    .m-grp {
      gap: 0;
    }
  }
  @media (max-width: 390px) {
    .m-status-row:has(:global([data-testid='sync-state'])) {
      flex-direction: column;
      height: auto;
      min-height: 0;
      gap: 0;
    }
    .m-status-row:has(:global([data-testid='sync-state'])) .m-save,
    .m-status-row:has(:global([data-testid='sync-state'])) :global([data-testid='sync-state']) {
      font-size: 11px;
      line-height: 14px;
      height: 14px;
      min-height: 14px;
    }
    .m-status-row:has(:global([data-testid='sync-state'])) .m-save-retry::after {
      inset: -30px -8px 0 -8px;
    }
    .m-status-row:has(:global([data-testid='sync-state'])) :global([data-testid='sync-state'][data-kind='synced'])::before {
      display: none;
    }
  }
  @media (max-width: 359px) {
    .m-spine:not(.tablet) .m-btn.labeled {
      width: 48px;
      padding: 2px 0;
    }
  }
  @media (max-width: 860px) {
    .m-spine.tablet {
      padding: 0 calc(10px + var(--safe-right, 0px)) var(--safe-bottom-eff, 0px) calc(10px + var(--safe-left, 0px));
      gap: 6px;
    }
    .m-views {
      gap: 2px;
    }
    .m-vw {
      padding: 0 8px;
      font-size: 13.5px;
    }
    .m-vw.on::after {
      left: 8px;
      right: 8px;
    }
    .m-spine.tablet .m-mid {
      padding-right: 0;
    }
    .m-spine.tablet .m-sess {
      font-size: 11px;
    }
  }
  @media (max-width: 780px) {
    :global(html[data-platform='ios']) .m-spine.tablet {
      display: grid;
      grid-template-columns: auto minmax(0, 1fr) auto;
      grid-template-rows: 24px 44px;
      row-gap: 0;
      column-gap: 6px;
      align-items: center;
      padding: 0 calc(10px + var(--safe-right, 0px)) var(--safe-bottom-eff, 0px) calc(10px + var(--safe-left, 0px));
    }
    :global(html[data-platform='ios']) .m-spine.tablet > .m-mid {
      grid-column: 1 / -1;
      grid-row: 1;
      flex: none;
      flex-direction: row;
      align-items: center;
      justify-content: center;
      gap: 10px;
      height: 24px;
      padding: 0;
      box-shadow: inset 0 -1px 0 color-mix(in oklch, var(--line-soft) 60%, transparent);
    }
    :global(html[data-platform='ios']) .m-spine.tablet > .m-grp:first-child {
      grid-column: 1;
      grid-row: 2;
    }
    :global(html[data-platform='ios']) .m-spine.tablet > .m-views {
      grid-column: 2;
      grid-row: 2;
      height: 44px;
      justify-content: safe center;
      gap: 2px;
    }
    :global(html[data-platform='ios']) .m-spine.tablet > .m-grp:last-child {
      grid-column: 3;
      grid-row: 2;
    }
    :global(html[data-platform='ios']) .m-spine.tablet .m-bar {
      width: 72px;
      flex: none;
    }
    :global(html[data-platform='ios']) .m-spine.tablet .m-sess {
      font-size: 11px;
      line-height: 18px;
    }
    :global(html[data-platform='ios']) .m-spine.tablet .m-btn.labeled {
      height: 44px;
    }
    :global(html[data-platform='ios']) .m-spine.tablet .m-btn.on::after {
      top: 2px;
    }
  }
  :global(html[data-platform='ios']) .m-spine:has(:global([data-testid='sync-state'])) {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    grid-template-rows: 44px 44px;
    row-gap: 0;
    column-gap: 6px;
    align-items: center;
  }
  :global(html[data-platform='ios']) .m-spine:has(:global([data-testid='sync-state'])) > .m-mid {
    grid-column: 1 / -1;
    grid-row: 1;
    flex: none;
    flex-direction: row;
    align-items: center;
    justify-content: center;
    gap: 10px;
    height: 44px;
    padding: 0;
    box-shadow: inset 0 -1px 0 color-mix(in oklch, var(--line-soft) 60%, transparent);
  }
  :global(html[data-platform='ios']) .m-spine:has(:global([data-testid='sync-state'])) > .m-grp:first-child {
    grid-column: 1;
    grid-row: 2;
  }
  :global(html[data-platform='ios']) .m-spine:has(:global([data-testid='sync-state'])) > .m-views {
    grid-column: 2;
    grid-row: 2;
    height: 44px;
    justify-content: safe center;
  }
  :global(html[data-platform='ios']) .m-spine:has(:global([data-testid='sync-state'])) > .m-grp:last-child {
    grid-column: 3;
    grid-row: 2;
  }
  :global(html[data-platform='ios']) .m-spine:has(:global([data-testid='sync-state'])) .m-status-row {
    height: 44px;
    min-height: 44px;
    flex: 0 0 auto;
  }
  :global(html[data-platform='ios']) .m-spine:has(:global([data-testid='sync-state'])) .m-status-row :global([data-testid='sync-state']) {
    min-width: 44px;
    min-height: 44px;
    height: 44px;
    line-height: 44px;
    justify-content: center;
  }
  :global(html[data-platform='ios']) .m-spine:has(:global([data-testid='sync-state'])) .m-bar {
    width: min(72px, 14vw);
    min-width: 24px;
    flex: 0 1 72px;
  }
  :global(html[data-platform='ios']) .m-spine:has(:global([data-testid='sync-state'])) .m-sess {
    font-size: 11px;
    line-height: 18px;
    flex: 0 1 auto;
  }
  :global(html[data-platform='ios']) .m-spine:has(:global([data-testid='sync-state'])) .m-btn.labeled {
    height: 44px;
  }
  :global(html[data-platform='ios']) .m-spine:has(:global([data-testid='sync-state'])) .m-btn.on::after {
    top: 2px;
  }
  @media (max-width: 460px) {
    :global(html[data-platform='ios']) .m-spine:has(:global([data-testid='sync-state'])) > .m-mid {
      gap: 8px;
    }
    :global(html[data-platform='ios']) .m-spine:has(:global([data-testid='sync-state'])) .m-bar {
      width: 32px;
      flex: 0 1 32px;
    }
  }
  @media (max-width: 740px) {
    .m-spine.tablet {
      padding: 0 calc(8px + var(--safe-right, 0px)) var(--safe-bottom-eff, 0px) calc(8px + var(--safe-left, 0px));
      column-gap: 4px;
    }
    .m-spine.tablet > .m-views {
      gap: 1px;
    }
    .m-vw {
      padding: 0 7px;
      font-size: 12.5px;
    }
    .m-vw.on::after {
      left: 7px;
      right: 7px;
    }
  }
  :global(html[data-platform='ios'][data-mobile-form='phone']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-spine[data-mode='bar'],
  :global(html[data-platform='ios'][data-mobile-form='phone']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-spine[data-mode='bar']:has(:global([data-testid='sync-state'])) {
    top: calc(var(--duo-rail-top, 174px) + 6px);
    bottom: var(--kb, 0px);
    height: auto;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    padding-top: 10px;
    padding-bottom: calc(8px + var(--safe-bottom-eff, 0px));
    background: var(--bg);
    overflow-y: auto;
    scrollbar-width: none;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-spine[data-mode='bar'] .m-lbl {
    display: none;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-spine[data-mode='bar'] .m-btn.labeled {
    height: 44px;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone'][data-duo-rail='trailing']) .m-spine[data-mode='bar'] {
    left: auto;
    right: 0;
    width: var(--duo-rail-w, var(--safe-right, 84px));
    padding-right: 12px;
    padding-left: 0;
    box-shadow: inset 1px 0 0 var(--line-soft);
  }
  :global(html[data-platform='ios'][data-mobile-form='phone'][data-duo-rail='leading']) .m-spine[data-mode='bar'] {
    left: 0;
    right: auto;
    width: var(--duo-rail-w, var(--safe-left, 84px));
    padding-left: 12px;
    padding-right: 0;
    box-shadow: inset -1px 0 0 var(--line-soft);
  }
  :global(html[data-platform='ios'][data-mobile-form='phone']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-spine[data-mode='bar']::-webkit-scrollbar {
    display: none;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-spine[data-mode='bar'] > .m-grp {
    flex-direction: column;
    gap: 4px;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-spine[data-mode='bar'] > .m-mid,
  :global(html[data-platform='ios'][data-mobile-form='phone']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-spine[data-mode='bar']:has(:global([data-testid='sync-state'])) > .m-mid {
    flex: 0 1 auto;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    width: 100%;
    height: auto;
    padding: 4px 2px;
    gap: 5px;
    box-shadow: none;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-spine[data-mode='bar'] .m-status-row {
    flex-direction: column;
    height: auto;
    min-height: 0;
    width: 100%;
    gap: 4px;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-spine[data-mode='bar'] .m-status-row :global([data-testid='sync-state']) {
    min-width: 44px;
    min-height: 44px;
    height: auto;
    max-width: 72px;
    margin-left: 0;
    padding: 4px 2px;
    flex-direction: column;
    justify-content: center;
    gap: 3px;
    font-size: 11px;
    line-height: 1.2;
    white-space: normal;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-spine[data-mode='bar'] .m-status-row :global([data-testid='sync-state'] .txt) {
    max-width: 62px;
    white-space: normal;
    text-align: center;
    overflow-wrap: anywhere;
    hyphens: auto;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-spine[data-mode='bar'] .m-status-row :global([data-testid='sync-state'][data-kind='synced'])::before {
    display: none;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-spine[data-mode='bar'] .m-status-row :global([data-testid='sync-state'][data-kind='synced'] i) {
    display: block;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-spine[data-mode='bar'] .m-save {
    font-size: 11px;
    line-height: 1.2;
    height: auto;
    max-width: 72px;
    flex-direction: column;
    white-space: normal;
    text-wrap: balance;
    text-align: center;
    justify-content: center;
    gap: 3px;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-spine[data-mode='bar'] .m-save i {
    flex: none;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-spine[data-mode='bar'] .m-bar {
    width: 34px;
    flex: none;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-spine[data-mode='bar'] .m-sess {
    font-size: 11px;
    line-height: 1.2;
    white-space: normal;
    text-align: center;
    max-width: 72px;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-spine[data-mode='bar'] .m-sess-num {
    display: block;
    white-space: normal;
    text-wrap: balance;
    max-width: 100%;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-spine[data-mode='bar'] .m-sess-when {
    display: block;
    white-space: nowrap;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone'][data-duo-rail='trailing']) .m-spine[data-mode='bar'] .m-btn.on::after,
  :global(html[data-platform='ios'][data-mobile-form='phone'][data-duo-rail='trailing']) .m-spine[data-mode='bar'] .m-btn.room-here::after {
    top: 10px;
    bottom: 10px;
    left: 0;
    right: auto;
    width: 2px;
    height: auto;
    border-radius: 0 2px 2px 0;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone'][data-duo-rail='leading']) .m-spine[data-mode='bar'] .m-btn.on::after,
  :global(html[data-platform='ios'][data-mobile-form='phone'][data-duo-rail='leading']) .m-spine[data-mode='bar'] .m-btn.room-here::after {
    top: 10px;
    bottom: 10px;
    left: auto;
    right: 0;
    width: 2px;
    height: auto;
    border-radius: 2px 0 0 2px;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone'][data-kb='open']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-spine[data-mode='bar'],
  :global(html[data-platform='ios'][data-mobile-form='phone'][data-kb='open']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-spine[data-mode='bar']:has(:global([data-testid='sync-state'])) {
    justify-content: safe center;
    gap: 12px;
    padding-top: 4px;
    padding-bottom: 4px;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone'][data-kb='open']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-spine[data-mode='bar'] > .m-grp {
    gap: 2px;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone'][data-kb='open']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-spine[data-mode='bar'] [data-testid='mobile-room-toggle'] {
    display: none;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone'][data-kb='open']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-spine[data-mode='bar'] > .m-mid,
  :global(html[data-platform='ios'][data-mobile-form='phone'][data-kb='open']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-spine[data-mode='bar']:has(:global([data-testid='sync-state'])) > .m-mid {
    display: none;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone'][data-kb='open']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-spine[data-mode='bar'].duo-kb-tight {
    justify-content: space-between;
    gap: 4px;
    padding-top: 10px;
    padding-bottom: 0;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone'][data-kb='open']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-spine[data-mode='bar'].duo-kb-tight [data-testid='focus-toggle'] {
    display: none;
  }
  .m-duo-kb-bar {
    display: none;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone'][data-kb='open']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-duo-kb-bar {
    position: fixed;
    bottom: var(--kb, 0px);
    height: 44px;
    z-index: 26;
    display: flex;
    flex-direction: row;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 0 12px 0 14px;
    background: var(--bg);
    box-shadow: inset 0 1px 0 var(--line-soft);
    user-select: none;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone'][data-kb='open']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-duo-kb-bar.tight {
    padding: 0 6px 0 14px;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone'][data-kb='open'][data-duo-rail='trailing']) .m-duo-kb-bar {
    left: var(--safe-left, 0px);
    right: var(--duo-rail-w, var(--safe-right, 84px));
  }
  :global(html[data-platform='ios'][data-mobile-form='phone'][data-kb='open'][data-duo-rail='leading']) .m-duo-kb-bar {
    left: var(--duo-rail-w, var(--safe-left, 84px));
    right: var(--safe-right, 0px);
  }
  .m-duo-kb-meta {
    display: flex;
    align-items: center;
    min-width: 0;
    flex: 1 1 auto;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone'][data-kb='open']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-duo-kb-bar.tight .m-duo-kb-meta {
    flex-direction: column;
    align-items: flex-start;
    justify-content: center;
    height: 44px;
    gap: 1px;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone'][data-kb='open']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-duo-kb-bar .m-status-row {
    flex-direction: row;
    align-items: center;
    justify-content: flex-start;
    width: auto;
    min-width: 0;
    max-width: 100%;
    height: 44px;
    gap: 6px;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone'][data-kb='open']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-duo-kb-bar.tight .m-status-row {
    height: 18px;
    min-height: 18px;
    overflow: visible;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone'][data-kb='open']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-duo-kb-bar .m-status-row :global([data-testid='sync-state']) {
    flex-direction: row;
    min-width: 44px;
    min-height: 44px;
    height: 44px;
    max-width: 170px;
    padding: 0 4px 0 0;
    margin-left: 0;
    font-size: 12px;
    gap: 6px;
    justify-content: flex-start;
    overflow: hidden;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone'][data-kb='open']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-duo-kb-bar.tight .m-status-row :global([data-testid='sync-state']) {
    align-self: flex-start;
    margin-top: -5px;
    padding: 5px 4px 21px 0;
    font-size: 11.5px;
    line-height: 18px;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone'][data-kb='open']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-duo-kb-bar .m-status-row :global([data-testid='sync-state'][data-kind='synced'])::before {
    margin-right: 0;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone'][data-kb='open']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-duo-kb-bar .m-status-row :global([data-testid='sync-state'] .txt) {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone'][data-kb='open']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-duo-kb-bar .m-save {
    font-size: 12px;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone'][data-kb='open']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-duo-kb-bar.tight .m-save {
    font-size: 11.5px;
    line-height: 18px;
    height: 18px;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone'][data-kb='open']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-duo-kb-bar .m-sess {
    max-width: none;
    white-space: nowrap;
    font-size: 11.5px;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone'][data-kb='open']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-duo-kb-bar.tight .m-sess {
    max-width: 100%;
    font-size: 11px;
    line-height: 15px;
  }
  .m-duo-kb-acts {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    flex: none;
  }
</style>
