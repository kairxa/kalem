<script lang="ts">
  import { onMount } from 'svelte';
  import { t, type MessageKey } from '../../i18n';
  import { sheetKeys, viewModal } from '../ui/sheet';

  let { onclose }: { onclose: () => void } = $props();
  const uid = $props.id();
  let sheet = $state<HTMLElement | null>(null);

  const SYMBOLS: { mark: string; cls: string; key: MessageKey }[] = [
    { mark: '', cls: 'sw-slip', key: 'timeline.guide.slip' },
    { mark: '↳', cls: 'sw-text', key: 'timeline.guide.echo' },
    { mark: '‖', cls: 'sw-text akari', key: 'timeline.guide.plumb' },
    { mark: '//', cls: 'sw-text', key: 'timeline.guide.fold' },
    { mark: '', cls: 'sw-circa', key: 'timeline.guide.circa' },
    { mark: t('timeline.mark.flashback'), cls: 'sw-text kuchiba', key: 'timeline.guide.flashback' },
    { mark: '', cls: 'sw-life', key: 'timeline.guide.life' },
    { mark: 'qy.', cls: 'sw-text shu', key: 'timeline.guide.qy' },
  ];
  const KEYS: { keys: string; key: MessageKey }[] = [
    { keys: '← →', key: 'timeline.guide.k.move' },
    { keys: '↑ ↓', key: 'timeline.guide.k.lane' },
    { keys: 'Enter', key: 'timeline.guide.k.open' },
    { keys: '[ ]', key: 'timeline.guide.k.era' },
    { keys: '/', key: 'timeline.guide.k.filter' },
    { keys: 'U', key: 'timeline.guide.k.unscheduled' },
    { keys: 'N', key: 'timeline.guide.k.add' },
    { keys: 'Ctrl Z', key: 'timeline.guide.k.undo' },
    { keys: '?', key: 'timeline.guide.k.guide' },
    { keys: 'Esc', key: 'timeline.guide.k.esc' },
    { keys: 'Ctrl Shift T', key: 'timeline.guide.k.room' },
  ];

  onMount(() => {
    const opener = document.activeElement as HTMLElement | null;
    sheet?.querySelector<HTMLElement>('button')?.focus();
    return () => {
      const lost = !document.activeElement || document.activeElement === document.body;
      if (lost && opener?.isConnected) opener.focus();
    };
  });
</script>

<div class="scrim" role="presentation" onclick={onclose}></div>
<div class="guide" role="dialog" aria-modal="true" aria-labelledby="{uid}-t" tabindex="-1" data-testid="timeline-guide" bind:this={sheet} {@attach viewModal} onkeydown={(e) => sheetKeys(e, sheet, onclose)}>
  <div class="head">
    <h2 id="{uid}-t">{t('timeline.guide.title')}</h2>
    <button type="button" class="close" data-testid="timeline-guide-close" onclick={onclose}>{t('timeline.guide.close')} <kbd>{t('timeline.key.esc')}</kbd></button>
  </div>
  <p class="lead">{t('timeline.guide.lead')}</p>
  <div class="cols">
    <section aria-labelledby="{uid}-s">
      <h3 id="{uid}-s">{t('timeline.guide.symbols')}</h3>
      <ul class="marks">
        {#each SYMBOLS as s (s.key)}
          <li><span class="sw {s.cls}" aria-hidden="true">{s.mark}</span><span>{t(s.key)}</span></li>
        {/each}
      </ul>
    </section>
    <section aria-labelledby="{uid}-k">
      <h3 id="{uid}-k">{t('timeline.guide.keys')}</h3>
      <ul class="keys">
        {#each KEYS as k (k.key)}
          <li><kbd>{k.keys}</kbd><span>{t(k.key)}</span></li>
        {/each}
      </ul>
    </section>
  </div>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    background: color-mix(in oklab, var(--bg) 66%, transparent);
    z-index: 40;
  }
  .guide {
    position: fixed;
    left: 50%;
    top: calc(50% + var(--titlebar-h, 0px) / 2);
    transform: translate(-50%, -50%);
    width: min(760px, calc(100vw - 32px));
    max-height: calc(100vh - var(--titlebar-h, 0px) - 48px);
    overflow-y: auto;
    padding: 18px 24px 22px;
    background: var(--bg-drawer);
    border: 1px solid var(--line);
    border-top: 2px solid var(--akari);
    border-radius: 4px;
    box-shadow: 0 24px 48px -28px var(--shadow);
    z-index: 41;
  }
  .head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
    border-bottom: 1px solid var(--line-soft);
    padding-bottom: 10px;
  }
  h2 {
    margin: 0;
    font-family: var(--serif);
    font-weight: 400;
    font-size: 21px;
    color: var(--ink);
  }
  .close {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 32px;
    font-size: 13px;
    color: var(--ink-2);
  }
  .close:hover {
    color: var(--ink);
  }
  .lead {
    margin: 10px 0 0;
    font-family: var(--serif);
    font-style: italic;
    font-size: 14px;
    line-height: 1.5;
    color: var(--ink-2);
  }
  .cols {
    display: grid;
    grid-template-columns: 1.2fr 1fr;
    gap: 22px;
    margin-top: 12px;
  }
  @media (max-width: 640px) {
    .cols {
      grid-template-columns: 1fr;
    }
  }
  h3 {
    margin: 0 0 6px;
    font-weight: 400;
    font-size: 11px;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    row-gap: 7px;
    align-items: baseline;
  }
  ul.marks {
    grid-template-columns: 34px minmax(0, 1fr);
    column-gap: 12px;
  }
  ul.keys {
    grid-template-columns: minmax(98px, max-content) minmax(0, 1fr);
    column-gap: 16px;
  }
  li {
    grid-column: 1 / -1;
    display: grid;
    grid-template-columns: subgrid;
    align-items: baseline;
    font-size: 13px;
    line-height: 1.45;
    color: var(--ink-2);
  }
  kbd {
    font-family: 'IBM Plex Mono', ui-monospace, monospace;
    font-size: 11.5px;
    color: var(--ink);
    padding: 1px 5px;
    border: 1px solid var(--line);
    border-radius: 3px;
    justify-self: start;
    white-space: nowrap;
  }
  .sw {
    justify-self: start;
    min-width: 26px;
    font-family: var(--serif);
    font-style: italic;
    color: var(--ink-2);
  }
  .sw.akari {
    color: var(--akari);
  }
  .sw.kuchiba {
    color: var(--kuchiba);
  }
  .sw.shu {
    color: var(--shu);
  }
  .sw-slip {
    width: 26px;
    height: 12px;
    border: 1px solid var(--line);
    border-top: 2px solid var(--ai);
    background: var(--bg-raise);
  }
  .sw-circa {
    width: 26px;
    height: 12px;
    border: 1px dashed var(--nezumi);
    border-top: 2px dashed var(--fuji);
  }
  .sw-life {
    width: 26px;
    height: 1.5px;
    background: var(--kaki);
    align-self: center;
  }
</style>
