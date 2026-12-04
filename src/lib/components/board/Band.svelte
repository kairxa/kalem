<script lang="ts">
  import type { Snippet } from 'svelte';
  import { t } from '../../i18n';
  import type { Band } from '../../stores/board';
  import { totalText } from './text';

  let {
    band,
    scopeTitle,
    kicker,
    isPart = false,
    hideHeading = false,
    hideTotal = false,
    note = null,
    children,
    foot,
  }: {
    band: Band;
    scopeTitle: string;
    kicker?: string;
    isPart?: boolean;
    hideHeading?: boolean;
    hideTotal?: boolean;
    note?: string | null;
    children: Snippet;
    foot?: Snippet;
  } = $props();

  const STRUCTURAL_PREFIX = /^(?:part|bagian|chapter|bab|section|act|babak|prologue|epilogue|prolog|epilog)\b/i;

  const uid = $props.id();
  const title = $derived(band.title ?? scopeTitle);
  const label = $derived.by(() => {
    if (kicker !== undefined) return kicker;
    if (band.kind !== 'folder') return t('board.looseKicker');
    if (STRUCTURAL_PREFIX.test(title.trim())) return '';
    if (isPart || band.items.some((it) => it.kind === 'folder')) return t('board.part', { n: band.position });
    return t('board.chapter', { n: band.position });
  });
</script>

<section
  class="band"
  data-testid="board-band"
  data-folder-id={band.kind === 'collection' ? undefined : band.folderId}
  data-collection-id={band.kind === 'collection' ? band.key : undefined}
  aria-labelledby="{uid}-t"
>
  <header class="band-l">
    {#if label}<div class="k">{label}</div>{/if}
    <h2 id="{uid}-t" data-testid="board-band-title" class:visually-hidden={band.kind === 'collection' || hideHeading}>{title}</h2>
    {#if !hideTotal}
      <p data-testid="board-band-total">{totalText(band.scenes, band.counts)}</p>
    {/if}
    {#if note}
      <p class="note" data-testid="board-band-note">{note}</p>
    {/if}
  </header>
  <div class="body">
    <div class="cards" role="list" aria-label={t('board.cards', { title })} data-band={band.key}>
      {@render children()}
    </div>
    {@render foot?.()}
  </div>
</section>

<style>
  .band {
    display: grid;
    grid-template-columns: 224px minmax(0, 1fr);
    padding: 32px 0 36px 4px;
    border-top: 1px solid var(--line-soft);
  }
  .body {
    min-width: 0;
  }
  .band-l {
    padding: 2px 24px 0 0;
    min-width: 0;
  }
  .k {
    font-size: 12px;
    letter-spacing: 0.09em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  h2 {
    font-family: var(--serif);
    font-weight: 400;
    font-size: 23px;
    line-height: 1.2;
    margin: 6px 0 8px;
    color: var(--ink);
    overflow-wrap: anywhere;
    text-wrap: balance;
  }
  h2:first-child {
    margin-top: 0;
  }
  .k + .visually-hidden + p {
    margin-top: 8px;
  }
  p {
    margin: 0;
    font-size: 13px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .note {
    line-height: 1.5;
    white-space: pre-line;
    overflow-wrap: anywhere;
  }
  .cards {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(max(220px, (100% - 48px) / 3), 1fr));
    gap: 24px;
    align-content: start;
  }
  @container board (max-width: 1040px) {
    .band {
      grid-template-columns: 184px minmax(0, 1fr);
    }
    .band-l {
      padding-right: 18px;
    }
    .cards {
      grid-template-columns: repeat(auto-fill, minmax(max(204px, (100% - 42px) / 3), 1fr));
      gap: 20px;
    }
  }
  @container board (max-width: 780px) {
    .band {
      grid-template-columns: minmax(0, 1fr);
      gap: 16px;
      padding: 24px 0 28px;
    }
    .band-l {
      padding-right: 0;
    }
    .cards {
      grid-template-columns: repeat(auto-fill, minmax(max(220px, (100% - 18px) / 2), 1fr));
      gap: 18px;
    }
  }
  @media (max-width: 900px) {
    .band {
      grid-template-columns: minmax(0, 1fr);
      gap: 16px;
    }
  }
</style>
