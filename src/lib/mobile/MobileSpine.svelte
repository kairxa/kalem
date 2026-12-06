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
  const sheetOpen = $derived(mobile.contentsOpen || (mobile.marginOpen && !mobile.marginDocked));
  const reanchoringDraft = $derived(mobile.getDraftById(mobile.reanchoringDraftId));
  let duoRail = $state(false);
  let duoRailTop = $state(174);
  const duoKbBar = $derived(duoRail && mobile.form === 'phone' && mobile.kbOpen);
  const duoKbTight = $derived(duoKbBar && mobile.viewportHeight > 0 && mobile.viewportHeight - mobile.kbPx - (duoRailTop + 6) < 156);
  let formatTick = $state(0);
  let moreBtn = $state<HTMLButtonElement>();
  let fmtBarEl = $state<HTMLDivElement>();
  let fmtInnerWidth = $state(0);
  let viewsEl = $state<HTMLDivElement>();
  let viewsFadeL = $state(false);
  let viewsFadeR = $state(false);

  function syncFmtWidth(): void {
    const el = fmtBarEl;
    if (!el) {
      fmtInnerWidth = 0;
      return;
    }
    const cs = getComputedStyle(el);
    const padX = (parseFloat(cs.paddingLeft) || 0) + (parseFloat(cs.paddingRight) || 0);
    fmtInnerWidth = Math.max(0, el.clientWidth - padX);
  }

  $effect(() => {
    const el = fmtBarEl;
    if (!el) {
      fmtInnerWidth = 0;
      return;
    }
    syncFmtWidth();
    const ro = typeof ResizeObserver !== 'undefined' ? new ResizeObserver(syncFmtWidth) : null;
    ro?.observe(el);
    return () => ro?.disconnect();
  });

  function syncViewsFade(): void {
    const el = viewsEl;
    if (!el) {
      viewsFadeL = false;
      viewsFadeR = false;
      return;
    }
    const maxScroll = el.scrollWidth - el.clientWidth;
    viewsFadeL = maxScroll > 2 && el.scrollLeft > 2;
    viewsFadeR = maxScroll > 2 && el.scrollLeft < maxScroll - 2;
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
    void ui.view;
    const el = viewsEl;
    if (!el) return;
    el.querySelector<HTMLElement>('.m-vw.on')?.scrollIntoView({ inline: 'nearest', block: 'nearest' });
    syncViewsFade();
  });

  $effect(() => {
    if (!turned && mobile.formatMoreOpen) {
      mobile.formatMoreOpen = false;
    }
  });

  onMount(() => {
    const syncDuoRail = () => {
      const root = document.documentElement;
      const v = root.dataset.duoRail;
      duoRail = root.dataset.platform === 'ios' && (v === 'trailing' || v === 'leading');
      const parsed = parseFloat(getComputedStyle(root).getPropertyValue('--duo-rail-top'));
      duoRailTop = Number.isFinite(parsed) && parsed > 0 ? parsed : 174;
    };
    syncDuoRail();
    const mo = typeof MutationObserver !== 'undefined' ? new MutationObserver(syncDuoRail) : null;
    mo?.observe(document.documentElement, { attributes: true, attributeFilter: ['data-duo-rail', 'data-platform', 'style'] });
    const offView = onViewUpdate((u) => {
      if (turned && (u.docChanged || u.selectionSet)) formatTick += 1;
    });
    return () => {
      mo?.disconnect();
      offView();
    };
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

  const OVERFLOW_PRIORITY = ['link', 'codex', 'quote', 'heading'] as const;

  function formatBarWidth(items: FormatItem[], hasMore: boolean): number {
    const count = items.length + (hasMore ? 1 : 0);
    if (count === 0) return 0;
    const hasNote = items.some((item) => item.id === 'codex' || item.id === 'comment' || item.id === 'footnote');
    const hasMark = items.some((item) => item.id !== 'codex' && item.id !== 'comment' && item.id !== 'footnote');
    return count * 44 + Math.max(0, count - 1) * 2 + (hasNote && hasMark ? 3 : 0);
  }

  const allItems = $derived(turned ? bubbleGroups().flat().filter((item) => item.group !== 'extension') : []);
  const thesaurusItem = $derived(turned ? formatItems().find((item) => item.id === 'thesaurus') : undefined);
  const landItems = $derived(thesaurusItem ? [...allItems, thesaurusItem] : allItems);
  const fmtAvailWidth = $derived(fmtInnerWidth > 0 ? fmtInnerWidth : Math.max(0, mobile.viewportWidth - 12));
  const movedFormatIds = $derived.by(() => {
    const moved = new Set<string>();
    const avail = fmtAvailWidth;
    if (avail <= 0) return moved;
    for (const id of OVERFLOW_PRIORITY) {
      const kept = allItems.filter((item) => !moved.has(item.id));
      const hasMore = moved.size > 0 || !!thesaurusItem;
      if (formatBarWidth(kept, hasMore) <= avail) break;
      if (allItems.some((item) => item.id === id)) moved.add(id);
    }
    return moved;
  });
  const primaryItems = $derived(allItems.filter((item) => !movedFormatIds.has(item.id)));
  const overflowItems = $derived([
    ...allItems.filter((item) => movedFormatIds.has(item.id)),
    ...(thesaurusItem ? [thesaurusItem] : []),
  ]);
  const firstNoteIdx = $derived(primaryItems.findIndex((item) => item.id === 'codex' || item.id === 'comment' || item.id === 'footnote'));

  function openTimeline(): void {
    if (ui.hasViewModal) return;
    mobile.closeLayers();
    ui.openTimeline();
  }

  function preserveEditorOnDockedToggle(e: Event): void {
    if (mobile.marginDocked && mobile.kbOpen && document.activeElement?.closest('.cm-content')) {
      e.preventDefault();
    }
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
    <div class="m-spine turned" bind:this={fmtBarEl} role="toolbar" aria-label={t('format.bubble')} data-testid="mobile-format-bar" data-mode="format">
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
    <nav class="m-spine" class:tablet={isTablet} class:duo-kb-tight={duoKbTight} aria-label={t('binder.contents')} data-testid="mobile-spine" data-mode="bar" inert={spineInert}>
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
            class:on={ui.view === 'timeline' && !mobile.notYetView}
            tabindex={sheetOpen || timelineDetailOnly ? -1 : undefined}
            aria-label={t('timeline.open')}
            aria-current={ui.view === 'timeline' && !mobile.notYetView ? 'page' : undefined}
            data-testid="mobile-timeline-toggle"
            onclick={openTimeline}
          >
            <IconTile icon="timeline" tint="akari" size="spine" />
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
          role="navigation"
          aria-label={t('view.switch')}
          data-testid="tablet-spine-views"
          inert={timelineDetailOnly}
        >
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

      {#if !duoKbBar}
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
            {@const when = stats.sessionWhen}
            {@const idx = when ? stats.sessionText.lastIndexOf(when) : -1}
            <div class="m-bar" aria-hidden="true"><span style:width="{progressPct}%"></span></div>
            <span class="m-sess" data-testid="mobile-session-count">
              {#if idx > 0}
                <span class="m-sess-num">{stats.sessionText.slice(0, idx)}</span><span class="m-sess-when">{when}</span>
              {:else}
                {stats.sessionText}
              {/if}
            </span>
          {/if}
        </div>
      {/if}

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
          onpointerdown={preserveEditorOnDockedToggle}
          onmousedown={preserveEditorOnDockedToggle}
          onclick={toggleMargin}
        >
          <IconTile icon="aside" tint="aside" size="spine" />
          {#if hasComment}
            <span class="m-dot" aria-hidden="true" data-testid="mobile-margin-dot"></span>
          {/if}
        </button>
      </div>
    </nav>
    {#if duoKbBar}
      <div class="m-duo-kb-bar" class:tight={duoKbTight} inert={spineInert || sheetOpen || timelineDetailOnly} data-testid="duo-kb-status">
        <div class="m-duo-kb-meta">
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
          {#if duoKbTight && settings.showTargets && ui.view === 'write'}
            <span class="m-sess" data-testid="mobile-session-count">{stats.sessionText}</span>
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
        {:else if settings.showTargets && ui.view === 'write'}
          <span class="m-sess" data-testid="mobile-session-count">{stats.sessionText}</span>
        {/if}
      </div>
    {/if}
  {/if}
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
    grid-template-columns: 1fr minmax(0, auto) 1fr;
    align-items: center;
    gap: 6px;
    padding: 0 calc(8px + var(--safe-right, 0px)) var(--safe-bottom-eff, 0px) calc(8px + var(--safe-left, 0px));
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
  .m-spine.turned {
    display: flex;
    justify-content: center;
    gap: 2px;
    padding: 0 calc(6px + var(--safe-right, 0px)) var(--safe-bottom-eff, 0px) calc(6px + var(--safe-left, 0px));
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
    top: calc((var(--mobile-spine-h, 56px) - 44px) / -2 + 1px);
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
    left: calc(12px + var(--safe-left, 0px));
    right: calc(12px + var(--safe-right, 0px));
    bottom: calc(var(--mobile-spine-h, 56px) + var(--safe-bottom-eff, 0px) + var(--kb, 0px) + 8px);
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
    left: calc(84px + var(--safe-left, 0px));
    right: auto;
    bottom: calc(var(--kb, 0px) + var(--safe-bottom-eff, 0px) + 12px);
    max-width: min(360px, calc(100vw - 260px - var(--safe-left, 0px) - var(--safe-right, 0px)));
  }
  .m-reanchor.tablet {
    left: 50%;
    right: auto;
    transform: translateX(-50%);
    width: min(420px, calc(100vw - 32px - var(--safe-left, 0px) - var(--safe-right, 0px)));
    bottom: calc(var(--mobile-spine-h, 64px) + var(--safe-bottom-eff, 0px) + var(--kb, 0px) + 12px);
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
    border-radius: 8px;
    font-size: 14px;
    color: var(--ink-3);
    position: relative;
    white-space: nowrap;
    display: inline-flex;
    align-items: center;
    justify-content: center;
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
    top: 2px;
    height: 2px;
    border-radius: 2px;
    background: var(--akari);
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
  .m-fmt-pop {
    position: fixed;
    right: calc(8px + var(--safe-right, 0px));
    bottom: calc(var(--mobile-spine-h, 56px) + var(--safe-bottom-eff, 0px) + var(--kb, 0px) + 4px);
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
  @media (max-height: 420px) {
    .m-rail-title {
      display: none;
    }
    .m-rail {
      justify-content: safe center;
    }
  }
  :global(html[data-kb='open']) .m-rail {
    justify-content: safe center;
    gap: 2px;
    padding: calc(2px + var(--safe-top, 0px)) 0 2px var(--safe-left, 0px);
  }
  :global(html[data-kb='open']) .m-rail-title,
  :global(html[data-kb='open']) .m-rail .m-rule {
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
  :global(html[data-platform='ios'][data-mobile-form='phone'][data-duo-rail='trailing']) .m-spine[data-mode='bar'] .m-btn.on::after {
    top: 10px;
    bottom: 10px;
    left: 0;
    right: auto;
    width: 2px;
    height: auto;
    border-radius: 0 2px 2px 0;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone'][data-duo-rail='leading']) .m-spine[data-mode='bar'] .m-btn.on::after {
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
  :global(html[data-platform='ios'][data-mobile-form='phone'][data-kb='open']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-spine[data-mode='bar'] [data-testid='mobile-timeline-toggle'] {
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
  :global(html[data-platform='ios'][data-mobile-form='phone']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-spine.turned {
    padding: 0 10px var(--safe-bottom-eff, 0px) 10px;
  }
</style>
