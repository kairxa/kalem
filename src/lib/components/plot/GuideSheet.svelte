<script lang="ts">
  import { onMount } from 'svelte';
  import { t, type MessageKey } from '../../i18n';
  import { shortcutsFor } from '../../platform';
  import Icon from '../ui/Icon.svelte';
  import { trapSheetTab, viewModal } from '../ui/sheet';

  let { onclose }: { onclose: () => void } = $props();

  const uid = $props.id();
  let sheet = $state<HTMLElement>();

  const SYMBOLS = ['thread', 'knot', 'hatch', 'echo', 'marks', 'diag', 'stub', 'akari'] as const;
  const KEYS: { id: string; keys: string[] }[] = [
    { id: 'move', keys: ['←', '↑', '↓', '→'] },
    { id: 'enter', keys: ['Enter'] },
    { id: 'synopses', keys: ['S'] },
    { id: 'order', keys: ['M'] },
    { id: 'plan', keys: ['P'] },
    { id: 'undo', keys: [shortcutsFor('Ctrl'), 'Z'] },
    { id: 'guide', keys: ['?'] },
    { id: 'esc', keys: ['Esc'] },
  ];

  onMount(() => {
    const opener = document.activeElement as HTMLElement | null;
    sheet?.querySelector<HTMLElement>('[data-testid="plot-guide-close"]')?.focus();
    return () => {
      const lost = !document.activeElement || document.activeElement === document.body;
      if (lost && opener?.isConnected) opener.focus();
    };
  });

  function onkeydown(e: KeyboardEvent) {
    e.stopPropagation();
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Escape' || e.key === '?') {
      e.preventDefault();
      onclose();
    } else if (e.key === 'Tab') trapSheetTab(e, sheet ?? null);
  }
</script>

<div class="scrim" role="presentation" onclick={onclose}></div>
<div class="guide" role="dialog" aria-modal="true" aria-labelledby="{uid}-t" tabindex="-1" data-chrome="sheet" data-testid="plot-guide" bind:this={sheet} {@attach viewModal} {onkeydown}>
  <div class="head">
    <div>
      <span class="kick">{t('plot.guide.kicker')}</span>
      <h2 id="{uid}-t">{t('plot.guide.title')}</h2>
    </div>
    <button class="close" data-testid="plot-guide-close" onclick={onclose}>{t('plot.guide.close')}<Icon name="close" size={11} /></button>
  </div>
  <div class="body">
    <div class="col">
      <h3>{t('plot.guide.symbols')}</h3>
      <ul class="syms">
        {#each SYMBOLS as s (s)}
          <li data-testid="plot-guide-symbol" data-symbol={s}>
            <span class="sym {s}" aria-hidden="true">
              {#if s === 'knot'}+{:else if s === 'echo'}↳{:else if s === 'marks'}<i class="r"></i><i class="d"></i>{:else if s === 'diag'}<svg viewBox="0 0 22 16"><rect class="sp" x="1" y="2.5" width="8" height="3" rx="1.5" /><line x1="5" y1="4" x2="17" y2="12" /><circle cx="5" cy="4" r="2.2" /><rect class="dm" x="14.5" y="9.5" width="5" height="5" transform="rotate(45 17 12)" /></svg>{/if}
            </span>
            <div><strong>{t(`plot.guide.sym.${s}`)}</strong>{t(`plot.guide.sym.${s}Body`)}</div>
          </li>
        {/each}
      </ul>
    </div>
    <div class="col">
      <h3>{t('plot.guide.keys')}</h3>
      <ul class="keys">
        {#each KEYS as k (k.id)}
          <li data-testid="plot-guide-key"><span>{t(`plot.guide.key.${k.id}` as MessageKey)}</span><span class="kk">{#each k.keys as key (key)}<kbd>{key}</kbd>{/each}</span></li>
        {/each}
      </ul>
      <p class="more">{t('plot.guide.more')}</p>
    </div>
  </div>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 40;
    background: color-mix(in oklab, var(--bg-rail) 68%, transparent);
    animation: fade 0.2s var(--ease);
  }
  .guide {
    position: fixed;
    z-index: 41;
    top: 50%;
    left: 50%;
    transform: translate(-50%, -50%);
    width: min(640px, calc(100vw - 32px));
    max-height: calc(100vh - var(--titlebar-h) - 48px);
    overflow-y: auto;
    padding: 18px 22px 20px;
    background: var(--bg-drawer);
    border: 1px solid var(--line);
    border-top: 2px solid var(--akari);
    border-radius: 3px;
    box-shadow: 0 24px 48px -18px var(--shadow);
    outline: none;
  }
  .head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
    padding-bottom: 10px;
    border-bottom: 1px solid var(--line-soft);
  }
  .kick,
  h3 {
    font-size: 10.5px;
    letter-spacing: 0.11em;
    text-transform: uppercase;
    color: var(--ink-3);
    font-weight: 400;
  }
  h2 {
    margin: 3px 0 0;
    font-family: var(--serif);
    font-weight: 400;
    font-size: 22px;
    color: var(--ink);
  }
  .close {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 2px 6px;
    border-radius: var(--radius-sm);
    font-size: 12.5px;
    color: var(--ink-3);
  }
  .close:hover {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .close:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
  }
  .body {
    display: grid;
    grid-template-columns: 1.25fr 0.75fr;
    gap: 22px;
    margin-top: 14px;
  }
  h3 {
    margin: 0 0 9px;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
  }
  .syms {
    gap: 9px;
  }
  .syms li {
    display: grid;
    grid-template-columns: 28px minmax(0, 1fr);
    gap: 9px;
    align-items: start;
    font-size: 12.5px;
    line-height: 1.45;
    color: var(--ink-2);
  }
  .syms strong {
    display: block;
    font-family: var(--serif);
    font-weight: 400;
    font-size: 14px;
    color: var(--ink);
  }
  .sym {
    display: grid;
    place-items: center;
    height: 20px;
  }
  .sym.thread {
    position: relative;
    width: 22px;
    height: 2px;
    margin-top: 9px;
    background: var(--ai);
  }
  .sym.thread::before {
    content: '';
    position: absolute;
    left: 0;
    top: -3px;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--ai);
  }
  .sym.knot {
    width: 17px;
    height: 17px;
    border: 1px solid color-mix(in oklch, var(--ai) 55%, var(--line));
    border-radius: 2px;
    font-size: 12px;
    color: var(--ink-2);
    background: var(--bg);
  }
  .sym.hatch {
    width: 22px;
    height: 14px;
    border: 1px dashed var(--line);
    background: repeating-linear-gradient(135deg, transparent 0 4px, var(--line) 4px 5px);
  }
  .sym.echo {
    font-family: var(--serif);
    font-style: italic;
    font-size: 14px;
    color: var(--fuji);
  }
  .sym.marks {
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }
  .sym.marks .r {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    border: 1.3px solid var(--ink-2);
  }
  .sym.marks .d {
    width: 6.5px;
    height: 6.5px;
    transform: rotate(45deg);
    background: var(--ai);
  }
  .sym.diag svg {
    width: 22px;
    height: 16px;
  }
  .sym.diag .sp {
    fill: color-mix(in oklch, var(--akari) 36%, transparent);
    stroke: color-mix(in oklch, var(--akari) 70%, transparent);
    stroke-width: 0.8;
  }
  .sym.diag line {
    stroke: color-mix(in oklch, var(--kaki) 78%, var(--ink-3));
    stroke-width: 1.1;
  }
  .sym.diag circle {
    fill: var(--bg-drawer);
    stroke: var(--akari);
    stroke-width: 1.2;
  }
  .sym.diag .dm {
    fill: var(--ai);
  }
  .sym.stub {
    width: 22px;
    height: 14px;
    border: 1px dashed var(--nezumi);
    border-radius: 2px;
  }
  .sym.akari {
    width: 22px;
    height: 14px;
    border: 1px solid var(--akari);
    border-radius: 2px;
    box-shadow: 0 0 0 2px color-mix(in oklch, var(--akari) 30%, transparent);
  }
  .keys {
    gap: 6px;
  }
  .keys li {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
    padding-bottom: 5px;
    border-bottom: 1px solid color-mix(in oklab, var(--line-soft) 65%, transparent);
    font-size: 12.5px;
    color: var(--ink-2);
  }
  .kk {
    display: inline-flex;
    gap: 3px;
    white-space: nowrap;
  }
  kbd {
    min-width: 18px;
    padding: 0 5px;
    border: 1px solid var(--line);
    border-bottom-width: 2px;
    border-radius: 3px;
    font: inherit;
    font-size: 11.5px;
    text-align: center;
    color: var(--ink);
    background: var(--bg-raise);
  }
  .more {
    margin: 10px 0 0;
    font-family: var(--serif);
    font-style: italic;
    font-size: 12.5px;
    line-height: 1.45;
    color: var(--ink-3);
  }
  @media (max-width: 640px) {
    .body {
      grid-template-columns: 1fr;
    }
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .close {
    min-height: 44px;
    min-width: 44px;
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
</style>
