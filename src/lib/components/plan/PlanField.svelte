<script lang="ts" module>
  const SIZING = typeof CSS !== 'undefined' && typeof CSS.supports === 'function' && CSS.supports('field-sizing', 'content');

  function focusNextField(el: HTMLElement): void {
    const panel = el.closest('[data-plan-panel]');
    if (!panel) return;
    const fields = [...panel.querySelectorAll<HTMLElement>('[data-plan-field]')];
    fields[fields.indexOf(el) + 1]?.focus();
  }
</script>

<script lang="ts">
  import { onDestroy } from 'svelte';
  import { autosize } from '../../actions/autosize';
  import { isImeKey } from '../../editor/ime';
  import { oneLine } from '../../stores/fields';

  interface Props {
    value: string | null;
    oncommit: (text: string) => Promise<boolean> | boolean;
    same?: (text: string) => boolean;
    multiline?: boolean;
    testid: string;
    label?: string;
    labelledby?: string;
    placeholder?: string;
    id?: string;
    class?: string;
    draft?: string;
    key?: string;
  }

  let { value, oncommit, same, multiline = false, testid, label, labelledby, placeholder, id, class: cls = '', draft = $bindable(''), key }: Props = $props();

  const shown = () => oneLine(value);
  let dirty = false;

  $effect.pre(() => {
    const now = oneLine(value);
    if (!dirty) draft = now;
  });

  async function commit(): Promise<void> {
    if (!dirty) return;
    dirty = false;
    const clean = oneLine(draft);
    if (same ? same(clean) : clean === shown()) {
      draft = shown();
      return;
    }
    const ok = await oncommit(clean);
    if (!ok) {
      dirty = true;
      return;
    }
    if (!dirty) draft = shown();
  }

  onDestroy(() => void commit());

  function onkeydown(e: KeyboardEvent) {
    if (isImeKey(e)) return;
    if (e.key === 'Enter') {
      e.preventDefault();
      void commit();
      focusNextField(e.currentTarget as HTMLElement);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      dirty = false;
      draft = shown();
    }
  }

  function oninput() {
    dirty = true;
    if (/[\r\n]/.test(draft)) draft = draft.replace(/[ \t]*[\r\n]+[ \t]*/g, ' ');
  }

  function onpaste(e: ClipboardEvent) {
    const text = e.clipboardData?.getData('text/plain');
    if (!text || !/[\r\n]/.test(text)) return;
    e.preventDefault();
    const flat = text.replace(/[ \t]*[\r\n]+[ \t]*/g, ' ');
    const el = e.currentTarget as HTMLInputElement | HTMLTextAreaElement;
    if (!document.execCommand?.('insertText', false, flat)) {
      el.setRangeText(flat, el.selectionStart ?? el.value.length, el.selectionEnd ?? el.value.length, 'end');
      draft = el.value;
      oninput();
    }
  }

  const fit = (el: HTMLTextAreaElement, v: unknown) => (SIZING ? {} : autosize(el, v));
</script>

{#if multiline}
  <textarea
    {id}
    class="pf multi {cls}"
    rows="1"
    data-testid={testid}
    data-plan-field
    data-key={key}
    aria-label={label}
    aria-labelledby={labelledby}
    {placeholder}
    bind:value={draft}
    use:fit={draft}
    {oninput}
    {onkeydown}
    {onpaste}
    onblur={() => void commit()}
  ></textarea>
{:else}
  <input
    {id}
    class="pf {cls}"
    data-testid={testid}
    data-plan-field
    data-key={key}
    aria-label={label}
    aria-labelledby={labelledby}
    {placeholder}
    autocomplete="off"
    spellcheck="false"
    bind:value={draft}
    {oninput}
    {onkeydown}
    {onpaste}
    onblur={() => void commit()}
  />
{/if}

<style>
  .pf {
    display: block;
    width: 100%;
    min-width: 0;
    margin: 0;
    padding: 4px 8px;
    border: 1px solid transparent;
    border-radius: 5px;
    background: transparent;
    color: var(--ink);
    font: inherit;
    line-height: inherit;
    outline: none;
    transition:
      border-color 0.2s,
      background-color 0.2s;
  }
  .multi {
    resize: none;
    overflow: hidden;
    field-sizing: content;
    min-height: calc(1lh + 10px);
  }
  .pf::placeholder {
    color: var(--ink-3);
    font-style: italic;
  }
  .pf:hover {
    border-color: var(--line-soft);
  }
  .pf:focus:not([data-rest]) {
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
    background: var(--bg-raise);
  }
  @media (prefers-reduced-motion: reduce) {
    .pf {
      transition: none;
    }
  }
</style>
