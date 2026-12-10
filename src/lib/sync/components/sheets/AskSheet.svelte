<script lang="ts">
  import type { SyncAsk } from '../../../ipc/types/SyncAsk';
  import type { SyncChoice } from '../../../ipc/types/SyncChoice';
  import { ts, type SyncMessageKey } from '../../i18n';
  import BookSheet from './BookSheet.svelte';

  type Ask = Exclude<SyncAsk, { kind: 'join_existing' }>;
  let { ask, busy, line, answer, dismiss, returnFocus }: {
    ask: Ask;
    busy: boolean;
    line: string;
    answer: (choice: Exclude<SyncChoice, 'join' | 'cancel'>) => void;
    dismiss: () => void;
    returnFocus: () => void;
  } = $props();

  const uid = $props.id();
  let buttons = $state<Partial<Record<Exclude<SyncChoice, 'join' | 'cancel'>, HTMLButtonElement>>>({});
  $effect.pre(() => {
    if (ask.kind === 'first_sync' && ask.cover.kind !== 'verified' &&
      document.activeElement === buttons.use_synced) buttons.keep_both?.focus();
  });
  const title = $derived(ask.kind === 'first_sync'
    ? ts(ask.n === 1 ? 'sync.first.one' : 'sync.first.many', { n: ask.n })
    : ask.kind === 'bulk_delete' ? bulkTitle(ask)
    : ask.kind === 'older_copy' ? ts('sync.older.title') : ts('sync.missing.title'));

  function bulkTitle(bulk: Extract<Ask, { kind: 'bulk_delete' }>): string {
    if (!bulk.counts) return ts('sync.bulk.title', { n: bulk.n });
    const { scenes, folders } = bulk.counts;
    const sceneText = scenes ? ts(scenes === 1 ? 'sync.bulk.sceneOne' : 'sync.bulk.scenes', { n: scenes }) : '';
    const folderText = folders ? ts(folders === 1 ? 'sync.bulk.folderOne' : 'sync.bulk.folders', { n: folders }) : '';
    const items = sceneText && folderText ? ts('sync.bulk.join', { scenes: sceneText, folders: folderText }) : sceneText || folderText;
    return ts('sync.bulk.items', { items });
  }
  const titles = $derived(ask.kind === 'bulk_delete' ? ask.titles.slice(0, 10) : []);
</script>

{#snippet choice(id: Exclude<SyncChoice, 'join' | 'cancel'>, label: SyncMessageKey, safe: boolean, description?: string, checkpoint?: string)}
  <div class="choice">
    <button type="button" class:btn-action={safe || id === 'delete_them'} class:btn-cancel={id === 'dismiss'}
      class:quiet={id === 'use_synced' || id === 'use_this' || id === 'upload_older'}
      bind:this={buttons[id]} class:danger={id === 'delete_them'} data-testid="sync-choice-{id}" data-safe-choice={safe ? '' : undefined}
      aria-describedby={[description ? `${uid}-${id}-detail` : '', checkpoint ? `${uid}-${id}-checkpoint` : ''].filter(Boolean).join(' ') || undefined}
      aria-disabled={busy} aria-busy={busy}
      onclick={() => { if (!busy) answer(id); }}>{ts(label)}</button>
    {#if description}<p id="{uid}-{id}-detail">{description}</p>{/if}
    {#if checkpoint}<p id="{uid}-{id}-checkpoint" data-testid="sync-first-checkpoint">{checkpoint}</p>{/if}
  </div>
{/snippet}

<BookSheet testid="sync-{ask.kind.replaceAll('_', '-')}-sheet" {title} {busy} {line} dismissWhileBusy oncancel={dismiss} {returnFocus}>
  {#snippet details()}
    {#if ask.kind === 'first_sync'}
      <p>{ts('sync.first.oneSided')}</p>
    {:else if ask.kind === 'bulk_delete' && titles.length}
      <ul data-testid="sync-bulk-titles">
        {#each titles as title, index (index)}<li>{title}</li>{/each}
      </ul>
      {#if titles.length < ask.n}<p>{ts('sync.bulk.partial', { shown: titles.length, n: ask.n })}</p>{/if}
    {:else if ask.kind === 'remote_missing' && ask.name}
      <dl><dt>{ts('sync.missing.file')}</dt><dd>{ask.name}</dd></dl>
    {:else if ask.kind === 'older_copy'}
      <p>{ts('sync.older.body')}</p>
      {#if ask.name}<dl><dt>{ts('sync.missing.file')}</dt><dd>{ask.name}</dd></dl>{/if}
    {/if}
  {/snippet}
  {#snippet actions()}
    {#if ask.kind === 'first_sync'}
      {@render choice('keep_both', 'sync.first.keepBoth', true, `${ts('sync.first.keepBody')} ${ts('sync.first.sameName')}`)}
      {#if ask.cover.kind === 'verified'}
        {@render choice('use_synced', 'sync.first.useSynced', false, ts('sync.first.syncedBody'), ts('sync.first.checkpoint'))}
      {:else}
        <p data-testid="sync-first-cover">{ts(ask.cover.kind === 'history_off' ? 'sync.first.historyOff' :
          ask.cover.kind === 'unverified' ? 'sync.first.unverified' :
          ask.cover.n === 1 ? 'sync.first.oversizeOne' : 'sync.first.oversizeMany',
          { m: ask.cover.kind === 'oversize' ? ask.cover.n : 0 })}</p>
      {/if}
      {@render choice('use_this', 'sync.first.useThis', false, ts('sync.first.thisBody'))}
    {:else if ask.kind === 'bulk_delete'}
      {@render choice('keep_them', 'sync.bulk.keep', true, ts('sync.bulk.keepBody'))}
      {@render choice('delete_them', 'sync.bulk.delete', false)}
    {:else if ask.kind === 'older_copy'}
      {@render choice('upload_older', 'sync.older.upload', false)}
      {@render choice('dismiss', 'sync.older.dismiss', false, ts('sync.older.dismissBody'))}
    {:else}
      {@render choice('reupload', 'sync.missing.upload', true)}
      {@render choice('dismiss', 'sync.missing.dismiss', false, ts('sync.missing.dismissBody'))}
    {/if}
  {/snippet}
</BookSheet>

<style>
  .quiet {
    flex: none;
    margin: 4px 0 8px;
    padding: 3px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    font-size: 12px;
    color: var(--ink-2);
  }
  .quiet:hover:not([aria-disabled='true']) {
    color: var(--ink);
    border-color: var(--ink-3);
  }
  .quiet[aria-disabled='true'] {
    opacity: 0.5;
    cursor: default;
  }
  .choice {
    margin: 12px 0;
  }
  p, ul, dl {
    margin: 6px 0;
    font-size: 13px;
    line-height: 1.55;
    color: var(--ink-2);
    overflow-wrap: anywhere;
  }
  dd { margin: 0; }
  dt { color: var(--ink-3); }
</style>
