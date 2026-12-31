<script lang="ts">
  import RowMenu from '../lib/components/binder/RowMenu.svelte';
  import CodexCard from '../lib/components/codex/CodexCard.svelte';
  import CodexCreate from '../lib/components/codex/CodexCreate.svelte';
  import CodexPortrait from '../lib/components/codex/CodexPortrait.svelte';
  import EntryFields from '../lib/components/codex/EntryFields.svelte';
  import FormatBubble from '../lib/components/format/FormatBubble.svelte';
  import LinkPopover from '../lib/components/format/LinkPopover.svelte';
  import SuggestionBar from '../lib/components/format/SuggestionBar.svelte';
  import EditorNotes from '../lib/components/notes/EditorNotes.svelte';
  import { openEditorMenu, openGrammarPopover, openLinkPopover, openThesaurusPopover } from '../lib/components/format/open';
  import { placeMenu, type MenuAnchor } from '../lib/components/format/place';
  import Colophon from '../lib/components/inspector/Colophon.svelte';
  import Inspector from '../lib/components/inspector/Inspector.svelte';
  import MarginNote from '../lib/components/margin/MarginNote.svelte';
  import MarginNotes from '../lib/components/margin/MarginNotes.svelte';
  import ContextStack from '../lib/components/plot/ContextStack.svelte';
  import MarginHeader from '../lib/components/revision/MarginHeader.svelte';
  import ComicMarginHost from '../lib/components/storyboard/ComicMarginHost.svelte';
  import StoryboardHost from '../lib/components/storyboard/StoryboardHost.svelte';
  import TargetMeter from '../lib/components/targets/TargetMeter.svelte';
  import Icon from '../lib/components/ui/Icon.svelte';
  import FocusExit from '../lib/components/write/FocusExit.svelte';
  import CuttingsHost from '../lib/components/write/CuttingsHost.svelte';
  import KeepBesideHost from '../lib/components/write/KeepBesideHost.svelte';
  import LensHost from '../lib/components/write/LensHost.svelte';
  import SceneFindHost from '../lib/components/write/SceneFindHost.svelte';
  import WriteHeader from '../lib/components/write/WriteHeader.svelte';
  import { onMount, tick, untrack, type Component } from 'svelte';
  import type { Transaction } from '@codemirror/state';
  import { trashCodexWithUndo } from '../lib/app/trashUndo';
  import { formatIsoDate } from '../lib/i18n/dates';
  import { codemirror, editorView } from '../lib/editor/codemirror';
  import { formatMenuItems } from '../lib/editor/formatItems';
  import { formatHooks } from '../lib/editor/formatKeys';
  import { onViewUpdate } from '../lib/editor/viewUpdates';
  import { noteEdit } from '../lib/editor/noteSession';
  import { isRecentProgrammaticEditorScroll } from '../lib/editor/extensions/typewriter';
  import { setSearchMarks } from '../lib/editor/extensions/searchMarks';
  import { setWritingTarget } from '../lib/editor/extensions/grammar';
  import { getLocale, t } from '../lib/i18n';
  import { binder } from '../lib/stores/binder.svelte';
  import { chapterFlow } from '../lib/stores/chapterFlow.svelte';
  import { codex } from '../lib/stores/codex.svelte';
  import { cuttings } from '../lib/stores/cuttings.svelte';
  import { drafting } from '../lib/stores/drafting.svelte';
  import { editorSession } from '../lib/stores/editorSession.svelte';
  import { fromDisk } from '../lib/stores/editorSessionHelpers';
  import { clampKeepBesideWidth, KEEP_BESIDE_HOST_MIN, keepBeside } from '../lib/stores/keepBeside.svelte';
  import { besideRoom, deskRoom, hasWideMargin, settingsSideWidth, TEXT_MIN } from '../lib/stores/media.svelte';
  import { hasAnyLiveDoc, isComicProject } from '../lib/stores/binderComic';
  import { project } from '../lib/stores/project.svelte';
  import { packs } from '../lib/stores/packs.svelte';
  import { readAloud } from '../lib/stores/readAloud.svelte';
  import { clip, research } from '../lib/stores/research.svelte';
  import { revision } from '../lib/stores/revision.svelte';
  import { sceneFind } from '../lib/stores/sceneFind.svelte';
  import { sceneOps } from '../lib/stores/sceneOps.svelte';
  import { search } from '../lib/stores/search.svelte';
  import { settings } from '../lib/stores/settings.svelte';
  import { mobile } from '../lib/mobile/hooks.svelte';
  import { findTag } from '../lib/stores/tags';
  import { ui } from '../lib/stores/ui.svelte';
  import { update } from '../lib/update/update.svelte';

  let { visible, onExitFocus }: { visible: boolean; onExitFocus?: () => void } = $props();

  const activeId = $derived(editorSession.activeId);
  const comicBook = $derived(isComicProject(project.info));
  const bookEmpty = $derived(
    binder.tree !== null && (comicBook ? !hasAnyLiveDoc(binder.tree.manuscript) : binder.tree.manuscript.children.length === 0),
  );
  let writing = $state(false);
  let ChapterFlowComp = $state<Component | null>(null);
  let ReadAloudComp = $state<Component<{ tight?: boolean }> | null>(null);
  let loadingFlow = false;
  let loadingAloud = false;

  $effect(() => {
    if (chapterFlow.open && !ChapterFlowComp && !loadingFlow) {
      loadingFlow = true;
      void import('../lib/components/write/ChapterFlowView.svelte')
        .then((m) => {
          ChapterFlowComp = m.default;
        })
        .catch(() => {})
        .finally(() => {
          loadingFlow = false;
        });
    }
  });

  $effect(() => {
    if (readAloud.visible && readAloud.availableOnPlatform && !ReadAloudComp && !loadingAloud) {
      loadingAloud = true;
      void import('../lib/components/write/ReadAloudBar.svelte')
        .then((m) => {
          ReadAloudComp = m.default;
        })
        .catch(() => {})
        .finally(() => {
          loadingAloud = false;
        });
    }
  });

  $effect(() => {
    readAloud.onActiveSceneChanged(activeId);
  });

  $effect(() => {
    void activeId;
    if (sceneFind.open) {
      if (!sceneFind.query || !sceneFind.matches.length) setSearchMarks(null);
      else setSearchMarks({ ranges: sceneFind.matches, activeRange: sceneFind.activeMatch });
      return;
    }
    const found = search.open && !search.error && activeId ? search.results?.docs.find((d) => d.id === activeId) : undefined;
    if (!found || !activeId) setSearchMarks(null);
    else if (!search.regex) setSearchMarks({ query: { text: search.text, regex: false, matchCase: search.matchCase, wholeWord: search.wholeWord } });
    else {
      const raw = untrack(() => editorSession.bodyOf(activeId)) ?? '';
      const pos = (o: number) => o - (raw.slice(0, o).match(/\r\n/g)?.length ?? 0);
      setSearchMarks({ ranges: found.hits.filter((h) => h.field === 'body').map((h) => ({ from: pos(h.start), to: pos(h.end) })) });
    }
  });
  $effect(() => () => setSearchMarks(null));

  async function openGuide() {
    if (await project.openGuide(getLocale())) void update.markNoteSeen();
  }

  async function writeFirst() {
    if (writing) return;
    writing = true;
    try {
      binder.selectedId = binder.tree?.manuscript.id ?? null;
      await binder.create('doc');
    } finally {
      writing = false;
    }
  }
  const at = $derived(activeId ? binder.find(activeId) : null);
  const folder = $derived(at?.parent && at.parent.id !== binder.tree?.manuscript.id ? at.parent : null);
  const status = $derived(findTag(project.info?.statuses ?? [], at?.node.status));
  const doc = $derived(at && at.node.kind === 'doc' && !at.inTrash ? at.node : null);
  const entry = $derived(activeId && !at ? codex.find(activeId) : null);
  const note = $derived(activeId && !at && !entry ? research.note(activeId) : null);
  const desk = $derived(entry ? 'entry' : note ? 'research' : 'scene');
  const comicPageTab = $derived(doc?.doc_type === 'comic' && ui.comicMarginTab === 'page');
  const fetched = $derived(note?.fetched ? (formatIsoDate(note.fetched.slice(0, 10)) ?? note.fetched) : null);

  $effect(() => {
    void binder.tree;
    void activeId;
    untrack(() => revision.sync());
  });

  $effect(() => {
    void activeId;
    void binder.tree;
    void codex.entries;
    void settings.grammarEnabled;
    void settings.grammarDialect;
    void settings.grammarPreset;
    untrack(() => packs.syncGrammar());
  });

  async function copySource() {
    if (!note?.source) return;
    try {
      await navigator.clipboard.writeText(note.source);
      ui.toast(t('research.copied'), 'info', { key: 'research-copy' });
    } catch (e) {
      ui.report(e);
    }
  }
  let titleEl = $state<HTMLElement>();
  let titleInputEl = $state<HTMLElement>();
  let headEl = $state<HTMLElement>();
  let inspector = $state<ReturnType<typeof Inspector>>();

  let editingTitle = $state(false);
  $effect(() => {
    void activeId;
    editingTitle = false;
  });

  $effect(() => {
    if (!ui.focus) return;
    untrack(() => {
      if (!editingTitle) return;
      if (titleInputEl instanceof HTMLTextAreaElement) commitTitle(titleInputEl.value);
      else editingTitle = false;
    });
  });

  let titleRange: [number, number] | null = null;

  function focusEnd(el: HTMLTextAreaElement): void {
    queueMicrotask(() => {
      el.focus();
      const [from, to] = titleRange ?? [el.value.length, el.value.length];
      titleRange = null;
      el.setSelectionRange(from, to);
    });
  }

  $effect(() => {
    const reveal = ui.fieldReveal;
    if (!reveal || reveal.id !== activeId) return;
    untrack(async () => {
      ui.fieldReveal = null;
      if (doc?.doc_type === 'comic') ui.revealComicScript(reveal.id, reveal.field === 'synopsis' ? 'notes' : undefined);
      await tick();
      if (reveal.field === 'title') {
        if (!doc && !note) return;
        titleRange = [reveal.start, reveal.end];
        editingTitle = true;
      } else {
        if (doc?.doc_type === 'comic') { ui.comicMarginTab = 'notes'; await tick(); }
        const el = document.querySelector<HTMLTextAreaElement>('[data-testid="inspector-synopsis"]');
        el?.focus();
        el?.setSelectionRange(reveal.start, reveal.end);
      }
    });
  });

  function commitTitle(value: string) {
    if (!editingTitle || (!doc && !entry && !note)) return;
    editingTitle = false;
    const title = value.replace(/\s*\n\s*/g, ' ');
    if (entry) void codex.rename(entry.id, title);
    else if (note?.id) void research.rename(note.id, title);
    else if (doc) void binder.rename(doc.id, title);
  }

  function oncontextmenu(e: MouseEvent) {
    const view = editorView();
    if (!view || !activeId) return;
    if ((e.target as Element | null)?.closest?.('.cm-image')) return;
    const sel = view.state.selection.main;
    const pos = view.posAtCoords({ x: e.clientX, y: e.clientY });
    if (sel.empty || pos === null || pos < sel.from || pos > sel.to) return;
    e.preventDefault();
    openEditorMenu(view, { x: e.clientX, y: e.clientY });
  }

  function onWindowContextmenu(e: MouseEvent) {
    if (ui.editorMenu && (e.target as Element | null)?.closest?.('[data-testid="editor-menu"], [data-testid="editor-host"]')) e.preventDefault();
  }

  function closeEditorMenu() {
    ui.editorMenu = null;
    editorView()?.focus();
  }

  function fitMenu(node: HTMLElement, at: MenuAnchor) {
    let anchor = at;
    const menu = node.firstElementChild as HTMLElement | null;
    const place = () => {
      if (!menu) return;
      const r = menu.getBoundingClientRect();
      const p = placeMenu(anchor, { width: r.width, height: r.height }, { width: window.innerWidth, height: window.innerHeight });
      node.style.left = `${p.left}px`;
      node.style.top = `${p.top}px`;
    };
    const ro = new ResizeObserver(place);
    if (menu) ro.observe(menu);
    window.addEventListener('resize', place);
    place();
    return {
      update(next: MenuAnchor) { anchor = next; place(); },
      destroy: () => { ro.disconnect(); window.removeEventListener('resize', place); },
    };
  }

  function onEditorClick(e: MouseEvent) {
    if (e.button !== 0 || e.metaKey || e.ctrlKey || e.altKey || e.shiftKey) return;
    if (!(e.target as Element | null)?.closest?.('.cm-grammar-mark')) return;
    const view = editorView();
    if (!view || !activeId || !view.state.selection.main.empty) return;
    const pos = view.posAtCoords({ x: e.clientX, y: e.clientY });
    if (pos !== null) openGrammarPopover(view, pos, false);
  }

  $effect(() => {
    const th = ui.thesaurusPopover;
    const gr = ui.grammarPopover;
    const target = th
      ? { from: th.from, to: th.to, kind: 'thesaurus' as const }
      : gr
        ? { from: gr.lint.from, to: gr.lint.to, kind: gr.lint.kind }
        : null;
    untrack(() => {
      const view = editorView();
      if (view) view.dispatch({ effects: setWritingTarget.of(target) });
    });
  });

  function onScrollerScroll() {
    if (isRecentProgrammaticEditorScroll()) return;
    if (mobile.active && performance.now() - mobile.imeScrollAt < 500) return;
    if (ui.thesaurusPopover) ui.thesaurusPopover = null;
    if (ui.grammarPopover) ui.grammarPopover = null;
  }

  $effect(() => {
    void ui.view;
    void activeId;
    untrack(() => {
      ui.editorMenu = null;
      ui.linkPopover = null;
      ui.thesaurusPopover = null;
      ui.grammarPopover = null;
    });
  });

  onMount(() =>
    onViewUpdate((u) => {
      if (u.docChanged && u.view === editorView()) {
        if (untrack(() => ui.grammarPopover)) ui.grammarPopover = null;
        if (untrack(() => ui.thesaurusPopover)) ui.thesaurusPopover = null;
        const curId = untrack(() => activeId);
        if (curId) {
          for (const tr of u.transactions) {
            if (tr.docChanged && !tr.annotation(fromDisk)) readAloud.onEditorDocChanged(curId, tr);
          }
        }
      }
      if (!u.docChanged || u.view !== editorView() || !(settings.detailsOpen || settings.contextOpen)) return;
      if (untrack(() => desk) !== 'scene') return;
      const typed = (tr: Transaction) =>
        !tr.annotation(noteEdit) && (tr.isUserEvent('input.type') || tr.isUserEvent('input.paste') || tr.isUserEvent('input.drop') || tr.isUserEvent('delete'));
      if (!u.transactions.some(typed)) return;
      if (settings.detailsOpen) settings.set('detailsOpen', false);
      if (settings.contextOpen) settings.set('contextOpen', false);
    }),
  );

  onMount(() => {
    formatHooks.link = openLinkPopover;
    formatHooks.menu = (view) => openEditorMenu(view);
    formatHooks.thesaurus = openThesaurusPopover;
    formatHooks.grammar = (view) => openGrammarPopover(view);
    formatHooks.isLiveProse = () => {
      const id = untrack(() => editorSession.activeId);
      const hit = id ? untrack(() => binder.find(id)) : null;
      return !!hit && !hit.inTrash && hit.node.kind === 'doc' && (!hit.node.doc_type || hit.node.doc_type === 'prose');
    };
    formatHooks.saveCutting = (mode) => {
      void cuttings.saveSelection(mode);
      return true;
    };
    formatHooks.splitScene = () => sceneOps.openSplitModal();
    formatHooks.readAloudFromHere = () => {
      void readAloud.startFromEditor(true);
      return true;
    };
    return () => {
      formatHooks.link = () => false;
      formatHooks.menu = () => false;
      formatHooks.thesaurus = () => false;
      formatHooks.grammar = () => false;
      formatHooks.isLiveProse = () => false;
      formatHooks.saveCutting = () => false;
      formatHooks.splitScene = () => false;
      formatHooks.readAloudFromHere = () => false;
    };
  });

  function onTitleKey(e: KeyboardEvent & { currentTarget: HTMLTextAreaElement }) {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Enter') {
      e.preventDefault();
      commitTitle(e.currentTarget.value);
      editorSession.focus();
    } else if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      editingTitle = false;
      editorSession.focus();
    }
  }

  function focusEditor(e: MouseEvent) {
    if (e.target === e.currentTarget) editorSession.focus();
  }

  let sectionEl = $state<HTMLElement>();
  let fullW = $state(0);
  let barW = $state(0);
  let asideW = $state(0);
  let winW = $state(0);
  $effect(() => {
    const el = sectionEl;
    const slot = el?.parentElement;
    if (!el || !slot) return;
    const scroller = el.querySelector<HTMLElement>('.scroller');
    const measure = () => {
      fullW = slot.clientWidth;
      barW = scroller ? scroller.offsetWidth - scroller.clientWidth : 0;
      asideW = parseFloat(getComputedStyle(el).getPropertyValue('--aside-w')) || 0;
      winW = window.innerWidth;
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(slot);
    if (scroller) ro.observe(scroller);
    return () => ro.disconnect();
  });
  const beside = $derived(visible && ui.settingsOpen && !mobile.isCompact);
  const sideW = $derived(beside && besideRoom.matches ? Math.max(0, Math.min(settingsSideWidth(winW), winW) - asideW) : 0);
  const makeRoom = $derived(sideW > 0 && fullW - sideW - 48 >= TEXT_MIN);
  const keepBesideShown = $derived(
    visible &&
      keepBeside.active &&
      !ui.focus &&
      !ui.comicFullMode &&
      !makeRoom &&
      !mobile.isCompact &&
      fullW >= KEEP_BESIDE_HOST_MIN,
  );
  const cuttingsDesktopShown = $derived(
    visible &&
      cuttings.active &&
      !keepBesideShown &&
      !ui.focus &&
      !ui.comicFullMode &&
      !makeRoom &&
      !mobile.isCompact &&
      fullW >= 808,
  );
  $effect.pre(() => {
    cuttings.desktopDocked = cuttingsDesktopShown;
    return () => {
      cuttings.desktopDocked = false;
    };
  });
  const keepBesideW = $derived(keepBesideShown ? clampKeepBesideWidth(settings.keepBesideWidth, fullW) : 0);
  const rightDockW = $derived(keepBesideShown ? keepBesideW : cuttingsDesktopShown ? 340 : 0);
  const deskW = $derived(rightDockW > 0 ? fullW - rightDockW : fullW);
  const tight = $derived(deskW > 0 && deskW - 48 - (48 + 236) < TEXT_MIN);
  $effect(() => {
    deskRoom.tight = tight;
  });
  $effect(() => {
    deskRoom.settingsDocked = makeRoom;
    return () => {
      deskRoom.settingsDocked = false;
    };
  });
  $effect(() => {
    deskRoom.column = deskW > 0 && !ui.focus ? Math.round((hasWideMargin() && !tight ? deskW - 48 - (48 + 236) : deskW - 48) - barW) : null;
  });
  const fieldsRoom = $derived(hasWideMargin() && !tight);
  let phoneDetailsEl = $state<HTMLDetailsElement | null>(null);

  function focusPhoneSummary(e: MouseEvent): void {
    e.stopPropagation();
    if (!phoneDetailsEl) return;
    phoneDetailsEl.open = true;
    void tick().then(() => {
      const input = phoneDetailsEl?.querySelector<HTMLTextAreaElement>('[data-testid="entry-summary"]');
      input?.scrollIntoView({ block: 'center', behavior: 'instant' });
      input?.focus();
    });
  }

  async function trashPhoneEntry(id: string): Promise<void> {
    const ok = await trashCodexWithUndo(id);
    if (ok && ui.codexReturn) {
      ui.codexReturn = false;
      ui.view = 'codex';
    }
  }

  function canRenameWithF2(target: EventTarget | null): boolean {
    if (!visible || ui.focus || chapterFlow.open || !activeId || editingTitle || ui.modalOpen()) return false;
    if ((!doc && !entry && !note) || !titleEl || titleEl.offsetParent === null) return false;
    if (!(target instanceof Element) || !target.closest('.textcol')) return false;
    if (target.closest('.margin, .inspector, [role="menu"], [role="dialog"], input, textarea, select')) return false;
    const btn = target.closest('button');
    return !btn || titleEl.contains(btn);
  }

  function onDeskKeydown(e: KeyboardEvent): void {
    if (e.defaultPrevented || e.isComposing || e.keyCode === 229 || e.key !== 'F2') return;
    if (e.ctrlKey || e.metaKey || e.altKey || e.shiftKey) return;
    if (!canRenameWithF2(e.target)) return;
    e.preventDefault();
    editingTitle = true;
  }
</script>

<svelte:window oncontextmenu={onWindowContextmenu} />

<!-- svelte-ignore a11y_no_noninteractive_element_interactions (desk-scoped F2 rename shortcut) -->
<section
  class="write desk glow"
  class:hidden={!visible}
  class:tight={tight || makeRoom}
  class:beside={makeRoom}
  class:keep-beside={rightDockW > 0}
  style:--side-w={makeRoom ? `${sideW}px` : null}
  style:--keep-beside-w={rightDockW > 0 ? `${rightDockW}px` : null}
  aria-hidden={!visible}
  data-testid="write-view"
  data-desk={desk}
  data-veil={drafting.effectiveVeil ?? undefined}
  data-typewriter={settings.typewriterScroll ? 'true' : undefined}
  bind:this={sectionEl}
  onkeydown={onDeskKeydown}
>
  <StoryboardHost {doc} />
  {#if chapterFlow.open && ChapterFlowComp}
    <ChapterFlowComp />
  {/if}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions (mouse convenience only) -->
  <div
    class="scroller"
    hidden={chapterFlow.open}
    inert={chapterFlow.open}
    onclick={focusEditor}
    onscroll={onScrollerScroll}
    onwheel={() => readAloud.markUserScrolled()}
    ontouchmove={() => readAloud.markUserScrolled()}
    onpointerdown={() => readAloud.markUserScrolled()}
  >
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div class="sheet" onclick={focusEditor}>
      <div class="textcol">
        <div class="head" bind:this={headEl}>
          <WriteHeader
            {activeId}
            {at}
            {folder}
            {status}
            {doc}
            {entry}
            {note}
            bind:editingTitle
            bind:titleEl
            bind:titleInputEl
            {focusEnd}
            {onTitleKey}
            onCommitTitle={commitTitle}
          />
          {#if activeId}
            {#if doc}
              <Colophon node={doc} onedit={(key) => { ui.comicMarginTab = 'notes'; void tick().then(() => inspector?.focusField(key)); }} />
            {:else if entry && !fieldsRoom && mobile.active}
              <div class="phone-folio-lead" data-testid="phone-folio-lead">
                <div class="phone-folio-plate">
                  <CodexPortrait {entry} size="folio" decorative />
                </div>
                <button
                  type="button"
                  class="phone-folio-sum"
                  class:is-empty={!entry.summary}
                  data-testid="phone-folio-summary"
                  aria-label={t('codex.summary')}
                  onclick={focusPhoneSummary}
                >
                  {entry.summary ?? t('codex.summaryPlaceholder')}
                </button>
              </div>
            {:else if entry && !fieldsRoom}
              {#key entry.id}
                <div class="entry-narrow">
                  <EntryFields {entry} />
                </div>
              {/key}
            {:else if note?.source && !fieldsRoom}
              <div class="source-narrow" data-testid="research-source">
                <div class="src-head">{t('research.source')}</div>
                <div class="src-row">
                  <div class="src-info">
                    <p class="src-url" data-testid="research-source-url">{note.source}</p>
                    {#if fetched}<p class="src-date" data-testid="research-source-date">{t('research.fetched', { date: fetched })}</p>{/if}
                  </div>
                  <button class="src-copy" data-testid="research-source-copy" onclick={() => void copySource()}>
                    <Icon name="copy" size={13} />{t('research.copySource')}
                  </button>
                </div>
              </div>
            {/if}
          {/if}
        </div>
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions (a pointer convenience; Ctrl+Shift+E is the key) -->
        <div class="host" hidden={!activeId} aria-label={t('editor.label')} data-testid="editor-host" use:codemirror {oncontextmenu} onclick={onEditorClick}></div>
        {#if entry && !fieldsRoom && mobile.active}
          {#key entry.id}
            <details class="phone-entry-details" data-testid="phone-entry-details" bind:this={phoneDetailsEl}>
              <summary>{t('codex.details')}</summary>
              <div class="phone-entry-fields">
                <EntryFields {entry} />
                <div class="phone-entry-danger">
                  <button
                    type="button"
                    class="phone-entry-trash"
                    data-testid="entry-trash"
                    onclick={() => void trashPhoneEntry(entry.id)}
                  >
                    <Icon name="trash" size={14} />{t('codex.trash')}
                  </button>
                </div>
              </div>
            </details>
          {/key}
        {/if}
      </div>
      <aside class="margin" aria-label={t('editor.margin')} data-testid="margin" data-comic-page={comicPageTab ? '1' : undefined}>
        {#if activeId && desk === 'scene'}<MarginHeader scene={!!doc} comic={doc?.doc_type === 'comic'} />{/if}
        {#if doc}
          <ComicMarginHost {doc} />
          <MarginNotes active={visible && !ui.focus && !comicPageTab && !chapterFlow.open} above={() => headEl ?? null}>
            {#key doc.id}
              <MarginNote
                id="synopsis"
                kind="synopsis"
                ink="ink-3"
                pinned
                order={-1}
                anchor={{ type: 'el', el: () => titleInputEl ?? titleEl ?? null, align: 'title' }}
                anchorEls={() => (titleEl ? [titleEl] : [])}
                testid="synopsis-note"
              >
                <ContextStack id={doc.id} />
                <Inspector node={doc} bind:this={inspector} />
              </MarginNote>
            {/key}
            <CodexCard />
            <EditorNotes />
          </MarginNotes>
        {:else if entry && fieldsRoom}
          {#key entry.id}
            <div class="margin-in">
              <EntryFields {entry} />
            </div>
          {/key}
        {:else if note?.source && fieldsRoom}
          <div class="margin-in source" data-testid="research-source">
            <div class="src-head">{t('research.source')}</div>
            <p class="src-url" data-testid="research-source-url">{note.source}</p>
            {#if fetched}<p class="src-date" data-testid="research-source-date">{t('research.fetched', { date: fetched })}</p>{/if}
            <button class="src-copy" data-testid="research-source-copy" onclick={() => void copySource()}>
              <Icon name="copy" size={13} />{t('research.copySource')}
            </button>
          </div>
        {/if}
      </aside>
    </div>
  </div>
  {#if !activeId && !chapterFlow.open && !ui.templatePicker && !ui.compileOpen && !clip.open && !ui.importOpen && visible}
    {#if bookEmpty || writing}
      <div class="empty book" data-testid="editor-empty-book">
        <h1 class="empty-h">{comicBook ? t('editor.emptyBookComic') : t('editor.emptyBook')}</h1>
        <div class="starts">
          <button class="start first" data-testid="empty-write-first" disabled={writing} onclick={writeFirst}>{comicBook ? t('editor.writeFirstComic') : t('editor.writeFirst')}</button>
          <button class="start" data-testid="empty-plan-first" onclick={() => (ui.view = 'plan')}>{t('editor.planFirst')}</button>
        </div>
        <button class="guide" data-testid="empty-guide" onclick={openGuide} disabled={project.busy}>{t('welcome.guide')}</button>
      </div>
    {:else}
      {@const emptyText = comicBook ? t('editor.emptyComic') : t('editor.empty')}
      {@const createText = comicBook ? t('editor.emptyCreateComic') : t('editor.emptyCreate')}
      {@const createAt = emptyText.indexOf(createText)}
      <h1 class="empty" data-testid="editor-empty">
        {#if createAt >= 0}
          {emptyText.slice(0, createAt)}<button type="button" class="empty-act" data-testid="empty-create-scene" onclick={() => void binder.create('doc')}>{createText}</button>{emptyText.slice(createAt + createText.length)}
        {:else}
          {emptyText}
        {/if}
      </h1>
    {/if}
  {/if}
  {#if activeId && !chapterFlow.open && desk === 'scene' && !(comicPageTab && hasWideMargin() && !tight && !makeRoom && !mobile.isCompact)}<div class="meter-slot"><TargetMeter /></div>{/if}
  <CodexCreate />
  {#if !chapterFlow.open}
    <SceneFindHost />
    <LensHost />
    {#if !mobile.isCompact}
      <FormatBubble />
    {/if}
    <SuggestionBar />
    <LinkPopover />
  {/if}
  {#if readAloud.visible && readAloud.availableOnPlatform && ReadAloudComp}
    <ReadAloudComp tight={tight || makeRoom} />
  {/if}
  {#if ui.editorMenu}
    <div class="ctx" use:fitMenu={ui.editorMenu}>
      <RowMenu label={t('codex.editorMenu')} testid="editor-menu" align="left" items={formatMenuItems(editorView)} onclose={closeEditorMenu} />
    </div>
  {/if}
  {#if ui.focus}
    {#if mobile.FocusBar}
      {@const MobileFocusBar = mobile.FocusBar}
      <MobileFocusBar onexit={() => (onExitFocus ? onExitFocus() : ui.setFocus(false))} />
    {:else}
      <FocusExit onexit={() => (onExitFocus ? onExitFocus() : ui.setFocus(false))} />
    {/if}
  {/if}
</section>
<KeepBesideHost shown={keepBesideShown} width={keepBesideW} {fullW} />
<CuttingsHost shown={cuttingsDesktopShown} deskWidth={fullW} />

<style>
  .write {
    position: absolute;
    inset: 0;
    overflow: hidden;
    --glow-at: ellipse 620px 760px at calc(50% - 140px) 44%;
    --glow-tint: var(--glow);
  }
  .write {
    --sheet-span: calc(var(--text-w) + var(--margin-gap) + var(--margin-w));
    transition:
      --sheet-span 0.45s var(--ease),
      opacity 0.35s var(--ease);
  }
  .write.hidden {
    opacity: 0;
    visibility: hidden;
    transition:
      --sheet-span 0.45s var(--ease),
      opacity 0.35s var(--ease),
      visibility 0s 0.35s;
  }
  @media (prefers-reduced-motion: reduce) {
    .write,
    .write.hidden {
      transition: none;
    }
  }
  .scroller {
    position: absolute;
    inset: 0;
    overflow-y: auto;
    overflow-x: hidden;
    scrollbar-width: thin;
    scrollbar-color: var(--line) transparent;
    cursor: text;
    overflow-anchor: none;
  }
  .sheet {
    position: relative;
    width: min(100% - 48px, var(--sheet-span));
    margin: 0 auto;
    display: grid;
    grid-template-columns: minmax(0, var(--text-w)) var(--margin-gap) var(--margin-w);
    padding: var(--room-top) 0 0;
    min-height: 100%;
  }
  .textcol {
    grid-column: 1;
    min-width: 0;
    cursor: auto;
  }
  .margin {
    grid-column: 3;
    min-width: 0;
    cursor: auto;
    position: relative;
  }
  .ctx {
    position: fixed;
    z-index: 45;
    height: 0;
  }
  .ctx :global(.menu) {
    top: 0;
  }
  .source {
    font-size: 13px;
    line-height: 1.45;
    color: var(--ink-2);
    border-top: 1px solid var(--line-soft);
    padding-top: 12px;
  }
  .source-narrow {
    margin: -12px 0 24px;
    padding: 12px 0 14px;
    border-top: 1px solid var(--line-soft);
    border-bottom: 1px solid var(--line-soft);
    font-size: 13px;
    line-height: 1.45;
    color: var(--ink-2);
  }
  .src-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px 16px;
  }
  .src-info {
    min-width: 0;
    flex: 1 1 240px;
  }
  .src-head {
    font-size: 12px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--ai);
    margin-bottom: 4px;
  }
  .src-url {
    margin: 0;
    overflow-wrap: anywhere;
    color: var(--ink-2);
  }
  .src-date {
    margin: 4px 0 0;
    font-size: 12px;
    color: var(--ink-3);
  }
  .src-copy {
    margin-top: 10px;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 11px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    font-size: 12px;
    color: var(--ink-2);
    transition:
      color 0.15s,
      border-color 0.15s,
      background-color 0.15s;
  }
  .source-narrow .src-copy {
    margin-top: 0;
    flex: none;
  }
  .src-copy:hover {
    color: var(--ink);
    background: var(--bg-raise);
    border-color: var(--ink-3);
  }
  .src-copy:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  .phone-folio-lead {
    display: grid;
    grid-template-columns: 76px minmax(0, 1fr);
    gap: 14px;
    align-items: center;
    margin: 4px 0 20px;
    padding-bottom: 16px;
    border-bottom: 1px solid var(--line-soft);
  }
  .phone-folio-plate {
    width: 76px;
  }
  .phone-folio-plate :global(.plate.is-matted) {
    padding: 4px;
  }
  .phone-folio-sum {
    display: flex;
    align-items: center;
    min-width: 0;
    min-height: 44px;
    margin: 0;
    padding: 4px 0;
    text-align: left;
    font-family: var(--serif);
    font-style: italic;
    font-size: 15px;
    line-height: 1.5;
    color: var(--ink-2);
    background: none;
    border: 0;
    border-radius: var(--radius-sm);
    cursor: pointer;
  }
  .phone-folio-sum.is-empty {
    color: var(--ink-3);
  }
  .phone-entry-details {
    margin-top: 0;
    padding-top: 4px;
    border-top: 1px solid var(--line-soft);
  }
  .phone-entry-details > summary {
    display: flex;
    align-items: center;
    gap: 6px;
    list-style: none;
    font-size: 12px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--ink-2);
    cursor: pointer;
    min-height: 44px;
  }
  .phone-entry-details > summary::before {
    content: '›';
    display: inline-block;
    font-size: 14px;
    line-height: 1;
    transition: transform 0.15s;
  }
  .phone-entry-details[open] > summary::before {
    transform: rotate(90deg);
  }
  .phone-entry-fields {
    padding-top: 14px;
  }
  .phone-entry-danger {
    margin-top: 10px;
    padding-top: 10px;
    border-top: 1px solid var(--line-soft);
  }
  .phone-entry-trash {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 44px;
    padding: 0 8px;
    margin-left: -8px;
    border-radius: var(--radius-sm);
    font-size: 13.5px;
    color: var(--shu);
  }
  .entry-narrow {
    margin: 4px 0 24px;
    padding-bottom: 24px;
    border-bottom: 1px solid var(--line-soft);
  }
  .margin-in {
    position: sticky;
    top: 0;
    max-height: calc(100vh - var(--titlebar-h));
    overflow-y: auto;
    scrollbar-width: thin;
    scrollbar-color: var(--line-soft) transparent;
    padding-top: 6px;
    padding-bottom: 120px;
    padding-inline: 8px;
    margin-inline: -8px;
  }
  .meter-slot {
    position: absolute;
    bottom: 0;
    right: max(24px, (100% - (var(--text-w) + var(--margin-gap) + var(--margin-w))) / 2);
    width: var(--margin-w);
    max-width: calc(100% - 48px);
    padding: 24px 0 16px;
    background: linear-gradient(to top, var(--bg) 70%, transparent);
    pointer-events: none;
  }
  .meter-slot > :global(.meter) {
    pointer-events: auto;
  }
  .write.beside {
    right: var(--side-w);
  }
  .write.keep-beside {
    right: var(--keep-beside-w);
  }
  .write.tight {
    --sheet-span: var(--text-w);
  }
  .write.tight .sheet {
    width: min(100% - 48px, var(--text-w));
    grid-template-columns: minmax(0, 1fr);
  }
  .write.tight .margin {
    display: none;
  }
  .write.tight .meter-slot {
    left: 0;
    right: 0;
    bottom: 0;
    width: auto;
    max-width: none;
    padding: 26px 24px 14px;
    background: linear-gradient(to top, var(--bg) 68%, transparent);
    pointer-events: none;
    display: flex;
    justify-content: flex-end;
  }
  .write.tight .meter-slot > :global(.meter) {
    width: min(var(--margin-w), 100%);
    pointer-events: auto;
  }
  @media (max-width: 1180px) {
    .write {
      --sheet-span: var(--text-w);
    }
    .sheet {
      width: min(100% - 48px, var(--text-w));
      grid-template-columns: minmax(0, 1fr);
    }
    .margin {
      display: none;
    }
    .meter-slot {
      left: 0;
      right: 0;
      bottom: 0;
      width: auto;
      max-width: none;
      padding: 26px 24px 14px;
      background: linear-gradient(to top, var(--bg) 68%, transparent);
      pointer-events: none;
      display: flex;
      justify-content: flex-end;
    }
    .meter-slot > :global(.meter) {
      width: min(var(--margin-w), 100%);
      pointer-events: auto;
    }
    :global(:where(html[data-mobile-form='tablet-land'])) .write:not(.tight) {
      --sheet-span: calc(var(--text-w) + var(--margin-gap) + var(--margin-w));
    }
    :global(:where(html[data-mobile-form='tablet-land'])) .write:not(.tight) .sheet {
      width: min(100% - 48px, var(--sheet-span));
      grid-template-columns: minmax(0, var(--text-w)) minmax(18px, var(--margin-gap)) minmax(180px, var(--margin-w));
    }
    :global(:where(html[data-mobile-form='tablet-land'])) .write:not(.tight) .margin {
      display: block;
    }
    :global(:where(html[data-mobile-form='tablet-land'])) .write:not(.tight) .meter-slot {
      left: auto;
      right: 24px;
      bottom: 0;
      width: var(--margin-w);
      max-width: calc(100% - 48px);
      padding: 20px 0 14px;
      background: linear-gradient(to top, var(--bg) 68%, transparent);
      display: block;
    }
    :global(:where(html[data-mobile-form='tablet-land'])) .write:not(.tight) .meter-slot > :global(.meter) {
      width: 100%;
    }
  }
  .empty {
    position: absolute;
    left: 50%;
    top: 46%;
    transform: translate(-50%, -50%);
    width: min(100% - 48px, 420px);
    margin: 0;
    text-align: center;
    text-wrap: balance;
    pointer-events: none;
    font-family: var(--serif);
    font-style: italic;
    font-weight: 400;
    font-size: 17px;
    color: var(--ink-3);
  }
  .empty.book {
    pointer-events: auto;
  }
  .empty-h {
    margin: 0;
    font: inherit;
  }
  .empty-act {
    pointer-events: auto;
    font: inherit;
    color: inherit;
    text-decoration: underline;
    text-decoration-color: var(--line);
    text-underline-offset: 4px;
    cursor: pointer;
    padding: 0;
    border-radius: var(--radius-sm);
  }
  .empty-act:hover {
    color: var(--ink);
    text-decoration-color: currentColor;
  }
  .empty-act:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 3px;
  }
  .starts {
    display: flex;
    justify-content: center;
    gap: 8px;
    margin-top: 16px;
    font-family: var(--sans);
    font-style: normal;
  }
  .start {
    height: 32px;
    padding: 0 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: transparent;
    color: var(--ink-2);
    font: inherit;
    font-size: 13px;
    cursor: pointer;
  }
  .start:hover:not(:disabled) {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .start.first {
    background: color-mix(in oklch, var(--akari) 10%, transparent);
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
    color: var(--ink);
  }
  .start.first:hover:not(:disabled) {
    background: color-mix(in oklch, var(--akari) 18%, transparent);
  }
  .start:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .book .guide {
    margin-top: 18px;
    font-size: 13px;
    color: var(--ink-3);
    text-decoration: underline;
    text-decoration-color: var(--line);
    text-underline-offset: 4px;
  }
  .book .guide:hover:not(:disabled) {
    color: var(--ink);
    text-decoration-color: currentColor;
  }
  .host[hidden] {
    display: none;
  }
  :global([data-focus='true']) .write {
    --text-w: var(--focus-w);
    --sheet-span: var(--focus-w);
    --prose-size: var(--focus-prose-size, 20px);
    --prose-leading: var(--focus-prose-leading, 1.72);
    --prose-opsz: var(--focus-prose-opsz, 'opsz' 20);
    background: var(--bg);
  }
  :global([data-focus='true']) .write {
    --glow-at: ellipse closest-side;
    --glow-tint: var(--glow-focus);
    --glow-stop: 100%;
  }
  :global([data-focus='true']) .write::before {
    inset: auto;
    left: 50%;
    top: 50%;
    width: min(1000px, 100%);
    height: 520px;
    transform: translate(-50%, -50%);
  }
  :global([data-focus='true']) .scroller {
    top: 52px;
    bottom: 64px;
    mask-image: linear-gradient(to bottom, transparent 0, #000 12px, #000 calc(100% - 14px), transparent 100%);
    -webkit-mask-image: linear-gradient(to bottom, transparent 0, #000 12px, #000 calc(100% - 14px), transparent 100%);
  }
  :global([data-focus='true']) .sheet {
    padding-top: max(24px, calc(30vh - 52px));
  }
  :global([data-focus='true']) .sheet,
  :global([data-focus='true']) .write:not(.tight) .sheet {
    grid-template-columns: minmax(0, 1fr);
  }
  @media (max-height: 860px) {
    :global([data-focus='true']) .sheet {
      padding-top: max(24px, calc(16vh - 46px));
    }
  }
  :global([data-focus='true']) .textcol :global(.colophon),
  :global([data-focus='true']) .textcol :global(.colophon-edit),
  :global([data-focus='true']) .entry-narrow,
  :global([data-focus='true']) .source-narrow,
  :global([data-focus='true']) .phone-folio-lead,
  :global([data-focus='true']) .phone-entry-details,
  :global([data-focus='true']) .margin,
  :global([data-focus='true']) .meter-slot,
  :global([data-focus='true']) .write:not(.tight) .margin,
  :global([data-focus='true']) .write:not(.tight) .meter-slot {
    display: none;
  }
  @media (min-width: 1181px) {
    :global(.settling) .sheet {
      grid-template-columns: var(--text-w) minmax(0, var(--margin-gap)) minmax(0, var(--margin-w));
    }
    :global(.settling[data-focus='true']) .sheet {
      grid-template-columns: var(--text-w);
    }
  }
  :global(:where(html[data-mobile-form='tablet-land']) .settling) .write:not(.tight) .sheet {
    grid-template-columns: var(--text-w) minmax(0, var(--margin-gap)) minmax(0, var(--margin-w));
  }
  :global(:where(html[data-mobile-form='tablet-land']) .settling[data-focus='true']) .write:not(.tight) .sheet {
    grid-template-columns: var(--text-w);
  }
  :global(.settling) .textcol {
    animation: settle 0.45s var(--ease);
  }
  @keyframes settle {
    from {
      opacity: 0.85;
      transform: translateY(4px);
    }
  }
  .write[data-veil='paragraph'] :global(.cm-line.cm-focus-dim),
  .write[data-veil='line'] :global(.cm-veil-blur) {
    filter: blur(4.8px);
    transition: filter 0.14s var(--ease);
  }
  .write[data-veil='full'] :global(.cm-line) {
    filter: blur(6.2px);
    transition: filter 0.14s var(--ease);
  }
  .write[data-typewriter='true'] :global(.cm-content) {
    padding-top: 28vh;
    padding-bottom: 50vh;
  }
  @media (prefers-reduced-motion: reduce) {
    :global(.settling) .textcol,
    .write[data-veil='paragraph'] :global(.cm-line.cm-focus-dim),
    .write[data-veil='line'] :global(.cm-veil-blur),
    .write[data-veil='full'] :global(.cm-line) {
      animation: none;
      transition: none;
    }
  }
</style>
