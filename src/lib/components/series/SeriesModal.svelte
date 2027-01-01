<script module lang="ts">
  export const SERIES_MODAL_MARKER = 'kalem-series-modal-v1';
</script>

<script lang="ts">
  import { untrack } from 'svelte';
  import { t, getLocale } from '../../i18n';
  import { KalemError, type SeriesBookOverview, type SeriesOverview } from '../../ipc';
  import { open } from '../../ipc/dialog';
  import { folderName, joinPath } from '../../paths';
  import { focusDialog, sheetKeys } from '../ui/sheet';
  import {
    createSeriesBook,
    createSeriesRecord,
    deleteSeriesRecord,
    fetchSeriesOverview,
    formatSeriesBookMetrics,
    formatSeriesBookStatus,
    linkSeriesBook,
    mapSeriesError,
    normalizeBookPath,
    regenerateOpenProjectId,
    relocateSeriesBook,
    renameSeriesRecord,
    reorderSeriesBooks,
    syncOpenSeriesMeta,
    unlinkSeriesBook,
  } from '../../series/seriesData';
  import { project } from '../../stores/project.svelte';
  import { series } from '../../stores/series.svelte';
  import { formatNumber } from '../../stores/stats.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { update } from '../../update/update.svelte';
  import Icon from '../ui/Icon.svelte';
  import Select from '../ui/Select.svelte';

  const android = import.meta.env.TAURI_ENV_PLATFORM === 'android';

  let selectedId = $state<string | null>(null);
  let overview = $state.raw<SeriesOverview | null>(null);
  let loadingOverview = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let duplicateIdBookPath = $state<string | null>(null);

  let newSeriesTitle = $state('');
  let showCreateForm = $state(false);
  let renameDraft = $state('');
  let renaming = $state(false);
  let confirmDeleteId = $state<string | null>(null);

  let showNewBook = $state(false);
  let newBookTitle = $state('');
  let newBookNum = $state('');
  let seedCodex = $state(true);
  let seedCalendar = $state(true);
  let createdBookPath = $state<string | null>(null);
  let unregisteredBook = $state<{ seriesId: string; path: string; title: string; bookNumber: string | null } | null>(null);
  let seedNotice = $state<string | null>(null);

  let recentPickPath = $state('');
  let androidRelocateBookId = $state<string | null>(null);
  let androidRelocatePath = $state('');
  let relocateTarget = $state<{ projectId: string; newPath: string; foundId: string; foundTitle: string } | null>(null);
  let dialogEl = $state<HTMLElement | null>(null);
  let seq = 0;
  let wasOpen = false;

  const samePath = (a: string | null | undefined, b: string | null | undefined): boolean =>
    Boolean(a && b && normalizeBookPath(a) === normalizeBookPath(b));
  const isStaleTarget = (id: string): boolean => selectedId !== id || !series.modalOpen;
  const canMutateTarget = (id: string | null): id is string => Boolean(id && overview?.id === id && !loadingOverview && !busy);

  let lastSelectedId: string | null = null;
  let lastSession = -1;

  function resetSelectionState(): void {
    seq++;
    overview = null; loadingOverview = false;
    confirmDeleteId = null; renaming = false; renameDraft = '';
    relocateTarget = null; androidRelocateBookId = null; duplicateIdBookPath = null;
    showNewBook = false; newBookTitle = ''; newBookNum = '';
    createdBookPath = null; unregisteredBook = null; seedNotice = null;
    recentPickPath = ''; androidRelocatePath = '';
  }

  function resetTransient(): void {
    resetSelectionState();
    showCreateForm = false; newSeriesTitle = ''; error = null;
  }

  $effect(() => {
    const isOpen = series.modalOpen;
    const sess = project.session;
    if (sess !== lastSession) { lastSession = sess; untrack(() => resetTransient()); }
    if (!isOpen) { wasOpen = false; untrack(() => resetTransient()); return; }
    const justOpened = !wasOpen;
    wasOpen = true;
    const preferred = series.modalSeriesId;
    if (preferred && series.list.some((s) => s.id === preferred)) selectedId = preferred;
    else if (!selectedId || !series.list.some((s) => s.id === selectedId)) {
      selectedId = series.currentSeries?.id ?? series.list.find((s) => s.id === project.info?.series_id)?.id ?? series.list[0]?.id ?? null;
    }
    if (justOpened && series.list.length === 0) {
      showCreateForm = true;
      untrack(() => { if (!newSeriesTitle && project.info?.series) newSeriesTitle = project.info.series; });
    }
  });

  $effect(() => {
    const id = series.modalOpen ? selectedId : null;
    if (id !== lastSelectedId) { lastSelectedId = id; untrack(() => resetSelectionState()); }
    if (!id) { overview = null; return; }
    void reloadOverview(id);
  });

  async function reloadOverview(id: string): Promise<void> {
    const mySeq = ++seq;
    loadingOverview = true;
    try {
      const ov = await fetchSeriesOverview(id);
      if (mySeq !== seq) return;
      overview = ov;
    } catch (e) {
      if (mySeq !== seq) return;
      overview = null;
      error = mapSeriesError(e);
    } finally {
      if (mySeq === seq) loadingOverview = false;
    }
  }

  const seriesOptions = $derived(
    series.list.map((s) => ({ value: s.id, label: `${s.title} (${s.book_count})` })),
  );

  const needsDeviceSetup = $derived.by(() => {
    const sid = project.info?.series_id;
    if (!sid) return false;
    return !series.list.some((s) => s.id === sid);
  });

  const openBookNotInSelected = $derived.by(() => {
    if (!project.info || !overview) return false;
    return !overview.books.some((b) => b.is_open);
  });

  const duplicateIsOpenBook = $derived(
    Boolean(
      duplicateIdBookPath &&
        project.info &&
        (samePath(duplicateIdBookPath, project.info.root) ||
          overview?.books.some((b) => b.is_open && samePath(b.path, duplicateIdBookPath))),
    ),
  );

  function nextFreeBookNumber(): string {
    const used = new Set((overview?.books ?? []).map((b) => (b.book_number ?? '').trim()));
    for (let n = 1; n <= 999; n++) {
      const s = String(n);
      if (!used.has(s)) return s;
    }
    return String((overview?.books.length ?? 0) + 1);
  }

  const openBookMismatch = $derived(
    overview?.books.find((b) => b.is_open && b.meta_mismatch) ?? null,
  );

  const recentOptions = $derived.by(() => {
    const linked = new Set(overview?.books.map((b) => normalizeBookPath(b.path)) ?? []);
    return project.recent
      .filter((r) => !linked.has(normalizeBookPath(r.path)))
      .map((r) => ({ value: r.path, label: r.title }));
  });

  async function pickFolder(title: string): Promise<string | null> {
    try {
      const picked = await open({ directory: true, multiple: false, title });
      return typeof picked === 'string' ? picked : null;
    } catch (e) {
      ui.report(e);
      return null;
    }
  }

  async function handleAdoptDeviceSeries(): Promise<void> {
    if (!project.info?.series_id || busy) return;
    busy = true;
    error = null;
    try {
      const title = project.info.series?.trim() || project.info.title;
      const created = await createSeriesRecord(title, true, project.info.series_number ?? null);
      selectedId = created.series.id;
      series.modalSeriesId = created.series.id;
      showCreateForm = false;
      await reloadOverview(created.series.id);
    } catch (err) {
      error = mapSeriesError(err);
    } finally {
      busy = false;
    }
  }

  async function handleCreateSeries(e: SubmitEvent): Promise<void> {
    e.preventDefault();
    const title = newSeriesTitle.trim();
    if (!title || busy) return;
    busy = true;
    error = null;
    try {
      const created = await createSeriesRecord(title, false, null);
      selectedId = created.series.id;
      series.modalSeriesId = created.series.id;
      newSeriesTitle = '';
      showCreateForm = false;
      await reloadOverview(created.series.id);
    } catch (err) {
      error = mapSeriesError(err);
    } finally {
      busy = false;
    }
  }

  async function handleRename(e: SubmitEvent): Promise<void> {
    e.preventDefault();
    const targetId = selectedId;
    if (!targetId || overview?.id !== targetId || loadingOverview || !renameDraft.trim() || busy) return;
    busy = true;
    error = null;
    try {
      await renameSeriesRecord(targetId, renameDraft.trim());
      renaming = false;
      if (selectedId === targetId) await reloadOverview(targetId);
    } catch (err) {
      error = mapSeriesError(err);
    } finally {
      busy = false;
    }
  }

  async function handleDeleteSeries(): Promise<void> {
    const targetId = selectedId;
    if (!targetId || confirmDeleteId !== targetId || busy || loadingOverview || overview?.id !== targetId) return;
    busy = true;
    error = null;
    try {
      await deleteSeriesRecord(targetId);
      confirmDeleteId = null;
      selectedId = series.list[0]?.id ?? null;
      series.modalSeriesId = selectedId;
      if (selectedId) await reloadOverview(selectedId);
      else overview = null;
    } catch (err) {
      error = mapSeriesError(err);
    } finally {
      busy = false;
    }
  }

  async function linkPath(bookPath: string, preferredNumber?: string | null): Promise<void> {
    const targetId = selectedId;
    if (!targetId || overview?.id !== targetId || loadingOverview || !bookPath || busy) return;
    busy = true;
    error = null;
    duplicateIdBookPath = null;
    try {
      const isOpen = Boolean(project.info && samePath(bookPath, project.info.root));
      const num =
        preferredNumber !== undefined
          ? preferredNumber
          : isOpen
            ? (project.info?.series_number ?? nextFreeBookNumber())
            : nextFreeBookNumber();
      await linkSeriesBook(targetId, bookPath, num);
      recentPickPath = '';
      unregisteredBook = null;
      if (selectedId === targetId) await reloadOverview(targetId);
    } catch (err) {
      if (err instanceof KalemError && err.message.includes('duplicate_project_id')) {
        duplicateIdBookPath = bookPath;
      }
      error = mapSeriesError(err);
    } finally {
      busy = false;
    }
  }

  async function handlePickLinkBook(): Promise<void> {
    const picked = await pickFolder(t('series.pickBookFolder'));
    if (picked) await linkPath(picked);
  }

  async function handleRegenerateId(): Promise<void> {
    if (busy || !project.info || !duplicateIsOpenBook) return;
    busy = true;
    error = null;
    try {
      await regenerateOpenProjectId();
      const pendingPath = duplicateIdBookPath;
      duplicateIdBookPath = null;
      if (pendingPath && selectedId) {
        await linkSeriesBook(selectedId, pendingPath, project.info?.series_number ?? nextFreeBookNumber());
        await reloadOverview(selectedId);
      }
      ui.toast(t('series.regeneratedId'), 'info', { key: 'series-regen' });
    } catch (err) {
      error = mapSeriesError(err);
    } finally {
      busy = false;
    }
  }

  async function handleUnlink(projectId: string): Promise<void> {
    const targetId = selectedId;
    if (!targetId || overview?.id !== targetId || loadingOverview || busy) return;
    busy = true;
    error = null;
    try {
      await unlinkSeriesBook(targetId, projectId);
      if (selectedId === targetId) await reloadOverview(targetId);
    } catch (err) {
      error = mapSeriesError(err);
    } finally {
      busy = false;
    }
  }

  async function handleMoveBook(index: number, delta: -1 | 1): Promise<void> {
    const targetId = selectedId;
    if (!targetId || !overview || overview.id !== targetId || loadingOverview || busy) return;
    const nextIdx = index + delta;
    if (nextIdx < 0 || nextIdx >= overview.books.length) return;
    busy = true;
    error = null;
    try {
      const copy = [...overview.books];
      const [moved] = copy.splice(index, 1);
      copy.splice(nextIdx, 0, moved);
      await reorderSeriesBooks(
        targetId,
        copy.map((b, i) => ({ project_id: b.project_id, book_number: b.book_number ?? String(i + 1) })),
      );
      if (selectedId === targetId) await reloadOverview(targetId);
    } catch (err) {
      error = mapSeriesError(err);
    } finally {
      busy = false;
    }
  }

  async function handleBookNumberChange(book: SeriesBookOverview, value: string): Promise<void> {
    const targetId = selectedId;
    if (!targetId || !overview || overview.id !== targetId || loadingOverview || busy) return;
    busy = true;
    error = null;
    try {
      await reorderSeriesBooks(
        targetId,
        overview.books.map((b) => ({
          project_id: b.project_id,
          book_number: b.project_id === book.project_id ? (value.trim() || undefined) : b.book_number,
        })),
      );
      if (selectedId === targetId) await reloadOverview(targetId);
    } catch (err) {
      error = mapSeriesError(err);
    } finally {
      busy = false;
    }
  }

  async function handleRelocate(book: SeriesBookOverview, chosenPath?: string): Promise<void> {
    const targetId = selectedId;
    if (!canMutateTarget(targetId)) return;
    const path = chosenPath ?? (await pickFolder(t('series.pickRelocateFolder')));
    if (!path || isStaleTarget(targetId)) return;
    busy = true; error = null; relocateTarget = null;
    try {
      const res = await relocateSeriesBook(targetId, book.project_id, path, false);
      if (isStaleTarget(targetId)) return;
      if (res.kind === 'id_mismatch') {
        relocateTarget = { projectId: book.project_id, newPath: path, foundId: res.found_id, foundTitle: res.found_title };
      } else {
        await reloadOverview(targetId);
      }
    } catch (err) {
      if (selectedId === targetId) error = mapSeriesError(err);
    } finally { busy = false; }
  }

  async function confirmRelocateMismatch(): Promise<void> {
    const targetId = selectedId;
    if (!targetId || !relocateTarget || busy) return;
    busy = true; error = null;
    try {
      await relocateSeriesBook(targetId, relocateTarget.projectId, relocateTarget.newPath, true);
      if (isStaleTarget(targetId)) return;
      relocateTarget = null;
      await reloadOverview(targetId);
    } catch (err) {
      if (selectedId === targetId) error = mapSeriesError(err);
    } finally { busy = false; }
  }

  async function handleSyncOpenMeta(): Promise<void> {
    const targetId = selectedId;
    if (!canMutateTarget(targetId)) return;
    busy = true; error = null;
    try {
      await syncOpenSeriesMeta(targetId);
      if (!isStaleTarget(targetId)) await reloadOverview(targetId);
      ui.toast(t('series.metaUpdated'), 'info', { key: 'series-meta' });
    } catch (err) {
      if (selectedId === targetId) error = mapSeriesError(err);
    } finally { busy = false; }
  }

  async function resolveCreateDest(title: string): Promise<string | null> {
    const folder = folderName(title);
    if (android) return folder;
    const parent = await pickFolder(t('welcome.pickParent'));
    return parent ? joinPath(parent, folder) : null;
  }

  async function handleCreateBook(e: SubmitEvent): Promise<void> {
    e.preventDefault();
    const targetId = selectedId;
    const title = newBookTitle.trim();
    if (!title || !canMutateTarget(targetId)) return;
    const destPath = await resolveCreateDest(title);
    if (!destPath || isStaleTarget(targetId)) return;
    busy = true; error = null; createdBookPath = null; unregisteredBook = null; seedNotice = null;
    try {
      const sourceId = overview?.books.find((b) => b.status === 'available')?.project_id;
      const chosenNum = newBookNum.trim() || nextFreeBookNumber();
      const res = await createSeriesBook({
        series_id: targetId, dest_path: destPath, title, book_number: chosenNum, lang: getLocale(),
        seed_from_project_id: seedCodex || seedCalendar ? sourceId : undefined,
        seed_codex: seedCodex, seed_calendar: seedCalendar,
      });
      if (isStaleTarget(targetId)) return;
      newBookTitle = ''; newBookNum = ''; showNewBook = false;
      const notes = [
        ...(res.portraits_skipped > 0 ? [t('series.seedPortraitsSkipped', { n: formatNumber(res.portraits_skipped) })] : []),
        ...(res.seed_truncated ? [t('series.seedTruncatedNotice')] : []),
      ];
      seedNotice = notes.length ? notes.join(' ') : null;
      await reloadOverview(targetId);
      if (isStaleTarget(targetId)) return;
      if (res.registered) {
        createdBookPath = res.path;
        ui.toast(t('series.bookCreated', { title }), 'info', { key: 'series-book-created' });
      } else {
        unregisteredBook = { seriesId: targetId, path: res.path, title, bookNumber: chosenNum };
      }
    } catch (err) {
      if (selectedId === targetId) error = mapSeriesError(err);
    } finally { busy = false; }
  }

  async function openBookPath(path: string): Promise<void> {
    series.closeModal();
    if (await project.open(path)) void update.markNoteSeen();
  }
</script>

{#if series.modalOpen}
  <div
    class="sm-scrim"
    role="presentation"
    data-testid="series-modal-scrim"
    onclick={() => !busy && series.closeModal()}
  >
    <div
      bind:this={dialogEl}
      class="sm-dialog"
      role="dialog"
      aria-modal="true"
      aria-labelledby="series-modal-title"
      tabindex="-1"
      data-testid="series-modal"
      data-marker={SERIES_MODAL_MARKER}
      {@attach focusDialog}
      onkeydown={(e) => sheetKeys(e, dialogEl, () => !busy && series.closeModal())}
      onclick={(e) => e.stopPropagation()}
    >
      <header class="sm-head">
        <div class="sm-head-l">
          <h2 id="series-modal-title">{t('series.modalTitle')}</h2>
          <p class="sm-disclosure">{t('series.deviceLocalNote')}</p>
        </div>
        <button
          type="button"
          class="sm-close"
          aria-label={t('common.close')}
          data-testid="series-modal-close"
          onclick={() => series.closeModal()}
        >
          <Icon name="close" size={16} />
        </button>
      </header>

      <div class="sm-body">
        {#if series.loadError}
          <div class="sm-alert" role="alert" data-testid="series-registry-error">
            <span>{mapSeriesError(series.loadError)}</span>
          </div>
        {/if}

        {#if needsDeviceSetup && project.info}
          <div class="sm-banner" data-testid="series-device-setup">
            <span>{t('series.deviceSetupNotice', { series: project.info.series || project.info.title })}</span>
            <button
              type="button"
              class="sm-btn primary"
              disabled={busy}
              data-testid="series-device-setup-btn"
              onclick={() => void handleAdoptDeviceSeries()}
            >
              {t('series.deviceSetupAction')}
            </button>
          </div>
        {/if}

        {#if error}
          <div class="sm-alert" role="alert" data-testid="series-modal-error">
            <span>{error}</span>
            {#if duplicateIdBookPath}
              {#if duplicateIsOpenBook}
                <button
                  type="button"
                  class="sm-btn"
                  data-testid="series-regenerate-id"
                  disabled={busy}
                  onclick={() => void handleRegenerateId()}
                >
                  {t('series.makeSeparateBook')}
                </button>
              {:else}
                <div class="sm-row-acts">
                  <span class="sm-muted">{t('series.openCopyFirst')}</span>
                  <button
                    type="button"
                    class="sm-btn"
                    data-testid="series-open-copy-btn"
                    disabled={busy}
                    onclick={() => duplicateIdBookPath && void openBookPath(duplicateIdBookPath)}
                  >
                    {t('series.openBook')}
                  </button>
                </div>
              {/if}
            {/if}
          </div>
        {/if}

        <div class="sm-bar">
          {#if series.list.length > 0}
            <div class="sm-select-wrap">
              <Select
                testid="series-select"
                label={t('series.selectSeries')}
                value={selectedId ?? ''}
                options={seriesOptions}
                onchange={(v) => {
                  selectedId = v;
                  series.modalSeriesId = v;
                  renaming = false;
                  confirmDeleteId = null;
                }}
              />
            </div>
          {/if}
          <button
            type="button"
            class="sm-btn"
            data-testid="series-new-toggle"
            onclick={() => {
              showCreateForm = !showCreateForm;
              error = null;
            }}
          >
            <Icon name="plus" size={13} />
            <span>{t('series.newSeries')}</span>
          </button>
        </div>

        {#if showCreateForm}
          <form class="sm-form-card" onsubmit={handleCreateSeries} data-testid="series-create-form">
            <label class="sm-field">
              <span>{t('series.seriesName')}</span>
              <input
                type="text"
                bind:value={newSeriesTitle}
                placeholder={t('series.seriesNamePlaceholder')}
                data-testid="series-create-input"
                maxlength="120"
                required
              />
            </label>
            <div class="sm-row-acts">
              <button type="submit" class="sm-btn primary" disabled={busy || !newSeriesTitle.trim()} data-testid="series-create-submit">
                {t('series.createSeries')}
              </button>
              {#if series.list.length > 0}
                <button type="button" class="sm-btn" onclick={() => (showCreateForm = false)}>{t('common.cancel')}</button>
              {/if}
            </div>
          </form>
        {/if}

        {#if loadingOverview}
          <p class="sm-muted">{t('series.loading')}</p>
        {:else if overview && overview.id === selectedId}
          <div class="sm-overview-head">
            {#if renaming}
              <form class="sm-inline-form" onsubmit={handleRename}>
                <input
                  type="text"
                  bind:value={renameDraft}
                  aria-label={t('series.seriesName')}
                  data-testid="series-rename-input"
                  maxlength="120"
                  required
                />
                <button type="submit" class="sm-btn primary" disabled={busy} data-testid="series-rename-save">{t('common.save')}</button>
                <button type="button" class="sm-btn" onclick={() => (renaming = false)}>{t('common.cancel')}</button>
              </form>
            {:else}
              <div class="sm-meta-line">
                <strong data-testid="series-overview-title">{overview.title}</strong>
                <span class="sm-muted">
                  {t(overview.words_truncated ? 'series.totalWordsAtLeast' : 'series.totalWords', {
                    n: formatNumber(overview.total_words),
                  })}
                </span>
              </div>
              <div class="sm-row-acts">
                <button
                  type="button"
                  class="sm-btn"
                  data-testid="series-rename-btn"
                  onclick={() => {
                    renameDraft = overview!.title;
                    renaming = true;
                  }}
                >
                  {t('common.rename')}
                </button>
                {#if confirmDeleteId === overview.id}
                  <button type="button" class="sm-btn danger" disabled={busy || loadingOverview} data-testid="series-delete-confirm" onclick={() => void handleDeleteSeries()}>
                    {t('series.deleteConfirm')}
                  </button>
                  <button type="button" class="sm-btn" onclick={() => (confirmDeleteId = null)}>{t('common.cancel')}</button>
                {:else}
                  <button type="button" class="sm-btn" disabled={busy || loadingOverview} data-testid="series-delete-btn" onclick={() => (confirmDeleteId = overview!.id)}>
                    {t('common.delete')}
                  </button>
                {/if}
              </div>
            {/if}
          </div>

          {#if openBookMismatch}
            <div class="sm-banner" data-testid="series-meta-mismatch">
              <span>{t('series.metaMismatch')}</span>
              <button type="button" class="sm-btn primary" disabled={busy} data-testid="series-sync-meta-btn" onclick={() => void handleSyncOpenMeta()}>
                {t('series.updateMeta')}
              </button>
            </div>
          {/if}

          {#if relocateTarget}
            <div class="sm-banner" role="alert" data-testid="series-relocate-mismatch">
              <span>{t('series.relocateIdMismatch', { title: relocateTarget.foundTitle })}</span>
              <div class="sm-row-acts">
                <button type="button" class="sm-btn primary" disabled={busy} data-testid="series-relocate-accept" onclick={() => void confirmRelocateMismatch()}>
                  {t('series.relocateAccept')}
                </button>
                <button type="button" class="sm-btn" onclick={() => (relocateTarget = null)}>{t('common.cancel')}</button>
              </div>
            </div>
          {/if}

          {#if overview.truncated}
            <div class="sm-banner" data-testid="series-overview-truncated">
              <span>{t('series.truncatedNotice')}</span>
            </div>
          {/if}

          {#if seedNotice}
            <div class="sm-banner" data-testid="series-seed-notice">
              <span>{seedNotice}</span>
            </div>
          {/if}

          {#if unregisteredBook && unregisteredBook.seriesId === selectedId}
            <div class="sm-alert" role="alert" data-testid="series-unregistered-banner">
              <span>{t('series.bookCreatedUnregistered', { title: unregisteredBook.title })}</span>
              <div class="sm-row-acts">
                <button
                  type="button"
                  class="sm-btn primary"
                  disabled={busy}
                  data-testid="series-link-retry-btn"
                  onclick={() => unregisteredBook && unregisteredBook.seriesId === selectedId && void linkPath(unregisteredBook.path, unregisteredBook.bookNumber)}
                >
                  {t('series.linkNow')}
                </button>
                <button
                  type="button"
                  class="sm-btn"
                  onclick={() => unregisteredBook && void openBookPath(unregisteredBook.path)}
                >
                  {t('series.openBook')}
                </button>
              </div>
            </div>
          {/if}

          {#if createdBookPath}
            <div class="sm-banner" data-testid="series-created-banner">
              <span>{t('series.createdReady')}</span>
              <button type="button" class="sm-btn primary" onclick={() => createdBookPath && void openBookPath(createdBookPath)}>
                {t('series.openBook')}
              </button>
            </div>
          {/if}

          <section class="sm-section">
            <div class="sm-sec-head">
              <h3>{t('series.booksHeading')}</h3>
              <div class="sm-row-acts">
                {#if openBookNotInSelected && project.info}
                  <button
                    type="button"
                    class="sm-btn primary"
                    disabled={busy}
                    data-testid="series-link-current"
                    onclick={() => project.info && void linkPath(project.info.root)}
                  >
                    {t('series.linkCurrentBook')}
                  </button>
                {/if}
                {#if !android}
                  <button type="button" class="sm-btn" disabled={busy} data-testid="series-link-folder" onclick={() => void handlePickLinkBook()}>
                    {t('series.linkBook')}
                  </button>
                {/if}
                <button type="button" class="sm-btn" disabled={busy} data-testid="series-new-book-toggle" onclick={() => (showNewBook = !showNewBook)}>
                  {t('series.newBookInSeries')}
                </button>
              </div>
            </div>

            {#if recentOptions.length > 0}
              <div class="sm-recent-link">
                <div class="sm-select-wrap">
                  <Select
                    testid="series-recent-select"
                    label={t('series.linkFromRecent')}
                    value={recentPickPath}
                    options={[{ value: '', label: t('series.linkFromRecent') }, ...recentOptions]}
                    onchange={(v) => (recentPickPath = v)}
                  />
                </div>
                <button
                  type="button"
                  class="sm-btn"
                  disabled={busy || !recentPickPath}
                  data-testid="series-link-recent-btn"
                  onclick={() => recentPickPath && void linkPath(recentPickPath)}
                >
                  {t('series.linkAction')}
                </button>
              </div>
            {/if}

            {#if showNewBook}
              <form class="sm-form-card" onsubmit={handleCreateBook} data-testid="series-new-book-form">
                <div class="sm-grid-2">
                  <label class="sm-field">
                    <span>{t('series.newBookTitle')}</span>
                    <input type="text" bind:value={newBookTitle} data-testid="series-new-book-title" required />
                  </label>
                  <label class="sm-field">
                    <span>{t('series.bookNumber')}</span>
                    <input type="text" bind:value={newBookNum} placeholder={String(overview.books.length + 1)} data-testid="series-new-book-num" />
                  </label>
                </div>
                <div class="sm-checks">
                  <label class="sm-check">
                    <input type="checkbox" bind:checked={seedCodex} data-testid="series-seed-codex" />
                    <span>{t('series.seedCodex')}</span>
                  </label>
                  <label class="sm-check">
                    <input type="checkbox" bind:checked={seedCalendar} data-testid="series-seed-calendar" />
                    <span>{t('series.seedCalendar')}</span>
                  </label>
                </div>
                <div class="sm-row-acts">
                  <button type="submit" class="sm-btn primary" disabled={busy || !newBookTitle.trim()} data-testid="series-new-book-submit">
                    {t('series.createBookAction')}
                  </button>
                  <button type="button" class="sm-btn" onclick={() => (showNewBook = false)}>{t('common.cancel')}</button>
                </div>
              </form>
            {/if}

            {#if overview.books.length === 0}
              <p class="sm-muted">{t('series.noBooksYet')}</p>
            {:else}
              <ul class="sm-books" data-testid="series-books-list">
                {#each overview.books as book, idx (book.project_id)}
                  <li class="sm-book" data-testid="series-book-row" data-project-id={book.project_id}>
                    <input
                      class="sm-num-input"
                      type="text"
                      value={book.book_number ?? ''}
                      aria-label={t('series.bookNumberFor', { title: book.title })}
                      placeholder="#"
                      disabled={busy}
                      onchange={(e) => void handleBookNumberChange(book, (e.currentTarget as HTMLInputElement).value)}
                    />
                    <div class="sm-book-info">
                      <div class="sm-book-title-row">
                        <span class="sm-book-title">{book.title}</span>
                        {#if book.is_open}
                          <span class="sm-pill open">{t('series.thisBook')}</span>
                        {:else if book.status !== 'available'}
                          <span class="sm-pill warn">{formatSeriesBookStatus(book.status)}</span>
                        {/if}
                      </div>
                      {#if book.status === 'available'}
                        <span class="sm-book-sub">{formatSeriesBookMetrics(book)}</span>
                      {/if}
                    </div>
                    <div class="sm-book-acts">
                      <button
                        type="button"
                        class="sm-icon-btn"
                        aria-label={t('series.moveUpFor', { title: book.title })}
                        disabled={busy || idx === 0}
                        onclick={() => void handleMoveBook(idx, -1)}
                      >
                        ↑
                      </button>
                      <button
                        type="button"
                        class="sm-icon-btn"
                        aria-label={t('series.moveDownFor', { title: book.title })}
                        disabled={busy || idx === overview.books.length - 1}
                        onclick={() => void handleMoveBook(idx, 1)}
                      >
                        ↓
                      </button>
                      {#if book.status === 'available' && !book.is_open}
                        <button type="button" class="sm-btn" disabled={busy} onclick={() => void openBookPath(book.path)}>
                          {t('series.openBook')}
                        </button>
                      {:else if book.status !== 'available' && !android}
                        <button type="button" class="sm-btn" disabled={busy} data-testid="series-relocate-btn" onclick={() => void handleRelocate(book)}>
                          {t('series.relocate')}
                        </button>
                      {:else if book.status !== 'available' && android}
                        <button
                          type="button"
                          class="sm-btn"
                          disabled={busy || recentOptions.length === 0}
                          data-testid="series-relocate-btn"
                          onclick={() => {
                            androidRelocateBookId = androidRelocateBookId === book.project_id ? null : book.project_id;
                            androidRelocatePath = '';
                          }}
                        >
                          {t('series.relocate')}
                        </button>
                      {/if}
                      <button
                        type="button"
                        class="sm-btn"
                        disabled={busy}
                        data-testid="series-unlink-btn"
                        onclick={() => void handleUnlink(book.project_id)}
                      >
                        {t('series.unlink')}
                      </button>
                    </div>
                    {#if android && androidRelocateBookId === book.project_id}
                      <div class="sm-recent-link" data-testid="series-android-relocate">
                        <div class="sm-select-wrap">
                          <Select
                            testid="series-android-relocate-select"
                            label={t('series.relocatePickRecent')}
                            value={androidRelocatePath}
                            options={[{ value: '', label: t('series.relocatePickRecent') }, ...recentOptions]}
                            onchange={(v) => (androidRelocatePath = v)}
                          />
                        </div>
                        <button
                          type="button"
                          class="sm-btn primary"
                          disabled={busy || !androidRelocatePath}
                          data-testid="series-android-relocate-apply"
                          onclick={() => {
                            const chosen = androidRelocatePath;
                            androidRelocateBookId = null;
                            androidRelocatePath = '';
                            if (chosen) void handleRelocate(book, chosen);
                          }}
                        >
                          {t('series.relocateAccept')}
                        </button>
                      </div>
                    {/if}
                  </li>
                {/each}
              </ul>
            {/if}
          </section>
        {/if}
      </div>
    </div>
  </div>
{/if}

<style>
  .sm-scrim {
    position: fixed;
    inset: 0;
    z-index: 60;
    background: color-mix(in oklch, var(--shadow) 52%, transparent);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 16px;
  }
  .sm-dialog {
    width: min(680px, 100%);
    max-height: min(86vh, 760px);
    display: flex;
    flex-direction: column;
    background: var(--bg-drawer);
    border: 1px solid var(--line);
    border-radius: var(--radius-sheet);
    box-shadow: 0 18px 48px color-mix(in oklch, var(--shadow) 42%, transparent);
    overflow: hidden;
  }
  .sm-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
    padding: 16px 20px 12px;
    border-bottom: 1px solid var(--line-soft);
  }
  .sm-head h2 {
    margin: 0;
    font: 400 21px/1.3 var(--serif);
    letter-spacing: -0.005em;
    color: var(--ink);
  }
  .sm-disclosure {
    margin: 4px 0 0;
    font-size: 12.5px;
    color: var(--ink-3);
  }
  .sm-close {
    min-width: 36px;
    min-height: 36px;
    border: 0;
    border-radius: var(--radius-btn);
    background: transparent;
    color: var(--ink-2);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
  }
  .sm-close:hover {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .sm-body {
    flex: 1 1 auto;
    overflow-y: auto;
    padding: 16px 20px 20px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .sm-bar,
  .sm-overview-head,
  .sm-sec-head,
  .sm-recent-link {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 10px;
  }
  .sm-select-wrap {
    flex: 1 1 200px;
    min-width: 160px;
  }
  .sm-meta-line {
    display: flex;
    align-items: baseline;
    flex-wrap: wrap;
    gap: 8px 12px;
  }
  .sm-row-acts {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }
  .sm-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    min-height: 34px;
    padding: 5px 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg);
    color: var(--ink-2);
    font-size: 13px;
    cursor: pointer;
  }
  .sm-btn:hover:not(:disabled) { background: var(--bg-raise); color: var(--ink); }
  .sm-btn.primary { border-color: color-mix(in oklch, var(--akari) 55%, transparent); background: transparent; color: var(--akari); }
  .sm-btn.primary:hover:not(:disabled), .sm-btn.primary:focus-visible:not(:disabled) { background: color-mix(in oklch, var(--akari) 12%, transparent); color: var(--ink); }
  .sm-check input { accent-color: var(--akari); }
  .sm-btn.danger {
    border-color: var(--shu);
    color: var(--shu);
  }
  .sm-btn:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .sm-icon-btn {
    min-width: 32px;
    min-height: 32px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: transparent;
    color: var(--ink-2);
    cursor: pointer;
  }
  .sm-icon-btn:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .sm-form-card {
    padding: 12px 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius-card);
    background: var(--bg-drawer);
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .sm-inline-form {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    width: 100%;
  }
  .sm-inline-form input,
  .sm-field input {
    padding: 7px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg);
    color: var(--ink);
    font-size: 13.5px;
  }
  .sm-field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 12.5px;
    color: var(--ink-2);
  }
  .sm-grid-2 {
    display: grid;
    grid-template-columns: 2fr 1fr;
    gap: 10px;
  }
  .sm-checks {
    display: flex;
    flex-wrap: wrap;
    gap: 14px;
  }
  .sm-check {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 13px;
    color: var(--ink);
    cursor: pointer;
  }
  .sm-banner,
  .sm-alert {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 10px;
    padding: 10px 12px;
    border-radius: var(--radius-card);
    font-size: 13px;
  }
  .sm-banner {
    border: 1px solid var(--line);
    background: var(--bg-raise);
    color: var(--ink);
  }
  .sm-alert {
    border: 1px solid var(--shu);
    background: var(--bg-drawer);
    color: var(--shu);
  }
  .sm-section {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .sm-sec-head h3 {
    margin: 0;
    font-size: 14px;
    font-weight: 500;
    color: var(--ink);
  }
  .sm-books {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .sm-book {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px;
    padding: 10px 12px;
    border: 1px solid var(--line-soft);
    border-radius: var(--radius-card);
    background: var(--bg-drawer);
  }
  .sm-num-input {
    width: 48px;
    padding: 5px 6px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg);
    color: var(--ink);
    font-size: 12.5px;
    text-align: center;
  }
  .sm-book-info {
    flex: 1 1 160px;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .sm-book-title-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
  }
  .sm-book-title {
    font-size: 14px;
    color: var(--ink);
    font-weight: 500;
  }
  .sm-book-sub,
  .sm-muted {
    font-size: 12.5px;
    color: var(--ink-3);
  }
  .sm-pill {
    font-size: 11px;
    padding: 2px 7px;
    border-radius: 999px;
    border: 1px solid var(--line);
  }
  .sm-pill.open {
    border-color: var(--akari);
    color: var(--akari);
  }
  .sm-pill.warn {
    border-color: var(--shu);
    color: var(--shu);
  }
  .sm-book-acts {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
  }
  @media (max-width: 600px) {
    .sm-scrim {
      padding: 0;
      align-items: flex-end;
    }
    .sm-dialog {
      width: 100%;
      max-height: 92vh;
      border-radius: var(--radius-sheet) var(--radius-sheet) 0 0;
    }
    .sm-btn,
    .sm-icon-btn,
    .sm-close,
    .sm-num-input,
    .sm-check {
      min-height: 44px;
      min-width: 44px;
    }
    .sm-grid-2 {
      grid-template-columns: 1fr;
    }
  }
</style>
