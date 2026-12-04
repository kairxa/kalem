<script lang="ts">
  import { tick } from 'svelte';
  import type { CountUnit, Version } from '../../ipc';
  import { listMove, type VersionDay } from '../../stores/history';
  import Icon from '../ui/Icon.svelte';
  import { dayLabel, deltaText, foldLabel, reasonLabel, timeOf, timeSpan, versionLabel } from './labels';

  let {
    days,
    selectedId,
    open,
    unit,
    label,
    onselect,
    ontoggle,
  }: {
    days: VersionDay[];
    selectedId: string | null;
    open: ReadonlySet<string>;
    unit: CountUnit;
    label: string;
    onselect: (id: string) => void;
    ontoggle: (key: string) => void;
  } = $props();

  let listEl = $state<HTMLElement>();
  let stop = $state<string | null>(null);

  const year = $derived(days.length ? Number(days[0].key.slice(0, 4)) : undefined);
  const nav = $derived(
    days.flatMap((d) =>
      d.items.flatMap((item) => (item.kind === 'snapshot' ? [item.version.id] : [item.key, ...(open.has(item.key) ? item.versions.map((v) => v.id) : [])])),
    ),
  );
  const current = $derived(stop && nav.includes(stop) ? stop : selectedId && nav.includes(selectedId) ? selectedId : (nav[0] ?? null));

  function sumDelta(versions: readonly Version[]) {
    return versions.reduce((a, v) => ({ words: a.words + v.delta.words, chars: a.chars + v.delta.chars }), { words: 0, chars: 0 });
  }

  async function onkeydown(e: KeyboardEvent) {
    if (e.altKey || e.ctrlKey || e.metaKey) return;
    const i = current ? nav.indexOf(current) : 0;
    const next = listMove(e.key, i, nav.length);
    if (next === null) return;
    e.preventDefault();
    stop = nav[next];
    await tick();
    listEl?.querySelector<HTMLElement>(`[data-nav="${CSS.escape(nav[next])}"]`)?.focus();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions (arrow keys move between the buttons inside) -->
<div class="vlist" role="group" aria-label={label} data-testid="history-list" bind:this={listEl} {onkeydown}>
  {#each days as day (day.key)}
    <section class="day" aria-label={dayLabel(day.key, year)}>
      <h3 class="dayh">{dayLabel(day.key, year)}</h3>
      <ul>
        {#each day.items as item (item.kind === 'snapshot' ? item.version.id : item.key)}
          {#if item.kind === 'snapshot'}
            {@const v = item.version}
            <li>
              <button
                class="row snap"
                class:sel={v.id === selectedId}
                data-testid="version-row"
                data-kind={v.kind}
                data-nav={v.id}
                tabindex={current === v.id ? 0 : -1}
                aria-current={v.id === selectedId ? 'true' : undefined}
                onclick={() => {
                  stop = v.id;
                  onselect(v.id);
                }}
              >
                <span class="mark" aria-hidden="true"><Icon name="snapshot" size={13} /></span>
                <span class="body">
                  <span class="name" class:untitled={!v.title?.trim()}>{versionLabel(v)}</span>
                  <span class="meta"><span>{timeOf(v.at)}</span><span class="delta">{deltaText(v.delta, unit)}</span></span>
                </span>
              </button>
            </li>
          {:else}
            {@const isOpen = open.has(item.key)}
            <li class="fold" data-testid="version-day" data-open={isOpen}>
              <button
                class="row foldh"
                data-testid="version-day-toggle"
                data-nav={item.key}
                tabindex={current === item.key ? 0 : -1}
                aria-expanded={isOpen}
                onclick={() => {
                  stop = item.key;
                  ontoggle(item.key);
                }}
              >
                <span class="mark" aria-hidden="true"><Icon name="chev" size={10} class={isOpen ? 'down' : ''} /></span>
                <span class="body">
                  <span class="name quiet">{foldLabel(item.versions)}</span>
                  <span class="meta">
                    <span>{timeSpan(item.versions[item.versions.length - 1].at, item.versions[0].at)}</span>
                    <span class="delta">{deltaText(sumDelta(item.versions), unit)}</span>
                  </span>
                </span>
              </button>
              {#if isOpen}
                <ul class="inner">
                  {#each item.versions as v (v.id)}
                    <li>
                      <button
                        class="row small"
                        class:sel={v.id === selectedId}
                        data-testid="version-row"
                        data-kind={v.kind}
                        data-reason={v.reason ?? undefined}
                        data-nav={v.id}
                        tabindex={current === v.id ? 0 : -1}
                        aria-current={v.id === selectedId ? 'true' : undefined}
                        onclick={() => {
                          stop = v.id;
                          onselect(v.id);
                        }}
                      >
                        <span class="body">
                          <span class="name">{versionLabel(v)}{#if reasonLabel(v)}<span class="why">{' · '}{reasonLabel(v)}</span>{/if}</span>
                          <span class="meta"><span>{timeOf(v.at)}</span><span class="delta">{deltaText(v.delta, unit)}</span></span>
                        </span>
                      </button>
                    </li>
                  {/each}
                </ul>
              {/if}
            </li>
          {/if}
        {/each}
      </ul>
    </section>
  {/each}
</div>

<style>
  .vlist {
    display: flex;
    flex-direction: column;
    gap: 22px;
  }
  .dayh {
    margin: 0 0 6px 10px;
    font-size: 12px;
    font-weight: 400;
    letter-spacing: 0.06em;
    color: var(--ink-3);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .row {
    position: relative;
    width: 100%;
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 8px 10px;
    border-radius: 6px;
    text-align: left;
    color: var(--ink-2);
    transition:
      background-color 0.15s,
      color 0.15s;
  }
  .row:hover {
    background: var(--bg-raise);
  }
  .row.sel {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .row.sel::before {
    content: '';
    position: absolute;
    left: -9px;
    top: 10px;
    bottom: 10px;
    width: 2px;
    border-radius: 2px;
    background: var(--akari);
  }
  .row:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: -1px;
  }
  .mark {
    flex: none;
    width: 16px;
    height: 22px;
    display: grid;
    place-items: center;
    color: var(--ink-3);
  }
  .snap .mark {
    color: var(--akari);
  }
  .mark :global(.down) {
    transform: rotate(90deg);
  }
  .body {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .name {
    overflow-wrap: anywhere;
  }
  .snap .name {
    font-family: var(--serif);
    font-size: 17px;
    line-height: 1.3;
    color: var(--ink);
    text-wrap: balance;
  }
  .snap .name.untitled {
    font-style: italic;
    color: var(--ink-2);
  }
  .name.quiet {
    font-size: 13px;
    color: var(--ink-3);
    line-height: 22px;
  }
  .meta {
    display: flex;
    gap: 12px;
    font-size: 12px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .inner {
    margin: 2px 0 4px 26px;
    border-left: 1px solid var(--line-soft);
    padding-left: 6px;
  }
  .row.small {
    padding: 6px 10px;
    font-size: 13px;
  }
  .row.small.sel::before {
    left: -8px;
  }
  .why {
    color: var(--ink-3);
  }
</style>
