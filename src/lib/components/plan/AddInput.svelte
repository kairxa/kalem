<script lang="ts">
  import { isImeKey } from '../../editor/ime';
  import { oneLine } from '../../stores/fields';
  import Icon from '../ui/Icon.svelte';

  interface Props {
    testid: string;
    placeholder: string;
    label?: string;
    onadd: (text: string, box: HTMLInputElement) => void;
  }

  let { testid, placeholder, label, onadd }: Props = $props();
  let text = $state('');
  let box = $state<HTMLInputElement>();

  function add() {
    const clean = oneLine(text).slice(0, 200);
    text = '';
    if (clean && box) onadd(clean, box);
  }

  function onblur(e: FocusEvent) {
    const to = e.relatedTarget;
    if (to instanceof Element && to.closest('[data-testid="plan-view"]') && document.hasFocus()) add();
  }

  function onkeydown(e: KeyboardEvent) {
    if (isImeKey(e)) return;
    if (e.key === 'Enter') {
      e.preventDefault();
      add();
    } else if (e.key === 'Escape' && text) {
      e.preventDefault();
      e.stopPropagation();
      text = '';
    }
  }

  function onpaste(e: ClipboardEvent) {
    const raw = e.clipboardData?.getData('text/plain');
    if (!raw || !/[\r\n]/.test(raw)) return;
    e.preventDefault();
    const flat = raw.replace(/[ \t]*[\r\n]+[ \t]*/g, ' ');
    const el = e.currentTarget as HTMLInputElement;
    if (!document.execCommand?.('insertText', false, flat)) {
      el.setRangeText(flat, el.selectionStart ?? el.value.length, el.selectionEnd ?? el.value.length, 'end');
      text = el.value;
    }
  }
</script>

<label class="add">
  <Icon name="plus" size={12} />
  <input
    data-testid={testid}
    data-plan-add
    aria-label={label ?? placeholder}
    {placeholder}
    autocomplete="off"
    spellcheck="false"
    bind:value={text}
    bind:this={box}
    {onkeydown}
    {onpaste}
    {onblur}
  />
</label>

<style>
  .add {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 6px;
    padding: 0 8px;
    color: var(--ink-3);
  }
  input {
    flex: 1;
    min-width: 0;
    padding: 4px 6px;
    margin-left: -6px;
    border: 1px solid transparent;
    border-radius: 5px;
    background: transparent;
    color: var(--ink);
    font: inherit;
    font-size: 14px;
    outline: none;
    transition: border-color 0.2s;
  }
  input::placeholder {
    color: var(--ink-3);
  }
  input:hover {
    border-color: var(--line-soft);
  }
  input:focus {
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
    background: var(--bg-raise);
  }
  @media (prefers-reduced-motion: reduce) {
    input {
      transition: none;
    }
  }
</style>
