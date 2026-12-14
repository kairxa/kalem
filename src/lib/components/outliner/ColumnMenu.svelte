<script lang="ts">
  import { onMount } from 'svelte';
  import { t } from '../../i18n';

  let {
    columns,
    visible,
    name,
    ontoggle,
    onnewfield,
    onclose,
  }: {
    columns: readonly string[];
    visible: readonly string[];
    name: (col: string) => string;
    ontoggle: (col: string) => void;
    onnewfield: () => void;
    onclose: () => void;
  } = $props();

  let menu: HTMLDivElement;
  const items = () => [...menu.querySelectorAll<HTMLElement>('[role^="menuitem"]')];

  function clampHorizontal() {
    if (!menu) return;
    menu.style.left = '';
    if (getComputedStyle(menu).position !== 'absolute') return;
    const r = menu.getBoundingClientRect();
    const room = menu.closest<HTMLElement>('.outliner')?.getBoundingClientRect();
    const minLeft = (room?.left ?? 0) + 8;
    const maxRight = (room?.right ?? window.innerWidth) - 8;
    if (r.right > maxRight) {
      const shift = Math.max(minLeft - r.left, maxRight - r.right);
      menu.style.left = `${Math.round(shift)}px`;
    }
  }

  onMount(() => {
    clampHorizontal();
    items()[0]?.focus();
    const outside = (e: PointerEvent) => {
      const target = e.target as Element;
      if (!menu.contains(target) && !target.closest?.('[data-testid="outliner-columns"]')) onclose();
    };
    window.addEventListener('pointerdown', outside, true);
    window.addEventListener('resize', clampHorizontal);
    return () => {
      window.removeEventListener('pointerdown', outside, true);
      window.removeEventListener('resize', clampHorizontal);
    };
  });

  function onkeydown(e: KeyboardEvent) {
    const list = items();
    const i = list.indexOf(document.activeElement as HTMLElement);
    if (e.key === 'Escape' || e.key === 'Tab') onclose();
    else if (e.key === 'ArrowDown') list[(i + 1) % list.length]?.focus();
    else if (e.key === 'ArrowUp') list[(i - 1 + list.length) % list.length]?.focus();
    else if (e.key === 'Home') list[0]?.focus();
    else if (e.key === 'End') list.at(-1)?.focus();
    else return;
    e.preventDefault();
    e.stopPropagation();
  }
</script>

<div class="menu" role="menu" data-chrome="menu" tabindex="-1" aria-label={t('outliner.columns')} data-testid="outliner-columns-menu" bind:this={menu} {onkeydown}>
  {#each columns as col (col)}
    <button
      role="menuitemcheckbox"
      aria-checked={visible.includes(col)}
      aria-disabled={col === 'title' || undefined}
      data-col={col}
      onclick={() => {
        if (col !== 'title') ontoggle(col);
      }}
    >
      <span class="box" aria-hidden="true"></span>
      <span class="lbl">{name(col)}</span>
    </button>
  {/each}
  <div class="sep" role="separator"></div>
  <button role="menuitem" data-testid="field-new" onclick={onnewfield}>
    <span class="box plus" aria-hidden="true"></span>
    <span class="lbl">{t('outliner.newField')}</span>
  </button>
</div>

<style>
  .menu {
    position: absolute;
    top: calc(100% + 4px);
    left: 0;
    z-index: 20;
    min-width: 220px;
    max-height: 60vh;
    overflow-y: auto;
    padding: 4px;
    background: var(--bg-raise);
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    box-shadow: 0 14px 30px -18px var(--shadow);
    display: flex;
    flex-direction: column;
  }
  button {
    display: flex;
    align-items: center;
    gap: 9px;
    text-align: left;
    padding: 5px 10px;
    border-radius: var(--radius-sm);
    color: var(--ink-2);
    font-size: 13px;
    white-space: nowrap;
  }
  button:hover {
    background: var(--bg-hover);
    color: var(--ink);
  }
  button:focus-visible {
    background: var(--bg-hover);
    color: var(--ink);
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: -1px;
  }
  button[aria-disabled='true'] {
    cursor: default;
    opacity: 0.62;
  }
  .box {
    flex: none;
    width: 13px;
    height: 13px;
    border-radius: 3px;
    box-shadow: inset 0 0 0 1px var(--ink-3);
    position: relative;
  }
  [aria-checked='true'] .box {
    background: var(--akari);
    box-shadow: none;
  }
  [aria-checked='true'] .box::after {
    content: '';
    position: absolute;
    left: 3.5px;
    top: 2.5px;
    width: 6px;
    height: 3.5px;
    border-left: 1.5px solid var(--bg);
    border-bottom: 1.5px solid var(--bg);
    transform: rotate(-45deg);
  }
  .box.plus {
    box-shadow: none;
  }
  .box.plus::before,
  .box.plus::after {
    content: '';
    position: absolute;
    background: var(--ink-3);
  }
  .box.plus::before {
    left: 5px;
    top: 1px;
    width: 1.5px;
    height: 10px;
  }
  .box.plus::after {
    left: 1px;
    top: 5px;
    width: 10px;
    height: 1.5px;
  }
  .sep {
    height: 1px;
    background: var(--line-soft);
    margin: 4px 6px;
  }
</style>
