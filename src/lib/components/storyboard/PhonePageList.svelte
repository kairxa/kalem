<script lang="ts">
  import { t } from '../../i18n';
  import type { PageBlock, SpreadLayout, StoryboardDoc } from '../../storyboard/index';
  import { storyboardStore } from '../../storyboard/store.svelte';
  import Icon from '../ui/Icon.svelte';
  import SketchThumb from './SketchThumb.svelte';

  let {
    docPath,
    parsed,
    spreadLayout,
    selectedIndex,
    pageAspect,
    spreadAspect,
    onopeninspector,
    onsketch,
    onappend,
    onfixblank,
    onfixmove,
  }: {
    docPath: string;
    parsed: StoryboardDoc;
    spreadLayout: SpreadLayout;
    selectedIndex: number | null;
    pageAspect: string;
    spreadAspect: string;
    onopeninspector: (blockIndex: number) => void;
    onsketch: (blk: PageBlock) => void;
    onappend: (kind: 'page' | 'blank') => void;
    onfixblank: (blockIndex: number) => void;
    onfixmove: (blockIndex: number) => void;
  } = $props();

  function sideLabel(kind: PageBlock['kind'], side: 'left' | 'right'): string {
    if (kind === 'spread') return t('storyboard.spreadKind');
    return side === 'left' ? t('storyboard.leftPage') : t('storyboard.rightPage');
  }
</script>

<div class="ph-stack" data-testid="phone-page-list">
  {#each spreadLayout.rows as row, rowIdx (rowIdx)}
    {#each row.slots as slot, sIdx (sIdx)}
      {#if slot.kind === 'block'}
        {@const blk = parsed.blocks[slot.block_index]}
        {#if blk}
          {@const isSketch = Boolean(blk.rough && storyboardStore.isSketchPath(blk.rough.path))}
          {@const src = blk.rough ? storyboardStore.roughImageSrc(docPath, blk.rough.path) : null}
          {@const hasFile = Boolean(blk.rough && storyboardStore.hasRough(docPath, blk.rough.path))}
          {@const missing = Boolean(blk.rough && !hasFile)}
          {@const heading = slot.folio_start === slot.folio_end
            ? t('storyboard.pageHeading', { folio: slot.folio_start })
            : t('storyboard.spreadHeading', { start: slot.folio_start, end: slot.folio_end })}
          <article
            class="ph-card"
            class:is-selected={selectedIndex === blk.index}
            class:is-blank={blk.kind === 'blank'}
            class:is-spread={blk.kind === 'spread'}
            class:is-diag-card={row.kind === 'diag'}
            data-testid={`storyboard-card-${blk.index}`}
          >
            <button
              type="button"
              class="card-select ph-select"
              onclick={() => onopeninspector(blk.index)}
            >
              <div class="ph-head">
                <span class="ph-folio">{heading}</span>
                <span class="ph-side">· {sideLabel(blk.kind, slot.side)}</span>
                {#if blk.kind === 'blank'}
                  <span class="ph-lbl">— {t('storyboard.blankPage')}</span>
                {:else if blk.label}
                  <span class="ph-lbl">— {blk.label}</span>
                {/if}
                <span class="ph-meta">
                  {#if slot.reveal === 'pass'}
                    <span class="reveal-dot pass" role="img" data-testid="reveal-badge-pass" title={t('storyboard.revealPass')} aria-label={t('storyboard.revealPass')}></span>
                  {:else if slot.reveal === 'warn'}
                    <span class="reveal-dot warn" role="img" data-testid="reveal-badge-warn" title={t('storyboard.revealWarn')} aria-label={t('storyboard.revealWarn')}></span>
                  {/if}
                  {#if blk.kind !== 'blank'}
                    <span class="panel-cnt">{t('storyboard.panelsCompact', { count: blk.panels.length })}</span>
                  {/if}
                </span>
              </div>

              <div class="ph-stage" class:has-art={Boolean((isSketch && hasFile) || src)}>
                {#if blk.kind === 'blank'}
                  <div class="ph-blank">{t('storyboard.blankPage')}</div>
                {:else if isSketch && hasFile && blk.rough}
                  <div class="ph-art-box" style:aspect-ratio={blk.kind === 'spread' ? spreadAspect : pageAspect}>
                    <SketchThumb
                      {docPath}
                      rawPath={blk.rough.path}
                      alt={heading}
                      aspect={blk.kind === 'spread' ? spreadAspect : pageAspect}
                      fill
                      showBadge={false}
                      testid={`card-sketch-thumb-${blk.index}`}
                    />
                  </div>
                {:else if src}
                  <div class="ph-art-box" style:aspect-ratio={blk.kind === 'spread' ? spreadAspect : pageAspect}>
                    <img class="ph-thumb" src={src} alt={heading} loading="lazy" />
                  </div>
                {:else}
                  <div class="ph-beats">
                    {#if missing}
                      <div class="missing-badge" data-testid={`card-missing-rough-${blk.index}`}>
                        {t('storyboard.missingRough')}
                      </div>
                    {/if}
                    {#if blk.panels.length === 0}
                      <span class="ph-empty-hint">{t('storyboard.noPanelsYet')}</span>
                    {:else}
                      {#each blk.panels.slice(0, 3) as panel, pIdx (pIdx)}
                        {@const first = panel.lines[0]}
                        <div class="ph-beat">
                          <span class="ph-beat-num">{t('storyboard.panelShort', { n: panel.index + 1 })}</span>
                          {#if first?.speaker || first?.text?.trim()}
                            <span class="ph-beat-line">
                              {#if first?.speaker}<strong>{first.speaker}:</strong> {/if}{first?.text ?? ''}
                            </span>
                          {:else}
                            <span class="ph-beat-empty">{t('storyboard.emptyPanelHint')}</span>
                          {/if}
                        </div>
                      {/each}
                    {/if}
                  </div>
                {/if}
              </div>
            </button>

            <div class="ph-foot">
              {#if blk.kind !== 'blank'}
                <button
                  type="button"
                  class="ph-btn"
                  class:is-primary={selectedIndex === blk.index}
                  data-testid={`card-sketch-btn-${blk.index}`}
                  onclick={() => onsketch(blk)}
                >
                  <Icon name="pen" size={13} />
                  <span>{isSketch ? t('storyboard.editSketchShort') : t('storyboard.sketch')}</span>
                </button>
                <button
                  type="button"
                  class="ph-btn"
                  data-testid={`card-panels-btn-${blk.index}`}
                  onclick={() => onopeninspector(blk.index)}
                >{t('storyboard.panelsCount', { count: blk.panels.length })}</button>
              {:else}
                <button
                  type="button"
                  class="ph-btn"
                  data-testid={`card-panels-btn-${blk.index}`}
                  onclick={() => onopeninspector(blk.index)}
                >{t('storyboard.editPage')}</button>
              {/if}
            </div>
          </article>
        {/if}
      {/if}
    {/each}

    {#if row.kind === 'diag'}
      {@const diagSlot = row.slots[0]}
      {#if diagSlot?.kind === 'block'}
        <div class="ph-diag" data-testid="storyboard-straddle-banner">
          <span>{t('storyboard.straddleWarn')}</span>
          <div class="ph-diag-acts">
            <button
              type="button"
              class="ph-btn is-primary"
              data-testid="straddle-fix-blank"
              onclick={() => onfixblank(diagSlot.block_index)}
            >{t('storyboard.fixInsertBlank')}</button>
            {#if diagSlot.block_index > 0}
              <button
                type="button"
                class="ph-btn"
                data-testid="straddle-fix-move"
                onclick={() => onfixmove(diagSlot.block_index)}
              >{t('storyboard.fixMovePrevAfter')}</button>
            {/if}
          </div>
        </div>
      {/if}
    {/if}

    {#if row.turn_after}
      <div class="ph-turn" role="separator" aria-label={t('storyboard.pageTurn')}>
        <span>{t('storyboard.pageTurn')}</span>
      </div>
    {/if}
  {/each}

  <div class="ph-add-card">
    <button
      type="button"
      class="ph-add-main"
      data-testid="storyboard-add-page-ghost"
      onclick={() => onappend('page')}
    >{t('storyboard.addPageGhost')}</button>
    <button
      type="button"
      class="ph-add-blank"
      data-testid="storyboard-add-blank-ghost"
      onclick={() => onappend('blank')}
    >{t('storyboard.addBlank')}</button>
  </div>
</div>

<style>
  .ph-stack {
    width: 100%;
    max-width: 520px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .ph-card {
    border: 1px solid var(--line);
    border-radius: var(--radius-card);
    background: var(--bg-raise);
    overflow: hidden;
    display: flex;
    flex-direction: column;
  }
  .ph-card.is-selected {
    border-color: color-mix(in oklch, var(--akari) 55%, var(--line));
  }
  .ph-card.is-diag-card {
    border-color: var(--shu);
  }
  .ph-select {
    border: 0;
    background: transparent;
    color: inherit;
    font: inherit;
    text-align: left;
    padding: 0;
    cursor: pointer;
    display: flex;
    flex-direction: column;
    width: 100%;
  }
  .ph-head {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 10px 12px 8px;
    border-bottom: 1px solid var(--line-soft);
    min-width: 0;
  }
  .ph-folio {
    font-size: 0.8rem;
    font-weight: 600;
    color: var(--ink);
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  .ph-side {
    font-size: 0.74rem;
    color: var(--ink-3);
    white-space: nowrap;
  }
  .ph-lbl {
    font-size: 0.76rem;
    color: var(--ink-2);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }
  .ph-meta {
    margin-left: auto;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }
  .reveal-dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    display: inline-block;
  }
  .reveal-dot.pass {
    background: var(--koke);
  }
  .reveal-dot.warn {
    background: var(--shu);
  }
  .panel-cnt {
    font-size: 0.74rem;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .ph-stage {
    padding: 10px 12px;
    min-height: 68px;
    display: flex;
    flex-direction: column;
    justify-content: center;
  }
  .ph-stage.has-art {
    align-items: center;
    background: color-mix(in oklch, var(--bg) 55%, var(--bg-raise));
  }
  .ph-art-box {
    width: 100%;
    max-height: 220px;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    border-radius: var(--radius-sm);
  }
  .ph-thumb {
    max-width: 100%;
    max-height: 220px;
    object-fit: contain;
    display: block;
  }
  .ph-blank {
    color: var(--ink-3);
    font-size: 0.82rem;
    font-style: italic;
    padding: 8px 0;
  }
  .ph-beats {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .ph-beat {
    display: flex;
    align-items: baseline;
    gap: 6px;
    font-size: 0.82rem;
    line-height: 1.4;
    color: var(--ink-2);
  }
  .ph-beat-num {
    font-family: ui-monospace, monospace;
    font-size: 0.72rem;
    color: var(--ink-3);
    flex-shrink: 0;
  }
  .ph-beat-line {
    overflow: hidden;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
  }
  .ph-empty-hint,
  .ph-beat-empty {
    font-size: 0.8rem;
    color: var(--ink-3);
  }
  .missing-badge {
    font-size: 0.74rem;
    color: var(--shu);
  }
  .ph-foot {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 12px 10px;
    border-top: 1px solid var(--line-soft);
  }
  .ph-btn {
    flex: 1 1 0;
    min-height: 44px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg);
    color: var(--ink);
    padding: 6px 12px;
    font: inherit;
    font-size: 0.82rem;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
  }
  .ph-btn.is-primary {
    border-color: color-mix(in oklch, var(--akari) 52%, var(--line));
    background: color-mix(in oklch, var(--akari) 12%, var(--bg));
    font-weight: 500;
  }
  .ph-turn {
    display: flex;
    align-items: center;
    gap: 10px;
    color: var(--ink-3);
    font-size: 0.72rem;
    letter-spacing: 0.03em;
    padding: 2px 4px;
  }
  .ph-turn::before,
  .ph-turn::after {
    content: '';
    flex: 1 1 auto;
    height: 1px;
    background: var(--line-soft);
  }
  .ph-diag {
    border: 1px solid var(--shu);
    border-radius: var(--radius-card);
    background: var(--bg-raise);
    color: var(--shu);
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    font-size: 0.8rem;
  }
  .ph-diag-acts {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .ph-add-card {
    border: 1px dashed var(--line);
    border-radius: var(--radius-card);
    padding: 10px 12px;
    display: flex;
    gap: 8px;
    background: transparent;
  }
  .ph-add-main {
    flex: 1 1 auto;
    min-height: 44px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg-raise);
    color: var(--ink);
    font: inherit;
    font-size: 0.84rem;
    font-weight: 500;
    cursor: pointer;
    padding: 6px 12px;
  }
  .ph-add-blank {
    min-height: 44px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg-raise);
    color: var(--ink-2);
    font: inherit;
    font-size: 0.82rem;
    cursor: pointer;
    padding: 6px 12px;
  }
  .ph-select:focus-visible,
  .ph-btn:focus-visible,
  .ph-add-main:focus-visible,
  .ph-add-blank:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
</style>
