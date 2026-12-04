<script lang="ts" module>
  import type { MetaPatch } from '../../ipc';
  import { uniqueList } from '../../stores/fields';

  type KeywordsUpdate = (current: readonly string[]) => string[];

  export function keywordsPatch(current: readonly string[], update: KeywordsUpdate): MetaPatch | null {
    const next = uniqueList(update(current));
    return next.length === current.length && next.every((k, i) => k === current[i]) ? null : { keywords: next };
  }
</script>

<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import { isImeKey } from '../../editor/ime';
  import { t } from '../../i18n';
  import type { FieldKey } from './FieldControl.svelte';

  let {
    value,
    inputId,
    labelledby,
    label,
    testids = true,
    autofocus = false,
    kept,
    onkeep,
    oncommit,
    onkey,
  }: {
    value: readonly string[];
    inputId: string;
    labelledby?: string;
    label?: string;
    testids?: boolean;
    autofocus?: boolean;
    kept?: string;
    onkeep?: (text: string | null) => void;
    oncommit: (update: KeywordsUpdate) => void | Promise<boolean>;
    onkey?: (key: FieldKey) => void;
  } = $props();

  // svelte-ignore state_referenced_locally (read once: handed-over text)
  let text = $state(kept ?? '');
  if (untrack(() => kept) !== undefined) untrack(() => onkeep)?.(null);
  let input = $state<HTMLInputElement>();
  let gone = false;
  onDestroy(() => {
    gone = true;
    if (text.trim()) onkeep?.(text);
  });

  $effect(() => {
    if (autofocus && input) untrack(() => input?.focus());
  });

  function addTyped(): boolean {
    const parts = text.split(',');
    if (!parts.some((p) => p.trim())) return false;
    const typed = text;
    text = '';
    void Promise.resolve(oncommit((current) => [...current, ...parts])).then((ok) => {
      if (ok !== false) return;
      if (gone) onkeep?.(typed);
      else if (!text) text = typed;
    });
    return true;
  }

  function onkeydown(e: KeyboardEvent) {
    if (isImeKey(e)) return;
    if (e.key === 'Enter' || e.key === ',') {
      e.preventDefault();
      const added = addTyped();
      if (e.key === 'Enter' && !added) onkey?.('enter');
    } else if (e.key === 'Backspace' && !text && value.length) {
      e.preventDefault();
      if (e.repeat) return;
      oncommit((current) => current.slice(0, -1));
    } else if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      text = '';
      onkey?.('escape');
    } else if (e.key === 'Tab' && onkey) {
      e.preventDefault();
      addTyped();
      onkey(e.shiftKey ? 'shift-tab' : 'tab');
    }
  }

  function oninput() {
    if (text.includes(',')) addTyped();
  }
</script>

<div class="kw" data-testid={testids ? 'inspector-keywords' : undefined}>
  {#each value as keyword, i (keyword + i)}
    <span class="chip" data-testid={testids ? 'inspector-keyword' : undefined}>
      <span class="txt">{keyword}</span>
      <button
        type="button"
        class="x"
        aria-label={t('inspector.removeKeyword', { keyword })}
        title={t('inspector.removeKeyword', { keyword })}
        onclick={() => {
          oncommit((current) => current.filter((k) => k !== keyword));
          input?.focus();
        }}
      >
        <svg viewBox="0 0 10 10" aria-hidden="true"><path d="M2 2l6 6M8 2l-6 6" /></svg>
      </button>
    </span>
  {/each}
  <input
    id={inputId}
    class="add"
    bind:this={input}
    bind:value={text}
    placeholder={value.length ? t('inspector.addKeyword') : t('inspector.noKeywords')}
    autocomplete="off"
    aria-labelledby={labelledby}
    aria-label={label}
    data-testid={testids ? 'inspector-keyword-input' : undefined}
    {onkeydown}
    {oninput}
    onblur={() => addTyped()}
  />
</div>

<style>
  .kw {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 5px;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    padding: 0 2px 0 9px;
    border: 1px solid var(--line);
    border-radius: 999px;
    font-size: 13px;
    line-height: 20px;
    color: var(--ink-2);
    max-width: 100%;
  }
  .txt {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .x {
    width: 18px;
    height: 18px;
    display: grid;
    place-items: center;
    border-radius: 50%;
    color: var(--ink-3);
  }
  .x:hover,
  .x:focus-visible {
    color: var(--ink);
    background: var(--bg-hover);
    outline: none;
  }
  .x svg {
    width: 8px;
    height: 8px;
    stroke: currentColor;
    stroke-width: 1.4;
    fill: none;
  }
  .add {
    flex: 1;
    min-width: 72px;
    height: 24px;
    padding: 0 4px;
    background: transparent;
    border: 1px solid transparent;
    border-radius: 4px;
    font-size: 14px;
    color: var(--ink-2);
    outline: none;
  }
  .add::placeholder {
    color: var(--ink-3);
  }
  .add:hover {
    border-color: var(--line-soft);
  }
  .add:focus {
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
    box-shadow: 0 0 0 calc(var(--focus-ring-width, 1px) - 1px) var(--focus-ring);
    background: var(--bg);
  }
</style>
