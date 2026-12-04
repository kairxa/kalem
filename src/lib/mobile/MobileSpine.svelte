<script lang="ts">
  import { onMount, type Component } from 'svelte';
  import { editorView } from '../editor/codemirror';
  import { activeFormats } from '../editor/format';
  import { bubbleGroups, formatItems, itemEnabled, itemLabel, type FormatItem } from '../editor/formatItems';
  import { onViewUpdate } from '../editor/viewUpdates';
  import { t, type MessageKey } from '../i18n';
  import { editorSession, SAVE_HINT } from '../stores/editorSession.svelte';
  import { notes } from '../stores/notes.svelte';
  import { project } from '../stores/project.svelte';
  import { settings } from '../stores/settings.svelte';
  import { stats } from '../stores/stats.svelte';
  import { timeline } from '../stores/timeline.svelte';
  import { ui, type TabView } from '../stores/ui.svelte';
  import Glyph from '../components/format/Glyph.svelte';
  import { openThesaurusPopover } from '../components/format/open';
  import Icon from '../components/ui/Icon.svelte';
  import IconTile from '../components/ui/IconTile.svelte';
  import { mobile } from './hooks.svelte';

  let {
    syncPill = null,
    onfocus,
    onview,
  }: {
    syncPill?: Component | null;
    onfocus: () => void;
    onview: (view: TabView) => void;
  } = $props();

  const SAVE_LABEL: Record<string, MessageKey> = {
    saved: 'save.saved',
    dirty: 'save.dirty',
    saving: 'save.saving',
    unsaved: 'save.unsaved',
  };

  const active = $derived(editorSession.active);
  const hasComment = $derived(notes.comments.length > 0);
  const progressPct = $derived(Math.min(100, Math.round((stats.sessionProgress ?? 0) * 100)));
  const turned = $derived(mobile.hasSelection && ui.view === 'write' && !mobile.contentsOpen && !mobile.marginOpen && !mobile.commentComposer && !mobile.codexCard);
  const isLand = $derived(mobile.form === 'phone-land');
  const isTablet = $derived(mobile.form === 'tablet');
  const timelineDetailOnly = $derived(
    mobile.form === 'phone' && ui.view === 'timeline' && ui.timelineSheet && !timeline.sheet && ui.viewModalCount === 1,
  );
  const spineInert = $derived(!!mobile.commentComposer || !!mobile.codexCard || (ui.hasViewModal && !(timelineDetailOnly && !isLand)));
  const sheetOpen = $derived(mobile.contentsOpen || mobile.marginOpen);
  const reanchoringDraft = $derived(mobile.getDraftById(mobile.reanchoringDraftId));
  let formatTick = $state(0);
  let moreBtn = $state<HTMLButtonElement>();

  $effect(() => {
    if (!turned && mobile.formatMoreOpen) {
      mobile.formatMoreOpen = false;
    }
  });

  onMount(() => {
    return onViewUpdate((u) => {
      if (turned && (u.docChanged || u.selectionSet)) formatTick += 1;
    });
  });

  const TABLET_VIEWS: { id: 'write' | 'corkboard' | 'outliner' | 'plot' | 'names' | 'plan' | 'timeline' | 'history'; label: MessageKey }[] = [
    { id: 'write', label: 'view.write' },
    { id: 'corkboard', label: 'view.corkboard' },
    { id: 'outliner', label: 'view.outliner' },
    { id: 'plot', label: 'view.plot' },
    { id: 'names', label: 'names.title' },
    { id: 'plan', label: 'plan.title' },
    { id: 'timeline', label: 'timeline.title' },
    { id: 'history', label: 'view.history' },
  ];

  const allItems = $derived(turned ? bubbleGroups().flat().filter((item) => item.group !== 'extension') : []);
  const thesaurusItem = $derived(turned ? formatItems().find((item) => item.id === 'thesaurus') : undefined);
  const landItems = $derived(thesaurusItem ? [...allItems, thesaurusItem] : allItems);
  const overflowIds = $derived.by(() => {
    const w = mobile.viewportWidth;
    if (w > 0 && w <= 350) return new Set(['link', 'codex', 'heading', 'quote']);
    if (w > 0 && w <= 420) return new Set(['link', 'codex']);
    return new Set<string>();
  });
  const primaryItems = $derived(
    overflowIds.size ? allItems.filter((item) => !overflowIds.has(item.id)) : allItems,
  );
  const overflowItems = $derived([
    ...(overflowIds.size ? allItems.filter((item) => overflowIds.has(item.id)) : []),
    ...(thesaurusItem ? [thesaurusItem] : []),
  ]);
  const firstNoteIdx = $derived(primaryItems.findIndex((item) => item.id === 'codex' || item.id === 'comment' || item.id === 'footnote'));

  function openTimeline(): void {
    if (ui.hasViewModal) return;
    mobile.closeLayers();
    ui.openTimeline();
  }

  function toggleMargin(): void {
    if (ui.view === 'timeline') {
      if (ui.hasViewModal && !timelineDetailOnly) return;
      ui.timelineSheet = !ui.timelineSheet;
      return;
    }
    if (ui.hasViewModal) return;
    if (mobile.marginOpen) mobile.closeMargin();
    else mobile.openMargin();
  }

  function selectTabletView(id: (typeof TABLET_VIEWS)[number]['id']): void {
    if (ui.hasViewModal) return;
    mobile.closeLayers();
    if (id === 'timeline') {
      ui.openTimeline();
    } else if (id === 'names' || id === 'plan') {
      ui.view = id;
    } else {
      onview(id);
    }
  }

  function runFormat(item: FormatItem): void {
    const wasMore = mobile.formatMoreOpen;
    mobile.formatMoreOpen = false;
    const view = editorView();
    if (!view) return;
    if (item.id === 'comment' || item.id === 'footnote') {
      const sel = view.state.selection.main;
      const docLen = view.state.doc.length;
      const raw = view.state.sliceDoc(sel.from, sel.to);
      const leadWs = raw.length - raw.trimStart().length;
      const trailWs = raw.length - raw.trimEnd().length;
      const from = Math.min(sel.to, sel.from + leadWs);
      const to = Math.max(from, sel.to - trailWs);
      const quote = view.state.sliceDoc(from, to);
      const prefix = view.state.sliceDoc(Math.max(0, from - 24), from);
      const suffix = view.state.sliceDoc(to, Math.min(docLen, to + 24));
      mobile.openCommentComposer(quote, from, to, editorSession.activeId ?? '', item.id, undefined, prefix, suffix);
      return;
    }
    const status = itemEnabled(item, view.state);
    if (!status.ok) return;
    if (item.id === 'thesaurus') {
      openThesaurusPopover(view, false);
      formatTick += 1;
      return;
    }
    item.run(view);
    formatTick += 1;
    if (!item.opens) view.focus();
    else if (wasMore) moreBtn?.focus({ preventScroll: true });
  }

  function isActiveItem(item: FormatItem, _tick: number): boolean {
    const view = editorView();
    if (!view || !item.active) return false;
    return item.active(activeFormats(view.state));
  }

  function isEnabledItem(item: FormatItem, _tick: number): boolean {
    return itemEnabled(item, editorView()?.state).ok;
  }
</script>

{#if project.info}
  {#if reanchoringDraft && ui.view === 'write' && !mobile.commentComposer && !mobile.contentsOpen && !mobile.marginOpen}
    <div
      class="m-reanchor"
      class:phone-land={isLand}
      class:tablet={isTablet}
      class:fn={reanchoringDraft.kind === 'footnote'}
      role="status"
      data-testid="mobile-reanchor-bar"
    >
      <span class="m-reanchor-txt">
        {reanchoringDraft.kind === 'footnote' ? t('mobile.reanchorFootnote') : t('mobile.reanchorComment')}
      </span>
      <button
        type="button"
        class="m-reanchor-cancel"
        data-testid="mobile-reanchor-cancel"
        onclick={() => (mobile.reanchoringDraftId = null)}
      >
        {t('confirm.cancel')}
      </button>
    </div>
  {/if}
  {#if isLand}
    <nav class="m-rail" aria-label={t('binder.contents')} data-testid="mobile-spine" data-mode="rail" inert={spineInert}>
      <div class="m-rail-title">{project.info.title}</div>
      <button
        type="button"
        class="m-btn"
        class:on={mobile.contentsOpen}
        tabindex={sheetOpen ? -1 : undefined}
        aria-label={t('binder.contents')}
        aria-expanded={mobile.contentsOpen}
        aria-controls="contents"
        data-testid="contents-toggle"
        onclick={() => (mobile.contentsOpen ? mobile.closeContents() : mobile.openContents('manuscript'))}
      >
        <Icon name="binder" size={18} />
      </button>
      <button
        type="button"
        class="m-btn"
        class:on={ui.view === 'timeline'}
        tabindex={sheetOpen ? -1 : undefined}
        aria-label={t('timeline.open')}
        aria-current={ui.view === 'timeline' ? 'page' : undefined}
        data-testid="mobile-timeline-toggle"
        onclick={openTimeline}
      >
        <IconTile icon="timeline" tint="akari" size="spine" />
      </button>
      <div class="m-rule"></div>
      <button
        type="button"
        class="m-btn"
        tabindex={sheetOpen ? -1 : undefined}
        aria-label={t('focus.label')}
        aria-pressed={ui.focus}
        data-testid="focus-toggle"
        onclick={onfocus}
      >
        <Icon name="focus" size={18} />
      </button>
    </nav>

    {#if ui.view === 'write'}
      <div class="m-rcluster" data-testid="mobile-right-cluster" inert={spineInert}>
      {#if turned}
        <div class="m-pad" role="toolbar" aria-label={t('format.bubble')} data-testid="mobile-format-bar">
          {#each landItems as item (item.id)}
            <button
              type="button"
              class="m-fmt"
              class:shu={item.id === 'comment'}
              class:on={isActiveItem(item, formatTick)}
              disabled={!isEnabledItem(item, formatTick)}
              aria-label={itemLabel(item)}
              data-testid="mobile-fmt-{item.id}"
              onpointerdown={(e) => e.preventDefault()}
              onclick={() => runFormat(item)}
            >
              {#if item.icon}
                <Icon name={item.icon} size={17} />
              {:else if item.glyph}
                <Glyph name={item.glyph} size={17} />
              {/if}
            </button>
          {/each}
        </div>
      {:else}
        <div class="m-mid">
          {#if active}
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
          {#if syncPill}
            {@const Pill = syncPill}
            <Pill modal={false} />
          {/if}
          {#if settings.showTargets}
            <div class="m-bar" aria-hidden="true"><span style:width="{progressPct}%"></span></div>
            <span class="m-sess" data-testid="mobile-session-count">{stats.sessionText}</span>
          {/if}
        </div>
        <button
          type="button"
          class="m-btn"
          class:on={mobile.marginOpen}
          tabindex={sheetOpen ? -1 : undefined}
          aria-label={t('margin.header')}
          aria-expanded={mobile.marginOpen}
          data-testid="mobile-margin-toggle"
          onclick={() => (mobile.marginOpen ? mobile.closeMargin() : mobile.openMargin())}
        >
          <IconTile icon="aside" tint="aside" size="spine" />
          {#if hasComment}
            <span class="m-dot" aria-hidden="true" data-testid="mobile-margin-dot"></span>
          {/if}
        </button>
      {/if}
      </div>
    {/if}
  {:else if turned}
    <div class="m-spine turned" role="toolbar" aria-label={t('format.bubble')} data-testid="mobile-format-bar" data-mode="format">
      {#each primaryItems as item, idx (item.id)}
        {#if idx > 0 && idx === firstNoteIdx}
          <i class="m-fmt-sep" aria-hidden="true"></i>
        {/if}
        <button
          type="button"
          class="m-fmt"
          class:shu={item.id === 'comment'}
          class:on={isActiveItem(item, formatTick)}
          disabled={!isEnabledItem(item, formatTick)}
          aria-label={itemLabel(item)}
          data-testid="mobile-fmt-{item.id}"
          onpointerdown={(e) => e.preventDefault()}
          onclick={() => runFormat(item)}
        >
          {#if item.icon}
            <Icon name={item.icon} size={17} />
          {:else if item.glyph}
            <Glyph name={item.glyph} size={17} />
          {/if}
        </button>
      {/each}
      {#if overflowItems.length}
        <button
          type="button"
          class="m-fmt"
          class:on={mobile.formatMoreOpen}
          bind:this={moreBtn}
          aria-label={t('mobile.formatMore')}
          aria-expanded={mobile.formatMoreOpen}
          data-testid="mobile-fmt-more"
          onpointerdown={(e) => e.preventDefault()}
          onclick={() => (mobile.formatMoreOpen = !mobile.formatMoreOpen)}
        >
          <Icon name="more" size={17} />
        </button>
      {/if}
    </div>
    {#if mobile.formatMoreOpen && overflowItems.length}
      <div class="m-fmt-pop" role="menu" data-testid="mobile-fmt-overflow">
        {#each overflowItems as item (item.id)}
          <button
            type="button"
            role="menuitem"
            class="m-fmt-item"
            disabled={!isEnabledItem(item, formatTick)}
            data-testid="mobile-fmt-{item.id}"
            onpointerdown={(e) => e.preventDefault()}
            onclick={() => runFormat(item)}
          >
            {#if item.icon}
              <Icon name={item.icon} size={16} />
            {:else if item.glyph}
              <Glyph name={item.glyph} size={16} />
            {/if}
            <span>{itemLabel(item)}</span>
          </button>
        {/each}
      </div>
    {/if}
  {:else}
    <nav class="m-spine" class:tablet={isTablet} aria-label={t('binder.contents')} data-testid="mobile-spine" data-mode="bar" inert={spineInert}>
      <div class="m-grp" inert={timelineDetailOnly}>
        <button
          type="button"
          class="m-btn"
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
          <Icon name="binder" size={18} />
        </button>
        {#if !isTablet}
          <button
            type="button"
            class="m-btn"
            class:on={ui.view === 'timeline'}
            tabindex={sheetOpen || timelineDetailOnly ? -1 : undefined}
            aria-label={t('timeline.open')}
            aria-current={ui.view === 'timeline' ? 'page' : undefined}
            data-testid="mobile-timeline-toggle"
            onclick={openTimeline}
          >
            <IconTile icon="timeline" tint="akari" size="spine" />
          </button>
        {/if}
      </div>

      {#if isTablet}
        <div class="m-views" role="navigation" aria-label={t('view.switch')} data-testid="tablet-spine-views" inert={timelineDetailOnly}>
          {#each TABLET_VIEWS as v (v.id)}
            <button
              type="button"
              class="m-vw"
              class:on={ui.view === v.id && !mobile.notYetView}
              tabindex={sheetOpen || timelineDetailOnly ? -1 : undefined}
              aria-current={ui.view === v.id && !mobile.notYetView ? 'page' : undefined}
              data-testid="view-tab-{v.id}"
              onclick={() => selectTabletView(v.id)}
            >
              {t(v.label)}
            </button>
          {/each}
        </div>
      {/if}

      <div class="m-mid" inert={sheetOpen || timelineDetailOnly}>
        <div class="m-status-row">
          {#if active}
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
          {#if syncPill}
            {@const Pill = syncPill}
            <Pill modal={false} />
          {/if}
        </div>
        {#if settings.showTargets && ui.view === 'write'}
          <div class="m-bar" aria-hidden="true"><span style:width="{progressPct}%"></span></div>
          <span class="m-sess" data-testid="mobile-session-count">{stats.sessionText}</span>
        {/if}
      </div>

      <div class="m-grp">
        <button
          type="button"
          class="m-btn"
          inert={timelineDetailOnly}
          tabindex={sheetOpen || timelineDetailOnly ? -1 : undefined}
          aria-label={t('focus.label')}
          aria-pressed={ui.focus}
          data-testid="focus-toggle"
          onclick={() => !ui.hasViewModal && onfocus()}
        >
          <Icon name="focus" size={18} />
        </button>
        <button
          type="button"
          class="m-btn"
          class:on={ui.view === 'timeline' ? ui.timelineSheet : mobile.marginOpen}
          tabindex={sheetOpen ? -1 : undefined}
          aria-label={t('margin.header')}
          aria-expanded={ui.view === 'timeline' ? ui.timelineSheet : mobile.marginOpen}
          data-testid="mobile-margin-toggle"
          onclick={toggleMargin}
        >
          <IconTile icon="aside" tint="aside" size="spine" />
          {#if hasComment}
            <span class="m-dot" aria-hidden="true" data-testid="mobile-margin-dot"></span>
          {/if}
        </button>
      </div>
    </nav>
  {/if}
{/if}

<style>
  .m-spine {
    position: fixed;
    left: 0;
    right: 0;
    bottom: var(--kb, 0px);
    height: var(--mobile-spine-h, 56px);
    z-index: 26;
    display: grid;
    grid-template-columns: 1fr minmax(0, auto) 1fr;
    align-items: center;
    gap: 6px;
    padding: 0 8px;
    background: var(--bg-rail);
    border-top: 1px solid var(--line-soft);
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
    height: 64px;
    padding: 0 14px;
    gap: 12px;
  }
  .m-spine.turned {
    display: flex;
    justify-content: center;
    gap: 2px;
    padding: 0 6px;
  }
  .m-grp {
    display: flex;
    align-items: center;
    gap: 2px;
    flex: none;
  }
  .m-btn,
  .m-fmt {
    min-width: 44px;
    min-height: 44px;
    border-radius: 10px;
    display: grid;
    place-items: center;
    position: relative;
    color: var(--ink-2);
    flex: none;
    -webkit-tap-highlight-color: transparent;
  }
  .m-btn.on,
  .m-fmt.on {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .m-spine .m-btn.on::after {
    content: '';
    position: absolute;
    left: 10px;
    right: 10px;
    top: calc((var(--mobile-spine-h, 56px) - 44px) / -2 - 1px);
    height: 2px;
    border-radius: 0 0 2px 2px;
    background: var(--akari);
  }
  .m-spine.tablet:has(.m-vw.on) .m-btn.on::after {
    display: none;
  }
  .m-fmt-sep {
    width: 1px;
    height: 22px;
    background: var(--line);
    flex: none;
  }
  .m-fmt.shu {
    color: var(--shu);
  }
  .m-fmt:disabled {
    opacity: 0.35;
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
  .m-rcluster .m-mid {
    align-items: flex-end;
    text-align: right;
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
  .m-reanchor {
    position: fixed;
    left: 12px;
    right: 12px;
    bottom: calc(var(--mobile-spine-h, 56px) + var(--kb, 0px) + 8px);
    z-index: 28;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 0 6px 0 14px;
    min-height: 44px;
    border-radius: 10px;
    border: 1px solid color-mix(in oklch, var(--shu) 50%, var(--line));
    background: var(--bg-drawer);
    box-shadow: 0 10px 28px -14px var(--shadow);
  }
  .m-reanchor.fn {
    border-color: color-mix(in oklch, var(--akari) 50%, var(--line));
  }
  .m-reanchor.phone-land {
    left: 84px;
    right: auto;
    bottom: calc(var(--kb, 0px) + 12px);
    max-width: min(360px, calc(100vw - 260px));
  }
  .m-reanchor.tablet {
    left: 50%;
    right: auto;
    transform: translateX(-50%);
    width: min(420px, calc(100vw - 32px));
    bottom: calc(64px + var(--kb, 0px) + 12px);
  }
  .m-reanchor-txt {
    font-size: 13px;
    color: var(--ink);
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .m-reanchor-cancel {
    flex: none;
    min-height: 44px;
    min-width: 44px;
    padding: 0 10px;
    border-radius: 8px;
    font-size: 13px;
    color: var(--ink-2);
  }
  .m-views {
    display: flex;
    align-items: center;
    gap: 4px;
    flex: 1 1 0;
    min-width: 0;
    overflow-x: auto;
    scrollbar-width: none;
  }
  .m-vw {
    flex: none;
    white-space: nowrap;
    min-height: 44px;
    padding: 0 11px;
    border-radius: 8px;
    font-size: 14px;
    color: var(--ink-3);
    position: relative;
  }
  @media (max-width: 400px) {
    .m-spine {
      gap: 4px;
      padding: 0 4px;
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
    .m-status-row:has(:global([data-testid='sync-state'])) :global([data-testid='sync-state'][data-kind='synced'])::before {
      display: none;
    }
  }
  .m-vw.on {
    color: var(--ink);
  }
  .m-vw.on::after {
    content: '';
    position: absolute;
    left: 10px;
    right: 10px;
    top: calc((64px - 44px) / -2 - 1px);
    height: 2px;
    border-radius: 0 0 2px 2px;
    background: var(--akari);
  }
  .m-fmt-pop {
    position: fixed;
    right: 8px;
    bottom: calc(var(--mobile-spine-h, 56px) + var(--kb, 0px) + 4px);
    z-index: 32;
    background: var(--bg-drawer);
    border: 1px solid var(--line);
    border-radius: 12px 12px 4px 12px;
    padding: 6px;
    box-shadow: 0 14px 32px -16px var(--shadow);
    display: flex;
    flex-direction: column;
    gap: 2px;
    animation: m-pop-up 0.16s var(--ease);
  }
  .m-fmt-item {
    min-height: 44px;
    padding: 0 12px;
    border-radius: 8px;
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 15px;
    color: var(--ink);
    white-space: nowrap;
  }
  .m-rail {
    position: fixed;
    left: 0;
    top: 0;
    bottom: var(--kb, 0px);
    width: 72px;
    z-index: 26;
    background: var(--bg-rail);
    border-right: 1px solid var(--line-soft);
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: flex-end;
    gap: 6px;
    padding: 12px 0;
    user-select: none;
  }
  .m-rail-title {
    margin-bottom: auto;
    writing-mode: vertical-rl;
    transform: rotate(180deg);
    max-height: 45%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-family: var(--serif);
    font-size: 13px;
    color: var(--ink-2);
  }
  :global(html[data-kb='open']) .m-rail {
    justify-content: center;
    gap: 4px;
    padding: 8px 0;
  }
  :global(html[data-kb='open']) .m-rail-title {
    display: none;
  }
  .m-rule {
    width: 24px;
    height: 1px;
    background: var(--line);
    margin: 4px 0;
  }
  .m-rcluster {
    position: fixed;
    right: 12px;
    bottom: calc(var(--kb, 0px) + 12px);
    z-index: 22;
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 8px;
    max-width: 170px;
  }
  .m-pad {
    display: grid;
    grid-template-columns: repeat(3, 44px);
    gap: 4px;
    padding: 6px;
    border-radius: 12px;
    background: var(--bg-rail);
    border: 1px solid var(--line-soft);
  }
  @keyframes m-pop-up {
    from { opacity: 0; transform: translateY(8px); }
  }
  @media (prefers-reduced-motion: reduce) {
    .m-fmt-pop {
      animation: none;
    }
  }
</style>
