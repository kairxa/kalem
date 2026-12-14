<script lang="ts">
  import { tick } from 'svelte';
  import { t } from '../../i18n';
  import { ipc } from '../../ipc';
  import type { ContinuityIssue } from '../../ipc/types/ContinuityIssue';
  import type { DateInput } from '../../ipc/types/DateInput';
  import type { DateParts } from '../../ipc/types/DateParts';
  import type { DatePrecision } from '../../ipc/types/DatePrecision';
  import type { PlotlineDef } from '../../ipc/types/PlotlineDef';
  import type { TimelineItem } from '../../ipc/types/TimelineItem';
  import type { TimelineSnapshot } from '../../ipc/types/TimelineSnapshot';
  import { binder } from '../../stores/binder.svelte';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { project } from '../../stores/project.svelte';
  import { timeline } from '../../stores/timeline.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { calendarName, issueText, itemTitle, reason, sourceName, tintOf } from '../../timeline/text';
  import { tip } from '../../timeline/tip';
  import { openEntry } from '../codex/open';
  import Select from '../ui/Select.svelte';

  interface Props {
    snap: TimelineSnapshot;
    plotlines: readonly PlotlineDef[];
    onselect: (id: string | null) => void;
    onclose?: () => void;
    phone?: boolean;
  }
  let { snap, plotlines, onselect, onclose, phone = false }: Props = $props();

  type Prec = 'year' | 'month' | 'day';
  interface Draft {
    era: string;
    year: string;
    month: string;
    day: string;
    time: string;
  }
  const PRECS: Prec[] = ['day', 'month', 'year'];
  const EMPTY = '—';
  const RANK: Record<DatePrecision, number> = { era: 0, year: 1, month: 2, day: 3, hour: 4, minute: 5 };
  const blank = (): Draft => ({ era: '', year: '', month: '', day: '', time: '' });
  const pad2 = (n: number) => String(n).padStart(2, '0');

  const uid = $props.id();
  const item = $derived(timeline.item(timeline.selected));
  const issues = $derived(item ? (timeline.issuesByItem.get(item.id) ?? []) : []);
  const flaggedCount = $derived(new Set(snap.issues.map((i) => i.item)).size);

  let start = $state<Draft>(blank());
  let stop = $state<Draft>(blank());
  let prec = $state<Prec>('day');
  let whenText = $state('');
  let endText = $state('');
  let titleText = $state('');
  let people = $state('');
  let place = $state('');
  let notes = $state('');
  let preview = $state<{ ok: boolean; text: string } | null>(null);
  let previewEnd = $state<{ ok: boolean; text: string } | null>(null);
  let shownFor = $state<string | null>(null);
  let timer: ReturnType<typeof setTimeout> | undefined;
  const calKey = $derived(JSON.stringify(snap.calendar));
  const seq = { start: 0, stop: 0, live: 0 };

  interface Target {
    id: string;
    source: TimelineItem['source'];
    entry: string | null;
    field: string | null;
    when: string;
    whenEnd: string | null;
    cal: string;
    session: number;
  }
  const targetOf = (it: TimelineItem): Target => ({ id: it.id, source: it.source, entry: it.entry, field: it.codex_field, when: it.when, whenEnd: it.when_end, cal: calKey, session: project.session });
  const fresh = (tg: Target) => tg.cal === calKey && tg.session === project.session;
  const showing = (tg: Target) => fresh(tg) && timeline.selected === tg.id;

  function itemSnapshotKey(it: TimelineItem | null): string | null {
    if (!it) return null;
    return JSON.stringify([calKey, it.id, it.when, it.when_end, it.parts, it.end_parts, it.title, it.location, it.notes, it.cast.map((c) => c.name)]);
  }

  function precForItem(it: TimelineItem | null): Prec {
    if (!it || RANK[it.start.precision] >= RANK.day) return 'day';
    return it.start.precision === 'month' ? 'month' : 'year';
  }

  function resetDraftsForItem(it: TimelineItem | null): void {
    start = it ? draftOf(it.parts, it.start.minute, it.start.precision) : blank();
    stop = it?.end ? draftOf(it.end_parts, it.end.minute, it.end.precision) : blank();
    prec = precForItem(it);
    whenText = it ? it.when.replace(/^~/, '') : '';
    endText = it?.when_end ?? '';
    titleText = it?.title ?? '';
    people = it ? it.cast.map((c) => c.name).join(', ') : '';
    place = it?.location ?? '';
    notes = it?.notes ?? '';
    preview = null;
    previewEnd = null;
    liveWhen = null;
  }

  $effect(() => {
    const it = item;
    const key = itemSnapshotKey(it);
    if (key === shownFor) return;
    shownFor = key;
    seq.live++;
    clearTimeout(timer);
    resetDraftsForItem(it);
  });

  const eras = $derived(snap.era_names);
  const structured = $derived(!!item && !!item.parts && snap.month_names.length > 0 && item.start.precision !== 'era' && (!item.end || !!item.end_parts));
  const monthOptions = $derived(snap.month_names.map((name, i) => ({ value: String(i + 1), label: name })));
  const stopMonths = $derived([{ value: '', label: EMPTY }, ...monthOptions]);
  const eraOptions = $derived.by(() => {
    const list = [...eras];
    for (const d of [start, stop]) if (d.era && !list.includes(d.era)) list.push(d.era);
    return list.map((e) => ({ value: e, label: e }));
  });
  const showEra = $derived(eraOptions.length > 1);

  function draftOf(p: DateParts | null, minute: number | null, precision: DatePrecision): Draft {
    if (!p) return blank();
    const r = RANK[precision];
    return {
      era: p.era ?? '',
      year: String(p.year),
      month: r >= RANK.month ? String(p.month) : '',
      day: r >= RANK.day ? String(p.day) : '',
      time: minute !== null && r >= RANK.hour ? `${pad2(Math.floor(minute / 60))}:${pad2(minute % 60)}` : '',
    };
  }

  const isPosInt = (n: number) => Number.isInteger(n) && n >= 1;

  function parseDraftMinute(raw: string): number | null | 'invalid' {
    const trimmed = raw.trim();
    if (!trimmed) return null;
    const m = /^(\d{1,2})(?::(\d{2}))?$/.exec(trimmed);
    if (!m || Number(m[2] ?? 0) > 59) return 'invalid';
    return Number(m[1]) * 60 + Number(m[2] ?? 0);
  }

  function inputOf(d: Draft, p: Prec, circa: boolean): DateInput | string {
    const year = d.year.trim();
    if (!/^-?\d+$/.test(year)) return t('timeline.ledger.needYear');
    const month = p === 'year' ? null : Number(d.month);
    if (month !== null && !isPosInt(month)) return t('timeline.ledger.needMonth');
    const day = p === 'day' ? Number(d.day.trim()) : null;
    if (day !== null && !isPosInt(day)) return t('timeline.ledger.needDay');
    const minute = p === 'day' ? parseDraftMinute(d.time) : null;
    if (minute === 'invalid') return t('timeline.ledger.needTime');
    const era = d.era.trim() || (eras.length === 1 ? eras[0] : '');
    return { era: era || null, year: Number(year), month, day, minute, circa };
  }

  function stopPrec(d: Draft): Prec | null {
    if (!d.year.trim()) return null;
    if (!d.month) return 'year';
    return d.day.trim() ? 'day' : 'month';
  }

  async function compose(input: DateInput | string): Promise<{ ok: true; when: string; text: string } | { ok: false; text: string }> {
    if (typeof input === 'string') return { ok: false, text: input };
    try {
      const p = await ipc.timelineCompose(input);
      return { ok: true, when: p.when, text: `${p.secondary ? `${p.display_long} · ${p.secondary}` : p.display_long}` };
    } catch (e) {
      return { ok: false, text: t('timeline.ledger.unreadable', { reason: reason(e) }) };
    }
  }

  function refused(): { ok: false; text: string } {
    return { ok: false, text: t('timeline.ledger.refused', { reason: timeline.error ?? '' }) };
  }

  function stale() {
    clearTimeout(timer);
    seq.live++;
  }

  function persistWhen(tg: Target, when: string): Promise<boolean> {
    stale();
    if (tg.source === 'scene') return timeline.setScene(tg.id, { when });
    if (tg.source === 'event') return timeline.updateEvent(tg.id, { when, circa: when.startsWith('~') });
    if (tg.entry && tg.field) return timeline.setCodex(tg.entry, { [tg.field]: when });
    return Promise.resolve(false);
  }

  async function persistEnd(tg: Target, text: string): Promise<void> {
    stale();
    if (text === (tg.whenEnd ?? '')) return;
    const end = text || null;
    let ok = false;
    if (tg.source === 'scene') ok = await timeline.setScene(tg.id, { when_end: end });
    else if (tg.source === 'event') ok = await timeline.updateEvent(tg.id, { when_end: end });
    else if (tg.entry && tg.field === 'date') ok = await timeline.setCodex(tg.entry, { date_end: end });
    else return;
    if (!ok && showing(tg)) previewEnd = refused();
  }

  async function commitStart() {
    stale();
    const it = item;
    if (!it) return;
    const tg = targetOf(it);
    const n = ++seq.start;
    const r = await compose(inputOf(start, prec, it.start.circa));
    if (n !== seq.start || !fresh(tg)) return;
    if (showing(tg)) preview = r.ok ? null : r;
    if (!r.ok || r.when === tg.when) return;
    const ok = await persistWhen(tg, r.when);
    if (!ok && showing(tg)) preview = refused();
  }

  async function commitStop() {
    stale();
    const it = item;
    if (!it) return;
    const tg = targetOf(it);
    const n = ++seq.stop;
    const p = stopPrec(stop);
    if (p === null) {
      previewEnd = null;
      await persistEnd(tg, '');
      return;
    }
    const r = await compose(inputOf(stop, p, false));
    if (n !== seq.stop || !fresh(tg)) return;
    if (showing(tg)) previewEnd = r.ok ? null : r;
    if (r.ok) await persistEnd(tg, r.when);
  }

  let liveWhen = $state<string | null>(null);
  function liveStart() {
    stale();
    const it = item;
    if (!it) return;
    const tg = targetOf(it);
    const input = inputOf(start, prec, it.start.circa);
    timer = setTimeout(async () => {
      const n = ++seq.live;
      const r = await compose(input);
      if (n !== seq.live || !showing(tg)) return;
      preview = r.ok && r.when === tg.when ? null : { ok: r.ok, text: r.text };
      liveWhen = r.ok ? r.when : null;
    }, 220);
  }

  function liveStop() {
    stale();
    const it = item;
    const p = stopPrec(stop);
    if (!it || p === null) {
      previewEnd = null;
      return;
    }
    const tg = targetOf(it);
    const input = inputOf(stop, p, false);
    timer = setTimeout(async () => {
      const n = ++seq.live;
      const r = await compose(input);
      if (n !== seq.live || !showing(tg)) return;
      previewEnd = { ok: r.ok, text: r.text };
    }, 220);
  }

  async function setPrec(next: Prec) {
    if (next === prec) return;
    stale();
    prec = next;
    if (next !== 'year' && !start.month) start.month = '1';
    if (next === 'day' && !start.day.trim()) start.day = '1';
    await commitStart();
  }

  function check(text: string, set: (v: { ok: boolean; text: string } | null) => void) {
    stale();
    if (!text.trim() || !item) {
      set(null);
      return;
    }
    const tg = targetOf(item);
    timer = setTimeout(async () => {
      const n = ++seq.live;
      let v: { ok: boolean; text: string };
      try {
        const p = await ipc.timelineParse(text);
        v = { ok: true, text: p.secondary ? `${p.display_long} · ${p.secondary}` : p.display_long };
      } catch (e) {
        v = { ok: false, text: t('timeline.ledger.unreadable', { reason: reason(e) }) };
      }
      if (n === seq.live && showing(tg)) set(v);
    }, 220);
  }

  const people$ = () =>
    people
      .split(',')
      .map((p) => p.trim())
      .filter(Boolean);

  async function commitWhen() {
    stale();
    const it = item;
    if (!it) return;
    const text = whenText.trim();
    if (!text || text === it.when.replace(/^~/, '')) return;
    const tg = targetOf(it);
    const circa = it.start.circa && !/^(~|c\.|ca\.|circa)/i.test(text);
    const ok = await persistWhen(tg, it.source === 'scene' && circa ? `~${text}` : text);
    if (!ok && showing(tg)) preview = refused();
  }

  async function commitEnd() {
    stale();
    const it = item;
    if (!it) return;
    await persistEnd(targetOf(it), endText.trim());
  }

  async function setCirca(on: boolean) {
    stale();
    const it = item;
    if (!it) return;
    const base = it.when.replace(/^~/, '');
    if (it.source === 'scene') await timeline.setScene(it.id, { when: on ? `~${base}` : base });
    else if (it.source === 'event') await timeline.updateEvent(it.id, { circa: on });
    else if (it.entry && it.codex_field) await timeline.setCodex(it.entry, { [it.codex_field]: on ? `~${base}` : base });
  }

  async function togglePlotline(id: string) {
    const it = item;
    if (!it) return;
    const next = it.plotlines.includes(id) ? it.plotlines.filter((p) => p !== id) : [...it.plotlines, id];
    if (it.source === 'scene') await timeline.setScene(it.id, { plotlines: next });
    else if (it.source === 'event') await timeline.updateEvent(it.id, { plotlines: next });
  }

  async function commitPeople() {
    const it = item;
    if (!it) return;
    const next = people$();
    if (next.join('|') === it.cast.map((c) => c.name).join('|')) return;
    if (it.source === 'scene') {
      const pov = it.pov ? [it.pov] : [];
      await timeline.setScene(it.id, { participants: next.filter((p) => !pov.some((v) => v.toLowerCase() === p.toLowerCase()) && !it.cast.some((c) => c.entry && c.entry === it.pov && c.name === p)) });
    } else if (it.source === 'event') await timeline.updateEvent(it.id, { participants: next });
  }

  async function commitSceneText(it: TimelineItem, kind: 'title' | 'place' | 'notes') {
    if (kind === 'place' && place.trim() !== (it.location ?? '')) await timeline.setScene(it.id, { location: place.trim() || null });
    if (kind === 'notes' && notes.trim() !== (it.notes ?? '')) await timeline.setScene(it.id, { synopsis: notes.trim() || null });
  }

  async function commitEventText(it: TimelineItem, kind: 'title' | 'place' | 'notes') {
    if (kind === 'title' && titleText.trim() && titleText.trim() !== it.title) await timeline.updateEvent(it.id, { title: titleText.trim() });
    if (kind === 'place' && place.trim() !== (it.location ?? '')) await timeline.updateEvent(it.id, { location: place.trim() || null });
    if (kind === 'notes' && notes.trim() !== (it.notes ?? '')) await timeline.updateEvent(it.id, { notes: notes.trim() || null });
  }

  async function commitText(kind: 'title' | 'place' | 'notes') {
    const it = item;
    if (!it) return;
    if (it.source === 'scene') return commitSceneText(it, kind);
    if (it.source === 'event') return commitEventText(it, kind);
  }

  function enter(e: KeyboardEvent, run: () => Promise<void>) {
    if (e.key === 'Enter' && !e.isComposing) {
      e.preventDefault();
      void run();
    }
  }

  async function openWrite(it: TimelineItem) {
    await binder.select(it.id, { holdInput: true });
    if (binder.selectedId !== it.id) return;
    ui.view = 'write';
    await tick();
    editorSession.focus();
  }

  async function openCodex(it: TimelineItem) {
    if (it.entry) await openEntry(it.entry);
  }

  async function remove(it: TimelineItem) {
    await timeline.deleteEvent(it.id);
    timeline.announce = t('timeline.deleted', { title: it.title });
  }

  async function resolve(it: TimelineItem, issue: ContinuityIssue, how: 'memory' | 'shift') {
    const ok = how === 'memory' ? await timeline.markMemory(it, true) : await timeline.shiftDate(it, issue);
    if (ok) timeline.announce = how === 'memory' ? t('timeline.qy.markedMemory') : t('timeline.qy.shifted');
  }

  function words(text: string, issue: ContinuityIssue): [string, string, string] {
    const key = issue.kind === 'after_death' ? t('timeline.qy.afterDeathKey', { days: issue.days }) : t('timeline.qy.beforeBirthKey', { days: issue.days });
    const at = text.indexOf(key);
    if (at < 0) return [text, '', ''];
    return [text.slice(0, at), key, text.slice(at + key.length)];
  }

  const keepEra = (s: string) => s.replace(/(\d) (?=\p{L})/gu, '$1\u00a0');
  const fieldLabel = $derived(item?.codex_field === 'born' ? t('timeline.ledger.born') : item?.codex_field === 'died' ? t('timeline.ledger.died') : t('timeline.ledger.when'));
</script>

<div class="margin-in" class:phone data-testid="timeline-margin">
  {#if !item}
    <div class="m-top">
      <span class="m-kicker">{t('timeline.margin.overview')}</span>
      {#if onclose}
        <button type="button" class="m-close" aria-label={t('timeline.margin.close')} data-testid="timeline-margin-close" onclick={onclose}><span aria-hidden="true">×</span></button>
      {/if}
    </div>
    <section class="m-sec first" aria-labelledby="{uid}-cont">
      <h2 class="m-sec-h" id="{uid}-cont">{t('timeline.margin.continuity', { n: flaggedCount })}</h2>
      {#each snap.issues as issue (`${issue.item}${issue.entry}`)}
        {@const it = timeline.item(issue.item)}
        {#if it}
          {@const [a, b, c] = words(issueText(issue, it), issue)}
          <div class="qy-box" data-testid="timeline-qy-overview">
            <div class="qy-head"><span class="qy" aria-hidden="true" use:tip={t('timeline.qy.abbr')}>{t('timeline.mark.qy')}</span><span class="visually-hidden">{t('timeline.qy.abbr')}: </span><span>{t('timeline.qy.kind')}</span></div>
            <p class="qy-body">{a}<span class="ul">{b}</span>{c}</p>
            <div class="qy-acts"><button type="button" class="qy-act" data-testid="timeline-qy-show" onclick={() => onselect(issue.item)}><span class="u">{t('timeline.qy.show')}</span></button></div>
          </div>
        {/if}
      {:else}
        <div class="qy-box calm"><div class="qy-head"><span class="qy" aria-hidden="true" use:tip={t('timeline.qy.abbr')}>{t('timeline.mark.qy')}</span><span>{t('timeline.qy.none')}</span></div></div>
      {/each}
    </section>
    <section class="m-sec" aria-labelledby="{uid}-live">
      {#if snap.secondary}
        <h2 class="m-sec-h" id="{uid}-live">{t('timeline.margin.where')}</h2>
        <p class="m-cals-sub">{calendarName(snap.calendar)} · {calendarName(snap.secondary)}</p>
      {:else}
        <h2 class="m-sec-h" id="{uid}-live"><span>{t('timeline.margin.where')}</span><span class="m-cals">{calendarName(snap.calendar)}</span></h2>
      {/if}
      <div class="m-tally" data-testid="timeline-tally">
        <span>{t('timeline.margin.scenes')}</span><span class="t-n">{snap.counts.scenes}</span>
        <span>{t('timeline.margin.events')}</span><span class="t-n">{snap.counts.events}</span>
        <span>{t('timeline.margin.codex')}</span><span class="t-n">{snap.counts.codex}</span>
        <button type="button" data-testid="timeline-tally-unscheduled" onclick={() => (timeline.drawer = 'unscheduled')}><span class="u">{t('timeline.margin.unscheduled')}</span></button><span class="t-n">{snap.counts.unscheduled}</span>
      </div>
      <p class="m-ov-note">{t('timeline.margin.note')}</p>
      {#each snap.warnings as w (w)}
        <p class="m-warn" role="note">{w}</p>
      {/each}
    </section>
  {:else}
    <div class="m-top">
      <span class="m-kicker">{t('timeline.margin.ledger')}</span>
      <span class="m-src c-{tintOf(item)}">{sourceName(item.source)}</span>
      <span class="m-acts">
        {#if !phone}
          <button type="button" class="m-ov-btn" data-testid="timeline-overview" onclick={() => onselect(null)}>{t('timeline.margin.back')}{#if !onclose}&nbsp;<span aria-hidden="true">×</span>{/if}</button>
        {/if}
        {#if onclose}
          <button type="button" class="m-close" aria-label={t('timeline.margin.close')} data-testid="timeline-margin-close" onclick={onclose}><span aria-hidden="true">×</span></button>
        {/if}
      </span>
    </div>
    <h2 class="m-title" data-testid="timeline-ledger-title">{itemTitle(item)}</h2>
    <div class="m-readout">
      <strong data-testid="timeline-ledger-date">{item.display_long}{item.display_end ? ` → ${item.display_end}` : ''}</strong>
      <small data-testid="timeline-ledger-iso">{item.when}{item.when_end ? ` – ${item.when_end}` : ''}{item.derived ? ` · ${t('timeline.derived')}` : ''}</small>
    </div>
    {#if snap.secondary && item.secondary}
      <div class="m-second-cal" data-testid="timeline-second-line"><span>{t('timeline.secondLine', { name: calendarName(snap.secondary) })}</span><strong>{keepEra(item.secondary)}{item.secondary_end ? ` → ${keepEra(item.secondary_end)}` : ''}</strong></div>
    {/if}
    {#each issues as issue (issue.entry)}
      {@const [a, b, c] = words(issueText(issue, item), issue)}
      <div class="qy-box" data-testid="timeline-qy">
        <div class="qy-head"><span class="qy" aria-hidden="true" use:tip={t('timeline.qy.abbr')}>{t('timeline.mark.qy')}</span><span class="visually-hidden">{t('timeline.qy.abbr')}: </span><span>{t('timeline.qy.kind')}</span></div>
        <p class="qy-body">{a}<span class="ul">{b}</span>{c}</p>
        <div class="qy-acts">
          {#if item.source !== 'codex'}
            <button type="button" class="qy-act" data-testid="timeline-mark-memory" onclick={() => void resolve(item, issue, 'memory')}><span class="u">{t('timeline.qy.memory')}</span></button>
          {/if}
          <button type="button" class="qy-act alt" data-testid="timeline-shift" onclick={() => void resolve(item, issue, 'shift')}><span class="u">{t('timeline.qy.shift')}</span></button>
        </div>
      </div>
    {/each}
    {#if item.is_memory}
      <div class="qy-box calm" data-testid="timeline-memory-note">
        <div class="qy-head"><span class="qy">{t('timeline.mark.flashback')}</span><span>{t('timeline.qy.isMemory')}</span></div>
        <div class="qy-acts">
          <button type="button" class="qy-act alt" data-testid="timeline-unmark-memory" onclick={() => void timeline.markMemory(item, false)}><span class="u">{t('timeline.qy.unmark')}</span></button>
          {#if timeline.canUndo}
            <button type="button" class="qy-act alt" data-testid="timeline-qy-undo" onclick={() => void timeline.undo()}><span class="u">{t('timeline.undo')}</span></button>
          {/if}
        </div>
      </div>
    {/if}
    <section class="m-sec ledger">
      <div class="ledger-form">
        {#if item.source === 'event'}
          <div class="lf full">
            <label for="{uid}-title">{t('timeline.ledger.name')}</label>
            <input id="{uid}-title" type="text" class="plain" data-testid="timeline-ledger-name" bind:value={titleText} onchange={() => void commitText('title')} onkeydown={(e) => enter(e, () => commitText('title'))} />
          </div>
        {/if}
        {#if structured}
          <fieldset class="lf full lf-date" data-testid="timeline-ledger-when-form">
            <div class="lf-row">
              <legend class="lf-lab">{fieldLabel}</legend>
              <span class="prec" role="group" aria-label={t('timeline.ledger.precision')}>
                {#each PRECS as p, i (p)}
                  {#if i > 0}<span class="dot" aria-hidden="true">·</span>{/if}
                  <button type="button" class="prec-opt" aria-pressed={prec === p} data-testid="timeline-ledger-prec-{p}" onclick={() => void setPrec(p)}><span class="u">{t(`timeline.ledger.p.${p}`)}</span></button>
                {/each}
                <span class="dot" aria-hidden="true">·</span>
                <button type="button" class="prec-opt" aria-pressed={item.start.circa} data-testid="timeline-ledger-circa" onclick={() => void setCirca(!item.start.circa)}><span class="u">{t('timeline.ledger.circaShort')}</span></button>
              </span>
            </div>
            <div class="parts" class:with-era={showEra}>
              {#if showEra}
                <div class="pf era">
                  <span class="pl" id="{uid}-era">{t('timeline.ledger.era')}</span>
                  <Select labelledby="{uid}-era" testid="timeline-ledger-era" class="ul-sel" value={start.era} options={eraOptions} onchange={(v) => { start.era = v; void commitStart(); }} />
                </div>
              {/if}
              <div class="pf year">
                <label class="pl" for="{uid}-y">{t('timeline.ledger.year')}</label>
                <input id="{uid}-y" type="text" inputmode="numeric" data-testid="timeline-ledger-when" bind:value={start.year} oninput={liveStart} onchange={() => void commitStart()} onkeydown={(e) => enter(e, commitStart)} />
              </div>
              {#if prec !== 'year'}
                <div class="pf month">
                  <span class="pl" id="{uid}-m">{t('timeline.ledger.month')}</span>
                  <Select labelledby="{uid}-m" testid="timeline-ledger-month" class="ul-sel" value={start.month} options={monthOptions} onchange={(v) => { start.month = v; void commitStart(); }} />
                </div>
              {/if}
              {#if prec === 'day'}
                <div class="pf day">
                  <label class="pl" for="{uid}-d">{t('timeline.ledger.day')}</label>
                  <input id="{uid}-d" type="text" inputmode="numeric" data-testid="timeline-ledger-day" bind:value={start.day} oninput={liveStart} onchange={() => void commitStart()} onkeydown={(e) => enter(e, commitStart)} />
                </div>
                <div class="pf time">
                  <label class="pl" for="{uid}-t">{t('timeline.ledger.time')}</label>
                  <input id="{uid}-t" type="text" inputmode="numeric" placeholder={t('timeline.ledger.timeHint')} data-testid="timeline-ledger-time" bind:value={start.time} oninput={liveStart} onchange={() => void commitStart()} onkeydown={(e) => enter(e, commitStart)} />
                </div>
              {/if}
            </div>
            {#if liveWhen && liveWhen !== item.when}<p class="lf-iso" data-testid="timeline-ledger-live-iso">{liveWhen}</p>{/if}
          </fieldset>
          {#if preview}
            <p class="lf-hint" class:bad={!preview.ok} role="status" data-testid="timeline-ledger-preview">{preview.text}</p>
          {/if}
          {#if item.codex_field !== 'born' && item.codex_field !== 'died'}
            <fieldset class="lf full lf-date" data-testid="timeline-ledger-end-form">
              <legend class="lf-lab">{t('timeline.ledger.ends')} <span class="opt">{t('timeline.ledger.endsHint')}</span></legend>
              <div class="parts" class:with-era={showEra}>
                {#if showEra}
                  <div class="pf era">
                    <span class="pl" id="{uid}-eera">{t('timeline.ledger.era')}</span>
                    <Select labelledby="{uid}-eera" class="ul-sel" value={stop.era || start.era} options={eraOptions} onchange={(v) => { stop.era = v; void commitStop(); }} />
                  </div>
                {/if}
                <div class="pf year">
                  <label class="pl" for="{uid}-ey">{t('timeline.ledger.year')}</label>
                  <input id="{uid}-ey" type="text" inputmode="numeric" placeholder={EMPTY} data-testid="timeline-ledger-end" bind:value={stop.year} oninput={liveStop} onchange={() => void commitStop()} onkeydown={(e) => enter(e, commitStop)} />
                </div>
                <div class="pf month">
                  <span class="pl" id="{uid}-em">{t('timeline.ledger.month')}</span>
                  <Select labelledby="{uid}-em" class="ul-sel" value={stop.month} options={stopMonths} onchange={(v) => { stop.month = v; if (!v) stop.day = ''; void commitStop(); }} />
                </div>
                <div class="pf day">
                  <label class="pl" for="{uid}-ed">{t('timeline.ledger.day')}</label>
                  <input id="{uid}-ed" type="text" inputmode="numeric" placeholder={EMPTY} disabled={!stop.month} bind:value={stop.day} oninput={liveStop} onchange={() => void commitStop()} onkeydown={(e) => enter(e, commitStop)} />
                </div>
                <div class="pf time">
                  <label class="pl" for="{uid}-et">{t('timeline.ledger.time')}</label>
                  <input id="{uid}-et" type="text" inputmode="numeric" placeholder={stop.day.trim() ? t('timeline.ledger.timeHint') : EMPTY} disabled={!stop.day.trim()} bind:value={stop.time} oninput={liveStop} onchange={() => void commitStop()} onkeydown={(e) => enter(e, commitStop)} />
                </div>
              </div>
              {#if item.when_end}<p class="lf-iso">{item.when_end}</p>{/if}
            </fieldset>
            {#if previewEnd}
              <p class="lf-hint" class:bad={!previewEnd.ok} role="status" data-testid="timeline-ledger-preview-end">{previewEnd.text}</p>
            {/if}
          {/if}
        {:else}
          <div class="lf">
            <label for="{uid}-when">{fieldLabel}</label>
            <input id="{uid}-when" type="text" data-testid="timeline-ledger-when" bind:value={whenText} oninput={() => check(whenText, (v) => (preview = v))} onchange={() => void commitWhen()} onkeydown={(e) => enter(e, commitWhen)} />
          </div>
          {#if item.codex_field !== 'born' && item.codex_field !== 'died'}
            <div class="lf">
              <label for="{uid}-end">{t('timeline.ledger.ends')}</label>
              <input id="{uid}-end" type="text" data-testid="timeline-ledger-end" bind:value={endText} placeholder={t('timeline.ledger.endsHint')} oninput={() => check(endText, (v) => (previewEnd = v))} onchange={() => void commitEnd()} onkeydown={(e) => enter(e, commitEnd)} />
            </div>
          {/if}
          {#if preview || previewEnd}
            {@const p = preview ?? previewEnd}
            <p class="lf-hint" class:bad={!p?.ok} role="status" data-testid="timeline-ledger-preview">{p?.text}</p>
          {/if}
          <div class="lf-foot">
            <label class="lf-circa"><input type="checkbox" data-testid="timeline-ledger-circa" checked={item.start.circa} onchange={(e) => void setCirca(e.currentTarget.checked)} />{t('timeline.ledger.circa')}</label>
          </div>
        {/if}
        {#if item.source !== 'codex'}
          <div class="lf full">
            <span class="lf-lab" id="{uid}-pl">{t('timeline.ledger.plotlines')}</span>
            <div class="chips" role="group" aria-labelledby="{uid}-pl">
              {#each plotlines as p (p.id)}
                <button type="button" class="chip" aria-pressed={item.plotlines.includes(p.id)} data-testid="timeline-ledger-plotline" onclick={() => void togglePlotline(p.id)}><span class="u">{p.name ?? p.id}</span></button>
              {/each}
            </div>
          </div>
          <div class="lf full">
            <label for="{uid}-who">{t('timeline.ledger.people')}</label>
            <input id="{uid}-who" type="text" class="plain" data-testid="timeline-ledger-people" bind:value={people} onchange={() => void commitPeople()} onkeydown={(e) => enter(e, commitPeople)} />
          </div>
          <div class="lf full">
            <label for="{uid}-loc">{t('timeline.ledger.place')}</label>
            <input id="{uid}-loc" type="text" class="plain" bind:value={place} onchange={() => void commitText('place')} onkeydown={(e) => enter(e, () => commitText('place'))} />
          </div>
          <div class="lf full">
            <label for="{uid}-notes">{item.source === 'scene' ? t('timeline.ledger.synopsis') : t('timeline.ledger.notes')}</label>
            <textarea id="{uid}-notes" rows="3" bind:value={notes} onchange={() => void commitText('notes')}></textarea>
          </div>
        {/if}
      </div>
    </section>
    <div class="m-foot">
      {#if item.source === 'scene'}
        <button type="button" class="m-link" data-testid="timeline-open-write" onclick={() => void openWrite(item)}><span class="u">{t('timeline.openWrite')} <span aria-hidden="true">→</span></span></button>
      {:else if item.source === 'codex'}
        <button type="button" class="m-link" data-testid="timeline-open-codex" onclick={() => void openCodex(item)}><span class="u">{t('timeline.openCodex')} <span aria-hidden="true">→</span></span></button>
      {:else}
        <button type="button" class="m-link danger" data-testid="timeline-delete-event" onclick={() => void remove(item)}><span class="u">{t('timeline.deleteEvent')}</span></button>
      {/if}
    </div>
  {/if}
</div>

<style>
  .margin-in {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
  }
  .m-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    min-height: 28px;
  }
  .m-kicker {
    white-space: nowrap;
    font-size: 10.5px;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .m-src {
    font-size: 10px;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--c, var(--ink-2));
    border-bottom: 1.5px solid var(--c, var(--line));
    padding-bottom: 1px;
  }
  .m-ov-btn {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-height: 28px;
    font-size: 11.5px;
    color: var(--ink-3);
    padding: 2px 6px;
    border-radius: var(--radius-sm);
  }
  .m-ov-btn:hover {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .m-acts {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    margin-left: auto;
  }
  .m-top .m-close {
    margin-left: auto;
  }
  .m-acts .m-close {
    margin-left: 0;
  }
  .m-close {
    display: inline-grid;
    place-items: center;
    width: 28px;
    height: 28px;
    flex: none;
    border-radius: var(--radius-btn);
    font-size: 17px;
    line-height: 1;
    color: var(--ink-2);
  }
  .m-close:hover {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .m-cals {
    text-align: right;
    letter-spacing: 0.06em;
  }
  .m-cals-sub {
    margin: -5px 0 0;
    font-family: var(--serif);
    font-style: italic;
    font-size: 12px;
    color: var(--ink-3);
  }
  .m-title {
    margin: 0;
    font-family: var(--serif);
    font-weight: 400;
    font-size: 20px;
    line-height: 1.18;
    letter-spacing: -0.01em;
    color: var(--ink);
    overflow-wrap: anywhere;
  }
  .m-readout {
    padding: 3px 0 6px;
    border-bottom: 1px solid var(--line-soft);
  }
  .m-readout strong {
    display: block;
    font-family: var(--serif);
    font-weight: 400;
    font-size: 15px;
    color: var(--ink);
  }
  .m-readout small {
    display: block;
    font-family: 'IBM Plex Mono', ui-monospace, monospace;
    font-size: 11px;
    color: var(--ink-3);
    margin-top: 1px;
  }
  .m-second-cal {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 5px 0 4px;
    border-bottom: 1px solid var(--line-soft);
  }
  .m-second-cal span {
    font-size: 10px;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .m-second-cal strong {
    font-family: var(--serif);
    font-weight: 400;
    font-size: 12.5px;
    color: var(--ink);
  }
  .qy-box {
    padding: 8px 10px;
    border: 1px solid color-mix(in oklch, var(--shu) 55%, transparent);
    border-radius: 3px;
    background: linear-gradient(90deg, color-mix(in oklch, var(--shu) 8%, transparent), transparent 95%);
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .qy-box.calm {
    border-color: var(--line);
    background: color-mix(in oklab, var(--bg-rail) 55%, transparent);
  }
  .qy-head {
    display: flex;
    align-items: baseline;
    gap: 7px;
    font-size: 11px;
    color: var(--shu);
  }
  .qy-head .qy {
    font-family: var(--serif);
    font-style: italic;
    font-size: 15px;
    line-height: 1;
    text-decoration: none;
    cursor: help;
  }
  .qy-box.calm .qy-head {
    color: var(--ink-3);
  }
  .qy-body {
    margin: 0;
    font-family: var(--serif);
    font-style: italic;
    font-size: 13px;
    line-height: 1.52;
    color: var(--ink-2);
  }
  .qy-body .ul {
    color: var(--ink);
    text-decoration: underline wavy var(--shu) 1px;
    text-underline-offset: 3.5px;
    text-decoration-skip-ink: none;
  }
  .qy-acts {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 14px;
    margin-top: 2px;
  }
  .u {
    border-bottom: 1px solid transparent;
    padding-bottom: 2px;
  }
  .qy-act {
    display: inline-flex;
    align-items: center;
    min-height: 24px;
    font-size: 12px;
    color: var(--shu);
  }
  .qy-act .u {
    border-bottom-color: color-mix(in oklch, var(--shu) 50%, transparent);
  }
  .qy-act:hover {
    color: var(--ink);
  }
  .qy-act:hover .u {
    border-bottom-color: var(--ink);
  }
  .qy-act.alt {
    color: var(--ink-2);
  }
  .qy-act.alt .u {
    border-bottom-color: var(--line);
  }
  .qy-act.alt:hover {
    color: var(--akari);
  }
  .qy-act.alt:hover .u {
    border-bottom-color: var(--akari);
  }
  .m-sec {
    border-top: 1px solid var(--line-soft);
    padding-top: 9px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .m-sec.first {
    border-top: 0;
    padding-top: 0;
  }
  .m-sec-h {
    margin: 0;
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
    font-weight: 400;
    font-size: 10.5px;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .m-tally {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 6px 12px;
    font-size: 12.5px;
    color: var(--ink-2);
    align-items: baseline;
  }
  .t-n {
    font-variant-numeric: tabular-nums;
    color: var(--ink-3);
    text-align: right;
  }
  .m-tally button {
    display: inline-flex;
    align-items: center;
    color: var(--ink-2);
    text-align: left;
    justify-self: start;
  }
  .m-tally button .u {
    border-bottom-color: var(--line);
    padding-bottom: 1px;
  }
  .m-tally button:hover {
    color: var(--akari);
  }
  .m-tally button:hover .u {
    border-bottom-color: var(--akari);
  }
  .m-ov-note,
  .m-warn {
    margin: 4px 0 0;
    font-family: var(--serif);
    font-style: italic;
    font-size: 12.5px;
    line-height: 1.5;
    color: var(--ink-3);
  }
  .m-warn {
    color: var(--ink-2);
  }
  .ledger-form {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px 10px;
  }
  .lf {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .lf.full,
  .lf-foot,
  .lf-hint {
    grid-column: 1 / -1;
  }
  .lf label,
  .lf-lab {
    font-size: 10px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .lf input[type='text'],
  .lf textarea {
    width: 100%;
    min-width: 0;
    min-height: 28px;
    background: transparent;
    border: 0;
    border-bottom: 1px solid var(--line);
    padding: 3px 1px;
    font-family: 'IBM Plex Mono', ui-monospace, monospace;
    font-size: 12px;
    color: var(--ink);
    font-variant-numeric: tabular-nums;
  }
  .lf input.plain,
  .lf textarea {
    font-family: var(--sans);
    font-size: 13px;
  }
  .lf textarea {
    resize: none;
    border: 0;
    border-bottom: 1px solid var(--line);
    border-radius: 0;
    padding: 3px 1px;
    line-height: 1.5;
    background: transparent;
  }
  .lf-date {
    margin: 0;
    padding: 0;
    border: 0;
    min-width: 0;
    gap: 4px;
  }
  .lf-row {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 2px 8px;
  }
  .lf-date legend {
    float: left;
    padding: 0;
  }
  .lf-date > legend + .parts {
    clear: both;
  }
  .opt {
    text-transform: none;
    letter-spacing: 0;
    font-family: var(--serif);
    font-style: italic;
    font-size: 11.5px;
  }
  .prec {
    display: inline-flex;
    align-items: baseline;
    flex-wrap: wrap;
    gap: 0 5px;
    font-size: 11.5px;
  }
  .prec .dot {
    color: var(--ink-3);
  }
  .prec-opt {
    display: inline-flex;
    align-items: center;
    min-height: 24px;
    font-size: 11.5px;
    color: var(--ink-3);
  }
  .prec-opt:hover {
    color: var(--ink);
  }
  .prec-opt[aria-pressed='true'] {
    color: var(--ink);
  }
  .prec-opt[aria-pressed='true'] .u {
    border-bottom-color: var(--akari);
  }
  .parts {
    display: grid;
    grid-template-columns: 62px minmax(0, 1fr) 44px;
    gap: 6px 10px;
    align-items: end;
  }
  .pf {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .pf.era {
    grid-column: 1 / -1;
  }
  .pf.time {
    grid-column: 1;
  }
  .pl {
    font-size: 9.5px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .lf-date input:disabled {
    opacity: 0.45;
  }
  .lf-date :global(.ul-sel) {
    min-height: 28px;
    padding: 3px 1px;
    border: 0;
    border-bottom: 1px solid var(--line);
    border-radius: 0;
    background: transparent;
    font-family: var(--serif);
    font-size: 13.5px;
  }
  .lf-date :global(.ul-sel:focus-visible) {
    border-bottom-color: var(--akari);
    box-shadow: none;
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  .lf-iso {
    margin: 2px 0 0;
    font-family: 'IBM Plex Mono', ui-monospace, monospace;
    font-size: 11px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .lf input:focus:not(:focus-visible),
  .lf textarea:focus:not(:focus-visible) {
    outline: none;
    border-bottom-color: var(--akari);
  }
  .lf input:focus-visible,
  .lf textarea:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
    border-bottom-color: var(--akari);
  }
  .lf-hint {
    margin: 0;
    font-family: var(--serif);
    font-style: italic;
    font-size: 12px;
    color: var(--ink-2);
  }
  .lf-hint.bad {
    color: var(--shu);
  }
  .lf-circa {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 28px;
    font-family: var(--serif);
    font-style: italic;
    font-size: 12.5px;
    color: var(--ink-2);
    cursor: pointer;
  }
  .lf-circa input {
    accent-color: var(--akari);
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 12px;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    min-height: 26px;
    font-size: 12.5px;
    color: var(--ink-3);
  }
  .chip[aria-pressed='true'] {
    color: var(--ink);
  }
  .chip[aria-pressed='true'] .u {
    border-bottom-color: var(--akari);
  }
  .chip:hover {
    color: var(--ink);
  }
  .m-foot {
    display: flex;
    justify-content: flex-start;
    gap: 14px;
    border-top: 1px solid var(--line-soft);
    padding-top: 9px;
  }
  .m-link {
    display: inline-flex;
    align-items: center;
    min-height: 28px;
    font-size: 12.5px;
    color: var(--ink-2);
  }
  .m-link .u {
    border-bottom-color: var(--line);
  }
  .m-link:hover {
    color: var(--akari);
  }
  .m-link:hover .u {
    border-bottom-color: var(--akari);
  }
  .m-link.danger:hover {
    color: var(--shu);
  }
  .m-link.danger:hover .u {
    border-bottom-color: var(--shu);
  }
  .phone .m-ov-btn,
  .phone .qy-act,
  .phone .chip,
  .phone .m-link,
  .phone .lf-circa,
  .phone .prec-opt,
  .phone .m-tally button,
  .phone .lf input[type='text'],
  .phone .lf-date :global(.ul-sel),
  :global(:is([data-platform='android'], [data-platform='ios'])) .margin-in .m-ov-btn,
  :global(:is([data-platform='android'], [data-platform='ios'])) .margin-in .qy-act,
  :global(:is([data-platform='android'], [data-platform='ios'])) .margin-in .chip,
  :global(:is([data-platform='android'], [data-platform='ios'])) .margin-in .m-link,
  :global(:is([data-platform='android'], [data-platform='ios'])) .margin-in .lf-circa,
  :global(:is([data-platform='android'], [data-platform='ios'])) .margin-in .prec-opt,
  :global(:is([data-platform='android'], [data-platform='ios'])) .margin-in .m-tally button,
  :global(:is([data-platform='android'], [data-platform='ios'])) .margin-in .lf input[type='text'],
  :global(:is([data-platform='android'], [data-platform='ios'])) .margin-in .lf-date :global(.ul-sel) {
    min-height: 44px;
  }
  .phone .m-close,
  :global(:is([data-platform='android'], [data-platform='ios'])) .margin-in .m-close {
    width: 44px;
    height: 44px;
    font-size: 20px;
  }
  .phone .prec-opt,
  :global(:is([data-platform='android'], [data-platform='ios'])) .margin-in .prec-opt {
    min-width: 44px;
    justify-content: center;
  }
</style>
