<script lang="ts">
  import { load, type Store } from '@tauri-apps/plugin-store';
  import { onDestroy, onMount, tick, untrack } from 'svelte';
  import { t } from '../../i18n';
  import { open } from '../../ipc/dialog';
  import { sync } from '../../ipc/sync';
  import type { SyncBook } from '../../ipc/types/SyncBook';
  import { folderName } from '../../paths';
  import { isMobileOs } from '../../platform';
  import { binder } from '../../stores/binder.svelte';
  import { docsIn } from '../../stores/board';
  import { ui } from '../../stores/ui.svelte';
  import { project } from '../../stores/project.svelte';
  import { assertNever } from '../assertNever';
  import { bookAccountError, BOOK_KEYS_WAIT, sameBookRoot } from '../books';
  import { askJobs } from '../askJobs.svelte';
  import { bookJobs } from '../bookJobs.svelte';
  import { heldCount, pillKeys, pillState } from '../derive';
  import { focusSyncHeading } from '../focus';
  import { ts, type SyncMessageKey } from '../i18n';
  import { keysHold } from '../keysHold.svelte';
  import { syncStatus } from '../status.svelte';
  import { openBookBinding } from '../storage';
  import OnlineHistory from './OnlineHistory.svelte';
  import AskSheet from './sheets/AskSheet.svelte';
  import BookSheet from './sheets/BookSheet.svelte';
  import JoinSheet from './sheets/JoinSheet.svelte';
  import PasswordSheet from './sheets/PasswordSheet.svelte';

  const uid = $props.id();
  const accountEpoch = untrack(() => syncStatus.accountEpoch);
  const snapshot = $derived(syncStatus.snapshot);
  const info = $derived(project.info);
  const root = $derived(info?.root ?? null);
  const ask = $derived(snapshot?.stop === 'client_too_old' ? null : bookJobs.join);
  const question = $derived(askJobs.displayAsk);
  const recovery = $derived(bookJobs.current && snapshot?.stop !== 'client_too_old' &&
    (sameBookRoot(bookJobs.recoveryOpening, root) || (!!bookJobs.retryBook?.recovery && sameBookRoot(bookJobs.retryBook.root, root))));
  const wrong = $derived(askJobs.wrong ?? (recovery ? 'off' : null));
  const answerKey = $derived(askJobs.key ?? askJobs.pending?.key ?? (recovery ? `${askJobs.context}:wrong` : null));
  const pending = $derived(askJobs.pending !== null);
  let otherSheet = $state(false);
  let reopenQuestion = $state<HTMLButtonElement | null>(null);
  onMount(() => {
    function read() {
      otherSheet = !!document.querySelector('[role="dialog"][aria-modal="true"]:not([data-testid="settings-sheet"]):not([data-testid^="sync-book-"]):not([data-testid^="sync-first-"]):not([data-testid^="sync-bulk-"]):not([data-testid^="sync-remote-"]):not([data-testid="sync-wrong-book-sheet"])');
    }
    const observer = new MutationObserver(read);
    observer.observe(document.body, { childList: true });
    read();
    return () => observer.disconnect();
  });
  const offline = $derived(snapshot?.offline ?? false);
  const wait = $derived(snapshot?.book?.keys_wait ?? null);
  const bound = $derived(snapshot?.bound || snapshot?.book != null);
  const historyBinding = $derived(openBookBinding(snapshot?.book, project.openContext?.instance ?? null));

  let heading = $state<HTMLElement | null>(null);
  let openRow = $state<HTMLElement | null>(null);
  let records = $state.raw<SyncBook[] | null>(null);
  let partial = $state(false);
  let listBusy = $state(false);
  let lastListAt = -Infinity;
  let refreshQueued = false;
  let listLine = $state<SyncMessageKey | null>(null);
  const busy = $derived(bookJobs.busy || pending);
  const busyText = $derived(bookJobs.busyText);
  const line = $derived(bookJobs.current ? bookJobs.line : '');
  const retryOpen = $derived(bookJobs.current ? bookJobs.retryBook : null);
  const retryRecovery = $derived(retryOpen?.recovery === true && sameBookRoot(retryOpen.root, root));
  $effect.pre(() => {
    if ((!answerKey || askJobs.aside !== answerKey) && reopenQuestion &&
      document.activeElement === reopenQuestion) heading?.focus();
  });
  let consentStore: Store | null = null;
  let uploadConfirmed: string[] = [];
  let prompt = $state<
    | { kind: 'root'; root: string; tool: string }
    | { kind: 'upload' | 'switch'; root: string }
    | { kind: 'stop'; root: string }
    | null
  >(null);
  let deleteBook = $state.raw<SyncBook | null>(null);
  const canAsk = $derived(!keysHold.stands && !otherSheet && !ui.confirm && !prompt && !deleteBook);
  let deleteLine = $state<SyncMessageKey | null>(null);
  let opener = $state<HTMLElement | null>(null);
  let alive = true;
  let listedVersion = untrack(() => bookJobs.listVersion);
  let listedWorker = untrack(() => snapshot?.worker_session);
  let openedVersion = untrack(() => bookJobs.openVersion);
  $effect(() => {
    project.session;
    prompt = null;
  });
  $effect(() => {
    const version = bookJobs.listVersion;
    const worker = snapshot?.worker_session;
    if (version === listedVersion && worker === listedWorker) return;
    listedVersion = version;
    if (worker !== listedWorker) {
      listedWorker = worker;
      records = null;
    }
    untrack(() => void list(true));
  });
  $effect(() => {
    const version = bookJobs.openVersion;
    if (version === openedVersion) return;
    openedVersion = version;
    opener = null;
    void tick().then(() => { if (alive && !answerKey && !ask) openRow?.focus(); });
  });

  const currentRow = $derived.by(() => {
    if (!info || !records) return null;
    const local = records.find((book) => sameBookRoot(book.here, info.root));
    if (local) return local;
    if (bound || wrong || partial) return null;
    const copies = records.filter((book) => book.here === null && book.project_id === info.id);
    return copies.length === 1 ? copies[0]! : null;
  });
  const otherRows = $derived(records?.filter((book) => book !== currentRow) ?? []);
  const onlyCopyWarning = $derived(deleteBook !== null && deleteBook.here === null && deleteBook.handle !== currentRow?.handle);
  const deleteConsequence = $derived.by((): SyncMessageKey | null => {
    if (!deleteBook) return null;
    if (deleteBook.here === null) return onlyCopyWarning ? 'sync.books.deleteOnlyCopy' : null;
    return sameBookRoot(deleteBook.here, root) ? 'sync.books.deleteHere' : 'sync.books.deleteClosed';
  });
  onDestroy(() => {
    alive = false;
  });
  $effect(() => {
    if (!offline) untrack(() => void list());
  });

  function refreshOnFocus(): void {
    if (ui.settingsOpen && ui.settingsPage === 'sync' && performance.now() - lastListAt >= 10_000) {
      void list();
    }
  }

  function sameContext(expected: string | null, epoch: number): boolean {
    return epoch === project.session && accountEpoch === syncStatus.accountEpoch && syncStatus.snapshot?.account != null &&
      (expected === null ? project.info === null : sameBookRoot(expected, project.info?.root));
  }

  function isCurrent(expected: string | null, epoch = project.session): boolean {
    return alive && sameContext(expected, epoch);
  }

  function returnFromQuestion(): void {
    if (!alive || !ui.settingsOpen || ui.settingsPage !== 'sync' || ui.confirm || otherSheet) return;
    const active = document.activeElement;
    if (active && active !== document.body && active.isConnected) return;
    if (askJobs.aside && reopenQuestion) reopenQuestion.focus();
    else (heading ?? openRow)?.focus();
  }

  function dismissQuestion(): void {
    askJobs.aside = answerKey;
  }

  function restoreFocus(): void {
    if (!alive || prompt || deleteBook || ask) return;
    const active = document.activeElement;
    if (active && active !== document.body && active.isConnected) return;
    const target = opener?.isConnected ? opener : openRow ?? heading;
    if (target) target.focus();
    else focusSyncHeading();
  }

  async function list(refresh = false): Promise<void> {
    if (!alive || offline) return;
    if (listBusy) {
      refreshQueued ||= refresh;
      return;
    }
    listBusy = true;
    lastListAt = performance.now();
    listLine = null;
    const worker = snapshot?.worker_session;
    try {
      const reply = await sync.syncBooks();
      if (!alive || accountEpoch !== syncStatus.accountEpoch ||
        syncStatus.snapshot?.account == null || snapshot?.worker_session !== worker) return;
      listLine = null;
      switch (reply.kind) {
        case 'listed':
          records = [...new Map(reply.books.map((book) => [book.handle, book])).values()];
          partial = reply.partial;
          break;
        case 'keys_unavailable':
          records = null;
          listLine = 'sync.keys.unavailable';
          break;
        default: assertNever(reply);
      }
    } catch (error) {
      if (alive && accountEpoch === syncStatus.accountEpoch && snapshot?.worker_session === worker) {
        records = null;
        listLine = bookAccountError(error);
      }
    } finally {
      listBusy = false;
      if (alive) void tick().then(restoreFocus);
      if (refreshQueued) {
        refreshQueued = false;
        void list();
      }
    }
  }

  async function operate(text: string, timeout: SyncMessageKey, run: () => Promise<void>): Promise<void> {
    if (busy || !alive) return;
    try {
      await bookJobs.run(text, timeout, run);
    } finally {
      if (alive) void tick().then(restoreFocus);
    }
  }

  function rememberOpener(event: MouseEvent): void {
    opener = event.currentTarget as HTMLElement;
  }

  function beginEnable(path: string): void {
    if (!sameBookRoot(path, project.info?.root) || !project.info) return;
    void change(path, false, uploadConfirmed.includes(project.info.id));
  }

  function turnOn(event: MouseEvent): void {
    if (!root || busy || ask || prompt) return;
    rememberOpener(event);
    const path = root;
    const epoch = project.session;
    if (wait === 'other_account') {
      prompt = { kind: 'switch', root: path };
      return;
    }
    void operate(ts('sync.books.turningOn'), 'sync.books.enableIo', async () => {
      try {
        const result = await sync.syncRootCheck(path);
        if (!consentStore) {
          try {
            consentStore = await load('settings.json');
            const saved = await consentStore.get<unknown>('syncUploadConfirmed');
            if (Array.isArray(saved)) uploadConfirmed = saved.filter((id): id is string => typeof id === 'string');
          } catch {
          }
        }
        if (!isCurrent(path, epoch)) return;
        bookJobs.line = '';
        if (result) prompt = { kind: 'root', root: path, tool: ts(`sync.books.tool.${result.tool}`) };
      } catch {
        if (isCurrent(path, epoch)) bookJobs.line = ts('sync.books.enableIo');
      }
    }).then(() => {
      if (isCurrent(path, epoch) && !line && !prompt) beginEnable(path);
    });
  }

  function confirmPrompt(): void {
    if (!prompt || busy) return;
    const answer = prompt;
    prompt = null;
    if (answer.kind === 'stop') {
      void change(answer.root, true);
      return;
    }
    if (!isCurrent(answer.root)) return;
    if (answer.kind === 'root') {
      beginEnable(answer.root);
      return;
    }
    if (answer.kind === 'upload' && info && !uploadConfirmed.includes(info.id)) {
      uploadConfirmed = [...uploadConfirmed, info.id];
      void consentStore?.set('syncUploadConfirmed', uploadConfirmed).catch(() => {});
    }
    void change(answer.root, false, true);
  }

  const scenes = $derived(binder.tree ? docsIn(binder.tree.manuscript).length : 0);

  function stopBook(path: string, event: MouseEvent): void {
    if (busy || prompt || ask) return;
    rememberOpener(event);
    prompt = { kind: 'stop', root: path };
  }

  async function change(path: string, stopping: boolean, allowUpload = false): Promise<void> {
    const epoch = project.session;
    const needsUpload = await bookJobs.change(path, stopping, !stopping && wrong !== null, allowUpload);
    if (needsUpload && isCurrent(path, epoch)) prompt = { kind: 'upload', root: path };
    if (alive) await tick().then(restoreFocus);
  }

  async function answerJoin(choice: 'join' | 'cancel'): Promise<void> {
    if (!ask || !root || busy) return;
    await bookJobs.answerJoin(ask, root, choice);
    if (alive) await tick().then(restoreFocus);
  }

  async function retryOpening(): Promise<void> {
    await bookJobs.retryOpen();
    if (alive) await tick().then(restoreFocus);
  }

  async function chooseFolder(book: SyncBook, event: MouseEvent): Promise<void> {
    if (busy || offline || book.here !== null || book.unreadable) return;
    rememberOpener(event);
    bookJobs.retryBook = null;
    const expected = root;
    const epoch = project.session;
    await operate('', 'sync.books.fetchIo', async () => {
      try {
        const title = titleOf(book);
        const path = isMobileOs()
          ? folderName(title)
          : await open({ directory: true, multiple: false, title: ts('sync.books.chooseFolder') });
        if (!path || !isCurrent(expected, epoch)) return;
        await bookJobs.fetch(book, path, title);
      } catch {
        if (isCurrent(expected, epoch)) {
          bookJobs.line = ts('sync.books.fetchIo');
        }
      }
    });
  }

  function showDelete(book: SyncBook, event: MouseEvent): void {
    if (busy || listBusy || offline || ask) return;
    rememberOpener(event);
    bookJobs.line = '';
    deleteLine = null;
    deleteBook = book;
  }

  function remove(password: string): void {
    const book = deleteBook;
    if (!book || busy) return;
    const local = sameBookRoot(book.here, root);
    deleteLine = null;
    void operate(ts('sync.books.deleting'), 'sync.generic.unreachable', async () => {
      try {
        const reply = await sync.syncBookRemove(book.handle, password);
        if (!alive || accountEpoch !== syncStatus.accountEpoch || syncStatus.snapshot?.account == null) return;
        bookJobs.line = '';
        switch (reply.kind) {
          case 'removed':
          case 'gone':
          case 'unknown':
            deleteBook = null;
                  records = records?.filter((row) => row.handle !== book.handle) ?? null;
            bookJobs.line = ts(reply.kind === 'unknown' ? 'sync.books.deleteUnknown' : reply.kind === 'gone'
              ? 'sync.books.gone' : local && sameBookRoot(book.here, project.info?.root)
                ? 'sync.books.deletedHere' : 'sync.books.deleted');
            void list(true);
            if (alive) {
              await tick();
              heading?.focus();
            }
            return;
          case 'bad_credentials':
            deleteLine = 'sync.flow.badPassword';
            return;
          case 'kdf_refused':
            deleteLine = 'sync.flow.kdfRefused';
            return;
          case 'keys_unavailable':
            deleteLine = 'sync.keys.unavailable';
            return;
          default: assertNever(reply);
        }
      } catch (error) {
        if (alive) {
          bookJobs.line = '';
          deleteLine = bookAccountError(error);
        }
      }
    });
  }

  function titleOf(book: SyncBook): string {
    return book.title ?? ts('sync.books.untitled');
  }

  function listedState(book: SyncBook): SyncMessageKey {
    if (book.unreadable === 'update_kalem') return 'sync.books.newer';
    if (book.unreadable === 'damaged') return 'sync.books.damaged';
    if (book.here === null) return 'sync.books.notHere';
    return book.on ? 'sync.books.whileOpen' : 'sync.books.off';
  }

  function openState(): SyncMessageKey | null {
    if (currentRow?.unreadable) return listedState(currentRow);
    if (wait) return BOOK_KEYS_WAIT[wait];
    if (snapshot?.book) {
      const pill = pillState(bookJobs.pillSnapshot, Date.now(), syncStatus.roundActiveSince, bookJobs.localSave);
      if (pill.kind === 'syncing') return 'sync.books.syncing';
      if (pill.kind === 'synced') {
        if (snapshot.book.last_settled !== null && heldCount(snapshot.book) === 0) return 'sync.books.synced';
        return null;
      }
      if (pill.kind !== 'none') return pillKeys(pill).text;
    }
    if (currentRow && currentRow.here !== null && !currentRow.on || project.openContext?.binding === 'off') return 'sync.books.off';
    return null;
  }

  const openStatus = $derived(openState());
</script>

<svelte:window onfocus={refreshOnFocus} />

{#snippet deleteAction(book: SyncBook, description: string)}
  <button type="button" class="link danger" data-testid="sync-book-delete" aria-describedby={description} aria-busy={busy} aria-disabled={busy || listBusy || offline} onclick={(event) => showDelete(book, event)}>{ts('sync.books.deleteEntry')}</button>
{/snippet}

<section class="group" aria-labelledby="{uid}-heading" data-testid="sync-books">
  <h4 id="{uid}-heading" tabindex="-1" bind:this={heading}>{ts('sync.books.heading')}</h4>
  {#if info}
    <div class="row" data-testid="sync-book-open" tabindex="-1" bind:this={openRow}>
      <div class="line">
        <p class="name" id="{uid}-open-title">{info.title}</p>
        {#if openStatus}<p class="state" data-testid="sync-book-state">{ts(openStatus)}</p>{/if}
      </div>
      <div class="actions">
        {#if answerKey && askJobs.aside === answerKey}
          <button type="button" class="link" data-testid="sync-question-reopen" bind:this={reopenQuestion}
            onclick={() => { askJobs.aside = null; }}>{ts('sync.pill.ask')}</button>
        {/if}
        {#if wrong === 'off' && !recovery}<p>{ts('sync.wrong.off')}</p>{/if}
        {#if (!wrong || (wrong === 'live' && !recovery)) && currentRow?.unreadable !== 'update_kalem'}
          {#if !wrong && wait === 'other_account'}
            <button type="button" class="act" data-testid="sync-book-switch" aria-busy={busy} aria-disabled={busy} onclick={turnOn}>{ts('sync.books.switch')}</button>
          {:else if snapshot?.book || (bound && (currentRow?.on ?? true))}
            <button type="button" class="link" data-testid="sync-book-off" aria-busy={busy} aria-disabled={busy} onclick={(event) => stopBook(info!.root, event)}>{ts('sync.books.turnOff')}</button>
          {:else}
            <button type="button" class="quiet" data-testid="sync-book-on" aria-busy={busy} aria-disabled={busy} onclick={turnOn}>{ts('sync.books.turnOn')}</button>
          {/if}
        {/if}
        {#if currentRow && !wrong}{@render deleteAction(currentRow, `${uid}-open-title`)}{/if}
      </div>
      {#if historyBinding !== null && snapshot?.book && snapshot.book.keys === 'ok' && !wrong}
        {#key historyBinding}
          <OnlineHistory book={snapshot.book} blocked={busy || !!ask || !!question || !!prompt || !!deleteBook}
            enableBlocked={!!snapshot.stop || snapshot.book.provisional || snapshot.book.last_settled === null} />
        {/key}
      {/if}
    </div>
  {:else}
    <p>{ts('sync.books.noOpen')}</p>
  {/if}

  {#if otherRows.length > 0}
    <ul>
      {#each otherRows as book, index (book.handle)}
        <li class="row" data-testid="sync-book-row">
          <div class="line">
            {#if book.unreadable !== 'update_kalem'}<p class="name" id="{uid}-list-{index}">{titleOf(book)}</p>{/if}
            <p class="state" id="{uid}-state-{index}">{ts(listedState(book))}</p>
          </div>
          <div class="actions">
            {#if !book.unreadable && book.here === null}
              <button type="button" class="link" data-testid="sync-book-folder" aria-describedby="{uid}-list-{index}" aria-busy={busy} aria-disabled={busy || offline} onclick={(event) => void chooseFolder(book, event)}>{isMobileOs() ? ts('sync.books.download') : ts('sync.books.chooseFolder')}</button>
            {:else if book.here !== null && book.on && book.unreadable !== 'update_kalem'}
              <button type="button" class="link" data-testid="sync-book-stop" aria-describedby="{uid}-list-{index}" aria-busy={busy} aria-disabled={busy} onclick={(event) => stopBook(book.here!, event)}>{ts('sync.books.stopHere')}</button>
            {/if}
            {@render deleteAction(book, book.unreadable === 'update_kalem' ? `${uid}-state-${index}` : `${uid}-list-${index}`)}
          </div>
        </li>
      {/each}
    </ul>
  {:else if records?.length === 0 && !partial && !offline}
    <p>{ts('sync.books.empty')}</p>
  {/if}

  <p class="note" role="status" data-testid="sync-books-list-line">{offline ? ts('sync.books.offline') : listLine ? ts(listLine) : listBusy ? ts('sync.generic.loading') : partial ? ts('sync.books.partial') : ''}</p>
  {#if !offline && (partial || listLine)}
    <button type="button" class="quiet" data-testid="sync-books-retry" aria-disabled={listBusy} aria-busy={listBusy} onclick={() => void list()}>{t('clip.retry')}</button>
  {/if}
  <p class="note" role="status" data-testid="sync-books-line">{busyText || line}</p>
  <p class="note" role="status" data-testid="sync-question-line">{answerKey && askJobs.aside !== answerKey ? '' : askJobs.line}</p>
  {#if retryOpen}
    <button type="button" class="quiet" data-testid="sync-book-open-retry" aria-busy={busy} aria-disabled={busy} onclick={retryOpening}>{t('clip.retry')}</button>
  {/if}
</section>

{#if ask && canAsk && root}
  <JoinSheet title={ask.title} {busy} line={busyText || line}
    answer={answerJoin} returnFocus={restoreFocus} />
{:else if question && answerKey && canAsk && !bookJobs.busy && askJobs.aside !== answerKey}
  {#key answerKey}
    <AskSheet ask={question} busy={pending} line={askJobs.sheetLine}
      answer={(choice) => void askJobs.send(question!, choice)} dismiss={dismissQuestion} returnFocus={returnFromQuestion} />
  {/key}
{:else if wrong && answerKey && canAsk && askJobs.aside !== answerKey && root}
  {#key answerKey}
    <BookSheet testid="sync-wrong-book-sheet" title={ts(recovery ? 'sync.books.heading' : 'sync.wrong.title')}
      body={recovery ? '' : `${ts(wrong === 'off' ? 'sync.wrong.off' : 'sync.wrong.body')} ${ts('sync.wrong.joinBody')}`}
      action={retryRecovery ? t('clip.retry') : ts('sync.wrong.join')}
      {busy} line={busyText || line} dismissWhileBusy
      onconfirm={() => { if (retryRecovery) void retryOpening(); else if (root) void change(root, false, true); }}
      oncancel={dismissQuestion} returnFocus={returnFromQuestion} />
  {/key}
{:else if prompt}
  {#key prompt.kind}
    <BookSheet
      testid="sync-book-{prompt.kind}-sheet"
      title={prompt.kind === 'stop' ? ts('sync.books.stopTitle') :
        prompt.kind === 'switch' ? ts('sync.keys.otherAccount') :
        prompt.kind === 'root' ? ts('sync.books.rootTitle', { tool: prompt.tool }) : ts('sync.books.firstTitle')}
      body={prompt.kind === 'stop' ? ts(sameBookRoot(prompt.root, root) ? 'sync.books.stopBody' : 'sync.books.stopClosed') :
        prompt.kind === 'switch' ? ts('sync.books.switchBody') :
        prompt.kind === 'root' ? ts('sync.books.rootWarning') :
        ts(scenes === 0 ? 'sync.books.firstZero' : scenes === 1 ? 'sync.books.firstOne' : 'sync.books.firstMany', { n: scenes })}
      action={ts(prompt.kind === 'stop' ? 'sync.books.stop' : prompt.kind === 'switch' ? 'sync.books.switch' : prompt.kind === 'root' ? 'sync.books.rootAnyway' : 'sync.books.start')}
      {busy} onconfirm={confirmPrompt} oncancel={() => (prompt = null)} returnFocus={restoreFocus} />
  {/key}
{:else if deleteBook}
  <PasswordSheet testid="sync-book-delete-sheet" title={ts('sync.books.delete')}
    lines={[...(deleteConsequence ? [ts(deleteConsequence)] : []), ts('sync.books.deleteWhy')]}
    warnFirstLine={onlyCopyWarning}
    mode="single" fieldLabel={ts('sync.field.password')} action={ts('sync.books.delete')} tone="danger"
    {busy} busyText={busyText || line} line={deleteLine ? ts(deleteLine) : null}
    {opener} onclose={() => { deleteBook = null; void tick().then(restoreFocus); }}
    onsubmit={(passwords) => { if ('password' in passwords) remove(passwords.password); }} />
{/if}

<style>
  .group {
    border-top: 1px solid var(--line-soft);
    padding: 18px 0 6px;
  }
  h4 {
    margin: 0 0 12px;
    font-size: var(--ui-small);
    font-weight: 400;
    letter-spacing: 0.09em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  h4:focus, .row:focus {
    outline: none;
  }
  p {
    margin: 0 0 8px;
    font-size: 13px;
    line-height: 1.5;
    color: var(--ink-2);
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
    border-top: 1px solid var(--line-soft);
  }
  .row {
    padding: 9px 0 10px;
    border-bottom: 1px solid var(--line-soft);
  }
  ul > .row:last-child {
    border-bottom: 0;
  }
  .row + ul {
    border-top: 0;
  }
  .line {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
  }
  .name {
    margin: 0;
    font-size: 13px;
    color: var(--ink);
    overflow-wrap: anywhere;
  }
  .state {
    flex: none;
    margin: 0;
    font-size: 12px;
    color: var(--ink-3);
  }
  .note {
    font-size: 12px;
  }
  .note:empty {
    margin: 0;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 14px;
    margin-top: 6px;
  }
  .act {
    padding: 4px 12px;
    border: 1px solid color-mix(in oklch, var(--akari) 45%, transparent);
    border-radius: var(--radius-btn);
    font-size: 13px;
    color: var(--akari);
  }
  .act:hover:not([aria-disabled='true']) {
    background: var(--bg-raise);
  }
  .act[aria-disabled='true'] {
    color: var(--ink-3);
    border-color: var(--line);
    cursor: default;
  }
  .quiet {
    flex: none;
    margin: 4px 0 8px;
    padding: 3px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    font-size: 12px;
    color: var(--ink-2);
  }
  .link {
    padding: 3px 0;
    font-size: 13px;
    color: var(--ink-2);
    text-decoration: underline;
    text-decoration-color: var(--line);
    text-underline-offset: 4px;
  }
  .link:hover:not([aria-disabled='true']) {
    color: var(--ink);
    text-decoration-color: var(--ink-3);
  }
  .link.danger:hover:not([aria-disabled='true']) {
    color: var(--shu);
    text-decoration-color: color-mix(in oklch, var(--shu) 55%, transparent);
  }
  .quiet:hover:not([aria-disabled='true']) {
    color: var(--ink);
    border-color: var(--ink-3);
  }
  .link[aria-disabled='true'] {
    color: var(--ink-3);
    text-decoration-color: transparent;
    cursor: default;
  }
  .quiet[aria-disabled='true'] {
    opacity: 0.5;
    cursor: default;
  }
</style>
