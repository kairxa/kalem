<script lang="ts">
  import { t } from '../../i18n';
  import { project } from '../../stores/project.svelte';
  import { series } from '../../stores/series.svelte';
  import { update } from '../../update/update.svelte';
  import Icon from '../ui/Icon.svelte';
</script>

{#if series.list.length > 0}
  <section class="welcome-series" aria-label={t('series.title')} data-testid="welcome-series">
    <div class="ws-head">
      <h2 class="ws-title">
        <Icon name="series" size={14} />
        <span>{t('series.title')}</span>
      </h2>
      <button
        type="button"
        class="ws-manage"
        data-testid="welcome-series-manage"
        onclick={() => series.openModal(series.list[0]?.id ?? null)}
      >
        {t('series.manage')}
      </button>
    </div>
    <ul class="ws-list">
      {#each series.list as s (s.id)}
        <li class="ws-card" data-testid="welcome-series-card" data-series-id={s.id}>
          <div class="ws-card-top">
            <button
              type="button"
              class="ws-name"
              onclick={() => series.openModal(s.id)}
            >
              {s.title}
            </button>
            <span class="ws-count">
              {t(s.book_count === 1 ? 'series.bookCount1' : 'series.bookCount', { n: s.book_count })}
            </span>
          </div>
          {#if s.books.length > 0}
            <div class="ws-books">
              {#each s.books as b (b.project_id)}
                <button
                  type="button"
                  class="ws-book"
                  class:missing={b.status !== 'available'}
                  disabled={project.busy}
                  data-testid="welcome-series-book"
                  onclick={async () => {
                    if (b.status === 'available') {
                      if (await project.open(b.path)) void update.markNoteSeen();
                    } else {
                      series.openModal(s.id);
                    }
                  }}
                >
                  {#if b.book_number}
                    <span class="ws-num">{b.book_number}</span>
                  {/if}
                  <span class="ws-btitle">{b.title}</span>
                  {#if b.status !== 'available'}
                    <span class="ws-missing-label">· {t(b.status === 'id_mismatch' ? 'series.statusIdMismatch' : b.status === 'unreadable' ? 'series.statusUnreadable' : 'series.statusMissing')}</span>
                  {/if}
                </button>
              {/each}
            </div>
          {/if}
        </li>
      {/each}
    </ul>
  </section>
{/if}

<style>
  .welcome-series {
    margin-top: 28px;
    padding-top: 20px;
    border-top: 1px solid var(--line-soft);
  }
  .ws-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin-bottom: 12px;
  }
  .ws-title {
    margin: 0;
    display: inline-flex;
    align-items: center;
    gap: 7px;
    font-size: 12px;
    font-weight: 500;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .ws-manage {
    padding: 4px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: transparent;
    color: var(--ink-2);
    font-size: 12px;
    cursor: pointer;
  }
  .ws-manage:hover {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .ws-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .ws-card {
    padding: 12px 14px;
    border: 1px solid var(--line-soft);
    border-radius: var(--radius-card);
    background: var(--bg-drawer);
  }
  .ws-card-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    margin-bottom: 8px;
  }
  .ws-name {
    border: 0;
    background: transparent;
    padding: 0;
    color: var(--ink);
    font-size: 14px;
    font-weight: 500;
    cursor: pointer;
    text-align: left;
  }
  .ws-name:hover {
    color: var(--akari);
  }
  .ws-count {
    font-size: 12px;
    color: var(--ink-3);
  }
  .ws-books {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .ws-book {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 32px;
    padding: 4px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg);
    color: var(--ink-2);
    font-size: 12.5px;
    cursor: pointer;
  }
  .ws-book:hover {
    border-color: var(--ink-3);
    color: var(--ink);
  }
  .ws-book.missing {
    border-style: dashed;
    color: var(--ink-3);
  }
  .ws-num {
    font-size: 11px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .ws-missing-label {
    font-size: 11px;
    color: var(--shu);
  }
  @media (max-width: 760px) {
    .ws-manage,
    .ws-name,
    .ws-book {
      min-height: 44px;
    }
  }
</style>
