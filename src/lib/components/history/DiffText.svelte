<script lang="ts">
  import { t } from '../../i18n';
  import type { DiffOp } from '../../ipc';

  let { ops, side = 'both' }: { ops: readonly DiffOp[]; side?: 'both' | 'old' | 'new' } = $props();

  const shown = $derived(ops.filter((op) => (side === 'old' ? op.kind !== 'insert' : side === 'new' ? op.kind !== 'delete' : true)));

  function splitRuns(text: string): { text: string; nl: boolean }[] {
    return text
      .split(/((?:\r?\n)+)/)
      .filter((part) => part.length > 0)
      .map((part) => ({ text: part, nl: /^(?:\r?\n)+$/.test(part) }));
  }

  function newlineOnly(text: string): boolean {
    return /^(?:\r?\n)+$/.test(text);
  }
</script>

<div class="diff" data-side={side}>{#each shown as op, i (i)}{#if op.kind === 'insert'}{#if newlineOnly(op.text)}<ins class="nl" data-sr-start={t('compare.srAdded')} data-sr-end={t('compare.srEnd')}>{op.text}</ins>{:else}{#each splitRuns(op.text) as run, j (j)}{#if run.nl}{run.text}{:else}<ins class:ws={!run.text.trim()} data-sr-start={t('compare.srAdded')} data-sr-end={t('compare.srEnd')}>{run.text}</ins>{/if}{/each}{/if}{:else if op.kind === 'delete'}{#if newlineOnly(op.text)}<del class="nl" data-sr-start={t('compare.srRemoved')} data-sr-end={t('compare.srEnd')}>{op.text}</del>{:else}{#each splitRuns(op.text) as run, j (j)}{#if run.nl}{run.text}{:else}<del data-sr-start={t('compare.srRemoved')} data-sr-end={t('compare.srEnd')}>{run.text}</del>{/if}{/each}{/if}{:else}{op.text}{/if}{/each}</div>

<style>
  .diff {
    font-family: var(--serif);
    font-size: 17px;
    line-height: var(--prose-leading);
    font-variation-settings: var(--prose-opsz);
    color: var(--ink-2);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  ins:not(.ws):not(.nl) {
    padding: 0 1px;
    box-decoration-break: clone;
    -webkit-box-decoration-break: clone;
  }
  ins {
    text-decoration: underline 1px var(--ins-line);
    text-underline-offset: 3px;
    background: var(--ins-bg);
    color: var(--ink);
    border-radius: 2px;
  }
  ins.ws {
    background: none;
    text-decoration: none;
    box-shadow: inset 1px 0 var(--ins-line);
  }
  ins.nl,
  del.nl {
    background: none;
    text-decoration: none;
    box-shadow: none;
    color: inherit;
    padding: 0;
  }
  del {
    text-decoration: line-through 1px var(--del-ink);
    color: var(--del-ink);
  }
  ins::before,
  del::before {
    content: attr(data-sr-start) ' ';
  }
  ins::after,
  del::after {
    content: ' ' attr(data-sr-end);
  }
  ins::before,
  ins::after,
  del::before,
  del::after {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(100%);
    white-space: nowrap;
  }
</style>
