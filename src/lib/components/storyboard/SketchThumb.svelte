<script lang="ts">
  import { t } from '../../i18n';
  import { SKETCH_PAPER } from '../../storyboard/sketch';
  import { storyboardStore } from '../../storyboard/store.svelte';

  let {
    docPath,
    rawPath,
    alt,
    maxHeight = '240px',
    aspect = '1000 / 1414',
    fill = false,
    showBadge = true,
    testid = 'sketch-thumb',
  }: {
    docPath: string;
    rawPath: string;
    alt: string;
    maxHeight?: string;
    aspect?: string;
    fill?: boolean;
    showBadge?: boolean;
    testid?: string;
  } = $props();

  const previewUri = $derived(storyboardStore.sketchPreviewUri(docPath, rawPath));
</script>

<div class="sketch-thumb-wrap" class:is-fill={fill} data-testid={testid}>
  {#if previewUri}
    <img class="sketch-thumb-img" style:max-height={fill ? undefined : maxHeight} src={previewUri} {alt} />
  {:else}
    <div
      class="sketch-thumb-paper"
      style:max-height={fill ? undefined : maxHeight}
      style:aspect-ratio={aspect}
      style:background={SKETCH_PAPER}
      aria-label={alt}
    ></div>
  {/if}
  {#if showBadge}
    <span class="sketch-pen-badge" title={t('storyboard.sketchBadge')} data-testid="sketch-thumb-pen" aria-hidden="true">
      <svg width="11" height="11" viewBox="0 0 16 16" fill="none">
        <path
          d="M11.8 2.2a1.4 1.4 0 0 1 2 2l-8.1 8.1-3.1.9.9-3.1 8.3-7.9Z"
          stroke="currentColor"
          stroke-width="1.4"
          stroke-linejoin="round"
        />
      </svg>
    </span>
  {/if}
</div>

<style>
  .sketch-thumb-wrap {
    position: relative;
    width: 100%;
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--bg-drawer);
    border-radius: 4px;
    overflow: hidden;
  }
  .sketch-thumb-wrap.is-fill {
    background: transparent;
    border-radius: 0;
  }
  .sketch-thumb-img {
    max-width: 100%;
    object-fit: contain;
    display: block;
    border-radius: 2px;
    box-shadow: 0 1px 2px color-mix(in oklch, var(--shadow) 14%, transparent);
  }
  .sketch-thumb-wrap.is-fill .sketch-thumb-img {
    width: 100%;
    height: 100%;
    border-radius: 0;
    box-shadow: none;
  }
  .sketch-thumb-paper {
    width: 100%;
    height: 100%;
    border-radius: 2px;
  }
  .sketch-pen-badge {
    position: absolute;
    right: 6px;
    bottom: 6px;
    width: 20px;
    height: 20px;
    border-radius: 999px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    background: color-mix(in oklch, var(--bg-raise) 86%, transparent);
    color: var(--ink-2);
    border: 1px solid var(--line);
    pointer-events: none;
  }
</style>
