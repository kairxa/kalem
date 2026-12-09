<script lang="ts">
  import { t } from '../../i18n';
  import type { SpreadLayout, SpreadRow, SpreadSlot, StoryboardDoc } from '../../storyboard/index';
  import { storyboardStore } from '../../storyboard/store.svelte';

  let {
    docPath,
    parsed,
    spreadLayout,
  }: {
    docPath: string;
    parsed: StoryboardDoc;
    spreadLayout: SpreadLayout;
  } = $props();

  let rowIdx = $state(0);
  let showScript = $state(true);

  $effect(() => {
    const max = Math.max(0, spreadLayout.rows.length - 1);
    if (rowIdx > max) rowIdx = max;
  });

  function visualSlots(row: SpreadRow): SpreadSlot[] {
    if (row.kind !== 'pair' || row.slots.length !== 2) return row.slots;
    return spreadLayout.lead_side === 'right' ? [row.slots[1], row.slots[0]] : row.slots;
  }

  function step(delta: -1 | 1) {
    const next = rowIdx + delta;
    if (next >= 0 && next < spreadLayout.rows.length) rowIdx = next;
  }

  function onKeydown(e: KeyboardEvent) {
    const rtl = spreadLayout.lead_side === 'right';
    if (e.key === 'ArrowRight') {
      e.preventDefault();
      step(rtl ? -1 : 1);
    } else if (e.key === 'ArrowLeft') {
      e.preventDefault();
      step(rtl ? 1 : -1);
    } else if (e.key === ' ') {
      e.preventDefault();
      step(1);
    }
  }

  const visibleIndices = $derived(
    spreadLayout.rows
      .map((_, i) => i)
      .filter((i) => Math.abs(i - rowIdx) <= 1),
  );
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div
  class="sb-read"
  tabindex="0"
  role="region"
  aria-label={t('storyboard.modeRead')}
  data-testid="storyboard-read"
  onkeydown={onKeydown}
>
  {#if spreadLayout.rows.length === 0}
    <p class="read-empty">{t('storyboard.readEmpty')}</p>
  {:else}
    <div class="read-nav">
      <button
        type="button"
        class="nav-btn"
        disabled={rowIdx === 0}
        data-testid="read-prev"
        onclick={() => step(-1)}
      >{t('storyboard.readPrev')}</button>
      <span class="read-counter" data-testid="read-counter">
        {rowIdx + 1} / {spreadLayout.rows.length}
      </span>
      <button
        type="button"
        class="nav-btn"
        disabled={rowIdx >= spreadLayout.rows.length - 1}
        data-testid="read-next"
        onclick={() => step(1)}
      >{t('storyboard.readNext')}</button>
      <label class="script-toggle">
        <input type="checkbox" bind:checked={showScript} />
        <span>{t('storyboard.readToggleScript')}</span>
      </label>
    </div>

    <div class="read-stage">
      {#each visibleIndices as idx (idx)}
        {@const row = spreadLayout.rows[idx]}
        <div class="read-spread" class:two={row.kind === 'pair'} hidden={idx !== rowIdx}>
          {#each visualSlots(row) as slot, sIdx (sIdx)}
            {#if slot.kind === 'ghost'}
              <div class="read-page ghost"><span>{t('storyboard.prevGhost')}</span></div>
            {:else}
              {@const blk = parsed.blocks[slot.block_index]}
              {#if blk}
                {@const src = blk.rough ? storyboardStore.roughSrc(docPath, blk.rough.path) : null}
                {@const missing = Boolean(blk.rough && !storyboardStore.hasRough(docPath, blk.rough.path))}
                {@const heading = slot.folio_start === slot.folio_end
                  ? t('storyboard.pageHeading', { folio: slot.folio_start })
                  : t('storyboard.spreadHeading', { start: slot.folio_start, end: slot.folio_end })}
                <section class="read-page" data-testid={`read-page-${blk.index}`}>
                  <header class="read-page-head">
                    <span>{heading}</span>
                    {#if blk.label}<span>{blk.label}</span>{/if}
                  </header>
                  {#if blk.kind === 'blank'}
                    <div class="read-blank">{t('storyboard.blankPage')}</div>
                  {:else}
                    {#if src}
                      <img class="read-img" src={src} alt={heading} />
                    {:else if missing}
                      <div class="read-missing" data-testid={`read-missing-${blk.index}`}>
                        <strong>{t('storyboard.missingRough')}</strong>
                        <span>{t('storyboard.missingRoughHint')}</span>
                      </div>
                    {/if}
                    {#if showScript || !src}
                      <div class="read-script">
                        {#each blk.panels as panel, pIdx (pIdx)}
                          <div class="read-panel">
                            <div class="rp-head">{t('storyboard.panelHeading', { n: panel.index + 1 })}</div>
                            {#each panel.lines as ln, lIdx (lIdx)}
                              <div class="rp-line">{ln.speaker ? `${ln.speaker}: ${ln.text}` : ln.text}</div>
                            {/each}
                          </div>
                        {/each}
                      </div>
                    {/if}
                  {/if}
                </section>
              {/if}
            {/if}
          {/each}
        </div>
      {/each}
    </div>
  {/if}
</div>

<style>
  .sb-read {
    flex: 1 1 auto;
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: var(--bg);
    color: var(--ink);
    outline: none;
    font-family: var(--sans);
  }
  .read-empty {
    margin: auto;
    color: var(--ink-3);
  }
  .read-nav {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 12px;
    padding: 10px 16px;
    border-bottom: 1px solid var(--line);
    background: var(--bg-raise);
    font-size: 0.82rem;
  }
  .nav-btn {
    border: 1px solid var(--line);
    border-radius: 5px;
    background: var(--bg);
    color: var(--ink);
    padding: 4px 10px;
    cursor: pointer;
    font: inherit;
  }
  .nav-btn:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .read-counter {
    font-family: ui-monospace, monospace;
    color: var(--ink-2);
  }
  .script-toggle {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    margin-left: 12px;
    color: var(--ink-2);
  }
  .read-stage {
    flex: 1 1 auto;
    overflow-y: auto;
    padding: 20px;
    display: flex;
    justify-content: center;
  }
  .read-spread {
    width: 100%;
    max-width: 1080px;
    display: grid;
    grid-template-columns: 1fr;
    gap: 16px;
    align-items: start;
  }
  .read-spread.two {
    grid-template-columns: 1fr 1fr;
  }
  .read-page {
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--bg-raise);
    padding: 12px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-height: 360px;
  }
  .read-page.ghost {
    border-style: dashed;
    background: transparent;
    align-items: center;
    justify-content: center;
    color: var(--ink-3);
  }
  .read-page-head {
    display: flex;
    justify-content: space-between;
    font-size: 0.78rem;
    color: var(--ink-2);
    font-weight: 600;
  }
  .read-img {
    width: 100%;
    max-height: 62vh;
    object-fit: contain;
    background: var(--bg-drawer);
    border-radius: 4px;
  }
  .read-missing {
    padding: 10px;
    border: 1px solid var(--shu);
    border-radius: 6px;
    color: var(--shu);
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 0.78rem;
  }
  .read-blank {
    margin: auto;
    color: var(--ink-3);
  }
  .read-script {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .read-panel {
    padding: 6px 8px;
    border: 1px solid var(--line);
    border-radius: 5px;
    background: var(--bg);
    font-size: 0.8rem;
  }
  .rp-head {
    font-size: 0.72rem;
    color: var(--ink-3);
    margin-bottom: 3px;
  }
  .rp-line {
    line-height: 1.45;
  }
</style>
