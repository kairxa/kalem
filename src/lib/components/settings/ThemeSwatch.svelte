<script lang="ts">
  import type { Theme } from '../../themes/validate';
  import { BASE_TOKENS } from '../../themes/validate';

  let { theme, chosen = false }: { theme: Theme | null; chosen?: boolean } = $props();

  const SHOWN = ['bg', 'bg-rail', 'line-soft', 'ink', 'ink-2', 'ink-3', 'akari', 'shu', 'selection'];

  const style = $derived.by(() => {
    if (!theme) return '';
    const values: Record<string, string> = { ...BASE_TOKENS[theme.base], ...theme.tokens };
    return SHOWN.filter((n) => values[n])
      .map((n) => `--${n}: ${values[n]}`)
      .join('; ');
  });
</script>

<span class="swatch" class:empty={!theme} class:chosen data-testid="theme-swatch" aria-hidden="true" {style}>
  {#if theme}
    <span class="rail"></span>
    <span class="page">
      <span class="line l1"></span>
      <span class="line l2"><span class="sel"></span></span>
      <span class="line l3"></span>
      <span class="caret"></span>
    </span>
    <span class="dot"></span>
  {/if}
</span>

<style>
  .swatch {
    --selection: color-mix(in oklch, var(--akari) 26%, transparent);
    position: relative;
    display: block;
    height: 56px;
    border-radius: 4px;
    overflow: hidden;
    background: var(--bg);
    box-shadow:
      0 0 0 1px var(--line),
      inset 0 0 0 1px var(--line-soft);
  }
  .swatch.chosen {
    box-shadow:
      0 0 0 1px var(--line),
      0 0 0 3px var(--bg-raise),
      0 0 0 4px var(--akari),
      inset 0 0 0 1px var(--line-soft);
  }
  .swatch.empty {
    background: var(--bg-hover);
  }
  .rail {
    position: absolute;
    inset: 0 auto 0 0;
    width: 12px;
    background: var(--bg-rail);
    box-shadow: inset -1px 0 0 var(--line-soft);
  }
  .page {
    position: absolute;
    inset: 13px 22px 0 24px;
  }
  .line {
    position: relative;
    display: block;
    height: 4px;
    border-radius: 2px;
    margin-bottom: 7px;
  }
  .l1 {
    width: 92%;
    background: var(--ink);
  }
  .l2 {
    width: 74%;
    background: var(--ink-2);
  }
  .l3 {
    width: 48%;
    background: var(--ink-3);
  }
  .sel {
    position: absolute;
    inset: -3px 38% -3px 18%;
    border-radius: 1px;
    background: var(--selection);
  }
  .caret {
    position: absolute;
    left: 48%;
    top: 20px;
    width: 2px;
    height: 10px;
    margin-left: 3px;
    border-radius: 1px;
    background: var(--akari);
  }
  .dot {
    position: absolute;
    right: 9px;
    top: 12px;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--shu);
  }
</style>
