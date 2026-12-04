<script lang="ts">
  import { convertFileSrc } from '@tauri-apps/api/core';
  import { onMount } from 'svelte';
  import PdfViewer from '../lib/components/research/PdfViewer.svelte';
  import { dragKind, droppedUrl } from '../lib/components/research/drop';
  import { isMobileOs } from '../lib/platform';
  import { t } from '../lib/i18n';
  import { ipc } from '../lib/ipc';
  import { clip, fileName, KIND_NAME, openable, research, sizeText, urlOf } from '../lib/stores/research.svelte';
  import { ui } from '../lib/stores/ui.svelte';

  const uid = $props.id();
  let root = $state<HTMLElement>();
  let over = $state(false);
  const item = $derived(research.currentItem);

  onMount(() => root?.focus({ preventScroll: true }));

  async function launch(path: string, reveal: boolean) {
    try {
      await (reveal ? ipc.researchReveal(path) : ipc.researchOpen(path));
    } catch (e) {
      ui.report(e);
    }
  }

  function ondragover(e: DragEvent) {
    const kind = dragKind(e.dataTransfer);
    if (!kind) return;
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = kind === 'files' ? 'copy' : 'link';
    over = true;
  }

  function ondragleave(e: DragEvent) {
    const next = e.relatedTarget as Node | null;
    if (!next || !(e.currentTarget as HTMLElement).contains(next)) over = false;
  }

  function ondrop(e: DragEvent) {
    const kind = dragKind(e.dataTransfer);
    over = false;
    if (!kind) return;
    e.preventDefault();
    e.stopPropagation();
    if (kind === 'files') void research.drop([...(e.dataTransfer?.files ?? [])]);
    else {
      const url = droppedUrl(e.dataTransfer);
      if (url) clip.show(url, true);
    }
  }

  function onpaste(e: ClipboardEvent) {
    const url = urlOf(e.clipboardData?.getData('text/plain'));
    if (!url || isMobileOs()) return;
    e.preventDefault();
    clip.show(url, true);
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_no_noninteractive_tabindex (drop and paste: conveniences; Contents › Research's + is the keyboard path) -->
<section
  class="research glow glow-under"
  bind:this={root}
  tabindex="-1"
  aria-labelledby={item ? `${uid}-title` : undefined}
  aria-label={item ? undefined : t('research.title')}
  data-testid="research-view"
  data-kind={item?.kind}
  data-path={item?.path}
  data-drop={over ? 'true' : undefined}
  data-research-drop
  {ondragover}
  {ondragleave}
  {ondrop}
  {onpaste}
>
  {#if item}
    <div class="sheet" class:pdf={item.kind === 'pdf'}>
      <header class="head">
        <div class="kicker">{t('research.title')}</div>
        <h1 id="{uid}-title" data-testid="research-title">{item.title}</h1>
        <p class="meta" data-testid="research-meta">{t(KIND_NAME[item.kind])} · {sizeText(item.bytes)}</p>
        {#if item.large}<p class="large" data-testid="research-large">{t('research.large')}</p>{/if}
      </header>
      {#if item.kind === 'pdf'}
        {#key item.path}
          <PdfViewer path={item.path} />
        {/key}
      {:else if item.kind === 'image'}
        <div class="figure">
          <img data-testid="research-image" src={convertFileSrc(item.path, 'kalem-asset')} alt={item.title} />
        </div>
      {:else}
        <div class="other">
          <p data-testid="research-other">{t('research.other')}</p>
          <p class="file">{fileName(item.path)}</p>
          <div class="launch">
            {#if openable(item.path)}
              <button class="btn-action" data-testid="research-open-app" onclick={() => void launch(item.path, false)}>{t('research.openInApp')}</button>
            {/if}
            <button class="btn-cancel" data-testid="research-reveal" onclick={() => void launch(item.path, true)}>{t('research.reveal')}</button>
          </div>
        </div>
      {/if}
    </div>
  {:else}
    <p class="empty" data-testid="research-view-empty">{t('research.nothing')}</p>
  {/if}
</section>

<style>
  .research {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    --glow-at: ellipse 620px 760px at calc(50% - 140px) 44%;
    --glow-tint: var(--glow);
    outline: none;
  }
  .research[data-drop='true'] {
    box-shadow: inset 0 0 0 1px color-mix(in oklch, var(--ai) 70%, transparent);
    background-color: color-mix(in oklch, var(--ai) 4%, transparent);
  }
  .sheet {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    width: min(100% - 48px, var(--text-w) + var(--margin-gap) + var(--margin-w));
    margin: 0 auto;
    padding-top: var(--room-top);
    overflow-y: auto;
    scrollbar-width: thin;
    scrollbar-color: var(--line) transparent;
  }
  .sheet.pdf {
    width: 100%;
    overflow: hidden;
  }
  .sheet.pdf .head {
    width: min(100% - 48px, var(--text-w) + var(--margin-gap) + var(--margin-w));
    margin: 0 auto;
  }
  .kicker {
    font-size: 12px;
    letter-spacing: 0.09em;
    text-transform: uppercase;
    color: var(--ai);
    min-height: 22px;
    display: flex;
    align-items: center;
  }
  h1 {
    font-family: var(--serif);
    font-weight: 400;
    font-size: 38px;
    line-height: 1.12;
    letter-spacing: -0.012em;
    margin: 14px 0 8px;
    color: var(--ink);
    font-variation-settings: 'opsz' 60;
    overflow-wrap: anywhere;
    text-wrap: balance;
  }
  .meta,
  .large {
    margin: 0;
    font-size: 13px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .large {
    margin-top: 4px;
    color: var(--ink-2);
  }
  .head {
    padding-bottom: 22px;
  }
  .figure {
    flex: 1;
    min-height: 0;
    padding-bottom: 32px;
    display: flex;
    align-items: flex-start;
    justify-content: center;
  }
  .figure img {
    display: block;
    max-width: 100%;
    max-height: calc(100vh - var(--titlebar-h) - 200px);
    width: auto;
    height: auto;
    object-fit: contain;
    border-radius: 2px;
    box-shadow:
      0 0 0 1px var(--line-soft),
      0 10px 28px -18px var(--shadow);
  }
  .other {
    padding: min(10vh, 76px) 16px 40px;
    border-top: 1px solid var(--line-soft);
    text-align: center;
    font-family: var(--serif);
    font-size: 17px;
    line-height: 1.45;
    color: var(--ink-2);
  }
  .other p {
    margin: 0;
    text-wrap: balance;
  }
  .launch {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 8px;
    margin-top: 22px;
    font-family: var(--sans);
  }
  .other .file {
    margin-top: 6px;
    font-family: var(--sans);
    font-size: 13px;
    color: var(--ink-3);
    overflow-wrap: anywhere;
  }
  .empty {
    margin: auto;
    width: min(100% - 48px, 420px);
    text-align: center;
    font-family: var(--serif);
    font-style: italic;
    font-size: 17px;
    color: var(--ink-3);
  }
</style>
