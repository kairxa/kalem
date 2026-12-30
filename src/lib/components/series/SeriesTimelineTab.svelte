<script module lang="ts">
  export const SERIES_TIMELINE_MARKER = 'kalem-series-timeline-v1';
</script>

<script lang="ts">
  import { t } from '../../i18n';
  import type { SeriesTimelineItem, SeriesTimelineSnapshot } from '../../ipc';
  import { fetchSeriesTimeline, mapSeriesError } from '../../series/seriesData';
  import { project } from '../../stores/project.svelte';
  import { ui } from '../../stores/ui.svelte';

  let { seriesId }: { seriesId: string } = $props();

  let snapshot = $state.raw<SeriesTimelineSnapshot | null>(null);
  let loading = $state(false);
  let error = $state<string | null>(null);
  let combineAnyway = $state(false);
  let reqSeq = 0;

  $effect(() => {
    const id = seriesId;
    const session = project.session;
    const seq = ++reqSeq;
    loading = true;
    error = null;
    combineAnyway = false;
    void fetchSeriesTimeline(id).then(
      (res) => {
        if (seq !== reqSeq || project.session !== session) return;
        snapshot = res;
        loading = false;
      },
      (e) => {
        if (seq !== reqSeq || project.session !== session) return;
        error = mapSeriesError(e);
        loading = false;
        ui.report(e);
      },
    );
  });

  const combinedItems = $derived.by<SeriesTimelineItem[]>(() => {
    if (!snapshot) return [];
    if (snapshot.calendars_compatible) return snapshot.items;
    return snapshot.by_book
      .flatMap((g) => g.items)
      .slice()
      .sort((a, b) => a.order_day - b.order_day || a.title.localeCompare(b.title));
  });

  const showInterleaved = $derived(!!snapshot && (snapshot.calendars_compatible || combineAnyway));
</script>

<div class="st-root" data-testid="series-timeline" data-marker={SERIES_TIMELINE_MARKER}>
  {#if loading}
    <p class="st-empty">{t('series.loading')}</p>
  {:else if error}
    <p class="st-err" role="alert">{error}</p>
  {:else if snapshot}
    {#if snapshot.unavailable_books.length > 0}
      <div class="st-cal-note" data-testid="series-timeline-unavailable">
        <span>
          {t(snapshot.unavailable_books.length === 1 ? 'series.unavailableBooks1' : 'series.unavailableBooks', {
            n: snapshot.unavailable_books.length,
          })}
        </span>
      </div>
    {/if}

    {#if snapshot.truncated}
      <div class="st-cal-note" data-testid="series-timeline-truncated">
        <span>{t('series.truncatedNotice')}</span>
      </div>
    {/if}

    {#if !snapshot.calendars_compatible}
      <div class="st-cal-note" data-testid="series-timeline-cal-note">
        <span>{t('series.timeline.differentCalendars')}</span>
        <label class="st-toggle">
          <input type="checkbox" bind:checked={combineAnyway} data-testid="series-timeline-combine" />
          <span>{t('series.timeline.combineChronologically')}</span>
        </label>
      </div>
    {/if}

    {#if showInterleaved}
      {#if combinedItems.length === 0}
        <p class="st-empty">{t('series.timeline.empty')}</p>
      {:else}
        <ol class="st-list" data-testid="series-timeline-interleaved">
          {#each combinedItems as item (`${item.project_id}:${item.id}`)}
            <li class="st-item" data-testid="series-timeline-item">
              <span class="st-when">
                {item.circa ? `~${item.when_display}` : item.when_display}
                {#if item.when_end_display}– {item.when_end_display}{/if}
              </span>
              <span class="st-main">
                <span class="st-title">{item.title}</span>
                <span class="st-badge" class:is-open={item.is_open}>
                  {item.book_number ? `#${item.book_number} · ` : ''}{item.book_title}
                </span>
              </span>
              {#if item.notes}
                <p class="st-notes">{item.notes}</p>
              {/if}
            </li>
          {/each}
        </ol>
      {/if}
    {:else}
      <div class="st-groups" data-testid="series-timeline-grouped">
        {#each snapshot.by_book as g (g.project_id)}
          <section class="st-group">
            <header class="st-ghead">
              <h3>
                {g.book_number ? `#${g.book_number} · ` : ''}{g.book_title}
              </h3>
              <span class="st-cal">{g.calendar_name}</span>
            </header>
            {#if g.items.length === 0}
              <p class="st-empty-sm">{t('series.timeline.emptyBook')}</p>
            {:else}
              <ol class="st-list">
                {#each g.items as item (`${g.project_id}:${item.id}`)}
                  <li class="st-item" data-testid="series-timeline-item">
                    <span class="st-when">
                      {item.circa ? `~${item.when_display}` : item.when_display}
                      {#if item.when_end_display}– {item.when_end_display}{/if}
                    </span>
                    <span class="st-main">
                      <span class="st-title">{item.title}</span>
                    </span>
                    {#if item.notes}
                      <p class="st-notes">{item.notes}</p>
                    {/if}
                  </li>
                {/each}
              </ol>
            {/if}
          </section>
        {/each}
      </div>
    {/if}
  {/if}
</div>

<style>
  .st-root {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .st-cal-note {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 10px 16px;
    padding: 10px 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius-card);
    background: var(--bg-raise);
    font-size: 13px;
    color: var(--ink-2);
  }
  .st-toggle {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--ink);
    cursor: pointer;
    min-height: 36px;
  }
  .st-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .st-item {
    display: grid;
    grid-template-columns: minmax(110px, 160px) 1fr;
    gap: 4px 16px;
    padding: 10px 14px;
    border: 1px solid var(--line-soft);
    border-radius: var(--radius-card);
    background: var(--bg-drawer);
  }
  .st-when {
    font-size: 12.5px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .st-main {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px 10px;
  }
  .st-title {
    font-size: 14px;
    color: var(--ink);
    font-weight: 500;
  }
  .st-badge {
    font-size: 11.5px;
    padding: 2px 7px;
    border-radius: 999px;
    border: 1px solid var(--line);
    color: var(--ink-2);
  }
  .st-badge.is-open {
    border-color: var(--akari);
    color: var(--akari);
  }
  .st-notes {
    grid-column: 2;
    margin: 2px 0 0;
    font-size: 12.5px;
    color: var(--ink-2);
  }
  .st-groups {
    display: flex;
    flex-direction: column;
    gap: 18px;
  }
  .st-ghead {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
    margin-bottom: 8px;
  }
  .st-ghead h3 {
    margin: 0;
    font-size: 15px;
    font-weight: 500;
    color: var(--ink);
  }
  .st-cal {
    font-size: 12px;
    color: var(--ink-3);
  }
  .st-toggle input {
    accent-color: var(--akari);
  }
  .st-empty,
  .st-empty-sm,
  .st-err {
    margin: 0;
    padding: 16px 0;
    font-size: 13.5px;
    color: var(--ink-3);
  }
  .st-err {
    color: var(--shu);
  }
  @media (max-width: 600px) {
    .st-item {
      grid-template-columns: 1fr;
    }
    .st-notes {
      grid-column: 1;
    }
    .st-toggle {
      min-height: 44px;
    }
  }
</style>
