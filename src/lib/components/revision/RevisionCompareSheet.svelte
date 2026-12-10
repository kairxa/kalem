<script lang="ts">
  import { tick } from 'svelte';
  import { t } from '../../i18n';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { project } from '../../stores/project.svelte';
  import { revision } from '../../stores/revision.svelte';
  import CompareView from '../history/CompareView.svelte';
  import Icon from '../ui/Icon.svelte';
  import { sheetTabbables, trapSheetTab } from '../ui/sheet';

  const uid = $props.id();
  let sheet = $state<HTMLElement | null>(null);
  let closeButton = $state<HTMLButtonElement | null>(null);
  const c = $derived(revision.compare);
  const open = $derived(!!c);

  $effect(() => {
    if (!open || !sheet) return;
    void tick().then(() => closeButton?.focus());
  });

  async function close() {
    revision.closeCompare();
    await tick();
    const pill = [...document.querySelectorAll<HTMLElement>('[data-testid="revision-pill"], [data-testid="titlebar-revision"]')].find((el) => el.getClientRects().length > 0);
    if (pill) pill.focus();
    else editorSession.focus();
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      void close();
    } else if (e.key === 'Tab' && sheet) {
      trapSheetTab(e, sheet, sheetTabbables(sheet));
    }
  }
</script>

{#if c}
  <div class="scrim" role="presentation" onclick={() => void close()}></div>
  <div
    class="sheet"
    role="dialog"
    data-chrome="sheet"
    aria-modal="true"
    aria-labelledby="{uid}-title"
    tabindex="-1"
    data-testid="revision-compare-sheet"
    bind:this={sheet}
    {onkeydown}
  >
    <header class="head">
      <h2 id="{uid}-title">{t('revision.compareTitle', { n: c.round })}</h2>
      <button class="x" bind:this={closeButton} title={t('revision.compareClose')} aria-label={t('revision.compareClose')} data-testid="revision-compare-close" onclick={() => void close()}>
        <Icon name="close" size={14} />
      </button>
    </header>
    <div class="body">
      <CompareView
        diff={c.diff}
        layout={c.layout}
        granularity={c.granularity}
        unit={project.info?.targets.unit ?? 'words'}
        oldLabel={t('revision.compareOld', { n: c.round })}
        newLabel={t('revision.compareNew')}
        fadeKey={null}
        testid="revision-compare-view"
        onlayout={(l) => revision.setLayout(l)}
        ongranularity={(g) => void revision.setGranularity(g)}
      />
    </div>
  </div>
{/if}

<style>
  .scrim {
    position: fixed;
    inset: var(--titlebar-h) 0 0 0;
    background: color-mix(in oklch, var(--bg) 60%, transparent);
    z-index: 40;
    animation: fade 0.2s var(--ease);
  }
  .sheet {
    position: fixed;
    top: var(--titlebar-h);
    right: 0;
    bottom: 0;
    width: min(760px, 100vw);
    display: flex;
    flex-direction: column;
    background: var(--bg-drawer);
    border-left: 1px solid var(--line-soft);
    box-shadow: -12px 0 32px -24px var(--shadow);
    padding: 12px 0 0;
    z-index: 41;
    animation: slide 0.2s var(--ease);
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 4px 24px 12px;
    border-bottom: 1px solid var(--line-soft);
  }
  .head h2 {
    margin: 0;
    font-family: var(--serif);
    font-weight: 400;
    font-size: 21px;
    line-height: 1.3;
    letter-spacing: -0.005em;
    color: var(--ink);
    text-wrap: balance;
  }
  .x {
    flex: none;
    width: 28px;
    height: 28px;
    border-radius: var(--radius-btn);
    display: grid;
    place-items: center;
    color: var(--ink-3);
    align-self: center;
    transition:
      background-color 0.15s,
      color 0.15s;
  }
  .x:hover {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 16px 24px 36px;
    scrollbar-width: thin;
    scrollbar-color: var(--line) transparent;
  }
  @keyframes slide {
    from {
      transform: translateX(16px);
      opacity: 0;
    }
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .sheet,
    .scrim {
      animation: none;
    }
  }
</style>
