<script lang="ts">
  import { autosize } from '../../actions/autosize';
  import { entryKey } from '../../codex/kinds';
  import { t } from '../../i18n';
  import type { BinderNode, CodexEntry, ResearchItem, TagDef } from '../../ipc';
  import { binder } from '../../stores/binder.svelte';
  import { chapterFlow } from '../../stores/chapterFlow.svelte';
  import { codex, inkOf } from '../../stores/codex.svelte';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { tagName } from '../../stores/tags';
  import { ui } from '../../stores/ui.svelte';
  import RowMenu from '../binder/RowMenu.svelte';
  import { tagGroup } from '../binder/tagMenu';
  import BeatChip from '../plot/BeatChip.svelte';

  let {
    activeId,
    at,
    folder,
    status,
    doc,
    entry,
    note,
    editingTitle = $bindable(false),
    titleEl = $bindable<HTMLElement | undefined>(undefined),
    titleInputEl = $bindable<HTMLElement | undefined>(undefined),
    focusEnd,
    onTitleKey,
    onCommitTitle,
  }: {
    activeId: string | null;
    at: { node: BinderNode; parent: BinderNode | null; inTrash: boolean } | null;
    folder: BinderNode | null;
    status: TagDef | null;
    doc: BinderNode | null;
    entry: CodexEntry | null;
    note: ResearchItem | null;
    editingTitle: boolean;
    titleEl?: HTMLElement;
    titleInputEl?: HTMLElement;
    focusEnd: (el: HTMLTextAreaElement) => void;
    onTitleKey: (e: KeyboardEvent & { currentTarget: HTMLTextAreaElement }) => void;
    onCommitTitle: (value: string) => void;
  } = $props();

  let statusMenu = $state(false);
  let chip = $state<HTMLButtonElement>();

  const renamable = $derived(!!doc || !!entry || !!note);
  const titleText = $derived(editorSession.active?.title ?? '');
</script>

{#if activeId && entry}
  <div class="kicker entry c-{inkOf(entry)}" data-testid="entry-kicker">
    <button
      class="kicker-link"
      data-testid="entry-back-cast"
      aria-label={t('codex.backToCast')}
      title={t('codex.backToCast')}
      onclick={(e) => {
        e.stopPropagation();
        ui.codexReturn = false;
        ui.view = 'codex';
      }}
    >
      <span class="chev" aria-hidden="true">‹</span>{t('codex.title')}
    </button>
    <span class="dot" aria-hidden="true"></span>
    <span>{codex.labelFor(entryKey(entry))}</span>
  </div>
{:else if activeId && note}
  <div class="kicker research" data-testid="research-kicker">{t(note.source ? 'research.kickerClip' : 'research.kickerNote')}</div>
{:else if activeId}
  <div class="kicker">
    {#if doc && (!doc.doc_type || doc.doc_type === 'prose') && (folder || binder.tree?.manuscript)}
      <button
        type="button"
        class="kicker-link"
        data-testid="write-chapter-flow-btn"
        title={t('chapterFlow.action')}
        onclick={(e) => {
          e.stopPropagation();
          const targetId = folder?.id ?? binder.tree?.manuscript.id;
          if (targetId) void chapterFlow.openFor(targetId);
        }}
      >
        <span>{folder ? folder.title : t('binder.manuscript')}</span>
        <span class="chev" aria-hidden="true">›</span>
      </button>
    {:else if folder}
      <span>{folder.title}</span>
    {:else}
      <span>{t('binder.manuscript')}</span>
    {/if}
    {#if at && at.node.kind === 'doc'}
      <span class="dot" aria-hidden="true"></span>
      <span class="chip-wrap">
        <button
          class="chip c-{status?.color ?? 'nezumi'}"
          class:unset={!status}
          bind:this={chip}
          data-testid="status-chip"
          data-status={at.node.status ?? undefined}
          aria-haspopup="menu"
          aria-expanded={statusMenu}
          title={t('editor.status', { status: status ? tagName(status, 'status') : t('status.none') })}
          onclick={() => (statusMenu = !statusMenu)}
        >
          <i aria-hidden="true"></i>
          {status ? tagName(status, 'status') : t('status.none')}
        </button>
        {#if statusMenu}
          <RowMenu
            label={t('binder.status')}
            testid="status-menu"
            align="left"
            open="status"
            items={[tagGroup(at.node.id, 'status', at.node.status), tagGroup(at.node.id, 'label', at.node.label)]}
            onclose={(reason) => {
              statusMenu = false;
              if (reason !== 'scroll') chip?.focus();
            }}
          />
        {/if}
      </span>
      <BeatChip node={at.node} />
    {/if}
  </div>
{/if}

{#if activeId}
  {#if editingTitle && renamable}
    <textarea
      bind:this={titleInputEl}
      class="scene title-edit"
      rows="1"
      data-testid="scene-title-input"
      aria-label={t('editor.titleLabel')}
      value={entry?.title ?? note?.title ?? doc?.title}
      use:autosize
      use:focusEnd
      onkeydown={onTitleKey}
      onblur={(e) => onCommitTitle(e.currentTarget.value)}
    ></textarea>
  {:else if renamable}
    <h1 class="scene renamable">
      <button
        type="button"
        bind:this={titleEl}
        class="scene-btn"
        data-testid="scene-title"
        title={t('editor.titleHint')}
        aria-keyshortcuts="F2"
        onclick={() => {
          if (!ui.focus) editingTitle = true;
        }}
      >
        {titleText}
      </button>
    </h1>
  {:else}
    <h1 bind:this={titleEl} class="scene" data-testid="scene-title">{titleText}</h1>
  {/if}
{/if}

<style>
  .kicker {
    font-size: 12px;
    letter-spacing: 0.09em;
    text-transform: uppercase;
    color: var(--ink-3);
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 22px;
  }
  .kicker .dot {
    width: 3px;
    height: 3px;
    border-radius: 50%;
    background: var(--ink-3);
  }
  .kicker.research {
    color: var(--ai);
  }
  .kicker.entry {
    color: var(--c);
  }
  .kicker.entry .dot {
    background: var(--c);
  }
  .kicker-link {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font: inherit;
    letter-spacing: inherit;
    text-transform: inherit;
    color: inherit;
    padding: 0;
    border-radius: var(--radius-sm);
  }
  .kicker-link .chev {
    font-size: 14px;
    line-height: 1;
    opacity: 0.72;
  }
  .kicker-link:hover {
    text-decoration: underline;
    text-underline-offset: 3px;
  }
  .kicker-link:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  @media (max-width: 760px) {
    .kicker-link {
      min-height: 44px;
    }
  }
  :global([data-mobile-form]) .kicker-link {
    min-height: 44px;
  }
  .chip-wrap {
    position: relative;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 1px 9px 1px 7px;
    margin: -2px 0;
    border: 1px solid color-mix(in oklch, var(--c) 40%, transparent);
    border-radius: var(--radius-pill);
    color: var(--c);
    letter-spacing: 0.04em;
    text-transform: none;
    font-size: 12px;
  }
  .chip:hover,
  .chip[aria-expanded='true'] {
    border-color: var(--c);
  }
  .chip i {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--c);
  }
  .chip.unset {
    color: var(--ink-3);
    border-color: var(--line);
  }
  .chip.unset i {
    background: transparent;
    box-shadow: inset 0 0 0 1px var(--ink-3);
  }
  h1.scene,
  textarea.scene {
    font-family: var(--serif);
    font-weight: 400;
    font-size: 38px;
    line-height: 1.12;
    letter-spacing: -0.012em;
    margin: 14px 0 30px;
    color: var(--ink);
    font-variation-settings: 'opsz' 60;
    overflow-wrap: anywhere;
  }
  .scene-btn {
    display: block;
    width: 100%;
    padding: 0;
    margin: 0;
    border: 0;
    background: transparent;
    font: inherit;
    font-variation-settings: inherit;
    letter-spacing: inherit;
    line-height: inherit;
    color: inherit;
    text-align: left;
    cursor: text;
    border-radius: var(--radius-sm);
    text-decoration: underline dotted color-mix(in oklch, var(--line) 45%, transparent) 1px;
    text-underline-offset: 8px;
    transition: text-decoration-color 0.15s var(--ease);
  }
  .scene-btn:hover {
    text-decoration-color: var(--line);
  }
  .scene-btn:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 4px;
    text-decoration-color: var(--akari);
  }
  textarea.title-edit {
    display: block;
    width: 100%;
    resize: none;
    overflow: hidden;
    padding: 0;
    border: 0;
    background: transparent;
    outline: none;
    border-radius: var(--radius-sm);
    caret-color: var(--akari);
  }
  textarea.title-edit:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 4px;
  }
  .scene.title-edit:has(+ :global(.colophon)),
  .scene.title-edit:has(+ :global(.colophon-edit)),
  h1.scene:has(+ :global(.colophon)),
  h1.scene:has(+ :global(.colophon-edit)) {
    margin-bottom: 18px;
  }
  :global([data-focus='true']) .kicker,
  :global([data-focus='true']) h1.scene {
    display: none;
  }
</style>
