<script module lang="ts">
  export const SERIES_CODEX_MARKER = 'kalem-series-codex-v1';
</script>

<script lang="ts">
  import { onDestroy } from 'svelte';
  import { t } from '../../i18n';
  import {
    KalemError,
    type SeriesCodexBookEntry,
    type SeriesCodexDetail,
    type SeriesCodexGroup,
    type SeriesCodexSnapshot,
    type SeriesOverview,
    type SeriesPullFields,
    type SeriesPullResult,
  } from '../../ipc';
  import { mobile } from '../../mobile/hooks.svelte';
  import { buildFieldDiffRows } from '../../series/fieldDiff';
  import {
    createSeriesRecord,
    fetchSeriesCodex,
    fetchSeriesCodexPair,
    fetchSeriesOverview,
    mapSeriesError,
    pullSeriesCodexEntry,
    syncOpenSeriesMeta,
  } from '../../series/seriesData';
  import { deskDock } from '../../stores/deskDock.svelte';
  import { project } from '../../stores/project.svelte';
  import { series } from '../../stores/series.svelte';
  import { ui } from '../../stores/ui.svelte';
  import Select from '../ui/Select.svelte';

  const ALL_FIELDS = ['title', 'aliases', 'summary', 'body', 'meta', 'family', 'name', 'link', 'portrait'] as const;

  let subView = $derived(series.codexSubView);
  let snapshot = $state.raw<SeriesCodexSnapshot | null>(null);
  let overview = $state.raw<SeriesOverview | null>(null);
  let loading = $state(false);
  let error = $state<string | null>(null);

  let query = $state('');
  let kindFilter = $state<string>('all');
  let differsOnly = $state(false);

  let selectedGroupKey = $state<string | null>(null);
  let sourceProjectId = $state<string>('');
  let sourceDetail = $state.raw<SeriesCodexDetail | null>(null);
  let openDetail = $state.raw<SeriesCodexDetail | null>(null);
  let loadingDetail = $state(false);
  let selectedFields = $state<string[]>([]);
  let sameNameConfirmed = $state(false);
  let pulling = $state(false);
  let pullNotice = $state<string | null>(null);
  let pullNotes = $state<string[]>([]);
  let settingUpDevice = $state(false);

  let loadSeq = 0;
  let detailSeq = 0;

  const activeSeries = $derived(series.currentSeries);

  const unregisterPhoneDetail = deskDock.registerInDeskBack(
    'series-codex-detail',
    () => mobile.isPhone && !!selectedGroupKey,
    () => {
      if (!mobile.isPhone || !selectedGroupKey) return false;
      selectedGroupKey = null;
      return true;
    },
  );
  onDestroy(() => {
    unregisterPhoneDetail();
    series.codexSubView = 'codex';
  });

  function groupKey(g: SeriesCodexGroup): string {
    return g.key;
  }

  async function handleAdoptDeviceSeries(): Promise<void> {
    if (!project.info?.series_id || settingUpDevice) return;
    settingUpDevice = true;
    error = null;
    try {
      const title = project.info.series?.trim() || project.info.title;
      await createSeriesRecord(title, true, project.info.series_number ?? null);
    } catch (e) {
      error = mapSeriesError(e);
    } finally {
      settingUpDevice = false;
    }
  }

  async function reloadAll(seriesId: string): Promise<void> {
    const seq = ++loadSeq;
    const session = project.session;
    loading = true;
    error = null;
    try {
      const [snap, ov] = await Promise.all([fetchSeriesCodex(seriesId), fetchSeriesOverview(seriesId)]);
      if (seq !== loadSeq || project.session !== session) return;
      snapshot = snap;
      overview = ov;
    } catch (e) {
      if (seq !== loadSeq || project.session !== session) return;
      error = mapSeriesError(e);
      ui.report(e);
    } finally {
      if (seq === loadSeq) loading = false;
    }
  }

  $effect(() => {
    const cur = activeSeries;
    if (!cur) {
      snapshot = null;
      overview = null;
      selectedGroupKey = null;
      return;
    }
    void reloadAll(cur.id);
  });

  const openBookMismatch = $derived(
    overview?.books.find((b) => b.is_open && b.meta_mismatch) ?? null,
  );

  const kindOptions = $derived.by(() => {
    if (!snapshot) return [];
    const seen = new Map<string, string>();
    for (const g of snapshot.groups) {
      const id = g.kind === 'custom' && g.custom_kind ? `custom:${g.custom_kind}` : g.kind;
      if (!seen.has(id)) {
        const label =
          g.kind === 'custom'
            ? (g.custom_kind_name?.trim() || g.custom_kind || g.kind)
            : t(`codex.kind.${g.kind}`);
        seen.set(id, label);
      }
    }
    return [...seen.entries()].map(([id, label]) => ({ id, label }));
  });

  function entryMatchesQuery(e: SeriesCodexBookEntry, q: string): boolean {
    if (e.title.toLowerCase().includes(q)) return true;
    return e.aliases.some((a) => a.text.toLowerCase().includes(q));
  }

  const filteredGroups = $derived.by(() => {
    if (!snapshot) return [];
    const q = query.trim().toLowerCase();
    return snapshot.groups.filter((g) => {
      const k = g.kind === 'custom' && g.custom_kind ? `custom:${g.custom_kind}` : g.kind;
      if (kindFilter !== 'all' && k !== kindFilter) return false;
      if (differsOnly && g.differing_fields.length === 0) return false;
      if (!q) return true;
      return g.title.toLowerCase().includes(q) || g.entries.some((e) => entryMatchesQuery(e, q));
    });
  });

  const selectedGroup = $derived(
    selectedGroupKey ? (snapshot?.groups.find((g) => groupKey(g) === selectedGroupKey) ?? null) : null,
  );

  const openBookEntry = $derived<SeriesCodexBookEntry | null>(
    selectedGroup?.entries.find((e) => e.is_open) ?? null,
  );

  const siblingEntries = $derived<SeriesCodexBookEntry[]>(
    selectedGroup?.entries.filter((e) => !e.is_open) ?? [],
  );

  const chosenSourceEntry = $derived<SeriesCodexBookEntry | null>(
    siblingEntries.find((e) => e.project_id === sourceProjectId) ?? siblingEntries[0] ?? null,
  );

  const activeDiffFields = $derived<string[]>(
    openBookEntry && sourceDetail ? sourceDetail.differing_fields : (selectedGroup?.differing_fields ?? []),
  );

  const entryTitleById = $derived.by(() => {
    const map = new Map<string, string>();
    for (const g of snapshot?.groups ?? []) {
      for (const e of g.entries) {
        if (!map.has(e.entry_id)) map.set(e.entry_id, e.title);
      }
    }
    return map;
  });

  const fieldDiffRows = $derived(
    sourceDetail ? buildFieldDiffRows(sourceDetail, openDetail, activeDiffFields, entryTitleById) : [],
  );

  async function selectGroup(g: SeriesCodexGroup): Promise<void> {
    selectedGroupKey = groupKey(g);
    pullNotice = null;
    pullNotes = [];
    sameNameConfirmed = false;
    const firstSib = g.entries.find((e) => !e.is_open);
    sourceProjectId = firstSib?.project_id ?? '';
    selectedFields = g.differing_fields.length > 0 ? [...g.differing_fields] : [...ALL_FIELDS];
    await loadDetailsForSelection(g, firstSib ?? null);
  }

  async function loadDetailsForSelection(g: SeriesCodexGroup, src: SeriesCodexBookEntry | null): Promise<void> {
    const cur = activeSeries;
    if (!cur || !src) {
      sourceDetail = null;
      openDetail = null;
      return;
    }
    const seq = ++detailSeq;
    const session = project.session;
    loadingDetail = true;
    try {
      const openEntry = g.entries.find((e) => e.is_open) ?? null;
      const pair = await fetchSeriesCodexPair(
        cur.id,
        { project_id: src.project_id, entry_id: src.entry_id },
        openEntry ? { project_id: openEntry.project_id, entry_id: openEntry.entry_id } : null,
      );
      if (seq !== detailSeq || project.session !== session) return;
      if (!pair.flushed) {
        sourceDetail = null;
        openDetail = null;
        pullNotice = t('series.unsavedBlocked');
        loadingDetail = false;
        return;
      }
      sourceDetail = pair.sourceDetail;
      openDetail = pair.openDetail;
      if (openEntry && pair.sourceDetail.differing_fields.length > 0) {
        selectedFields = [...pair.sourceDetail.differing_fields];
      } else if (!openEntry) {
        selectedFields = [...ALL_FIELDS];
      }
    } catch (e) {
      if (seq !== detailSeq) return;
      ui.report(e);
    } finally {
      if (seq === detailSeq) loadingDetail = false;
    }
  }

  function toggleField(field: string): void {
    if (selectedFields.includes(field)) {
      selectedFields = selectedFields.filter((f) => f !== field);
    } else {
      selectedFields = [...selectedFields, field];
    }
  }

  function buildPullFields(list: readonly string[]): SeriesPullFields {
    const has = (k: string) => list.includes(k);
    return {
      title: has('title'),
      aliases: has('aliases'),
      summary: has('summary'),
      body: has('body'),
      meta: has('meta'),
      family: has('family'),
      name: has('name'),
      link: has('link'),
      portrait: has('portrait'),
    };
  }

  function canPullNow(): boolean {
    if (!activeSeries || !selectedGroup || !chosenSourceEntry || !sourceDetail) return false;
    if (!project.openContext?.instance || pulling || selectedFields.length === 0) return false;
    return !(openBookEntry && selectedGroup.match_kind === 'name' && !sameNameConfirmed);
  }

  function notifyPullOutcome(r: SeriesPullResult, fallbackTitle: string, isUpdate: boolean): void {
    const extra: string[] = [];
    if (r.kind_registered) extra.push(t('series.pullKindRegistered'));
    if (r.dropped_family_links.length > 0) {
      extra.push(t('series.pullDroppedFamily', { names: r.dropped_family_links.join(', ') }));
    }
    if (r.durability_warnings.length > 0) extra.push(t('series.pullDurabilityWarn'));
    if (r.portrait_skipped && !r.partial_failure) extra.push(t('series.pullPortraitSkipped'));
    pullNotes = extra;
    if (r.partial_failure) {
      pullNotice = t('series.pullPartial', { message: mapSeriesError(r.partial_failure) });
    } else if (r.portrait_skipped) {
      ui.toast(t('series.pullPortraitSkipped'), 'warn', { key: 'series-pull' });
    } else {
      ui.toast(t(isUpdate ? 'series.pullUpdated' : 'series.pullCopied', { title: r.entry?.title ?? fallbackTitle }), 'info', {
        key: 'series-pull',
      });
    }
  }

  function findRefreshedGroup(srcProjectId: string, srcEntryId: string): SeriesCodexGroup | null {
    if (!snapshot) return null;
    if (selectedGroupKey) {
      const exact = snapshot.groups.find((g) => groupKey(g) === selectedGroupKey);
      if (exact) return exact;
    }
    return snapshot.groups.find((g) => g.entries.some((e) => e.project_id === srcProjectId && e.entry_id === srcEntryId)) ?? null;
  }

  async function handlePull(): Promise<void> {
    if (!canPullNow()) return;
    const cur = activeSeries!;
    const g = selectedGroup!;
    const src = chosenSourceEntry!;
    const wasUpdate = !!openBookEntry;
    pulling = true;
    pullNotice = null;
    pullNotes = [];
    try {
      const res = await pullSeriesCodexEntry({
        series_id: cur.id,
        expected_instance: project.openContext!.instance,
        source_project_id: src.project_id,
        source_entry_id: src.entry_id,
        expected_source_file_hash: sourceDetail!.file_hash,
        mode: wasUpdate ? 'update' : 'copy',
        target_entry_id: openBookEntry?.entry_id,
        expected_target_file_hash: openDetail?.file_hash,
        fields: buildPullFields(selectedFields),
      });
      if (!res.flushed) {
        pullNotice = t('series.unsavedBlocked');
        return;
      }
      notifyPullOutcome(res.result, g.title, wasUpdate);
      await reloadAll(cur.id);
      const refreshedGroup = findRefreshedGroup(src.project_id, src.entry_id);
      if (refreshedGroup) {
        selectedGroupKey = groupKey(refreshedGroup);
        const refreshedSrc = refreshedGroup.entries.find((e) => e.project_id === src.project_id) ?? null;
        await loadDetailsForSelection(refreshedGroup, refreshedSrc);
      }
    } catch (e) {
      if (e instanceof KalemError && (e.kind === 'conflict' || e.message.includes('changed'))) {
        sameNameConfirmed = false;
        pullNotice = t('series.pullConflict');
        await reloadAll(cur.id);
        const refreshedGroup = findRefreshedGroup(src.project_id, src.entry_id);
        if (refreshedGroup) {
          selectedGroupKey = groupKey(refreshedGroup);
          const refreshedSrc = refreshedGroup.entries.find((e) => e.project_id === src.project_id) ?? null;
          await loadDetailsForSelection(refreshedGroup, refreshedSrc);
        }
      } else {
        pullNotice = mapSeriesError(e);
      }
    } finally {
      pulling = false;
    }
  }

  async function handleSyncMeta(): Promise<void> {
    if (!activeSeries) return;
    try {
      await syncOpenSeriesMeta(activeSeries.id);
      await reloadAll(activeSeries.id);
      ui.toast(t('series.metaUpdated'), 'info', { key: 'series-meta' });
    } catch (e) {
      ui.report(e);
    }
  }

  const showPhoneDetail = $derived(mobile.isPhone && !!selectedGroup);
</script>

<div class="sc-root" data-testid="series-codex-view" data-marker={SERIES_CODEX_MARKER}>
  {#if !activeSeries}
    <div class="sc-empty-box">
      {#if project.info?.series_id}
        <p>{t('series.deviceSetupNotice', { series: project.info.series || project.info.title })}</p>
        <button
          type="button"
          class="sc-btn primary"
          disabled={settingUpDevice}
          data-testid="series-codex-device-setup"
          onclick={() => void handleAdoptDeviceSeries()}
        >
          {t('series.deviceSetupAction')}
        </button>
        {#if error}
          <p class="sc-err" role="alert" data-testid="series-codex-adopt-error">{error}</p>
        {/if}
      {:else}
        <p>{t('series.notInSeries')}</p>
        <button type="button" class="sc-btn primary" onclick={() => series.openModal()}>
          {t('series.manage')}
        </button>
      {/if}
    </div>
  {:else}
    <div class="sc-top">
      <div class="sc-top-l">
        <strong class="sc-series-name">{activeSeries.title}</strong>
        <span class="sc-muted">
          {t(activeSeries.book_count === 1 ? 'series.bookCount1' : 'series.bookCount', { n: activeSeries.book_count })}
        </span>
        <div class="sc-sub-tabs" role="tablist" aria-label={t('series.title')}>
          <button
            type="button"
            role="tab"
            class="sc-tab"
            aria-selected={subView === 'codex'}
            data-testid="series-sub-codex"
            onclick={() => (series.codexSubView = 'codex')}
          >
            {t('series.codexTab')}
          </button>
          <button
            type="button"
            role="tab"
            class="sc-tab"
            aria-selected={subView === 'timeline'}
            data-testid="series-sub-timeline"
            onclick={() => (series.codexSubView = 'timeline')}
          >
            {t('series.timelineTab')}
          </button>
        </div>
      </div>
      <div class="sc-top-r">
        <span class="sc-note">{t('series.deviceLocalShort')}</span>
        <button type="button" class="sc-btn" data-testid="series-codex-manage" onclick={() => series.openModal(activeSeries.id)}>
          {t('series.manage')}
        </button>
      </div>
    </div>

    {#if openBookMismatch}
      <div class="sc-banner" data-testid="series-codex-mismatch">
        <span>{t('series.metaMismatch')}</span>
        <button type="button" class="sc-btn primary" onclick={() => void handleSyncMeta()}>
          {t('series.updateMeta')}
        </button>
      </div>
    {/if}

    {#if subView === 'timeline'}
      {#await import('./SeriesTimelineTab.svelte') then m}
        <m.default seriesId={activeSeries.id} />
      {:catch}
        <p class="sc-muted">{t('room.loadFailed')}</p>
      {/await}
    {:else if loading && !snapshot}
      <p class="sc-muted">{t('series.loading')}</p>
    {:else if error}
      <p class="sc-err" role="alert">{error}</p>
    {:else if snapshot}
      {#if snapshot.unavailable_books.length > 0}
        <div class="sc-banner" data-testid="series-unavailable-banner">
          <span>
            {t(snapshot.unavailable_books.length === 1 ? 'series.unavailableBooks1' : 'series.unavailableBooks', {
              n: snapshot.unavailable_books.length,
            })}
          </span>
          <button type="button" class="sc-btn" onclick={() => series.openModal(activeSeries.id)}>
            {t('series.relocate')}
          </button>
        </div>
      {/if}

      {#if snapshot.truncated}
        <div class="sc-banner" data-testid="series-codex-truncated">
          <span>{t('series.truncatedNotice')}</span>
        </div>
      {/if}

      <div class="sc-filters">
        <input
          type="search"
          class="sc-search"
          bind:value={query}
          placeholder={t('series.filterPlaceholder')}
          aria-label={t('series.filterPlaceholder')}
          data-testid="series-codex-search"
        />
        <button
          type="button"
          class="sc-pill-btn"
          aria-pressed={differsOnly}
          data-testid="series-filter-differs"
          onclick={() => (differsOnly = !differsOnly)}
        >
          {t('series.differs')}
        </button>
        {#if kindOptions.length > 1}
          <button
            type="button"
            class="sc-pill-btn"
            aria-pressed={kindFilter === 'all'}
            onclick={() => (kindFilter = 'all')}
          >
            {t('codex.allKinds')}
          </button>
          {#each kindOptions as k (k.id)}
            <button
              type="button"
              class="sc-pill-btn"
              aria-pressed={kindFilter === k.id}
              onclick={() => (kindFilter = kindFilter === k.id ? 'all' : k.id)}
            >
              {k.label}
            </button>
          {/each}
        {/if}
      </div>

      <div class="sc-split" class:phone-detail={showPhoneDetail}>
        <div class="sc-list-pane">
          {#if filteredGroups.length === 0}
            <p class="sc-muted">{t('series.noCodexMatches')}</p>
          {:else}
            <ul class="sc-list" data-testid="series-codex-list">
              {#each filteredGroups as g (groupKey(g))}
                {@const key = groupKey(g)}
                <li>
                  <button
                    type="button"
                    class="sc-row"
                    class:active={selectedGroupKey === key}
                    data-testid="series-codex-row"
                    onclick={() => void selectGroup(g)}
                  >
                    <div class="sc-row-top">
                      <span class="sc-row-title">{g.title}</span>
                      <div class="sc-badges">
                        {#if g.differing_fields.length > 0}
                          <span class="sc-badge diff" data-testid="series-badge-differs">{t('series.differs')}</span>
                        {/if}
                        {#if g.match_kind === 'name'}
                          <span class="sc-badge name" data-testid="series-badge-samename">{t('series.sameName')}</span>
                        {/if}
                      </div>
                    </div>
                    <div class="sc-row-books">
                      {#each g.entries as e (`${e.project_id}:${e.entry_id}`)}
                        <span class="sc-book-chip" class:open={e.is_open}>
                          {e.book_number ? `#${e.book_number} · ` : ''}{e.book_title}
                        </span>
                      {/each}
                    </div>
                  </button>
                </li>
              {/each}
            </ul>
          {/if}
        </div>

        <div class="sc-detail-pane" data-testid="series-codex-detail">
          {#if !selectedGroup}
            <p class="sc-muted">{t('series.selectEntryHint')}</p>
          {:else}
            {#if mobile.isPhone}
              <button type="button" class="sc-btn sc-back" data-testid="series-detail-back" onclick={() => (selectedGroupKey = null)}>
                <span aria-hidden="true">←</span>
                <span>{t('common.back')}</span>
              </button>
            {/if}

            <header class="sc-dhead">
              <h3>{selectedGroup.title}</h3>
              {#if siblingEntries.length > 1}
                <div class="sc-src-pick">
                  <Select
                    testid="series-source-book"
                    label={t('series.sourceBook')}
                    value={chosenSourceEntry?.project_id ?? ''}
                    options={siblingEntries.map((e) => ({
                      value: e.project_id,
                      label: e.book_number ? `#${e.book_number} · ${e.book_title}` : e.book_title,
                    }))}
                    onchange={(v) => {
                      sourceProjectId = v;
                      const next = siblingEntries.find((e) => e.project_id === v) ?? null;
                      if (selectedGroup) void loadDetailsForSelection(selectedGroup, next);
                    }}
                  />
                </div>
              {/if}
            </header>

            {#if pullNotice}
              <div class="sc-alert" role="alert" data-testid="series-pull-notice">{pullNotice}</div>
            {/if}
            {#each pullNotes as note, ni (ni)}
              <div class="sc-banner" data-testid="series-pull-extra">{note}</div>
            {/each}

            {#if siblingEntries.length === 0}
              <p class="sc-muted">{t('series.onlyInThisBook')}</p>
            {:else if loadingDetail}
              <p class="sc-muted">{t('series.loading')}</p>
            {:else if sourceDetail}
              <div class="sc-compare">
                <div class="sc-col">
                  <h4>{chosenSourceEntry?.book_title}</h4>
                  {#if sourceDetail.summary}
                    <p class="sc-summary">{sourceDetail.summary}</p>
                  {/if}
                  <pre class="sc-body-preview">{sourceDetail.body || t('series.emptyBody')}</pre>
                </div>
                {#if openDetail}
                  <div class="sc-col">
                    <h4>{t('series.thisBook')}</h4>
                    {#if openDetail.summary}
                      <p class="sc-summary">{openDetail.summary}</p>
                    {/if}
                    <pre class="sc-body-preview">{openDetail.body || t('series.emptyBody')}</pre>
                  </div>
                {/if}
              </div>

              {#if fieldDiffRows.length > 0}
                <div class="sc-diff-table" data-testid="series-field-diffs">
                  <div class="sc-diff-head">{t('series.fieldDiffHeading')}</div>
                  <dl class="sc-diff-list">
                    {#each fieldDiffRows as row (row.field)}
                      <dt>{row.label}</dt>
                      <dd>{row.source} → {row.target}</dd>
                    {/each}
                  </dl>
                </div>
              {/if}

              <fieldset class="sc-fields">
                <legend>{t('series.fieldsToPull')}</legend>
                <div class="sc-field-grid">
                  {#each ALL_FIELDS as f (f)}
                    <label class="sc-fcheck" class:differs={activeDiffFields.includes(f)}>
                      <input
                        type="checkbox"
                        checked={selectedFields.includes(f)}
                        data-testid="series-field-{f}"
                        onchange={() => toggleField(f)}
                      />
                      <span>{t(`series.field.${f}`)}</span>
                    </label>
                  {/each}
                </div>
              </fieldset>

              {#if openBookEntry && selectedGroup.match_kind === 'name'}
                <label class="sc-confirm-same" data-testid="series-samename-confirm">
                  <input type="checkbox" bind:checked={sameNameConfirmed} />
                  <span>{t('series.sameNameConfirm')}</span>
                </label>
              {/if}

              <div class="sc-pull-bar">
                <button
                  type="button"
                  class="sc-btn primary"
                  disabled={pulling || selectedFields.length === 0 || (!!openBookEntry && selectedGroup.match_kind === 'name' && !sameNameConfirmed)}
                  data-testid="series-pull-submit"
                  onclick={() => void handlePull()}
                >
                  {t(openBookEntry ? 'series.updateThisBook' : 'series.copyToThisBook')}
                </button>
              </div>
            {/if}
          {/if}
        </div>
      </div>
    {/if}
  {/if}
</div>

<style>
  .sc-root {
    flex: 1 1 auto;
    min-height: 0;
    overflow-y: auto;
    padding: 14px var(--room-x-end) 48px var(--room-x);
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .sc-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 10px 16px;
  }
  .sc-top-l,
  .sc-top-r {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px;
  }
  .sc-series-name {
    font-size: 15px;
    color: var(--ink);
  }
  .sc-sub-tabs {
    display: inline-flex;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    overflow: hidden;
  }
  .sc-tab {
    min-height: 32px;
    padding: 4px 12px;
    border: 0;
    background: transparent;
    color: var(--ink-2);
    font-size: 12.5px;
    cursor: pointer;
  }
  .sc-tab[aria-selected='true'] {
    background: var(--bg-raise);
    color: var(--ink);
    font-weight: 500;
  }
  .sc-note,
  .sc-muted {
    font-size: 12.5px;
    color: var(--ink-3);
  }
  .sc-err {
    color: var(--shu);
    font-size: 13px;
  }
  .sc-banner,
  .sc-alert {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 10px;
    padding: 10px 12px;
    border-radius: var(--radius-card);
    font-size: 13px;
  }
  .sc-banner {
    border: 1px solid var(--line);
    background: var(--bg-raise);
    color: var(--ink);
  }
  .sc-alert {
    border: 1px solid var(--shu);
    background: var(--bg-drawer);
    color: var(--shu);
  }
  .sc-filters {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }
  .sc-search {
    flex: 1 1 180px;
    max-width: 300px;
    padding: 6px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg);
    color: var(--ink);
    font-size: 13px;
  }
  .sc-pill-btn {
    min-height: 32px;
    padding: 4px 11px;
    border: 1px solid var(--line);
    border-radius: 999px;
    background: transparent;
    color: var(--ink-2);
    font-size: 12.5px;
    cursor: pointer;
  }
  .sc-pill-btn[aria-pressed='true'] {
    border-color: var(--akari);
    color: var(--akari);
    background: var(--bg-raise);
  }
  .sc-split {
    display: grid;
    grid-template-columns: minmax(260px, 340px) 1fr;
    gap: 16px;
    align-items: start;
  }
  .sc-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .sc-row {
    width: 100%;
    text-align: left;
    padding: 10px 12px;
    border: 1px solid var(--line-soft);
    border-radius: var(--radius-card);
    background: var(--bg-drawer);
    cursor: pointer;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .sc-row.active,
  .sc-row:hover {
    border-color: var(--akari);
  }
  .sc-row-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .sc-row-title {
    font-size: 14px;
    color: var(--ink);
    font-weight: 500;
  }
  .sc-badges {
    display: flex;
    gap: 4px;
    flex-wrap: wrap;
  }
  .sc-badge {
    font-size: 11px;
    padding: 1px 6px;
    border-radius: 999px;
    border: 1px solid var(--line);
  }
  .sc-badge.diff {
    border-color: var(--akari);
    color: var(--akari);
  }
  .sc-badge.name {
    border-style: dashed;
    color: var(--ink-2);
  }
  .sc-row-books {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .sc-book-chip {
    font-size: 11.5px;
    color: var(--ink-3);
    padding: 1px 6px;
    border-radius: 4px;
    background: var(--bg-raise);
  }
  .sc-book-chip.open {
    color: var(--ink);
  }
  .sc-detail-pane {
    padding: 14px 16px;
    border: 1px solid var(--line-soft);
    border-radius: var(--radius-card);
    background: var(--bg-drawer);
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .sc-dhead {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 10px;
  }
  .sc-dhead h3 {
    margin: 0;
    font-size: 16px;
    color: var(--ink);
  }
  .sc-src-pick {
    min-width: 180px;
  }
  .sc-compare {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
    gap: 12px;
  }
  .sc-col {
    padding: 10px 12px;
    border: 1px solid var(--line-soft);
    border-radius: var(--radius-btn);
    background: var(--bg);
  }
  .sc-col h4 {
    margin: 0 0 6px;
    font-size: 12.5px;
    color: var(--ink-3);
    text-transform: uppercase;
    letter-spacing: 0.06em;
  }
  .sc-summary {
    margin: 0 0 8px;
    font-size: 13px;
    color: var(--ink);
  }
  .sc-body-preview {
    margin: 0;
    font-family: inherit;
    font-size: 13px;
    white-space: pre-wrap;
    color: var(--ink-2);
    max-height: 200px;
    overflow-y: auto;
  }
  .sc-diff-table {
    padding: 10px 12px;
    border: 1px solid var(--line-soft);
    border-radius: var(--radius-btn);
    background: var(--bg);
    font-size: 12.5px;
  }
  .sc-diff-head {
    font-size: 11.5px;
    color: var(--ink-3);
    margin-bottom: 6px;
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }
  .sc-diff-list {
    margin: 0;
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 4px 12px;
  }
  .sc-diff-list dt {
    color: var(--ink-3);
    font-weight: 500;
  }
  .sc-diff-list dd {
    margin: 0;
    color: var(--ink);
    word-break: break-word;
  }
  .sc-fields {
    margin: 0;
    padding: 10px 12px;
    border: 1px solid var(--line-soft);
    border-radius: var(--radius-btn);
  }
  .sc-fields legend {
    padding: 0 6px;
    font-size: 12px;
    color: var(--ink-3);
  }
  .sc-field-grid {
    display: flex;
    flex-wrap: wrap;
    gap: 8px 14px;
  }
  .sc-fcheck {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 13px;
    color: var(--ink-2);
    cursor: pointer;
  }
  .sc-fcheck.differs {
    color: var(--ink);
    font-weight: 500;
  }
  .sc-confirm-same {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
    color: var(--ink);
    cursor: pointer;
  }
  .sc-fcheck input,
  .sc-confirm-same input {
    accent-color: var(--akari);
  }
  .sc-back {
    align-self: flex-start;
  }
  .sc-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    min-height: 34px;
    padding: 5px 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg);
    color: var(--ink-2);
    font-size: 13px;
    cursor: pointer;
  }
  .sc-btn.primary {
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
    background: transparent;
    color: var(--akari);
  }
  .sc-btn.primary:hover:not(:disabled),
  .sc-btn.primary:focus-visible:not(:disabled) {
    background: color-mix(in oklch, var(--akari) 12%, transparent);
    color: var(--ink);
  }
  .sc-btn:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .sc-empty-box {
    padding: 36px 20px;
    text-align: center;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 12px;
    color: var(--ink-2);
  }
  @media (max-width: 760px) {
    .sc-split {
      grid-template-columns: 1fr;
    }
    .sc-split.phone-detail .sc-list-pane {
      display: none;
    }
    .sc-split:not(.phone-detail) .sc-detail-pane {
      display: none;
    }
    .sc-btn,
    .sc-pill-btn,
    .sc-tab,
    .sc-search,
    .sc-fcheck,
    .sc-confirm-same {
      min-height: 44px;
    }
  }
</style>
