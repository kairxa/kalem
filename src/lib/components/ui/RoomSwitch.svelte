<script lang="ts" module>
  export interface RoomSwitchOption {
    id: string;
    label: string;
    active: boolean;
    testid?: string;
    tip?: string;
    badge?: string;
    badgeAria?: string;
    run: () => void;
  }

  let pendingFocus: { testid: string; id: string } | null = null;

  export function hasPendingSwitchFocus(): boolean {
    return pendingFocus !== null;
  }
</script>

<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { ui } from '../../stores/ui.svelte';

  let {
    label,
    testid,
    room,
    options,
  }: {
    label: string;
    testid?: string;
    room?: string;
    options: readonly RoomSwitchOption[];
  } = $props();

  let groupEl = $state<HTMLDivElement>();

  function applyPendingFocus() {
    if (!pendingFocus || !testid || pendingFocus.testid !== testid) return;
    const targetId = pendingFocus.id;
    const btn = groupEl?.querySelector<HTMLElement>(`[data-switch-opt="${targetId}"]`);
    if (!btn) return;
    btn.focus();
    queueMicrotask(() => {
      if (pendingFocus?.testid === testid && pendingFocus.id === targetId) pendingFocus = null;
    });
  }

  onMount(() => {
    applyPendingFocus();
  });

  function onKeydown(e: KeyboardEvent, idx: number) {
    let next = -1;
    if (e.key === 'ArrowRight') next = (idx + 1) % options.length;
    else if (e.key === 'ArrowLeft') next = (idx - 1 + options.length) % options.length;
    else if (e.key === 'Home') next = 0;
    else if (e.key === 'End') next = options.length - 1;
    if (next < 0) return;
    e.preventDefault();
    const target = options[next];
    const prevView = ui.view;
    if (testid) pendingFocus = { testid, id: target.id };
    if (!target.active) target.run();
    void tick().then(() => {
      if (testid) {
        const el = document.querySelector<HTMLElement>(`[data-testid="${testid}"] [data-switch-opt="${target.id}"][aria-current="page"]`);
        if (el) {
          el.focus();
          queueMicrotask(() => {
            if (pendingFocus?.testid === testid && pendingFocus.id === target.id) pendingFocus = null;
          });
        } else if (ui.view === prevView && pendingFocus?.testid === testid && pendingFocus.id === target.id) {
          pendingFocus = null;
        }
      } else {
        groupEl?.querySelectorAll<HTMLElement>('button.opt')[next]?.focus();
      }
    });
  }
</script>

<div class="switch" role="group" aria-label={label} data-testid={testid} data-room={room} bind:this={groupEl}>
  {#each options as opt, i (opt.id)}
    {#if i > 0}<span class="dot" aria-hidden="true">·</span>{/if}
    <button
      type="button"
      class="opt"
      class:on={opt.active}
      aria-current={opt.active ? 'page' : undefined}
      data-testid={opt.testid}
      data-switch-opt={opt.id}
      data-tip={opt.tip}
      onclick={() => {
        if (!opt.active) opt.run();
      }}
      onkeydown={(e) => onKeydown(e, i)}
    >
      {opt.label}{#if opt.badge}<span class="n" aria-hidden="true">{opt.badge}</span>{/if}{#if opt.badgeAria}<span class="visually-hidden">{opt.badgeAria}</span>{/if}
    </button>
  {/each}
</div>

<style>
  .switch {
    display: inline-flex;
    align-items: baseline;
    flex-wrap: wrap;
    gap: 4px 9px;
    text-transform: none;
    letter-spacing: 0;
    font-size: 13px;
  }
  .dot {
    color: var(--ink-3);
    user-select: none;
  }
  .opt {
    position: relative;
    display: inline-flex;
    align-items: baseline;
    gap: 5px;
    padding: 0 0 3px;
    color: var(--ink-3);
    line-height: 1.25;
    white-space: nowrap;
    transition: color 0.16s var(--ease);
  }
  .opt:not(.on):hover {
    color: var(--ink-2);
  }
  .opt:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 3px;
    border-radius: 2px;
  }
  .opt.on {
    color: var(--ink);
    cursor: default;
  }
  .opt.on::after {
    content: '';
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 1.5px;
    background: var(--akari);
  }
  .n {
    font-size: 11.5px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .opt.on .n {
    color: var(--akari);
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .opt {
    min-height: 44px;
    min-width: 44px;
    align-items: center;
    justify-content: center;
    padding-top: 0;
    padding-bottom: 0;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .opt.on::after {
    bottom: 9px;
  }
  @media (prefers-reduced-motion: reduce) {
    .opt {
      transition: none;
    }
  }
</style>
