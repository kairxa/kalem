<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { reducedMotion, viewFade } from '../lib/actions/motion';
  import CalendarSheet from '../lib/components/timeline/CalendarSheet.svelte';
  import EventDrawer from '../lib/components/timeline/EventDrawer.svelte';
  import FilterDrawer from '../lib/components/timeline/FilterDrawer.svelte';
  import GuideSheet from '../lib/components/timeline/GuideSheet.svelte';
  import Horizon from '../lib/components/timeline/Horizon.svelte';
  import PhoneRail from '../lib/components/timeline/PhoneRail.svelte';
  import TimelineMap from '../lib/components/timeline/TimelineMap.svelte';
  import TimelineMargin from '../lib/components/timeline/TimelineMargin.svelte';
  import UnscheduledTray from '../lib/components/timeline/UnscheduledTray.svelte';
  import PlanSwitch from '../lib/components/plot/PlanSwitch.svelte';
  import Icon from '../lib/components/ui/Icon.svelte';
  import Select from '../lib/components/ui/Select.svelte';
  import type { SelectOption } from '../lib/components/ui/select';
  import { getLocale, t, type MessageKey } from '../lib/i18n';
  import { isMobileOs } from '../lib/platform';
  import { mobile } from '../lib/mobile/hooks.svelte';
  import { binder } from '../lib/stores/binder.svelte';
  import { codex } from '../lib/stores/codex.svelte';
  import { project } from '../lib/stores/project.svelte';
  import { timeline } from '../lib/stores/timeline.svelte';
  import { ui } from '../lib/stores/ui.svelte';
  import {
    buildLanes,
    buildLayout,
    clearOfGutter,
    GUTTER_W,
    isFiltered,
    itemTime,
    lifeTracks,
    matches,
    minutesOf,
    nearestInLane,
    nextItem,
    plumbLines,
    ticksFor,
    xOf,
    type Cluster,
    type LaneMode,
    type Tick,
  } from '../lib/timeline/layout';
  import { calendarName } from '../lib/timeline/text';
  import { tip } from '../lib/timeline/tip';

  const uid = $props.id();
  const MODES: { id: LaneMode; key: MessageKey }[] = [
    { id: 'plotline', key: 'timeline.mode.plotline' },
    { id: 'pov', key: 'timeline.mode.pov' },
    { id: 'type', key: 'timeline.mode.type' },
    { id: 'one', key: 'timeline.mode.one' },
  ];
  const modeOptions = $derived<SelectOption[]>(MODES.map((m) => ({ value: m.id, label: t(m.key) })));

  let scroller = $state<HTMLDivElement>();
  let room = $state<HTMLElement>();
  let calTrigger = $state<HTMLButtonElement>();
  let reloadTimer: ReturnType<typeof setTimeout> | undefined;
  let narrow = $state(false);
  let collapsed = $state.raw<ReadonlySet<string>>(new Set());
  const touch = isMobileOs();

  const snap = $derived(timeline.snap);
  const info = $derived(project.info);
  const plotlines = $derived(info?.plotlines ?? []);
  const phone = $derived(mobile.isPhone);
  const slide = $derived(!phone && narrow);
  const marginShown = $derived(!slide || ui.timelineSheet);
  const flagged = $derived(new Set(snap?.issues.map((i) => i.item) ?? []));
  const filtered = $derived(isFiltered(timeline.filter));
  const visible = $derived(snap && filtered ? new Set(snap.items.filter((i) => matches(i, timeline.filter, flagged)).map((i) => i.id)) : null);
  const hpd = $derived(snap?.hours_per_day ?? 24);
  const layout = $derived.by(() => {
    if (!snap) return buildLayout([], 24, 365.2425);
    const times = snap.items.flatMap((i) => [itemTime(i, hpd), ...(i.end ? [minutesOf(i.end, hpd)] : [])]);
    return buildLayout(times, hpd, snap.avg_year_days, timeline.unfolded);
  });
  const names = $derived({
    world: t('timeline.lane.world'),
    none: t('timeline.lane.none'),
    scenes: t('timeline.source.scenes'),
    events: t('timeline.source.events'),
    codex: t('timeline.source.codex'),
    all: t('timeline.lane.all'),
    nobody: t('timeline.lane.nobody'),
  });
  const allLanes = $derived(snap ? buildLanes(snap.items, layout, { mode: timeline.laneMode, plotlines, names }) : []);
  const lanes = $derived(allLanes.map((l) => (collapsed.has(l.id) ? { ...l, slips: [] } : l)));
  const timed = $derived(new Map(snap?.items.flatMap((i) => (i.start.minute === null ? [] : [[itemTime(i, hpd), i.start.minute] as const])) ?? []));
  const yearAt = $derived(new Map(snap?.items.map((i) => [itemTime(i, hpd), i.year_label]) ?? []));
  const ticks = $derived(snap ? ticksFor(layout, snap.years, snap.months, timed, yearAt) : []);
  const second = $derived.by((): Tick[] => {
    if (!snap?.secondary) return [];
    const dayMin = hpd * 60;
    const out: Tick[] = [];
    for (const s of layout.segments) {
      if (s.kind === 'fold' && !s.unfolded) continue;
      if (s.kind === 'seg') {
        const item = snap.items.find((i) => itemTime(i, hpd) >= s.from && itemTime(i, hpd) <= s.to && i.secondary);
        if (item?.secondary) out.push({ x: s.x + 8, label: item.secondary.replace(/^c\. /, ''), major: false, align: 'start' });
      }
      for (const m of snap.second_years) if (m.day * dayMin > s.from && m.day * dayMin < s.to) out.push({ x: xOf(layout, m.day * dayMin), label: m.label, major: false });
    }
    const kept: Tick[] = [];
    for (const tk of out.sort((a, b) => a.x - b.x)) if (!kept.length || tk.x - kept[kept.length - 1].x > 120) kept.push(tk);
    return kept;
  });
  const plumbs = $derived(plumbLines(lanes, hpd));
  const ghosts = $derived.by(() => {
    const map = new Map<string, number>();
    for (const i of snap?.issues ?? []) {
      if (i.kind !== 'after_death') continue;
      const it = snap?.items.find((x) => x.id === i.item);
      if (it) map.set(i.entry, Math.max(map.get(i.entry) ?? 0, xOf(layout, itemTime(it, hpd))));
    }
    return map;
  });
  const tracks = $derived(snap ? lifeTracks(snap.lives, layout, (b, a) => Math.floor((a - b) / snap.avg_year_days), ghosts) : []);
  const clusters = $derived<Cluster[]>(
    layout.segments
      .filter((s) => s.kind === 'seg')
      .map((s) => ({ id: s.id, label: ticks.find((tk) => tk.major && Math.abs(tk.x - xOf(layout, s.from)) < 1)?.label ?? '', from: Math.floor(s.from / (hpd * 60)), to: Math.floor(s.to / (hpd * 60)) })),
  );
  const order = $derived(
    lanes
      .flatMap((l) => l.slips.filter((s) => !s.echo))
      .sort((a, b) => a.x - b.x || a.lane.localeCompare(b.lane))
      .map((s) => s.item.id)
      .filter((id) => !visible || visible.has(id)),
  );
  const span = $derived(snap && snap.years.length ? `${snap.years[0].label} — ${snap.years[snap.years.length - 1].label}` : '');
  const dated = $derived(snap ? snap.counts.scenes + snap.counts.events + snap.counts.codex : 0);
  const issueCount = $derived(flagged.size);
  const orient = $derived(!!timeline.focusSeg || filtered || timeline.unfolded.size > 0);
  const trail = $derived(slide && ui.timelineSheet ? 370 : 0);
  const heading = $derived(t('timeline.heading', { title: info?.title ?? '' }));
  const halves = $derived.by(() => {
    const parts = heading.split(' · ');
    return parts.length > 1 && parts.every((p) => p.length <= 34) ? parts : null;
  });

  onMount(() => {
    const mq = window.matchMedia('(max-width: 1080px)');
    narrow = mq.matches;
    const onmq = (e: MediaQueryListEvent) => (narrow = e.matches);
    mq.addEventListener('change', onmq);
    const id = project.info?.id ?? null;
    if (timeline.forProject !== id) {
      timeline.reset();
      timeline.forProject = id;
    }
    const unfollow = timeline.follow();
    void timeline.load().then(async () => {
      const want = ui.timelineFocus;
      ui.timelineFocus = null;
      if (want) await select(want);
      else if (timeline.selected) await select(timeline.selected, false, false);
      else await openingView();
    });
    return () => {
      void unfollow.then((off) => off());
      mq.removeEventListener('change', onmq);
      clearTimeout(reloadTimer);
      timeline.preview = null;
      timeline.hover = null;
      timeline.sheet = null;
      ui.timelineSheet = false;
    };
  });

  $effect(() => {
    void binder.tree;
    void codex.entries;
    void project.info;
    void getLocale();
    untrack(() => {
      if (!timeline.snap) return;
      clearTimeout(reloadTimer);
      reloadTimer = setTimeout(() => void timeline.load(), 120);
    });
  });

  function scrollSlipIntoView(id: string) {
    const at = lanes.flatMap((l) => l.slips).find((s) => !s.echo && s.item.id === id);
    if (!scroller || !at) return;
    const pane = slide ? room?.querySelector('[data-testid="timeline-margin-pane"]')?.getBoundingClientRect() : undefined;
    const cover = pane ? Math.max(0, scroller.getBoundingClientRect().right - pane.left) + 12 : 0;
    const view = Math.max(at.w + 16, scroller.clientWidth - GUTTER_W - cover);
    const l = at.x - 4;
    const visible = l >= scroller.scrollLeft + 8 && l + at.w <= scroller.scrollLeft + view;
    const want = visible ? scroller.scrollLeft : l + at.w / 2 - view / 2;
    scroller.scrollLeft = clearOfGutter(lanes, want, view, scroller.scrollWidth - scroller.clientWidth, { l, r: l + at.w });
  }

  async function select(id: string | null, focus = true, openSheet = true) {
    timeline.selected = id;
    if (!id) return;
    if (openSheet && (phone || slide)) ui.timelineSheet = true;
    if (phone) return;
    const home = allLanes.find((l) => collapsed.has(l.id) && l.slips.some((s) => !s.echo && s.item.id === id));
    if (home) toggleLane(home.id);
    await tick();
    const el = room?.querySelector<HTMLElement>(`[data-testid="timeline-slip"][data-id="${CSS.escape(id)}"]`);
    scrollSlipIntoView(id);
    el?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    if (focus) el?.focus({ preventScroll: true });
  }

  async function openingView() {
    await tick();
    const first = snap?.items.filter((i) => i.manuscript).sort((a, b) => a.manuscript!.order - b.manuscript!.order)[0];
    if (!first || !scroller) return;
    const at = itemTime(first, hpd);
    const seg = layout.segments.find((s) => s.kind === 'seg' && at >= s.from && at <= s.to);
    const max = scroller.scrollWidth - scroller.clientWidth;
    const most = Math.min(seg?.x ?? 0, max);
    const start = Math.max(0, ...layout.segments.map((s) => s.x).filter((x) => x <= most));
    scroller.scrollLeft = clearOfGutter(lanes, start, scroller.clientWidth - GUTTER_W, max);
  }

  function toggleLane(id: string) {
    const next = new Set(collapsed);
    if (!next.delete(id)) next.add(id);
    collapsed = next;
  }

  function closeMargin() {
    ui.timelineSheet = false;
    timeline.selected = null;
  }

  function focusEra(id: string | null) {
    timeline.focusSeg = id;
    const seg = layout.segments.find((s) => s.id === id);
    scroller?.scrollTo({ left: seg ? Math.max(0, seg.x - 24) : 0, behavior: reducedMotion() ? 'auto' : 'smooth' });
  }

  function stepEra(dir: 1 | -1) {
    const i = clusters.findIndex((c) => c.id === timeline.focusSeg);
    const next = clusters[i < 0 ? (dir === 1 ? 0 : clusters.length - 1) : Math.max(0, Math.min(clusters.length - 1, i + dir))];
    if (next) focusEra(next.id);
  }

  function wholeStory() {
    timeline.focusSeg = null;
    scroller?.scrollTo({ left: 0, behavior: reducedMotion() ? 'auto' : 'smooth' });
  }

  function setDrawer(d: typeof timeline.drawer) {
    const prev = timeline.drawer;
    timeline.drawer = prev === d ? null : d;
    if (timeline.drawer !== 'unscheduled' && timeline.drawer !== 'add') timeline.preview = null;
    if (timeline.drawer === null && prev) void restoreDrawerFocus(prev);
  }

  async function restoreDrawerFocus(prev: NonNullable<typeof timeline.drawer>) {
    await tick();
    const active = document.activeElement;
    if (active && active !== document.body && active.isConnected) return;
    (room?.querySelector<HTMLElement>(`[data-testid="timeline-${prev}-toggle"]`) ?? room)?.focus();
  }

  async function closeSheet() {
    const which = timeline.sheet;
    timeline.sheet = null;
    await tick();
    if (which === 'calendar') calTrigger?.focus();
  }

  function typing(e: KeyboardEvent): boolean {
    const el = e.target as HTMLElement | null;
    return !!el && (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA' || el.isContentEditable || !!el.closest('[role="listbox"], [role="menu"], [role="dialog"]'));
  }

  function handleTimelineArrow(e: KeyboardEvent): boolean {
    if (e.key === 'ArrowRight' || e.key === 'ArrowLeft') {
      e.preventDefault();
      void select(nextItem(order, timeline.selected, e.key === 'ArrowRight' ? 1 : -1));
      return true;
    }
    if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
      const current = lanes.flatMap((l) => l.slips).find((s) => !s.echo && s.item.id === timeline.selected) ?? null;
      const next = nearestInLane(lanes, current, e.key === 'ArrowDown' ? 1 : -1);
      if (next) {
        e.preventDefault();
        void select(next);
      }
      return true;
    }
    return false;
  }

  function handleTimelineEscape(e: KeyboardEvent) {
    if (timeline.drawer) {
      e.preventDefault();
      setDrawer(null);
    } else if (slide && ui.timelineSheet) {
      e.preventDefault();
      closeMargin();
    } else if (timeline.selected) {
      e.preventDefault();
      timeline.selected = null;
    }
  }

  const TIMELINE_KEY_ACTIONS: Record<string, () => void> = {
    '[': () => stepEra(-1),
    ']': () => stepEra(1),
    '/': () => {
      timeline.drawer = 'filter';
    },
    u: () => setDrawer('unscheduled'),
    U: () => setDrawer('unscheduled'),
    n: () => setDrawer('add'),
    N: () => setDrawer('add'),
    '?': () => {
      timeline.sheet = 'guide';
    },
  };

  function isUndoShortcut(e: KeyboardEvent): boolean {
    return (e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && e.key.toLowerCase() === 'z';
  }

  function handleTimelineEnter(e: KeyboardEvent) {
    if (!timeline.selected || (e.target as HTMLElement)?.dataset.testid !== 'timeline-slip') return;
    e.preventDefault();
    room?.querySelector<HTMLInputElement>('[data-testid="timeline-ledger-when"]')?.focus();
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.defaultPrevented || e.isComposing || timeline.sheet || ui.modalOpen() || typing(e)) return;
    if (isUndoShortcut(e)) {
      e.preventDefault();
      void timeline.undo();
      return;
    }
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    if (handleTimelineArrow(e)) return;
    if (e.key === 'Enter') return handleTimelineEnter(e);
    if (e.key === 'Escape') return handleTimelineEscape(e);
    const action = Object.hasOwn(TIMELINE_KEY_ACTIONS, e.key) ? TIMELINE_KEY_ACTIONS[e.key] : undefined;
    if (action) {
      e.preventDefault();
      action();
    }
  }
</script>

{#snippet calButton()}
  <button type="button" class="cal-trigger" aria-haspopup="dialog" aria-expanded={timeline.sheet === 'calendar'} data-testid="timeline-cal-trigger" bind:this={calTrigger} use:tip={t('timeline.calTip')} onclick={() => (timeline.sheet = 'calendar')}>
    <span class="u"><span>{calendarName(snap?.calendar)}</span>{#if snap?.secondary}<span class="cal-2"> + {calendarName(snap.secondary)}</span>{/if}<span class="caret" aria-hidden="true">▾</span></span>
  </button>
{/snippet}

{#snippet guideButton()}
  <button type="button" class="t-btn" aria-haspopup="dialog" data-testid="timeline-guide-toggle" use:tip={t('timeline.guideTip')} onclick={() => (timeline.sheet = 'guide')}><span class="u"><span class="q" aria-hidden="true">?</span>{t('timeline.guide')}</span></button>
{/snippet}

{#snippet toolStrip()}
  {@const hasFolds = layout.segments.some((s) => s.kind === 'fold')}
  <div class="tool-strip" role="toolbar" aria-label={t('timeline.tools')}>
    <div class="tools">
      <button type="button" class="t-btn" aria-expanded={timeline.drawer === 'filter'} data-testid="timeline-filter-toggle" use:tip={t('timeline.filterTip')} onclick={() => setDrawer('filter')}>
        <span class="u"><Icon name="search" size={13} />{t('timeline.filter')}{#if filtered}<span class="t-ct">· {visible?.size ?? 0}</span>{/if}</span>
      </button>
      <span class="t-sep" aria-hidden="true"></span>
      <button type="button" class="t-btn" aria-expanded={timeline.drawer === 'unscheduled'} data-testid="timeline-unscheduled-toggle" use:tip={t('timeline.unscheduledTip')} onclick={() => setDrawer('unscheduled')}>
        <span class="u"><span class="t-dot" class:on={(snap?.unscheduled.length ?? 0) > 0} aria-hidden="true"></span>{t('timeline.unscheduled')}<span class="t-ct">· {snap?.unscheduled.length ?? 0}</span></span>
      </button>
      <span class="t-sep" aria-hidden="true"></span>
      <button type="button" class="t-btn accent" aria-expanded={timeline.drawer === 'add'} data-testid="timeline-add-toggle" use:tip={t('timeline.addTip')} onclick={() => setDrawer('add')}><span class="u"><Icon name="plus" size={13} />{t('timeline.addEvent')}</span></button>
    </div>
    {#if !phone && (timeline.canUndo || hasFolds || slide)}
      <span class="t-sep grp" aria-hidden="true"></span>
      <div class="tools">
        {#if timeline.canUndo}
          <button type="button" class="t-btn" data-testid="timeline-undo" use:tip={t('timeline.undoTip', { what: timeline.undoLabel ?? '' })} onclick={() => void timeline.undo()}><span class="u"><Icon name="restore" size={13} />{t('timeline.undo')}</span></button>
          {#if hasFolds || slide}<span class="t-sep" aria-hidden="true"></span>{/if}
        {/if}
        {#if hasFolds}
          <button type="button" class="t-btn" data-testid="timeline-unfold-all" onclick={() => (timeline.unfolded.size ? timeline.foldAll() : (timeline.unfolded = new Set(layout.segments.filter((s) => s.kind === 'fold').map((s) => s.id))))}><span class="u">{timeline.unfolded.size ? t('timeline.foldEmpty') : t('timeline.unfoldAll')}</span></button>
          {#if slide}<span class="t-sep" aria-hidden="true"></span>{/if}
        {/if}
        {#if slide}
          <button type="button" class="t-btn" aria-expanded={ui.timelineSheet} data-testid="timeline-margin-toggle" use:tip={t('timeline.margin.toggleTip')} onclick={() => (ui.timelineSheet ? closeMargin() : (ui.timelineSheet = true))}><span class="u"><Icon name="aside" size={13} />{t('timeline.margin.toggle')}</span></button>
        {/if}
      </div>
    {:else if phone && (timeline.canUndo || slide)}
      <div class="tools">
        {#if timeline.canUndo}
          <button type="button" class="t-btn" data-testid="timeline-undo" use:tip={t('timeline.undoTip', { what: timeline.undoLabel ?? '' })} onclick={() => void timeline.undo()}><span class="u"><Icon name="restore" size={13} />{t('timeline.undo')}</span></button>
        {/if}
        {#if slide}
          <button type="button" class="t-btn" aria-expanded={ui.timelineSheet} data-testid="timeline-margin-toggle" use:tip={t('timeline.margin.toggleTip')} onclick={() => (ui.timelineSheet ? closeMargin() : (ui.timelineSheet = true))}><span class="u"><Icon name="aside" size={13} />{t('timeline.margin.toggle')}</span></button>
        {/if}
      </div>
    {/if}
  </div>
{/snippet}

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<section
  class="tl"
  class:phone
  class:slide
  aria-labelledby="{uid}-title"
  data-testid="timeline-view"
  data-page="timeline"
  data-timeline-room
  tabindex="-1"
  bind:this={room}
  {onkeydown}
  in:viewFade|global
  out:viewFade|global
>
  <div class="room">
    <header class="room-head head">
      <div class="tl-top">
        <div class="room-kicker kicker">
          <span class="k-ico" aria-hidden="true"><Icon name="timeline" size={13} /></span>
          <span>{t('binder.manuscript')}</span>
          <span class="k-dot" aria-hidden="true"></span>
          <span>{t('view.plot')}</span>
        </div>
        <div class="rooms">
          <PlanSwitch room="timeline" />
          {#if !phone}
            <button type="button" class="help" aria-haspopup="dialog" aria-label={t('timeline.guide')} aria-expanded={timeline.sheet === 'guide'} data-testid="timeline-guide-toggle" use:tip={t('timeline.guideTip')} onclick={() => (timeline.sheet = 'guide')}>?</button>
          {/if}
        </div>
        {#if span || snap || issueCount}
          <div class="k-meta">
            {#if span}<span class="k-dot" aria-hidden="true"></span><span class="k-span">{span}</span>{/if}
            {#if snap}<span class="k-dot" aria-hidden="true"></span><span class="k-n">{t('timeline.dated', { n: dated })}</span>{/if}
            {#if issueCount}
              <button type="button" class="proof-jump" aria-label={phone ? `${t('timeline.mark.qy')} ${t('timeline.queries', { n: issueCount })}` : undefined} data-testid="timeline-proof-jump" use:tip={t('timeline.proofTip')} onclick={() => void select(snap?.issues[0]?.item ?? null)}>
                <span class="pj-in"><span class="qy">{t('timeline.mark.qy')}</span> <span class="pj-t">{phone ? issueCount : t('timeline.queries', { n: issueCount })}</span> <span aria-hidden="true">{t('timeline.mark.jump')}</span></span>
              </button>
            {/if}
          </div>
        {/if}
      </div>
      <div class="title-row">
        <h1 class="room-title" id="{uid}-title">{#if halves}{#each halves as h, i (i)}{#if i > 0}{' · '}{/if}<span class="keep">{h}</span>{/each}{:else}{heading}{/if}</h1>
        {#if !phone}{@render calButton()}{/if}
      </div>
      {#if phone}
        <div class="phone-row">
          {@render calButton()}
          {@render guideButton()}
        </div>
        {@render toolStrip()}
      {:else}
        <div class="ctl-row">
          <div class="ctl-left">
            <div class="ctl-grp">
              <span class="by" id="{uid}-by">{t('timeline.arrangedBy')}</span>
              <Select
                testid="timeline-mode-select"
                labelledby="{uid}-by"
                width="auto"
                class="quiet-mode"
                value={timeline.laneMode}
                options={modeOptions}
                onchange={(v) => (timeline.laneMode = v as LaneMode)}
              />
            </div>
            <button type="button" class="ed-chk" aria-pressed={timeline.lifespans} data-testid="timeline-lifespans" use:tip={t('timeline.livesTip')} onclick={() => (timeline.lifespans = !timeline.lifespans)}><span class="silk" aria-hidden="true"></span><span class="u">{t('timeline.lives')}</span></button>
          </div>
          {@render toolStrip()}
        </div>
      {/if}
    </header>

    {#if snap}
      {#if timeline.drawer === 'filter'}
        <FilterDrawer {snap} {plotlines} onclose={() => setDrawer(null)} />
      {:else if timeline.drawer === 'unscheduled'}
        <UnscheduledTray {snap} {layout} onclose={() => setDrawer(null)} />
      {:else if timeline.drawer === 'add'}
        <EventDrawer {plotlines} onclose={() => setDrawer(null)} />
      {/if}

      {#if orient}
        <div class="orient" role="status" data-testid="timeline-orient">
          <span class="o-txt">
            {#if timeline.focusSeg}{t('timeline.orient.era', { era: clusters.find((c) => c.id === timeline.focusSeg)?.label ?? '' })}{/if}
            {#if filtered}{t('timeline.orient.filtered', { n: visible?.size ?? 0, total: snap.items.length })}{/if}
            {#if timeline.unfolded.size}{t('timeline.orient.unfolded', { n: timeline.unfolded.size })}{/if}
          </span>
          <span class="o-acts">
            {#if timeline.focusSeg}<button type="button" class="o-act" data-testid="timeline-whole" onclick={wholeStory}><span class="u">{t('timeline.wholeStory')}</span></button>{/if}
            {#if filtered}<button type="button" class="o-act" data-testid="timeline-orient-clear" onclick={() => timeline.clearFilter()}><span class="u">{t('timeline.clearFilter')}</span></button>{/if}
            {#if timeline.unfolded.size}<button type="button" class="o-act" data-testid="timeline-fold-all" onclick={() => timeline.foldAll()}><span class="u">{t('timeline.foldEmpty')}</span></button>{/if}
          </span>
        </div>
      {/if}

      {#if !snap.items.length}
        <p class="empty" data-testid="timeline-empty">{t('timeline.empty')}</p>
      {:else if phone}
        <PhoneRail {snap} {plotlines} {visible} {flagged} />
      {:else}
        <Horizon {snap} {clusters} {visible} {flagged} onfocus={focusEra} onpick={(id) => void select(id)} />
        <section class="folio" aria-label={t('timeline.map')}>
          <TimelineMap {snap} {layout} lanes={allLanes} {ticks} {second} {plumbs} {tracks} {visible} {flagged} {collapsed} {touch} {trail} onselect={(id) => void select(id, false)} ontogglelane={toggleLane} bind:scroller />
          <div class="folio-foot">
            <div class="leg" aria-hidden="true">
              <span><i class="c-koke"></i>{t('timeline.legend.done')}</span>
              <span><i class="c-ai"></i>{t('timeline.legend.draft')}</span>
              <span><i class="c-fuji"></i>{t('timeline.legend.revised')}</span>
              <span><i class="c-kuchiba"></i>{t('timeline.legend.event')}</span>
              <span><i class="da"></i>{t('timeline.circa')}</span>
              <span><i class="dm"></i>{t('timeline.legend.proof')}</span>
            </div>
            <span class="leg-note">{touch ? t('timeline.legend.noteTouch') : t('timeline.legend.note')}</span>
          </div>
        </section>
      {/if}
    {:else if timeline.loading}
      <p class="empty">{t('timeline.loading')}</p>
    {/if}
  </div>

  {#if snap && slide && touch && ui.timelineSheet}
    <div class="m-dim" aria-hidden="true"></div>
  {/if}
  {#if snap && !phone && marginShown}
    <aside class="margin" class:slide data-testid="timeline-margin-pane" aria-label={t('timeline.margin.label')}>
      <TimelineMargin {snap} {plotlines} onselect={(id) => void select(id)} onclose={slide ? closeMargin : undefined} />
    </aside>
  {/if}
</section>

{#if snap && timeline.sheet === 'calendar'}
  <CalendarSheet {snap} onclose={() => void closeSheet()} />
{/if}
{#if timeline.sheet === 'guide'}
  <GuideSheet onclose={() => void closeSheet()} />
{/if}
<p class="vh" role="status" data-testid="timeline-announce">{timeline.announce}</p>

<style>
  .tl {
    position: absolute;
    inset: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) 290px;
    overflow: hidden;
    background: var(--bg);
  }
  .tl:not([data-show-ring]) {
    outline: none;
  }
  .room {
    min-width: 0;
    min-height: 0;
    overflow-y: auto;
    padding: 0 var(--room-x-end) 24px var(--room-x);
  }
  .tl-top {
    display: flex;
    align-items: center;
    justify-content: flex-start;
    flex-wrap: wrap;
    gap: 4px 20px;
    min-height: 22px;
  }
  .rooms {
    display: inline-flex;
    align-items: center;
    gap: 12px;
    min-height: 22px;
  }
  .help {
    position: relative;
    width: 22px;
    height: 22px;
    border-radius: 50%;
    display: inline-grid;
    place-items: center;
    border: 1px solid var(--line);
    font-family: var(--serif);
    font-style: italic;
    font-size: 12.5px;
    color: var(--ink-3);
    transition:
      border-color 0.15s var(--ease),
      color 0.15s var(--ease);
  }
  .help:hover,
  .help[aria-expanded='true'] {
    border-color: var(--akari);
    color: var(--akari);
  }
  .help:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .help {
    width: 32px;
    height: 32px;
    min-width: 0;
    min-height: 0;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .help::after {
    content: '';
    position: absolute;
    inset: -6px;
  }
  .k-meta {
    display: inline-flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 4px 10px;
    font-size: 12px;
    letter-spacing: 0.09em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .margin {
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    background: var(--bg-drawer);
    border-left: 1px solid var(--line-soft);
    padding: var(--room-top) 18px 24px;
  }
  .tl.slide {
    grid-template-columns: minmax(0, 1fr);
  }
  .margin.slide {
    position: absolute;
    top: 0;
    right: 0;
    bottom: 0;
    z-index: 30;
    width: min(340px, calc(100% - 24px));
    border-left: 1px solid var(--line);
    box-shadow: -18px 0 36px -28px var(--shadow);
    padding: 16px 18px 24px;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .margin.slide {
    top: calc(12px + var(--safe-top, 0px));
    right: calc(12px + var(--safe-right, 0px));
    bottom: calc(var(--mobile-spine-h, 56px) + var(--safe-bottom-eff, 0px) + 12px);
    width: min(340px, calc(100% - 48px - var(--safe-left, 0px) - var(--safe-right, 0px)));
    border: 1px solid var(--line-soft);
    border-radius: 12px;
    box-shadow:
      0 0 0 1px var(--line-soft),
      0 24px 60px -20px var(--shadow);
  }
  .m-dim {
    position: absolute;
    inset: 0 0 calc(var(--mobile-spine-h, 56px) + var(--safe-bottom-eff, 0px)) 0;
    z-index: 29;
    background: color-mix(in oklab, var(--shadow) 16%, transparent);
    pointer-events: none;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .tl:not(.phone) .room {
    padding-bottom: calc(24px + var(--mobile-spine-h, 56px) + var(--safe-bottom-eff, 0px));
  }
  .head {
    padding: var(--room-top) 0 0;
    container-type: inline-size;
  }
  .kicker {
    flex-wrap: wrap;
    row-gap: 4px;
  }
  .k-ico {
    display: inline-grid;
    place-items: center;
    color: var(--akari);
  }
  .tl:not(.phone) .k-ico {
    margin-left: -23px;
  }
  .k-dot {
    width: 3px;
    height: 3px;
    border-radius: 50%;
    background: var(--ink-3);
  }
  .k-span {
    font-family: var(--serif);
    font-style: italic;
    text-transform: none;
    letter-spacing: 0;
    font-size: 13px;
    color: var(--ink-2);
  }
  .k-n {
    font-variant-numeric: tabular-nums;
  }
  .proof-jump {
    position: relative;
    display: inline-flex;
    align-items: center;
    min-height: 22px;
    padding: 0 0 0 10px;
    text-transform: none;
    letter-spacing: 0;
    font-family: var(--serif);
    font-style: italic;
    font-size: 13px;
    color: var(--shu);
  }
  .proof-jump::before {
    content: '';
    position: absolute;
    left: 0;
    top: 50%;
    width: 1.5px;
    height: 16px;
    transform: translateY(-50%);
    background: color-mix(in oklch, var(--shu) 60%, transparent);
  }
  .pj-in {
    display: inline-flex;
    align-items: baseline;
    gap: 5px;
  }
  .pj-t {
    text-decoration: underline;
    text-decoration-color: color-mix(in oklch, var(--shu) 50%, transparent);
    text-underline-offset: 3px;
  }
  .title-row {
    display: flex;
    align-items: center;
    justify-content: flex-start;
    flex-wrap: wrap;
    gap: 8px 20px;
    margin-top: 14px;
    padding-bottom: 4px;
    border-bottom: 1px solid var(--line-soft);
  }
  .title-row h1 {
    margin: 0;
    font-size: clamp(26px, 4cqi, 38px);
    text-wrap: balance;
    overflow-wrap: anywhere;
  }
  .keep {
    white-space: nowrap;
  }
  .u {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    border-bottom: 1.5px solid transparent;
    padding-bottom: 2px;
  }
  .cal-trigger {
    flex: none;
    display: inline-flex;
    align-items: center;
    min-height: 30px;
    font-family: var(--serif);
    font-size: 14px;
    color: var(--ink);
  }
  .cal-trigger .u {
    align-items: baseline;
    gap: 4px;
    border-bottom: 1px solid var(--line);
    padding-bottom: 1px;
  }
  .cal-trigger:hover .u {
    border-bottom-color: var(--akari);
  }
  .cal-2 {
    color: var(--ink-3);
    font-size: 12.5px;
  }
  .caret {
    font-size: 10px;
    color: var(--ink-3);
  }
  .ctl-row {
    display: flex;
    align-items: center;
    justify-content: flex-start;
    flex-wrap: wrap;
    gap: 4px 18px;
    padding: 2px 0;
    border-bottom: 1px solid var(--line-soft);
  }
  .ctl-left {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 2px 8px;
  }
  .ctl-row .tool-strip {
    margin-left: 0;
    padding: 0;
    gap: 2px 6px;
    justify-content: flex-start;
  }
  .ctl-row .tools {
    gap: 2px 6px;
  }
  .ctl-row .ctl-grp {
    gap: 2px 5px;
  }
  .ctl-row .by {
    margin-right: 0;
  }
  .ctl-row :is(.ed-chk, .t-btn) {
    font-size: 13px;
  }
  .ctl-row .ed-chk {
    gap: 5px;
  }
  .ctl-row .t-btn .u {
    gap: 4px;
  }
  .t-sep.grp {
    display: none;
  }
  .ctl-row .t-sep.grp {
    display: block;
  }
  .ctl-grp {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 2px 7px;
  }
  .ctl-grp :global(.quiet-mode) {
    display: inline-flex;
    align-items: center;
    height: auto;
    min-height: 28px;
    padding: 0 2px 1px;
    background: transparent;
    border: 0;
    border-bottom: 1px solid var(--line);
    border-radius: 0;
    font-size: 13px;
    color: var(--ink);
  }
  .ctl-grp :global(.quiet-mode:hover),
  .ctl-grp :global(.quiet-mode[aria-expanded='true']) {
    border-bottom-color: var(--akari);
  }
  .by {
    font-family: var(--serif);
    font-style: italic;
    font-size: 13px;
    color: var(--ink-3);
    margin-right: 4px;
  }
  .ed-chk,
  .t-btn,
  .o-act {
    display: inline-flex;
    align-items: center;
    min-height: 28px;
    font-size: 13.5px;
    color: var(--ink-3);
    transition: color 0.15s var(--ease);
  }
  .ed-chk:hover,
  .t-btn:hover,
  .o-act:hover {
    color: var(--ink);
  }
  .t-btn[aria-expanded='true'] .u {
    border-bottom-color: var(--akari);
  }
  .ed-chk {
    display: inline-flex;
    align-items: center;
    gap: 7px;
  }
  .ed-chk[aria-pressed='true'] {
    color: var(--ink);
  }
  .silk {
    width: 14px;
    height: 2px;
    background: var(--kaki);
    position: relative;
  }
  .silk::before {
    content: '';
    position: absolute;
    left: -2px;
    top: -2px;
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: var(--kaki);
  }
  .ed-chk[aria-pressed='false'] .silk {
    opacity: 0.35;
  }
  .tool-strip {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 4px 16px;
    padding: 6px 0 8px;
  }
  .tools {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 2px 12px;
  }
  .t-btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--ink-2);
  }
  .t-btn[aria-expanded='true'] {
    color: var(--ink);
  }
  .t-btn.accent {
    color: var(--ink);
  }
  .t-ct {
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .t-dot {
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: var(--line);
  }
  .t-dot.on {
    background: var(--ai);
  }
  .t-sep {
    width: 1px;
    height: 14px;
    background: var(--line-soft);
  }
  .q {
    display: inline-grid;
    place-items: center;
    width: 14px;
    height: 14px;
    border: 1px solid currentColor;
    border-radius: 50%;
    font-size: 9.5px;
  }
  .orient {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 4px 14px;
    margin: 0 0 8px;
    padding: 5px 10px;
    border: 1px solid color-mix(in oklch, var(--akari) 55%, transparent);
    border-radius: 3px;
    background: color-mix(in oklch, var(--akari) 6%, transparent);
  }
  .o-txt {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 12px;
    font-family: var(--serif);
    font-style: italic;
    font-size: 13px;
    color: var(--ink-2);
  }
  .o-acts {
    display: flex;
    gap: 4px 14px;
  }
  .o-act {
    color: var(--akari);
  }
  .o-act .u {
    border-bottom-color: color-mix(in oklch, var(--akari) 45%, transparent);
  }
  .folio {
    padding-top: 4px;
  }
  .folio-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 6px 14px;
    padding: 8px 0 0;
    font-size: 11px;
    color: var(--ink-3);
  }
  .leg {
    display: flex;
    flex-wrap: wrap;
    gap: 5px 12px;
    align-items: center;
  }
  .leg span {
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }
  .leg i {
    width: 10px;
    height: 2px;
    background: var(--c);
  }
  .leg i.da {
    background: transparent;
    border-top: 1.5px dashed var(--nezumi);
  }
  .leg i.dm {
    width: 5px;
    height: 5px;
    transform: rotate(45deg);
    background: var(--shu);
  }
  .leg-note {
    font-family: var(--serif);
    font-style: italic;
  }
  .empty {
    margin: 24px 0;
    max-width: 60ch;
    font-family: var(--serif);
    font-style: italic;
    font-size: 16px;
    line-height: 1.5;
    color: var(--ink-2);
  }
  .vh {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
  .tl.phone {
    grid-template-columns: minmax(0, 1fr);
  }
  .tl.phone .room {
    padding: 0;
  }
  .tl.phone .head {
    padding: 8px 16px 0;
  }
  .tl.phone .kicker {
    min-height: 44px;
  }
  .tl.phone .title-row {
    padding-bottom: 4px;
    border-bottom: 0;
  }
  .tl.phone .title-row h1 {
    font-size: 22px;
    line-height: 1.15;
  }
  .phone-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    border-top: 1px solid var(--line-soft);
    border-bottom: 1px solid var(--line-soft);
  }
  .tl.phone .cal-trigger,
  .tl.phone .t-btn,
  .tl.phone .proof-jump {
    min-height: 44px;
  }
  .tl.phone .proof-jump {
    min-width: 44px;
  }
  .tl.phone .tool-strip {
    padding: 0;
    flex-wrap: nowrap;
  }
  .tl.phone .tools {
    flex-wrap: nowrap;
    gap: 0 10px;
  }
  .tl.phone .orient,
  .tl.phone .empty {
    margin-left: 16px;
    margin-right: 16px;
  }
  .tl.phone .room > :global(:is(.sub-drawer, .tray)) {
    padding-inline: 16px;
  }
  .tl.phone .o-act {
    min-height: 44px;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .tl .ed-chk,
  :global(:is([data-platform='android'], [data-platform='ios'])) .tl .t-btn,
  :global(:is([data-platform='android'], [data-platform='ios'])) .tl .o-act,
  :global(:is([data-platform='android'], [data-platform='ios'])) .tl .cal-trigger,
  :global(:is([data-platform='android'], [data-platform='ios'])) .tl .proof-jump,
  :global(:is([data-platform='android'], [data-platform='ios'])) .tl .ctl-grp :global(.quiet-mode) {
    min-height: 44px;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .tl .t-btn {
    min-width: 44px;
    justify-content: center;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .tl .tool-strip,
  :global(:is([data-platform='android'], [data-platform='ios'])) .tl .ctl-left,
  :global(:is([data-platform='android'], [data-platform='ios'])) .tl .ctl-grp {
    row-gap: 0;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .tl .ctl-grp {
    column-gap: 6px;
  }
  @media (max-width: 900px) {
    .room {
      padding-bottom: 20px;
    }
  }
  :global(.tl-tip) {
    position: fixed;
    z-index: 200;
    max-width: min(320px, calc(100vw - 16px));
    padding: 5px 9px;
    background: var(--bg-raise);
    color: var(--ink);
    border: 1px solid var(--line);
    border-top: 1.5px solid var(--akari);
    border-radius: 3px;
    box-shadow: 0 10px 24px -16px var(--shadow);
    font-family: var(--serif);
    font-size: 12.5px;
    line-height: 1.4;
    pointer-events: none;
  }
  @media (prefers-reduced-motion: reduce) {
    .ed-chk,
    .t-btn,
    .o-act {
      transition: none;
    }
  }
</style>
