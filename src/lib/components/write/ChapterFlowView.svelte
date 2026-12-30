<script lang="ts">
  import { tick } from 'svelte';
  import { t } from '../../i18n';
  import { chapterFlow } from '../../stores/chapterFlow.svelte';
  import { readAloud } from '../../stores/readAloud.svelte';
  import { parseReadonlyMarkdown, type ReadonlyBlock, type ReadonlyInline } from '../../writing/readonlyMarkdown';
  import Icon from '../ui/Icon.svelte';
  import ProseReadOnly from './ProseReadOnly.svelte';

  let scrollEl = $state<HTMLDivElement | null>(null);

  $effect(() => {
    const el = scrollEl;
    if (!el) return;
    const onScrollInput = () => readAloud.markUserScrolled();
    el.addEventListener('wheel', onScrollInput, { passive: true });
    el.addEventListener('touchmove', onScrollInput, { passive: true });
    el.addEventListener('pointerdown', onScrollInput, { passive: true });
    return () => {
      el.removeEventListener('wheel', onScrollInput);
      el.removeEventListener('touchmove', onScrollInput);
      el.removeEventListener('pointerdown', onScrollInput);
    };
  });

  $effect(() => {
    const mode = readAloud.mode;
    const scId = readAloud.activeSceneId;
    const blkIdx = readAloud.activeBlockIndex;
    const paused = readAloud.userScrolled;
    if (mode !== 'flow' || !scId || blkIdx === null || paused || !scrollEl) return;
    void tick().then(() => {
      const target = scrollEl?.querySelector<HTMLElement>('.ro-active');
      if (!target || !scrollEl) return;
      const box = scrollEl.getBoundingClientRect();
      const rect = target.getBoundingClientRect();
      if (rect.top < box.top + 80 || rect.bottom > box.bottom - 120) {
        scrollEl.scrollTop += rect.top - (box.top + box.height * 0.35);
      }
    });
  });

  function inlineText(nodes: ReadonlyInline[]): string {
    let out = '';
    for (const n of nodes) {
      if (n.kind === 'text' || n.kind === 'code') out += n.text;
      else if (n.kind === 'em' || n.kind === 'strong' || n.kind === 'strike' || n.kind === 'link') {
        out += inlineText(n.children);
      } else if (n.kind === 'break') out += ' ';
    }
    return out;
  }

  function blockText(block: ReadonlyBlock): string {
    if (block.kind === 'heading' || block.kind === 'paragraph') return inlineText(block.children);
    if (block.kind === 'blockquote') return block.children.map(blockText).join(' ');
    if (block.kind === 'list') return block.items.map((it) => it.map(blockText).join(' ')).join(' ');
    return '';
  }

  async function startFlowReadAloud() {
    const entries = chapterFlow.scenes
      .filter((sc) => !sc.loadError)
      .map((sc) => {
        const parsed = parseReadonlyMarkdown(sc.body, { docPath: sc.path });
        return {
          id: sc.id,
          blocks: parsed.blocks
            .map((blk, blockIndex) => ({ text: blockText(blk), blockIndex }))
            .filter((b) => b.text.trim().length > 0),
        };
      });
    await readAloud.startFromFlow(entries);
  }
</script>

<div class="flow-overlay" data-testid="chapter-flow-view" role="region" aria-label={chapterFlow.folderTitle}>
  <header class="flow-head">
    <div class="head-left">
      <Icon name="flow" size={16} />
      <h1>{chapterFlow.folderTitle}</h1>
      <span class="ro-pill">{t('chapterFlow.readOnly')}</span>
    </div>
    <div class="head-right">
      <label class="toggle">
        <input
          type="checkbox"
          checked={chapterFlow.showExcluded}
          data-testid="chapter-flow-show-excluded"
          onchange={(e) => chapterFlow.setShowExcluded(e.currentTarget.checked)}
        />
        <span>{t('chapterFlow.showExcluded')}</span>
      </label>
      {#if readAloud.availableOnPlatform && chapterFlow.scenes.length > 0}
        <button
          type="button"
          class="btn"
          data-testid="chapter-flow-read-aloud"
          onclick={() => void startFlowReadAloud()}
        >
          <Icon name="volume" size={14} />
          <span>{t('readAloud.action')}</span>
        </button>
      {/if}
      <button
        type="button"
        class="btn"
        data-testid="chapter-flow-close"
        onclick={() => chapterFlow.close()}
      >
        {t('common.close')}
      </button>
    </div>
  </header>

  <div class="flow-scroll" bind:this={scrollEl}>
    <div class="flow-column">
      {#if chapterFlow.loading && chapterFlow.scenes.length === 0}
        <p class="empty">{t('common.loading')}</p>
      {:else if chapterFlow.scenes.length === 0}
        <p class="empty" data-testid="chapter-flow-empty">{t('chapterFlow.empty')}</p>
      {:else}
        {#each chapterFlow.scenes as scene, idx (scene.id)}
          {#each scene.headings as heading}
            <h2 class="chapter-heading">{heading}</h2>
          {/each}
          {#if idx > 0 && scene.headings.length === 0}
            <div class="scene-sep" aria-hidden="true">* * *</div>
          {/if}
          <section class="scene-block" data-testid="chapter-flow-scene">
            <header class="scene-head">
              <h3>{scene.title}</h3>
              <button
                type="button"
                class="edit-btn"
                data-testid="chapter-flow-edit-scene"
                onclick={() => void chapterFlow.jumpToEdit(scene.id)}
              >
                {t('chapterFlow.editScene')}
              </button>
            </header>
            {#if scene.loadError}
              <p class="load-err" data-testid="chapter-flow-load-error">{t('chapterFlow.loadError')}</p>
            {:else}
              <ProseReadOnly
                text={scene.body}
                docPath={scene.path}
                fullSize={true}
                activeBlockIndex={readAloud.mode === 'flow' && readAloud.activeSceneId === scene.id
                  ? readAloud.activeBlockIndex
                  : null}
              />
            {/if}
          </section>
        {/each}
        {#if chapterFlow.truncated}
          <p class="trunc" data-testid="chapter-flow-truncated">
            {t('chapterFlow.truncated', { shown: chapterFlow.scenes.length, total: chapterFlow.totalScenes })}
          </p>
        {/if}
      {/if}
    </div>
  </div>
</div>

<style>
  .flow-overlay {
    position: absolute;
    inset: 0;
    z-index: 24;
    background: var(--bg);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .flow-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 10px;
    padding: 10px 18px;
    border-bottom: 1px solid var(--line);
    background: var(--bg-drawer);
  }
  .head-left,
  .head-right {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }
  .flow-head h1 {
    margin: 0;
    font-family: var(--serif);
    font-size: 18px;
    font-weight: 400;
    color: var(--ink);
  }
  .ro-pill {
    font-size: 12px;
    padding: 2px 7px;
    border-radius: var(--radius-pill);
    background: var(--bg-raise);
    color: var(--ink-2);
  }
  .toggle {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12.5px;
    color: var(--ink-2);
    cursor: pointer;
  }
  .toggle input {
    accent-color: var(--akari);
  }
  .btn {
    min-height: 32px;
    padding: 0 11px;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--bg-raise);
    color: var(--ink);
    font: inherit;
    font-size: 12.5px;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    cursor: pointer;
  }
  .flow-scroll {
    flex: 1;
    overflow-y: auto;
    padding: 28px 20px 80px;
  }
  .flow-column {
    max-width: var(--text-w);
    margin: 0 auto;
  }
  .chapter-heading {
    margin: 28px 0 14px;
    font-size: 20px;
    font-weight: 600;
    color: var(--ink);
  }
  .scene-sep {
    text-align: center;
    margin: 24px 0;
    color: var(--ink-dim);
    letter-spacing: 0.35em;
  }
  .scene-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin-bottom: 10px;
  }
  .scene-head h3 {
    margin: 0;
    font-size: 14px;
    font-weight: 600;
    color: var(--ink-2);
  }
  .edit-btn {
    min-height: 30px;
    padding: 0 10px;
    border-radius: 6px;
    border: 1px solid var(--line);
    background: var(--bg-raise);
    color: var(--ink);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
  }
  .load-err {
    margin: 8px 0 16px;
    padding: 10px 12px;
    border-radius: 6px;
    background: var(--bg-raise);
    color: var(--ink-2);
    font-size: 13px;
  }
  .empty,
  .trunc {
    text-align: center;
    color: var(--ink-2);
    font-size: 13.5px;
    margin: 36px 0;
  }
  @media (max-width: 640px) {
    .btn,
    .edit-btn,
    .toggle {
      min-height: 44px;
    }
    .flow-head {
      padding: 10px 12px;
    }
  }
  :global([data-mobile-form]) .btn,
  :global([data-mobile-form]) .edit-btn,
  :global([data-mobile-form]) .toggle {
    min-height: 44px;
  }
  :global([data-mobile-form]) .flow-head {
    padding: 10px 12px;
  }
</style>
