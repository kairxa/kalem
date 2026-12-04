<script lang="ts">
  import { onDestroy, tick, untrack } from 'svelte';
  import { autosize } from '../../actions/autosize';
  import { isImeKey } from '../../editor/ime';
  import { t } from '../../i18n';
  import type { ContextItem } from '../../plot/context';
  import { binder } from '../../stores/binder.svelte';
  import { oneLine } from '../../stores/fields';

  interface Props {
    item: ContextItem;
    label: string;
    ongone?: () => void;
  }

  let { item, label, ongone }: Props = $props();

  // svelte-ignore state_referenced_locally (every level is one folder; the effect below follows it)
  let draft = $state(oneLine(item.text));
  let dirty = false;
  let el = $state<HTMLTextAreaElement>();

  $effect(() => {
    const now = oneLine(item.text);
    if (untrack(() => dirty)) return;
    draft = now;
  });

  async function commit(): Promise<void> {
    if (!dirty) return;
    dirty = false;
    const clean = oneLine(draft);
    if (clean === oneLine(item.text)) {
      draft = oneLine(item.text);
      return;
    }
    const hadFocus = el === document.activeElement;
    const ok = await binder.setMeta(item.id, { synopsis: clean || null });
    if (!ok) {
      dirty = true;
      return;
    }
    if (clean) return;
    await tick();
    if (el?.isConnected) return;
    const active = document.activeElement;
    if (hadFocus && (active === el || active === null || active === document.body)) ongone?.();
  }

  onDestroy(() => void commit());

  function onkeydown(e: KeyboardEvent) {
    if (isImeKey(e)) return;
    if (e.key === 'Enter') {
      e.preventDefault();
      void commit();
    } else if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      dirty = false;
      draft = oneLine(item.text);
    }
  }

  function oninput() {
    dirty = true;
    if (/[\r\n]/.test(draft)) draft = draft.replace(/[ \t]*[\r\n]+[ \t]*/g, ' ');
  }

  function fitNow(el: HTMLTextAreaElement) {
    el.style.height = 'auto';
    if (el.scrollHeight > 0) el.style.height = `${el.scrollHeight}px`;
  }
</script>

<textarea
  bind:this={el}
  rows="1"
  bind:value={draft}
  use:fitNow
  use:autosize={draft}
  data-testid="context-item-text"
  aria-label={t('context.editSynopsis', { level: label, title: item.title })}
  oninput={oninput}
  onblur={() => void commit()}
  onkeydown={onkeydown}
></textarea>

<style>
  textarea {
    display: block;
    width: 100%;
    margin: 0;
    padding: 0;
    border: 0;
    background: transparent;
    color: inherit;
    font: inherit;
    font-variation-settings: inherit;
    line-height: 1.5;
    overflow: hidden;
    resize: none;
    overflow-wrap: anywhere;
    outline: none;
    transition:
      color 0.2s,
      box-shadow 0.2s;
  }
  textarea:hover {
    box-shadow: 0 0 0 1px var(--line-soft);
  }
  textarea:focus {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 3px;
    background: var(--bg);
    color: var(--ink);
  }
  @media (prefers-reduced-motion: reduce) {
    textarea {
      transition: none;
    }
  }
</style>
