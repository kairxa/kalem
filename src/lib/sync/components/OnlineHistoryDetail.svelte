<script lang="ts">
  import { tick } from 'svelte';

  import CompareView from '../../components/history/CompareView.svelte';
  import { dayLabel, timeOf } from '../../components/history/labels';
  import Icon from '../../components/ui/Icon.svelte';
  import Select from '../../components/ui/Select.svelte';
  import type { SelectOption } from '../../components/ui/select';
  import { t } from '../../i18n';
  import { mobile } from '../../mobile/hooks.svelte';
  import { localDay } from '../../stores/history';
  import { stats } from '../../stores/stats.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { formatSyncSize, ts } from '../i18n';
  import {
    browseFailMessage,
    omissionReasonLabel,
    onlineEntryLabel,
    onlineFileKindLabel,
    onlineHistory,
  } from '../onlineHistory.svelte';
  import OnlineRestoreConfirm from './OnlineRestoreConfirm.svelte';

  const uid = $props.id();
  const unit = $derived(stats.unit);
  const snap = $derived(onlineHistory.snapshot);
  const cmp = $derived(onlineHistory.compare);
  const scenes = $derived((snap?.files ?? []).filter((f) => f.kind === 'scene'));
  const otherFiles = $derived((snap?.files ?? []).filter((f) => f.kind !== 'scene'));
  const selectedFile = $derived(snap?.files.find((f) => f.archive_path === onlineHistory.selectedPath) ?? null);
  const isScene = $derived(selectedFile?.kind === 'scene');
  const canReplace = $derived(Boolean(isScene && cmp && cmp.live_state === 'live' && cmp.live_doc_id && !cmp.sync_paused));
  const usePhoneSelect = $derived(mobile.isPhone && scenes.length > 5);
  const displayTitle = $derived(cmp?.archived_title || selectedFile?.title || '');
  const sceneOptions = $derived<SelectOption[]>(
    scenes.map((f) => ({
      value: f.archive_path,
      label:
        f.state === 'deleted'
          ? `${f.title} (${ts('sync.onlineHistory.stateDeleted')})`
          : f.state === 'trashed'
            ? `${f.title} (${ts('sync.onlineHistory.stateTrashed')})`
            : f.title,
    })),
  );

  let otherOpen = $state(false);
  let omittedOpen = $state(false);
  let confirmBtn = $state<HTMLButtonElement>();
  let replaceBtn = $state<HTMLButtonElement>();
  let saveNewBtn = $state<HTMLButtonElement>();
  let versionHeading = $state<HTMLHeadingElement>();
  let lastTrigger = $state<'replace_scene' | 'save_as_new_scene' | null>(null);

  function whenText(ms: number): string {
    const iso = new Date(ms).toISOString();
    return t('history.when', { day: dayLabel(localDay(iso)), time: timeOf(iso) });
  }

  function deviceText(isThis: boolean, tag: string): string {
    return isThis ? ts('sync.devices.thisDevice') : ts('sync.onlineHistory.otherDevice', { tag });
  }

  async function ask(mode: 'replace_scene' | 'save_as_new_scene'): Promise<void> {
    lastTrigger = mode;
    onlineHistory.askRestore(mode);
    await tick();
    confirmBtn?.focus();
  }

  async function cancelAndFocus(): Promise<void> {
    onlineHistory.cancelRestore();
    await tick();
    (lastTrigger === 'replace_scene' ? replaceBtn : saveNewBtn)?.focus();
  }

  async function runRestore(mode: 'replace_scene' | 'save_as_new_scene', allowWithout: boolean): Promise<void> {
    await onlineHistory.restore(mode, allowWithout);
    if (!onlineHistory.confirmMode) {
      await tick();
      const target = (lastTrigger === 'replace_scene' ? replaceBtn : saveNewBtn) ?? saveNewBtn ?? versionHeading;
      target?.focus();
    }
  }

  async function copyArchivedText(): Promise<void> {
    const text = cmp?.archived_text ?? cmp?.diff?.ops.filter((op) => op.kind !== 'insert').map((op) => op.text).join('') ?? '';
    if (!text) return;
    try {
      await navigator.clipboard.writeText(text);
      ui.toast(ts('sync.signup.copied'), 'info');
    } catch {
      ui.toast(ts('sync.onlineHistory.copyFailed'), 'error');
    }
  }
</script>

<div class="detail" data-testid="online-history-detail">
  {#if mobile.isPhone && onlineHistory.selectedKey}
    <button
      type="button"
      class="back-list"
      data-testid="online-history-back-list"
      disabled={onlineHistory.restoring}
      onclick={() => onlineHistory.clearSelection()}
    >
      <Icon name="chev" size={12} class="back-chev" /><span>{t('history.backToList')}</span>
    </button>
  {/if}

  {#if !onlineHistory.selectedKey}
    <p class="hint" data-testid="online-history-hint">{ts('sync.onlineHistory.chooseHint')}</p>
  {:else if onlineHistory.inspecting}
    <p class="hint" data-testid="online-history-inspecting">{ts('sync.generic.loading')}</p>
  {:else if onlineHistory.snapshotError}
    <div class="err-box" data-testid="online-history-snapshot-error">
      <p>{browseFailMessage(onlineHistory.snapshotError)}</p>
      <button type="button" class="act" onclick={() => void onlineHistory.retrySelectedEntry()}>
        {ts('sync.onlineHistory.retry')}
      </button>
    </div>
  {:else if snap}
    <header class="vhead">
      <div class="vtitle">
        <span class="label-caps">
          {whenText(snap.time)} · {deviceText(snap.is_this_device, snap.device_tag)}
        </span>
        <h2 tabindex="-1" bind:this={versionHeading}>{onlineEntryLabel(snap)}</h2>
      </div>
    </header>

    {#if snap.files_truncated}
      <p class="note" data-testid="online-history-files-truncated">
        {ts('sync.onlineHistory.filesTruncated', { n: snap.files.length })}
      </p>
    {/if}

    {#if scenes.length > 0}
      <div class="files" data-testid="online-history-files">
        <h3 class="label-caps" id="{uid}-scenes">{ts('sync.onlineHistory.scenesHeading')}</h3>
        {#if usePhoneSelect}
          <Select
            testid="online-history-scene-select"
            labelledby="{uid}-scenes"
            value={onlineHistory.selectedPath ?? ''}
            options={sceneOptions}
            disabled={onlineHistory.restoring}
            onchange={(val) => {
              if (val) void onlineHistory.selectFile(val);
            }}
          />
        {:else}
          <ul class="file-list">
            {#each scenes as file (file.archive_path)}
              <li>
                <button
                  type="button"
                  class="frow"
                  class:sel={onlineHistory.selectedPath === file.archive_path}
                  data-testid="online-history-file"
                  data-archive-path={file.archive_path}
                  aria-current={onlineHistory.selectedPath === file.archive_path ? 'true' : undefined}
                  disabled={onlineHistory.restoring}
                  onclick={() => void onlineHistory.selectFile(file.archive_path)}
                >
                  <span class="ftitle">{file.title}</span>
                  {#if file.state !== 'live'}
                    <span class="badge">{ts(file.state === 'trashed' ? 'sync.onlineHistory.stateTrashed' : 'sync.onlineHistory.stateDeleted')}</span>
                  {/if}
                </button>
              </li>
            {/each}
          </ul>
        {/if}
      </div>
    {/if}

    {#if otherFiles.length > 0}
      <div class="collapsible">
        <button
          type="button"
          class="toggle-sec"
          aria-expanded={otherOpen}
          data-testid="online-history-other-toggle"
          onclick={() => (otherOpen = !otherOpen)}
        >
          <Icon name="chev" size={10} class={otherOpen ? 'down' : ''} />
          <span>{ts('sync.onlineHistory.otherFiles', { n: otherFiles.length })}</span>
        </button>
        {#if otherOpen}
          <ul class="file-list">
            {#each otherFiles as file (file.archive_path)}
              <li>
                <button
                  type="button"
                  class="frow"
                  class:sel={onlineHistory.selectedPath === file.archive_path}
                  data-testid="online-history-file"
                  data-archive-path={file.archive_path}
                  aria-current={onlineHistory.selectedPath === file.archive_path ? 'true' : undefined}
                  disabled={onlineHistory.restoring}
                  onclick={() => void onlineHistory.selectFile(file.archive_path)}
                >
                  <span class="ftitle">{file.title}</span>
                  <span class="badge">{onlineFileKindLabel(file.kind)}</span>
                </button>
              </li>
            {/each}
          </ul>
        {/if}
      </div>
    {/if}

    {#if snap.omitted.length > 0 || snap.unknown_count > 0}
      <div class="collapsible">
        <button
          type="button"
          class="toggle-sec"
          aria-expanded={omittedOpen}
          data-testid="online-history-omitted-toggle"
          onclick={() => (omittedOpen = !omittedOpen)}
        >
          <Icon name="chev" size={10} class={omittedOpen ? 'down' : ''} />
          <span>{ts('sync.onlineHistory.notIncluded', { n: snap.omitted.length + snap.unknown_count })}</span>
        </button>
        {#if omittedOpen}
          <p class="note">{ts('sync.onlineHistory.notIncludedNote', { limit: formatSyncSize(snap.file_max) })}</p>
          <ul class="omitted-list">
            {#each snap.omitted as item (item.path)}
              <li><span>{item.path}</span><span class="badge">{omissionReasonLabel(item.reason)}</span></li>
            {/each}
          </ul>
          {#if snap.omitted_truncated}
            <p class="note" data-testid="online-history-omitted-truncated">
              {ts('sync.onlineHistory.omittedTruncated')}
            </p>
          {/if}
        {/if}
      </div>
    {/if}

    {#if onlineHistory.comparing}
      <p class="hint" data-testid="online-history-comparing">{ts('sync.generic.loading')}</p>
    {:else if onlineHistory.compareError}
      <div class="err-box" data-testid="online-history-compare-error">
        <p>{browseFailMessage(onlineHistory.compareError)}</p>
        {#if onlineHistory.selectedPath}
          <button type="button" class="act" onclick={() => void onlineHistory.selectFile(onlineHistory.selectedPath!)}>
            {ts('sync.onlineHistory.retry')}
          </button>
        {/if}
      </div>
    {:else if cmp && selectedFile}
      {#if isScene && cmp.sync_paused}
        <p class="note" role="status" data-testid="online-history-sync-paused-note">
          {ts('sync.onlineHistory.syncPaused')}
        </p>
      {/if}
      <div class="actions" data-testid="online-history-actions">
        {#if isScene}
          {#if canReplace && !onlineHistory.confirmMode}
            <button
              type="button"
              class="act"
              class:primary={!onlineHistory.preferSaveAsNew && cmp.local_history_on}
              data-testid="online-restore-replace"
              bind:this={replaceBtn}
              disabled={onlineHistory.restoring}
              onclick={() => void ask('replace_scene')}
            >
              <Icon name="restore" size={13} />{ts('sync.onlineHistory.restoreVersion')}
            </button>
          {/if}
          {#if !onlineHistory.confirmMode}
            <button
              type="button"
              class="act"
              class:primary={!canReplace || onlineHistory.preferSaveAsNew || !cmp.local_history_on}
              data-testid="online-restore-new"
              bind:this={saveNewBtn}
              disabled={onlineHistory.restoring}
              onclick={() => void ask('save_as_new_scene')}
            >
              {ts('sync.onlineHistory.saveAsNewScene')}
            </button>
          {/if}
        {:else}
          <p class="note" data-testid="online-history-readonly-note">{ts('sync.onlineHistory.bodyOnlyNote')}</p>
          <button type="button" class="act" data-testid="online-history-copy" onclick={() => void copyArchivedText()}>
            {ts('sync.onlineHistory.copyText')}
          </button>
        {/if}
      </div>

      {#if onlineHistory.confirmMode}
        <OnlineRestoreConfirm
          mode={onlineHistory.confirmMode}
          {cmp}
          {displayTitle}
          restoring={onlineHistory.restoring}
          bind:confirmBtn
          oncancel={() => void cancelAndFocus()}
          onconfirm={(m, allow) => void runRestore(m, allow)}
        />
      {/if}

      {#if (cmp.diff_skipped_too_large || cmp.live_state === 'deleted') && cmp.archived_text !== null}
        <div class="plain-preview" data-testid="online-history-large-preview">
          {#if cmp.diff_skipped_too_large}
            <p class="note">{ts('sync.onlineHistory.diffSkippedTooLarge')}</p>
          {/if}
          <pre>{cmp.archived_text}</pre>
        </div>
      {:else if cmp.diff}
        <CompareView
          diff={cmp.diff}
          layout={onlineHistory.layout}
          granularity={onlineHistory.granularity}
          {unit}
          oldLabel={ts('sync.onlineHistory.archivedLabel')}
          newLabel={t('history.now')}
          sumLead={t('compare.sinceThen')}
          fadeKey={`${snap.device}:${snap.counter}:${cmp.archive_path}:${onlineHistory.granularity}`}
          onlayout={(l) => onlineHistory.setLayout(l)}
          ongranularity={(g) => void onlineHistory.setGranularity(g)}
        />
      {/if}
    {/if}
  {/if}
</div>

<style>
  .detail {
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding-bottom: 32px;
    min-width: 0;
  }
  .back-list {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    align-self: flex-start;
    padding: 6px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: transparent;
    color: var(--ink-2);
    font-size: 13px;
    cursor: pointer;
  }
  .vhead h2 {
    margin: 4px 0 0;
    font-size: 18px;
    font-weight: 600;
    color: var(--ink);
  }
  .files,
  .collapsible {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .file-list,
  .omitted-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .frow {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 6px 10px;
    border: 1px solid transparent;
    border-radius: var(--radius-btn);
    background: transparent;
    color: var(--ink);
    font-size: 13px;
    text-align: start;
    cursor: pointer;
  }
  .frow:hover {
    background: var(--bg-drawer);
  }
  .frow.sel {
    background: var(--bg-raise);
    border-color: var(--line);
  }
  .ftitle {
    overflow-wrap: anywhere;
  }
  .badge {
    font-size: 11px;
    color: var(--ink-3);
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    padding: 1px 6px;
    flex: 0 0 auto;
  }
  .toggle-sec {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    align-self: flex-start;
    border: 0;
    padding: 4px 0;
    background: transparent;
    color: var(--ink-2);
    font-size: 12px;
    cursor: pointer;
  }
  .omitted-list li {
    display: flex;
    justify-content: space-between;
    gap: 8px;
    font-size: 12px;
    color: var(--ink-3);
    padding: 3px 0;
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .act {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 6px 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: transparent;
    color: var(--ink-2);
    font-size: 13px;
    cursor: pointer;
  }
  .act:hover:not(:disabled) {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .act.primary {
    border-color: var(--akari);
    color: var(--akari);
  }
  .note,
  .err-box p {
    margin: 0;
    font-size: 13px;
    line-height: 1.5;
    color: var(--ink-2);
  }
  .hint {
    margin: 0;
    font-family: var(--serif);
    font-style: italic;
    font-size: 16px;
    line-height: 1.5;
    color: var(--ink-3);
    max-width: 44ch;
  }
  .plain-preview pre {
    margin: 8px 0 0;
    padding: 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg-drawer);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    font-family: var(--serif);
    font-size: 14px;
    line-height: 1.6;
    color: var(--ink);
  }
  .back-list :global(svg.back-chev) {
    transform: rotate(180deg);
  }
  .toggle-sec :global(svg.down) {
    transform: rotate(90deg);
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) :global([data-testid='online-history-scene-select']),
  :global(:is([data-platform='android'], [data-platform='ios'])) .back-list,
  :global(:is([data-platform='android'], [data-platform='ios'])) .frow,
  :global(:is([data-platform='android'], [data-platform='ios'])) .act,
  :global(:is([data-platform='android'], [data-platform='ios'])) .toggle-sec {
    min-height: 44px;
  }
</style>
