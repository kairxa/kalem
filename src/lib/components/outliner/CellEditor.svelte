<script lang="ts">
  import { onDestroy } from 'svelte';
  import { t } from '../../i18n';
  import type { BinderNode, FieldDef } from '../../ipc';
  import { binder } from '../../stores/binder.svelte';
  import { oneLine, sameValue } from '../../stores/fields';
  import { project } from '../../stores/project.svelte';
  import { isAppShortcut } from '../../stores/shortcuts';
  import { trackInlineSave } from '../../stores/sketchFlush';
  import { isImeKey } from '../../editor/ime';
  import RowMenu from '../binder/RowMenu.svelte';
  import { tagGroup } from '../binder/tagMenu';
  import FieldControl, { type FieldCommit, type FieldKey } from '../inspector/FieldControl.svelte';
  import KeywordsInput, { keywordsPatch } from '../inspector/KeywordsInput.svelte';

  let {
    node,
    col,
    def,
    label,
    restingHeight = 0,
    restingTop = 0,
    kept,
    onkeep,
    onclose,
  }: {
    node: BinderNode;
    col: string;
    def: FieldDef | null;
    label: string;
    restingHeight?: number;
    restingTop?: number;
    kept?: string;
    onkeep?: (text: string | null) => void;
    onclose: (move: 'tab' | 'shift-tab' | 'blur' | null) => void;
  } = $props();

  const uid = $props.id();
  // svelte-ignore state_referenced_locally (one node per editor)
  const id = node.id;
  // svelte-ignore state_referenced_locally (the value when editing starts)
  let text = $state(col === 'title' ? node.title : oneLine(node.synopsis));
  // svelte-ignore state_referenced_locally
  const column = col;
  // svelte-ignore state_referenced_locally
  const storedSynopsis = oneLine(node.synopsis);
  let dirty = false;
  let done = false;
  let committing = false;
  let lastMetaSave: Promise<boolean> | null = null;
  let wrap = $state<HTMLDivElement>();

  function finish(move: 'tab' | 'shift-tab' | 'blur' | null) {
    if (done) return;
    done = true;
    onclose(move);
  }

  async function commitText(): Promise<boolean> {
    if (!dirty || (column !== 'title' && column !== 'synopsis')) return true;
    dirty = false;
    if (column === 'title') {
      const ok = await binder.rename(id, text);
      if (!ok) dirty = true;
      return ok;
    }
    const clean = oneLine(text);
    if (clean === storedSynopsis) return true;
    const ok = await binder.setMeta(id, { synopsis: clean || null });
    if (!ok) dirty = true;
    return ok;
  }

  function onTextKey(e: KeyboardEvent) {
    if (isImeKey(e)) return;
    if (e.key === 'Enter' || e.key === 'Tab') {
      e.preventDefault();
      void trackInlineSave(commitText(), `cell:${id}:${column}`);
      finish(e.key === 'Tab' ? (e.shiftKey ? 'shift-tab' : 'tab') : null);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      dirty = false;
      finish(null);
    }
    if (!isAppShortcut(e)) e.stopPropagation();
  }

  function onField(key: FieldKey) {
    if (key === 'escape' || key === 'enter') finish(null);
    else finish(key);
  }

  function onfocusout(e: FocusEvent) {
    const to = e.relatedTarget as Node | null;
    if (done || committing || (to && wrap?.contains(to))) return;
    void trackInlineSave(commitText(), `cell:${id}:${column}`);
    finish('blur');
  }

  async function commitAndClose(): Promise<boolean> {
    if (committing) return false;
    committing = true;
    try {
      if (column === 'title' || column === 'synopsis') {
        const snap = text;
        const ok = await commitText();
        if (!ok || text !== snap) return false;
        finish(null);
        return true;
      }
      lastMetaSave = null;
      const active = document.activeElement;
      if (active instanceof HTMLElement && wrap?.contains(active)) active.blur();
      await Promise.resolve();
      const pending = lastMetaSave;
      if (pending) {
        const ok = await pending;
        if (!ok) return false;
      }
      finish(null);
      return true;
    } finally {
      committing = false;
    }
  }

  $effect(() => {
    const el = wrap;
    if (!el) return;
    const onCommit = (e: Event) => {
      e.preventDefault();
      const cb = (e as CustomEvent<{ done?: (ok: Promise<boolean> | boolean) => void }>).detail?.done;
      const p = trackInlineSave(commitAndClose(), `cell:${id}:${column}`);
      cb?.(p);
    };
    el.addEventListener('kalem-commit', onCommit);
    return () => el.removeEventListener('kalem-commit', onCommit);
  });

  onDestroy(() => {
    if (done) return;
    done = true;
    void trackInlineSave(commitText(), `cell:${id}:${column}`);
  });

  function setMeta(value: FieldCommit): Promise<boolean> {
    const key = def?.key;
    if (!key) return Promise.resolve(false);
    const save = trackInlineSave(
      binder.setMeta(id, (n) => {
        const next = typeof value === 'function' ? value(n.meta[key]) : value;
        return sameValue(next, n.meta[key] ?? null) ? null : { meta: { [key]: next } };
      }),
      `cell:${id}:${column}`,
    );
    lastMetaSave = save;
    return save;
  }
  function fitSynopsis(el: HTMLTextAreaElement) {
    el.style.height = 'auto';
    const minH = Math.max(21, restingHeight);
    el.style.height = `${Math.max(minH, el.scrollHeight)}px`;
  }

  function attachSynopsis(el: HTMLTextAreaElement) {
    fitSynopsis(el);
    el.focus();
    el.select();
    el.scrollTop = 0;
    let width = el.clientWidth;
    const ro =
      typeof ResizeObserver === 'function'
        ? new ResizeObserver((entries) => {
            const next = entries[entries.length - 1].contentRect.width;
            if (next === width) return;
            width = next;
            fitSynopsis(el);
          })
        : null;
    ro?.observe(el);
    return () => ro?.disconnect();
  }
</script>

<div class="editor" data-testid="outliner-editor" bind:this={wrap} {onfocusout}>
  {#if col === 'title'}
    <input
      class="txt serif"
      aria-label={label}
      bind:value={text}
      oninput={() => (dirty = true)}
      onkeydown={onTextKey}
      {@attach (el) => {
        el.focus();
        el.select();
      }}
    />
  {:else if col === 'synopsis'}
    <textarea
      class="txt syn"
      rows="1"
      style:padding-top={restingTop ? `${restingTop}px` : undefined}
      aria-label={label}
      bind:value={text}
      oninput={(e) => {
        dirty = true;
        text = text.replace(/[\r\n]+/g, ' ');
        fitSynopsis(e.currentTarget);
      }}
      onkeydown={onTextKey}
      {@attach attachSynopsis}
    ></textarea>
  {:else if col === 'status' || col === 'label'}
    <RowMenu
      label={label}
      testid="outliner-tag-menu"
      align="left"
      open={col}
      items={[tagGroup(id, col, col === 'status' ? node.status : node.label)]}
      onclose={(reason) => finish(reason === 'scroll' ? 'blur' : null)}
    />
  {:else if col === 'keywords'}
    <KeywordsInput
      value={node.keywords}
      inputId="{uid}-kw"
      {label}
      testids={false}
      autofocus
      {kept}
      {onkeep}
      oncommit={(update) => {
        const p = trackInlineSave(binder.setMeta(id, (n) => keywordsPatch(n.keywords, update)), `cell:${id}:keywords`);
        lastMetaSave = p;
        return p;
      }}
      onkey={onField}
    />
  {:else if def}
    <FieldControl
      {def}
      value={node.meta[def.key]}
      plotlines={project.info?.plotlines ?? []}
      inputId="{uid}-f"
      {label}
      testid=""
      autofocus
      oncommit={setMeta}
      onkey={onField}
    />
  {:else}
    <span class="ro">{t('outliner.readOnly')}</span>
  {/if}
</div>

<style>
  .editor {
    position: relative;
    min-width: 0;
  }
  .txt {
    height: 30px;
    padding: 0 8px;
    margin: -5px -8px;
    width: calc(100% + 16px);
    background: var(--bg);
    border: 1px solid color-mix(in oklch, var(--akari) 60%, transparent);
    border-radius: 4px;
    color: var(--ink);
    font-size: 14px;
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: -1px;
  }
  .txt.serif {
    font-family: var(--serif);
    font-size: 16px;
  }
  .txt.syn {
    display: block;
    width: 100%;
    height: auto;
    min-height: 0;
    padding: 0;
    margin: 0;
    border: 0;
    border-radius: 3px;
    box-shadow: 0 0 0 4px var(--bg);
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 4px;
    line-height: 1.48;
    font-family: inherit;
    font-size: 14px;
    resize: none;
    overflow: hidden;
  }
  .editor :global(.ctl),
  .editor :global(.sel .ctl.choice) {
    background: var(--bg);
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
  }
  .ro {
    color: var(--ink-3);
  }
</style>
