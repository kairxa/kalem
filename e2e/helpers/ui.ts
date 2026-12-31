import { expect, type Locator, type Page } from '@playwright/test';

import { SAMPLE_TITLE } from '../../src/dev/mock-backend';
import type { BinderNode, BinderTree } from '../../src/lib/ipc/index';
import type { CodexKind } from '../../src/lib/ipc/types/CodexKind';
import { ipcMark, waitForIpc } from './ipc';

export const ui = (page: Page) => {
  const tid = (id: string) => page.getByTestId(id);
  return {
    welcome: tid('welcome'),
    welcomeTitle: tid('welcome-title'),
    welcomeCreate: tid('welcome-create'),
    welcomeOpen: tid('welcome-open'),
    recentItems: tid('recent-item'),
    recent: (title: string) => tid('recent-item').filter({ hasText: title }),

    contents: tid('contents'),
    contentsToggle: tid('contents-toggle'),
    newScene: tid('new-scene'),
    newFolder: tid('new-folder'),
    tree: page.getByTestId('binder-tree'),
    node: (title: string) => page.getByRole('treeitem').filter({ has: page.getByTestId('binder-node-title').getByText(title, { exact: true }) }),
    nodeTitles: tid('binder-node-title'),
    renameInput: tid('binder-rename-input'),
    nodeMenu: (title: string) => tid('binder-tree').getByRole('button', { name: `Actions for ${title}` }),
    menuItem: (name: string) => page.getByRole('menuitem', { name }),
    trashList: tid('binder-trash'),
    trashNode: (title: string) => tid('binder-trash-node').filter({ hasText: title }),
    restore: (title: string) => page.getByRole('button', { name: `Restore: ${title}` }),

    write: tid('write-view'),
    sceneTitle: tid('scene-title'),
    editorEmpty: tid('editor-empty'),
    editor: page.locator('[data-testid="editor-host"] .cm-content'),
    saveState: tid('save-state'),
    toasts: tid('toast'),
    projectMenuOpen: tid('project-menu-open'),
    projectMenu: tid('project-menu'),
    projectClose: tid('project-close'),
    helpOpen: tid('help-open'),

    app: tid('app'),
    lines: page.locator('[data-testid="editor-host"] .cm-line'),
    line: (text: string | RegExp) => page.locator('[data-testid="editor-host"] .cm-line').filter({ hasText: text }),
    settingsOpen: tid('settings-open'),
    focusToggle: tid('focus-toggle'),
    windowMin: tid('window-min'),
    windowMax: tid('window-max'),
    windowClose: tid('window-close'),
    settingsSheet: tid('settings-sheet'),
    choice: (group: 'theme' | 'language' | 'unit' | 'session', value: string) =>
      tid(`settings-${group}`).locator(`input[type="radio"][value="${value}"]`),
    showTargets: tid('settings-show-targets'),
    projectTarget: tid('settings-project-target'),
    sessionTarget: tid('settings-session-target'),
    statusChip: tid('status-chip'),
    count: (title: string) =>
      page.getByRole('treeitem').filter({ has: page.getByTestId('binder-node-title').getByText(title, { exact: true }) }).getByTestId('binder-count'),
    labelMark: (title: string) =>
      page.getByRole('treeitem').filter({ has: page.getByTestId('binder-node-title').getByText(title, { exact: true }) }).getByTestId('binder-label-mark'),
    targetMeter: tid('target-meter'),
    meterSceneCount: tid('meter-scene-count'),
    meterSession: tid('meter-session'),
    spineProgress: tid('spine-progress'),
    focusProgress: tid('focus-progress'),

    viewTab: (view: View) => tid(`view-tab-${view}`),
    boardSwitch: (view: 'corkboard' | 'outliner') => tid(`board-switch-${view}`),
    plotTimeline: tid('plot-timeline'),
    spineRoom: (room: SpineRoom) => tid(`spine-${room}`),
    spineRooms: page.locator(SPINE_ROOMS.map((r) => `[data-testid="spine-${r}"]`).join(', ')),
    spineCurrentRoom: page.locator(SPINE_ROOMS.map((r) => `[data-testid="spine-${r}"][aria-current="page"]`).join(', ')),
    corkboard: tid('corkboard'),
    outliner: tid('outliner'),
    boardKicker: tid('board-kicker'),
    boardUp: tid('board-up'),
    boardTitle: tid('board-title'),
    boardTotal: tid('board-total'),
    boardEditSearch: tid('board-edit-search'),
    bands: tid('board-band'),
    band: (title: string) => tid('board-band').filter({ has: tid('board-band-title').getByText(title, { exact: true }) }),
    cards: tid('card'),
    card: (title: string) => tid('card').filter({ has: tid('card-title').getByText(title, { exact: true }) }),
    cardMenu: (title: string) =>
      tid('card').filter({ has: tid('card-title').getByText(title, { exact: true }) }).getByTestId('card-menu'),
    cardMenuList: tid('card-menu-list'),
    cardSynopsisInput: tid('card-synopsis-input'),
    folderCards: tid('folder-card'),
    folderCard: (title: string) => tid('folder-card').filter({ hasText: title }),
    cardNew: tid('card-new'),
    dropIndicator: tid('drop-indicator'),

    outlinerGrid: tid('outliner-grid'),
    heads: tid('outliner-head'),
    head: (col: string) => page.locator(`[data-testid="outliner-head"][data-col="${col}"]`),
    groups: tid('outliner-group'),
    rows: tid('outliner-row'),
    row: (id: string) => page.locator(`[data-testid="outliner-row"][data-node-id="${id}"]`),
    cell: (id: string, col: string) =>
      page.locator(`[data-testid="outliner-row"][data-node-id="${id}"] [data-testid="outliner-cell"][data-col="${col}"]`),
    activeCell: page.locator('[data-testid="outliner-cell"][data-active="true"]'),
    outlinerEditor: tid('outliner-editor'),
    columnsButton: tid('outliner-columns'),
    columnsMenu: tid('outliner-columns-menu'),
    columnItem: (col: string) => tid('outliner-columns-menu').locator(`[role="menuitemcheckbox"][data-col="${col}"]`),
    fieldNew: tid('field-new'),
    fieldForm: tid('field-form'),
    fieldFormName: tid('field-form-name'),
    fieldFormType: tid('field-form-type'),
    fieldFormOptions: tid('field-form-options'),
    fieldFormSave: tid('field-form-save'),
    fieldFormCancel: tid('field-form-cancel'),
    fieldFormError: tid('field-form-error'),

    inspector: tid('inspector'),
    inspectorSynopsis: tid('inspector-synopsis'),
    inspectorKeywords: tid('inspector-keywords'),
    keywordChips: tid('inspector-keyword'),
    keywordInput: tid('inspector-keyword-input'),
    field: (key: string) => page.locator(`[data-testid="inspector-field"][data-key="${key}"]`),
    fieldInput: (key: string) => page.locator(`[data-testid="inspector-field"][data-key="${key}"] [data-testid="inspector-input"]`),
    plotline: (id: string) => page.locator(`[data-testid="inspector-plotline"][data-id="${id}"]`),
    inspectorExtra: tid('inspector-extra'),
    colophon: tid('colophon'),
    colophonItem: (key: string) => page.locator(`[data-testid="colophon-item"][data-key="${key}"]`),

    spineCollections: tid('contents-jump-collections'),
    collections: tid('binder-collections'),
    collectionRows: tid('collection-row'),
    collectionRow: (name: string) => tid('collection-row').filter({ hasText: name }),
    collectionMenu: (name: string) => tid('collection-menu').and(page.getByRole('button', { name: `Actions for ${name}`, exact: true })),
    collectionNew: tid('collection-new'),
    collectionNewSmart: tid('collection-new-smart'),
    collectionRename: tid('collection-rename-input'),
    collectionEditor: tid('collection-editor'),
    ce: {
      name: tid('collection-editor-name'),
      text: tid('collection-editor-text'),
      regex: tid('collection-editor-regex'),
      case: tid('collection-editor-case'),
      scope: (v: string) => tid('collection-editor-scope').locator(`input[value="${v}"]`),
      status: (v: string) => tid('collection-editor-status').locator(`input[value="${v}"]`),
      label: (v: string) => tid('collection-editor-label').locator(`input[value="${v}"]`),
      keywords: tid('collection-editor-keywords'),
      fieldRows: tid('collection-editor-field-row'),
      fieldKey: (i: number) => tid('collection-editor-field-row').nth(i).getByTestId('collection-editor-field-key'),
      fieldValue: (i: number) => tid('collection-editor-field-row').nth(i).getByTestId('collection-editor-field-value'),
      fieldAdd: tid('collection-editor-field-add'),
      count: tid('collection-editor-count'),
      error: tid('collection-editor-error'),
      save: tid('collection-editor-save'),
      cancel: tid('collection-editor-cancel'),
    },

    historyView: tid('history-view'),
    historyScope: (v: 'scene' | 'project') => tid('history-scope').locator(`input[type="radio"][value="${v}"]`),
    historyTab: (t: 'versions' | 'writing' | 'conflicts') => tid(`history-tab-${t}`),
    historyList: tid('history-list'),
    versionRows: tid('version-row'),
    versionsOf: (kind: string) => page.locator(`[data-testid="version-row"][data-kind="${kind}"]`),
    version: (text: string | RegExp) => tid('version-row').filter({ hasText: text }),
    versionDays: tid('version-day'),
    versionDayToggle: tid('version-day-toggle'),
    snapshotTake: tid('snapshot-take'),
    snapshotSheet: tid('snapshot-sheet'),
    snapshotTitle: tid('snapshot-title'),
    snapshotSave: tid('snapshot-save'),
    compareView: tid('compare-view'),
    compareLayout: tid('compare-layout'),
    compareGranularity: tid('compare-granularity'),
    compareGranularityOpt: (g: 'word' | 'char') => tid(`compare-granularity-${g}`),
    compareIns: page.locator('[data-testid="compare-view"] ins'),
    compareDel: page.locator('[data-testid="compare-view"] del'),
    versionChanges: tid('version-changes'),
    restoreVersion: tid('restore-version'),
    restoreConfirm: tid('restore-confirm'),
    statsChart: tid('stats-chart'),
    statsBars: tid('stats-bar'),
    statsBar: (date: string) => page.locator(`[data-testid="stats-bar"][data-date="${date}"]`),
    statsRange: (days: 30 | 90 | 365) => tid('stats-range').locator(`input[type="radio"][value="${days}"]`),
    streakCurrent: tid('stats-streak-current'),
    streakLongest: tid('stats-streak-longest'),
    statsProgress: tid('stats-progress'),
    statsTable: tid('stats-table'),
    spineSearch: tid('spine-search'),
    spineHistory: tid('spine-history'),
    conflictsBadge: tid('spine-conflicts-badge'),
    search: {
      panel: tid('search-panel'),
      input: tid('search-input'),
      replace: tid('search-replace'),
      regex: tid('search-regex'),
      case: tid('search-case'),
      word: tid('search-word'),
      scope: tid('search-scope'),
      title: tid('search-field-title'),
      synopsis: tid('search-field-synopsis'),
      error: tid('search-error'),
      summary: tid('search-summary'),
      docs: tid('search-doc'),
      doc: (id: string) => page.locator(`[data-testid="search-doc"][data-doc-id="${id}"]`),
      hits: tid('search-hit'),
      replaceOne: tid('search-replace-one'),
      replaceAll: tid('search-replace-all'),
      confirm: tid('search-replace-confirm'),
      undo: tid('search-undo'),
    },
    conflictList: tid('conflict-list'),
    conflictRows: tid('conflict-row'),
    conflictRow: (source: string) => page.locator(`[data-testid="conflict-row"][data-source="${source}"]`),
    conflictView: tid('conflict-view'),
    conflictKeepMine: tid('conflict-keep-mine'),
    conflictTakeTheirs: tid('conflict-take-theirs'),
    conflictMerge: tid('conflict-merge'),
    conflictMergeText: tid('conflict-merge-text'),
    conflictMergeSave: tid('conflict-merge-save'),

    cmEditor: page.locator('[data-testid="editor-host"] .cm-editor'),
    paraGaps: page.locator('[data-testid="editor-host"] .cm-line.cm-para-gap'),
    paraIndents: page.locator('[data-testid="editor-host"] .cm-line.cm-para-indent'),
    detailsToggle: tid('margin-details-toggle'),
    details: tid('margin-details'),
    colophonEdit: tid('colophon-edit'),
    contentsJump: (s: ContentsSection) => tid(`contents-jump-${s}`),
    contentsJumps: page.locator(CONTENTS_SECTIONS.map((s) => `[data-testid="contents-jump-${s}"]`).join(', ')),
    contentsJumpMarked: page.locator(CONTENTS_SECTIONS.map((s) => `[data-testid="contents-jump-${s}"][aria-current="true"]`).join(', ')),
    spineTile: (s: ContentsSection) => tid(`contents-jump-${s}`),
    spineTiles: page.locator(CONTENTS_SECTIONS.map((s) => `[data-testid="contents-jump-${s}"]`).join(', ')),
    spineMarked: page.locator(CONTENTS_SECTIONS.map((s) => `[data-testid="contents-jump-${s}"][aria-current="true"]`).join(', ')),
    spineTrack: tid('spine-track'),
    spineBookmark: tid('spine-bookmark'),
    settingsWriting: tid('settings-writing'),
    fontOptions: tid('settings-font-option'),
    fontOption: (font: string) => page.locator(`[data-testid="settings-font-option"][data-font="${font.replace(/"/g, '\\"')}"]`),
    fontSearch: tid('settings-font-search'),
    fontMissing: tid('settings-font-missing'),
    fontButton: tid('settings-font-button'),
    fontPopup: tid('settings-font-popup'),
    textSize: tid('settings-text-size'),
    lineSpacing: tid('settings-line-spacing'),
    columnWidth: tid('settings-column-width'),
    typographyReset: tid('settings-typography-reset'),
    paragraphStyle: (v: 'spaced' | 'book') => tid('settings-paragraph-style').locator(`input[type="radio"][value="${v}"]`),
    datePickerToggle: tid('date-picker-toggle'),
    datePicker: tid('date-picker'),
    dateDays: tid('date-day'),
    dateDay: (iso: string) => page.locator(`[data-testid="date-day"][data-date="${iso}"]`),
    datePrev: tid('date-prev'),
    dateNext: tid('date-next'),
    dateToday: tid('date-today'),
    dateClear: tid('date-clear'),

    codexSection: tid('codex-section'),
    codexGroup: (kind: CodexKind) => page.locator(`[data-testid="codex-group"][data-kind="${kind}"]`),
    codexRows: tid('codex-row'),
    codexRowId: (id: string) => page.locator(`[data-testid="codex-row"][data-entry-id="${id}"]`),
    codexRow: (title: string) => tid('codex-row').filter({ hasText: new RegExp(`^\\s*${escapeRe(title)}`) }),
    codexMenu: (title: string) => tid('codex-section').getByRole('button', { name: `Actions for ${title}`, exact: true }),
    codexNew: tid('codex-new'),
    codexNewKind: (kind: CodexKind) => page.locator(`[data-testid="codex-new-kind"][data-kind="${kind}"]`),
    namesOpen: tid('names-open'),
    spineCodex: tid('contents-jump-codex'),
    spineResearch: tid('contents-jump-research'),
    deskEntry: page.locator('[data-testid="write-view"][data-desk="entry"]'),
    deskScene: page.locator('[data-testid="write-view"][data-desk="scene"]'),
    entryKicker: tid('entry-kicker'),
    sceneTitleInput: tid('scene-title-input'),
    entryFields: tid('entry-fields'),
    entrySummary: tid('entry-summary'),
    entryAliases: tid('entry-alias'),
    entryAlias: (text: string) => page.locator(`[data-testid="entry-alias"][data-text="${text.replace(/"/g, '\\"')}"]`),
    entryAliasInput: tid('entry-alias-input'),
    entryAliasMenu: tid('entry-alias-menu'),
    entryKind: (kind: CodexKind) => tid('entry-kind').locator(`[data-kind="${kind}"]`),
    entryTint: (ink: string) => tid('entry-tint').locator(`[data-ink="${ink}"]`),
    entryField: (key: string) => page.locator(`[data-testid="entry-field"][data-key="${key}"]`),
    entryFieldInput: (key: string) => page.locator(`[data-testid="entry-field"][data-key="${key}"] [data-testid="entry-field-input"]`),
    appearsIn: tid('appears-in'),
    appearsRows: tid('appears-row'),
    appearsRow: (docId: string) => page.locator(`[data-testid="appears-row"][data-doc-id="${docId}"]`),
    appearsCollection: tid('appears-collection'),
    entryTemplateSave: tid('entry-template-save'),
    marks: (entryId?: string) => page.locator(`[data-testid="editor-host"] .cm-codex-mention${entryId ? `[data-entry-id="${entryId}"]` : ''}`),
    codexHover: tid('codex-hover'),
    codexHoverOpen: tid('codex-hover-open'),
    codexCard: tid('codex-card'),
    codexCardOpen: tid('codex-card-open'),
    codexLeader: tid('codex-leader'),
    codexCreate: tid('codex-create'),
    codexCreateName: tid('codex-create-name'),
    codexCreateKind: (kind: CodexKind) => tid('codex-create-kind').locator(`[data-kind="${kind}"]`),
    codexCreateTemplate: tid('codex-create-template'),
    codexCreateSave: tid('codex-create-save'),
    codexCreateError: tid('codex-create-error'),
    templatePicker: tid('template-picker'),
    templateOptions: tid('template-option'),
    templateOption: (id: string) => page.locator(`[data-testid="template-option"][data-template-id="${id}"]`),
    templatePickerEmpty: tid('template-picker-empty'),
    templateSaveOpen: tid('template-save-open'),
    templatePickerMore: tid('template-picker-more'),
    menuNewFromTemplate: tid('menu-new-from-template'),
    names: {
      view: tid('names-view'),
      culturesToggle: tid('names-cultures-toggle'),
      culturesPopover: tid('names-cultures-popover'),
      cultureSearch: tid('names-culture-search'),
      filtersToggle: tid('names-filters-toggle'),
      filtersPopover: tid('names-filters-popover'),
      activeCulture: (code: string) => page.locator(`[data-testid="names-active-culture"][data-culture="${code}"]`),
      culture: (code: string) => page.locator(`[data-testid="names-culture"][data-culture="${code}"]`),
      cultures: tid('names-culture'),
      gender: (v: 'any' | 'm' | 'f') => tid('names-gender').locator(`input[type="radio"][value="${v}"]`),
      commonness: (v: 'common' | 'any' | 'rare') => tid('names-commonness').locator(`input[type="radio"][value="${v}"]`),
      mix: tid('names-mix'),
      generate: tid('names-generate'),
      list: tid('names-list'),
      rows: tid('name-row'),
      row: (display: string) => page.locator(`[data-testid="name-row"][data-display="${display}"]`),
      shortlist: tid('names-shortlist'),
      shortlistRows: tid('shortlist-row'),
      shortlistRow: (display: string) => page.locator(`[data-testid="shortlist-row"][data-display="${display}"]`),
    },
    settingsAbout: tid('settings-about'),
    aboutSources: tid('about-source'),
    aboutSource: (id: string) => page.locator(`[data-testid="about-source"][data-source-id="${id}"]`),
    ceMentions: tid('ce-mentions'),
    marginNotes: tid('margin-notes'),
    marginLeaders: tid('margin-leaders'),
    synopsisNote: tid('synopsis-note'),
    note: (kind?: string) => page.locator(`[data-testid="margin-notes"] .note${kind ? `[data-note-kind="${kind}"]` : ''}`),
    leader: (kind?: string) => page.locator(`[data-testid="margin-leaders"] path${kind ? `[data-testid="${kind}-leader"]` : '[data-testid$="-leader"]'}`),
    leaderDot: (kind?: string) => page.locator(`[data-testid="margin-leaders"] circle${kind ? `[data-testid="${kind}-leader-dot"]` : '[data-testid$="-leader-dot"]'}`),
    format: {
      bubble: tid('format-bubble'),
      btn: (id: string) => tid(`format-${id}`),
      hint: tid('format-hint'),
      linkPopover: tid('link-popover'),
      linkUrl: tid('link-url'),
      linkApply: tid('link-apply'),
      linkRemove: tid('link-remove'),
      editorMenu: tid('editor-menu'),
      editorMenuItem: (id: string) => tid(`editor-menu-${id}`),
      menuOpen: tid('format-menu-open'),
      menu: tid('format-menu'),
      menuItem: (id: string) => tid(`format-menu-${id}`),
      marks: tid('settings-formatting-marks'),
      marksRadio: (v: 'active-line' | 'never') => tid('settings-formatting-marks').locator(`input[type="radio"][value="${v}"]`),
      editor: page.locator('[data-testid="editor-host"] .cm-editor'),
    },
    compile: {
      open: tid('compile-open'),
      sheet: tid('compile-sheet'),
      close: tid('compile-close'),
      format: (f: 'md' | 'html' | 'docx' | 'epub' | 'pdf') => tid('compile-format').locator(`input[data-format="${f}"]`),
      formatGroup: tid('compile-format'),
      scope: tid('compile-scope'),
      scopeCount: tid('compile-scope-count'),
      frontMatter: tid('compile-front-matter'),
      author: tid('compile-author'),
      paragraphs: (v: 'book' | 'spaced') => tid('compile-paragraphs').locator(`input[type="radio"][value="${v}"]`),
      page: tid('compile-page'),
      font: tid('compile-font'),
      runningHeads: tid('compile-running-heads'),
      pageNumbers: tid('compile-page-numbers'),
      comments: tid('compile-comments'),
      suggestions: tid('compile-suggestions'),
      run: tid('compile-run'),
      progress: tid('compile-progress'),
      error: tid('compile-error'),
      toastAction: tid('toast-action'),
      menuInclude: tid('binder-menu-compile'),
      excludedRows: page.locator('[data-testid="binder-node"][data-compile="false"]'),
    },
    review: {
      commentNote: tid('comment-note'),
      commentText: tid('comment-text'),
      commentResolve: tid('comment-resolve'),
      commentLeader: tid('comment-leader'),
      commentLeaderDot: tid('comment-leader-dot'),
      footnoteNote: tid('footnote-note'),
      footnoteNumber: tid('footnote-number'),
      footnoteText: tid('footnote-text'),
      footnoteDelete: tid('footnote-delete'),
      footnoteLeader: tid('footnote-leader'),
      footnoteLeaderDot: tid('footnote-leader-dot'),
      suggestionBar: tid('suggestion-bar'),
      suggestionAccept: tid('suggestion-accept'),
      suggestionReject: tid('suggestion-reject'),
      bubbleItem: (id: 'comment' | 'footnote') => tid(`format-${id}`),
      editorMenuItem: (id: 'comment' | 'footnote' | 'accept' | 'reject' | 'accept-all' | 'reject-all') => tid(`editor-menu-${id}`),
      menuItem: (id: 'comment' | 'footnote' | 'accept' | 'reject' | 'accept-all' | 'reject-all') => tid(`format-menu-${id}`),
      ins: page.locator('.cm-content .cm-critic-ins'),
      del: page.locator('.cm-content .cm-critic-del'),
      old: page.locator('.cm-content .cm-critic-old'),
      new: page.locator('.cm-content .cm-critic-new'),
      highlight: page.locator('.cm-content .cm-critic-highlight'),
      criticMarks: page.locator('.cm-content .cm-critic-mark'),
      point: page.locator('.cm-content .cm-critic-point'),
      footnoteRef: page.locator('.cm-content sup.cm-footnote-ref'),
      footnoteNum: page.locator('.cm-content .cm-footnote-num'),
      footnoteDef: page.locator('.cm-content .cm-footnote-def'),
    },
    image: {
      widget: tid('editor-image'),
      img: tid('editor-image-img'),
      missing: tid('editor-image-missing'),
      caption: tid('editor-image-caption'),
      captionInput: tid('editor-image-caption-input'),
      editorMenuItem: tid('editor-menu-image'),
      formatMenuItem: tid('format-menu-image'),
      dropCursor: page.locator('.cm-dropCursor'),
    },
    trash: {
      rowMenu: (title: string) => tid('binder-trash-menu').and(page.getByRole('button', { name: `Actions for ${title}` })),
      restore: tid('binder-menu-restore'),
      delete: tid('binder-menu-delete'),
      empty: tid('trash-empty'),
    },
    confirm: {
      sheet: tid('confirm-sheet'),
      title: tid('confirm-title'),
      list: tid('confirm-list'),
      items: tid('confirm-item'),
      more: tid('confirm-more'),
      note: tid('confirm-note'),
      cancel: tid('confirm-cancel'),
      ok: tid('confirm-ok'),
    },
    revision: {
      header: tid('margin-header'),
      headerLabel: tid('margin-header-label'),
      pill: tid('revision-pill'),
      titlebarPill: tid('titlebar-revision'),
      menu: tid('revision-menu'),
      show: tid('revision-show'),
      start: tid('revision-start'),
      compare: tid('revision-compare'),
      end: tid('revision-end'),
      compareSheet: tid('revision-compare-sheet'),
      compareView: tid('revision-compare-view'),
      compareClose: tid('revision-compare-close'),
      marks: page.locator('.cm-content .cm-rev'),
      mark: (round: number) => page.locator(`.cm-content .cm-rev[data-round="${round}"]`),
    },
    research: {
      section: tid('research-section'),
      add: tid('research-add'),
      addFiles: tid('research-add-files'),
      addNote: tid('research-add-note'),
      addClip: tid('research-add-clip'),
      rows: tid('research-row'),
      row: (title: string) => tid('research-row').filter({ hasText: title }),
      rowTag: tid('research-row-tag'),
      rowMenu: tid('research-row-menu'),
      menu: tid('research-menu'),
      menuOpen: tid('research-menu-open'),
      menuRename: tid('research-menu-rename'),
      menuRemove: tid('research-menu-remove'),
      empty: tid('research-empty'),
      view: tid('research-view'),
      title: tid('research-title'),
      meta: tid('research-meta'),
      large: tid('research-large'),
      image: tid('research-image'),
      pdf: tid('research-pdf'),
      page: tid('research-pdf-page'),
      pageno: tid('research-pdf-pageno'),
      zoomOut: tid('research-pdf-zoom-out'),
      zoomIn: tid('research-pdf-zoom-in'),
      fit: tid('research-pdf-fit'),
      zoom: tid('research-pdf-zoom'),
      loading: tid('research-pdf-loading'),
      error: tid('research-pdf-error'),
      other: tid('research-other'),
      desk: page.locator('.desk[data-desk="research"]'),
      kicker: tid('research-kicker'),
      source: tid('research-source'),
      sourceUrl: tid('research-source-url'),
      sourceDate: tid('research-source-date'),
      sourceCopy: tid('research-source-copy'),
    },
    clip: {
      sheet: tid('clip-sheet'),
      url: tid('clip-url'),
      images: tid('clip-images'),
      run: tid('clip-run'),
      progress: tid('clip-progress'),
      cancel: tid('clip-cancel'),
      error: tid('clip-error'),
      offline: tid('clip-offline'),
      fallback: tid('clip-fallback'),
      title: tid('clip-title'),
      text: tid('clip-text'),
      saveText: tid('clip-save-text'),
      close: tid('clip-close'),
    },
    import: {
      open: tid('welcome-import'),
      sheet: tid('import-sheet'),
      close: tid('import-close'),
      kind: tid('import-kind'),
      kindRadio: (v: 'scrivener' | 'markdown' | 'docx') => tid('import-kind').locator(`input[type="radio"][value="${v}"]`),
      choose: tid('import-choose'),
      sourcePath: tid('import-source-path'),
      title: tid('import-title'),
      run: tid('import-run'),
      progress: tid('import-progress'),
      error: tid('import-error'),
      report: tid('import-report'),
      counts: tid('import-report-counts'),
      issues: tid('import-issue'),
      done: tid('import-done'),
    },
  };
};

const escapeRe = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

const SPINE_ROOMS = ['write', 'board', 'plot', 'codex', 'history'] as const;
export type SpineRoom = (typeof SPINE_ROOMS)[number];
const CONTENTS_SECTIONS = ['manuscript', 'codex', 'research', 'collections', 'trash'] as const;
export type ContentsSection = (typeof CONTENTS_SECTIONS)[number];

export type View = 'write' | 'corkboard' | 'outliner' | 'history' | 'plot';

export type Ui = ReturnType<typeof ui>;

export async function gotoWelcome(page: Page): Promise<Ui> {
  await page.goto('/');
  const u = ui(page);
  await expect(u.welcome).toBeVisible();
  return u;
}

export async function settled(page: Page, timeout?: number): Promise<void> {
  await page.waitForFunction(
    () => document.getAnimations().every((a) => a.playState !== 'running' || (a.effect as KeyframeEffect | null)?.getTiming().iterations === Infinity),
    undefined,
    timeout === undefined ? {} : { timeout },
  );
}

export async function openSample(page: Page): Promise<Ui> {
  const u = await gotoWelcome(page);
  await u.recent(SAMPLE_TITLE).click();
  if ((page.viewportSize()?.width ?? 1440) >= 900) {
    await expect(u.tree).toBeVisible();
    await expect(u.node('Platform at Dusk')).toBeVisible();
  } else {
    await expect(u.welcome).toBeHidden();
    await expect(page.getByTestId('titlebar')).toBeVisible();
  }
  await settled(page);
  return u;
}

export async function openScene(page: Page, title: string): Promise<Ui> {
  const u = ui(page);
  if ((await u.contentsToggle.getAttribute('aria-expanded')) === 'false') {
    await u.contentsToggle.click();
    await expect(u.tree).toBeVisible();
  }
  await u.node(title).click();
  await expect(u.sceneTitle).toHaveText(title);
  await expect(u.editor).toBeVisible();
  return u;
}

export async function childTitles(page: Page, folder: string): Promise<string[]> {
  const row = ui(page).node(folder);
  const level = Number(await row.getAttribute('aria-level'));
  return page.getByRole('treeitem').evaluateAll(
    (rows, [folderTitle, lvl]) => {
      const out: string[] = [];
      let inside = false;
      for (const r of rows) {
        const l = Number(r.getAttribute('aria-level'));
        const title = r.querySelector('[data-testid="binder-node-title"]')?.textContent?.trim() ?? '';
        if (!inside) {
          inside = l === lvl && title === folderTitle;
          continue;
        }
        if (l <= (lvl as number)) break;
        if (l === (lvl as number) + 1) out.push(title);
      }
      return out;
    },
    [folder, level] as const,
  );
}

export async function createScene(page: Page, title: string): Promise<string> {
  const u = ui(page);
  const since = await ipcMark(page);
  await u.newScene.click();
  const created = await waitForIpc(page, 'node_create', { since });
  const { id } = created.result as { id: string };
  const row = u.tree.locator(`[data-node-id="${id}"]`);
  await expect(u.editor).toBeFocused();
  await row.press('F2');
  await expect(u.renameInput).toBeFocused();
  await u.renameInput.fill(title);
  await u.renameInput.press('Enter');
  await expect(u.node(title)).toBeVisible();
  return id;
}

export async function pointerDrag(page: Page, source: Locator, target: Locator, at = 0.8): Promise<void> {
  const s = (await source.boundingBox())!;
  const t = (await target.boundingBox())!;
  await page.mouse.move(s.x + s.width / 2, s.y + s.height / 2);
  await page.mouse.down();
  await page.mouse.move(s.x + s.width / 2, s.y + s.height / 2 + 8, { steps: 3 });
  await page.mouse.move(t.x + t.width / 2, t.y + t.height * at, { steps: 12 });
  await page.mouse.up();
}

export async function openSettings(page: Page, tab: 'general' | 'ai' | 'sync' | 'help' | 'about' = 'general'): Promise<Ui> {
  const u = ui(page);
  await page.keyboard.press('Control+Comma');
  await expect(u.settingsSheet).toBeVisible();
  const pageEl = page.getByTestId('settings-page');
  if ((await pageEl.getAttribute('data-page')) !== tab) await page.getByTestId(`settings-tab-${tab}`).click();
  await expect(pageEl).toHaveAttribute('data-page', tab);
  return u;
}

export async function openFontList(page: Page): Promise<Ui> {
  const u = ui(page);
  if (!(await u.fontPopup.isVisible())) await u.fontButton.click();
  await expect(u.fontPopup).toBeVisible();
  await expect(u.fontSearch).toBeFocused();
  return u;
}

export async function chooseFont(page: Page, font: string): Promise<void> {
  const u = await openFontList(page);
  await u.fontOption(font).scrollIntoViewIfNeeded();
  await u.fontOption(font).click();
  await expect(u.fontPopup).toHaveCount(0);
  await expect(u.fontButton).toHaveAttribute('data-font', font);
}

export async function openRowMenu(page: Page, title: string): Promise<Ui> {
  const u = ui(page);
  await u.node(title).hover();
  await u.nodeMenu(title).click();
  await expect(page.getByRole('menu').first()).toBeVisible();
  return u;
}

export async function pickTag(page: Page, title: string, kind: 'status' | 'label', id: string): Promise<void> {
  await openRowMenu(page, title);
  const item = page.getByTestId(`binder-menu-${kind}-${id}`);
  if (!(await item.isVisible())) await page.getByTestId(`binder-menu-${kind}`).click();
  await item.click();
}

export async function caretAfter(page: Page, text: string): Promise<void> {
  const line = ui(page).line(text).first();
  await line.click();
  await page.evaluate((needle) => {
    const lines = [...document.querySelectorAll('[data-testid="editor-host"] .cm-line')];
    const el = lines.find((l) => l.textContent?.includes(needle))!;
    const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
    for (let n = walker.nextNode(); n; n = walker.nextNode()) {
      const at = n.textContent!.indexOf(needle);
      if (at >= 0) {
        getSelection()!.collapse(n, at + needle.length);
        return;
      }
    }
    throw new Error(`no text node holds ${needle}`);
  }, text);
  await page.waitForTimeout(50);
  await page.mouse.move(2, 2);
}

export async function lineText(page: Page, text: string | RegExp): Promise<string> {
  return (await ui(page).line(text).first().textContent()) ?? '';
}

const VIEW_KEY: Record<View, string> = { write: 'Control+1', corkboard: 'Control+2', outliner: 'Control+3', history: 'Control+4', plot: 'Control+5' };

export async function showView(page: Page, view: View): Promise<Ui> {
  const u = ui(page);
  await page.keyboard.press(VIEW_KEY[view]);
  await expect(u.app).toHaveAttribute('data-view', view);
  const shown = { write: null, corkboard: u.corkboard, outliner: u.outliner, history: u.historyView, plot: page.getByTestId('plot-view') }[view];
  if (shown) await expect(shown).toBeVisible();
  return u;
}

export async function openHistory(page: Page, scene?: string): Promise<Ui> {
  await openSample(page);
  if (scene) await openScene(page, scene);
  return showView(page, 'history');
}

export async function chooseCheckpoint(page: Page, reason: string): Promise<void> {
  const u = ui(page);
  const row = page.locator(`[data-testid="version-row"][data-reason="${reason}"]`).first();
  if (!(await row.isVisible())) await u.versionDayToggle.first().click();
  await row.click();
}

export async function takeSnapshot(page: Page, title = ''): Promise<void> {
  const u = ui(page);
  await page.keyboard.press('Control+Shift+S');
  await expect(u.snapshotSheet).toBeVisible();
  await expect(u.snapshotTitle).toBeFocused();
  if (title) await page.keyboard.type(title);
  await page.keyboard.press('Enter');
  await waitForIpc(page, 'history_snapshot');
  await expect(u.snapshotSheet).toBeHidden();
}

export async function cmSelection(page: Page): Promise<{ from: number; to: number; text: string }> {
  return page.evaluate(() => {
    type View = { state: { selection: { main: { from: number; to: number } }; sliceDoc(a: number, b: number): string } };
    const el = document.querySelector('[data-testid="editor-host"] .cm-content') as (HTMLElement & { cmTile?: { root?: { view?: View } } }) | null;
    const view = el?.cmTile?.root?.view;
    if (!view) throw new Error('no editor view');
    const { from, to } = view.state.selection.main;
    return { from, to, text: view.state.sliceDoc(from, to) };
  });
}

export async function typeLate(page: Page, text: string): Promise<void> {
  await page.evaluate((t) => {
    type View = { state: { doc: { length: number } }; dispatch(spec: unknown): void };
    const el = document.querySelector('[data-testid="editor-host"] .cm-content') as (HTMLElement & { cmTile?: { root?: { view?: View } } }) | null;
    const view = el?.cmTile?.root?.view;
    if (!view) throw new Error('no editor view');
    const end = view.state.doc.length;
    view.dispatch({ changes: { from: end, insert: t }, userEvent: 'input.type' });
  }, text);
}

export async function openSearch(page: Page): Promise<Ui> {
  const u = ui(page);
  await page.keyboard.press('Control+Shift+F');
  await expect(u.search.panel).toBeVisible();
  await expect(u.search.input).toBeFocused();
  return u;
}

export async function markedText(loc: Locator): Promise<string> {
  return loc.evaluate((el) => {
    const walk = (n: Node): string => {
      if (n.nodeType === Node.TEXT_NODE) return n.textContent ?? '';
      const e = n as HTMLElement;
      if (e.classList?.contains('visually-hidden') || e.getAttribute?.('aria-hidden') === 'true') return '';
      const inner = [...n.childNodes].map(walk).join('');
      if (e.tagName === 'INS') return `[+${inner}]`;
      if (e.tagName === 'DEL') return `[-${inner}]`;
      return inner;
    };
    return walk(el);
  });
}

export async function openBoard(page: Page, view: 'corkboard' | 'outliner' = 'corkboard', folder?: string): Promise<Ui> {
  const u = await openSample(page);
  await showView(page, view);
  if (folder) await u.node(folder).click();
  return u;
}

export async function cardTitles(page: Page, band?: string): Promise<string[]> {
  const scope = band ? ui(page).band(band) : page;
  return scope.getByTestId('card-title').allInnerTexts();
}

export async function cardDrag(
  page: Page,
  source: Locator,
  target: Locator,
  side: 'before' | 'after' = 'before',
  opts: { release?: boolean } = {},
): Promise<void> {
  await target.evaluate((el) => el.scrollIntoView({ block: 'center', behavior: 'instant' }));
  await source.scrollIntoViewIfNeeded();
  const s = (await source.boundingBox())!;
  const t = (await target.boundingBox())!;
  await page.mouse.move(s.x + s.width / 2, s.y + s.height / 2);
  await page.mouse.down();
  await page.mouse.move(s.x + s.width / 2 + 10, s.y + s.height / 2 + 6, { steps: 3 });
  await page.mouse.move(t.x + t.width * (side === 'before' ? 0.2 : 0.8), t.y + t.height / 2, { steps: 14 });
  await page.waitForTimeout(50);
  if (opts.release !== false) await page.mouse.up();
}

export async function openCardMenu(page: Page, title: string): Promise<Ui> {
  const u = ui(page);
  await u.card(title).hover();
  await u.cardMenu(title).click();
  await expect(u.cardMenuList).toBeVisible();
  return u;
}

export function digits(s: string | null): number {
  return Number((s ?? '').replace(/[^0-9]/g, ''));
}

export async function openWriting(page: Page): Promise<Ui> {
  const u = await openSettings(page);
  await u.settingsWriting.scrollIntoViewIfNeeded();
  await expect(u.settingsWriting).toBeVisible();
  return u;
}

export async function setParagraphStyle(page: Page, style: 'spaced' | 'book'): Promise<void> {
  const u = ui(page);
  const wasOpen = await u.settingsSheet.isVisible();
  if (!wasOpen) await openWriting(page);
  await u.paragraphStyle(style).scrollIntoViewIfNeeded();
  await u.paragraphStyle(style).check();
  if (!wasOpen) {
    await page.keyboard.press('Escape');
    await expect(u.settingsSheet).toBeHidden();
  }
  if (await u.sceneTitle.isVisible()) await expect(u.cmEditor).toHaveAttribute('data-paragraphs', style);
  await settled(page);
}

const UNFOLD_SETTLE_MS = 400;

async function detailsUnfolded(page: Page): Promise<void> {
  await page.waitForFunction(() => {
    const d = document.querySelector('[data-testid="margin-details"]');
    return !!d && d.getAnimations().every((a) => a.playState !== 'running' && a.playState !== 'paused');
  });
}

export async function openDetails(page: Page, { every = true }: { every?: boolean } = {}): Promise<Ui> {
  const u = ui(page);
  await expect(u.detailsToggle).toBeVisible();
  if ((await u.detailsToggle.getAttribute('aria-expanded')) !== 'true') await u.detailsToggle.click();
  await expect(u.detailsToggle).toHaveAttribute('aria-expanded', 'true');
  await expect(u.details).toBeVisible();
  if (every) {
    await detailsUnfolded(page);
    const add = u.details.getByTestId('inspector-add-field');
    const top = await page.evaluate(() => document.querySelector('[data-testid="margin"]')?.closest('.scroller')?.scrollTop ?? 0);
    let added = false;
    while (await add.isVisible()) {
      if ((await add.getAttribute('aria-expanded')) !== 'true') await add.click();
      await u.details.getByTestId('inspector-add-field-choice').first().click();
      added = true;
    }
    const adv = u.details.getByTestId('inspector-advanced-toggle');
    if ((await adv.isVisible()) && (await adv.getAttribute('aria-expanded')) !== 'true') {
      await adv.click();
    }
    if (added) {
      await page.waitForTimeout(UNFOLD_SETTLE_MS);
      await page.evaluate((y) => {
        (document.activeElement as HTMLElement | null)?.blur();
        const desk = document.querySelector('[data-testid="margin"]')?.closest('.scroller');
        if (desk) desk.scrollTop = y;
      }, top);
    }
  }
  return u;
}

export async function showField(page: Page, key: string): Promise<void> {
  const u = ui(page);
  await expect(u.details).toBeVisible();
  if (await u.field(key).count()) return;
  await detailsUnfolded(page);
  const add = u.details.getByTestId('inspector-add-field');
  if ((await add.getAttribute('aria-expanded')) !== 'true') await add.click();
  await u.details.locator(`[data-testid="inspector-add-field-choice"][data-key="${key}"]`).click();
  await expect(u.field(key)).toBeVisible();
}

export async function pickDate(page: Page, input: Locator, iso: string): Promise<void> {
  const u = ui(page);
  const field = input.locator('xpath=..');
  const toggle = field.getByTestId('date-picker-toggle');
  await (((await toggle.count()) ? toggle : u.datePickerToggle.first())).click();
  await expect(u.datePicker).toBeVisible();
  for (let i = 0; i < 240 && !(await u.dateDay(iso).count()); i++) {
    const shown = (await u.dateDays.first().getAttribute('data-date')) ?? '';
    await (shown.slice(0, 7) < iso.slice(0, 7) ? u.dateNext : u.datePrev).click();
  }
  await u.dateDay(iso).click();
  await expect(u.datePicker).toBeHidden();
}

export async function bookmarkPlace(page: Page): Promise<{ at: number; fromBottom: number; trackHeight: number; centrePx: number }> {
  const u = ui(page);
  const at = Number(await u.spineBookmark.getAttribute('data-at'));
  const t = (await u.spineTrack.boundingBox())!;
  const b = (await u.spineBookmark.boundingBox())!;
  const centre = b.y + b.height / 2;
  return { at, fromBottom: (t.y + t.height - centre) / t.height, trackHeight: t.height, centrePx: t.y + t.height - centre };
}

export async function markedSection(page: Page): Promise<ContentsSection> {
  const marked = ui(page).contentsJumpMarked;
  await expect(marked).toHaveCount(1);
  return ((await marked.getAttribute('data-testid')) ?? '').replace('contents-jump-', '') as ContentsSection;
}

export async function openRoom(page: Page, room: SpineRoom): Promise<void> {
  await ui(page).spineRoom(room).click();
}

export async function openBoardView(page: Page, view: 'corkboard' | 'outliner'): Promise<void> {
  const u = ui(page);
  await u.spineRoom('board').click();
  if ((await u.app.getAttribute('data-view')) !== view) {
    await u.boardSwitch(view).click();
  }
}

export async function openPlotView(page: Page, view: 'plot' | 'plan' | 'timeline'): Promise<void> {
  const u = ui(page);
  await u.spineRoom('plot').click();
  const current = await u.app.getAttribute('data-view');
  if (current === view) return;
  if (view === 'plot') await page.getByTestId('plan-close').click();
  else if (view === 'plan') await page.getByTestId('plot-plan').click();
  else await u.plotTimeline.click();
}

export async function openTimeline(page: Page): Promise<void> {
  await openPlotView(page, 'timeline');
}

export async function openCodexView(page: Page, tab: 'cast' | 'family' | 'pinboard' | 'names'): Promise<void> {
  const u = ui(page);
  await u.spineRoom('codex').click();
  if (tab === 'names') {
    if ((await u.app.getAttribute('data-view')) !== 'names') await page.getByTestId('cast-names-open').click();
    return;
  }
  const btn = page.getByTestId(`codex-tab-${tab}`);
  if ((await btn.getAttribute('aria-current')) !== 'page') await btn.click();
}

export async function revealContentsSection(page: Page, section: ContentsSection): Promise<void> {
  const u = ui(page);
  if ((await u.contentsToggle.getAttribute('aria-expanded')) === 'false') {
    await u.contentsToggle.click();
  }
  await u.contentsJump(section).click();
}

export async function closeProject(page: Page): Promise<void> {
  const u = ui(page);
  await u.projectMenuOpen.click();
  await u.projectClose.click();
}

export function expectedPosition(tree: BinderTree, id: string, unit: 'words' | 'chars' = 'words'): number | null {
  const docs: BinderNode[] = [];
  const walk = (n: BinderNode) => (n.kind === 'doc' ? docs.push(n) : n.children.forEach(walk));
  walk(tree.manuscript);
  const i = docs.findIndex((d) => d.id === id);
  if (i < 0) return null;
  const total = docs.reduce((s, d) => s + d.counts[unit], 0);
  if (total === 0) return (i + 0.5) / docs.length;
  const before = docs.slice(0, i).reduce((s, d) => s + d.counts[unit], 0);
  return (before + docs[i].counts[unit] / 2) / total;
}

type CmView = {
  state: { doc: { length: number; lineAt(pos: number): { number: number; from: number; to: number } }; selection: { main: { from: number; to: number; head: number; anchor: number } }; sliceDoc(a?: number, b?: number): string };
  dispatch(spec: unknown): void;
  focus(): void;
};

export async function cmDoc(page: Page): Promise<string> {
  return page.evaluate(() => {
    const el = document.querySelector('[data-testid="editor-host"] .cm-content') as (HTMLElement & { cmTile?: { root?: { view?: CmView } } }) | null;
    const view = el?.cmTile?.root?.view;
    if (!view) throw new Error('no editor view');
    return view.state.sliceDoc();
  });
}

export async function setCaret(page: Page, anchor: number, head = anchor, { scrollIntoView = false } = {}): Promise<void> {
  await page.evaluate(
    ([a, h, scroll]) => {
      const el = document.querySelector('[data-testid="editor-host"] .cm-content') as (HTMLElement & { cmTile?: { root?: { view?: CmView } } }) | null;
      const view = el?.cmTile?.root?.view;
      if (!view) throw new Error('no editor view');
      view.focus();
      view.dispatch({ selection: { anchor: a, head: h }, scrollIntoView: scroll, userEvent: 'select' });
    },
    [anchor, head, scrollIntoView] as const,
  );
}

type CmViewM4 = CmView & {
  state: CmView['state'] & { doc: { line(n: number): { from: number; to: number } } };
  posAtDOM(node: Node, offset?: number): number;
  coordsAtPos(pos: number, side?: number): { top: number; bottom: number; left: number; right: number } | null;
  visibleRanges: readonly { from: number; to: number }[];
};

export async function pointOfText(page: Page, text: string, nth = 0): Promise<{ x: number; y: number }> {
  return page.evaluate(
    ([t, n]) => {
      const el = document.querySelector('[data-testid="editor-host"] .cm-content') as (HTMLElement & { cmTile?: { root?: { view?: CmViewM4 } } }) | null;
      const view = el?.cmTile?.root?.view;
      if (!view) throw new Error('no editor view');
      const doc = view.state.sliceDoc();
      let at = -1;
      for (let i = 0; i <= (n as number); i++) at = doc.indexOf(t as string, at + 1);
      if (at < 0) throw new Error(`no #${n} "${t}"`);
      const a = view.coordsAtPos(at);
      const b = view.coordsAtPos(at + (t as string).length);
      if (!a || !b) throw new Error('not drawn');
      return { x: (a.left + b.left) / 2, y: (a.top + a.bottom) / 2 };
    },
    [text, nth] as const,
  );
}

export const CAST = {
  mara: 'maraksrg',
  kai: 'kaiasano',
  sumi: 'sumiksrg',
  tokio: 'tokiofry',
  shiomi: 'shiomihb',
  stationery: 'ksrgstat',
  lantern: 'brasslnt',
} as const;

export async function openEntry(page: Page, title: string): Promise<Ui> {
  const u = ui(page);
  await u.codexRow(title).first().click();
  await expect(u.deskEntry).toBeVisible();
  await expect(u.sceneTitle).toHaveText(title);
  await expect(u.editor).toBeVisible();
  return u;
}

export async function selectText(page: Page, text: string, nth = 0): Promise<{ from: number; to: number }> {
  const doc = await cmDoc(page);
  let at = -1;
  for (let i = 0; i <= nth; i++) at = doc.indexOf(text, at + 1);
  if (at < 0) throw new Error(`"${text}" (#${nth}) is not in the doc`);
  await setCaret(page, at, at + text.length);
  return { from: at, to: at + text.length };
}

export async function openCreateEntry(page: Page): Promise<Ui> {
  const u = ui(page);
  await page.keyboard.press('Control+Shift+E');
  await expect(u.codexCreate).toBeVisible();
  return u;
}

export async function createEntryFromSelection(page: Page, name: string, nth = 0): Promise<string> {
  const u = ui(page);
  await selectText(page, name, nth);
  await openCreateEntry(page);
  await expect(u.codexCreateName).toHaveValue(name);
  const mark = await ipcMark(page);
  await page.keyboard.press('Enter');
  const made = await waitForIpc(page, 'codex_create', { since: mark });
  await expect(u.codexCreate).toBeHidden();
  return (made.result as { id: string }).id;
}

export async function openNames(page: Page): Promise<Ui> {
  const u = ui(page);
  await u.namesOpen.click();
  await expect(u.app).toHaveAttribute('data-view', 'names');
  await expect(u.names.view).toBeVisible();
  return u;
}

export async function starName(page: Page, row: Locator): Promise<void> {
  const mark = await ipcMark(page);
  await row.getByTestId('name-star').click();
  await waitForIpc(page, 'names_shortlist_toggle', { since: mark });
}

export async function openTemplatePicker(page: Page, rowTitle: string): Promise<Ui> {
  const u = await openRowMenu(page, rowTitle);
  await u.menuNewFromTemplate.click();
  await expect(u.templatePicker).toBeVisible();
  return u;
}

export async function caretOnMention(page: Page, entryId: string, nth = 0, inset = 1): Promise<{ from: number; to: number; line: number }> {
  return page.evaluate(
    ([id, n, k]) => {
      const el = document.querySelector('[data-testid="editor-host"] .cm-content') as (HTMLElement & { cmTile?: { root?: { view?: CmViewM4 } } }) | null;
      const view = el?.cmTile?.root?.view;
      if (!view) throw new Error('no editor view');
      const mark = document.querySelectorAll(`[data-testid="editor-host"] .cm-codex-mention[data-entry-id="${id}"]`)[n as number];
      if (!mark) throw new Error(`no mark #${n} of ${id}`);
      const from = view.posAtDOM(mark, 0);
      const to = from + (mark.textContent ?? '').length;
      view.focus();
      view.dispatch({ selection: { anchor: from + (k as number) }, userEvent: 'select' });
      return { from, to, line: view.state.doc.lineAt(from).number };
    },
    [entryId, nth, inset] as const,
  );
}

export async function markRanges(page: Page): Promise<{ from: number; to: number; entry: string; kind: string; text: string }[]> {
  return page.evaluate(() => {
    const el = document.querySelector('[data-testid="editor-host"] .cm-content') as (HTMLElement & { cmTile?: { root?: { view?: CmViewM4 } } }) | null;
    const view = el?.cmTile?.root?.view;
    if (!view) throw new Error('no editor view');
    return [...document.querySelectorAll<HTMLElement>('[data-testid="editor-host"] .cm-codex-mention')].map((m) => {
      const from = view.posAtDOM(m, 0);
      return { from, to: from + (m.textContent ?? '').length, entry: m.dataset.entryId ?? '', kind: m.dataset.kind ?? '', text: m.textContent ?? '' };
    });
  });
}

export async function visibleRanges(page: Page): Promise<{ from: number; to: number }[]> {
  return page.evaluate(() => {
    const el = document.querySelector('[data-testid="editor-host"] .cm-content') as (HTMLElement & { cmTile?: { root?: { view?: CmViewM4 } } }) | null;
    const view = el?.cmTile?.root?.view;
    if (!view) throw new Error('no editor view');
    return view.visibleRanges.map((r) => ({ from: r.from, to: r.to }));
  });
}

export interface Box {
  x: number;
  y: number;
  width: number;
  height: number;
}

export async function marginCardGeometry(page: Page): Promise<{
  card: Box | null;
  header: Box | null;
  line: number | null;
  lineMiddle: number | null;
  columnRight: number;
  leader: { start: { x: number; y: number }; end: { x: number; y: number } } | null;
  synopsis: Box | null;
  details: Box | null;
  inspectorBottom: number | null;
  meter: Box | null;
  synopsisNote: Box | null;
}> {
  return page.evaluate(() => {
    const box = (el: Element | null | undefined) => {
      if (!el) return null;
      const r = el.getBoundingClientRect();
      return r.width || r.height ? { x: r.x, y: r.y, width: r.width, height: r.height } : null;
    };
    const card = document.querySelector('[data-testid="codex-card"]');
    const el = document.querySelector('[data-testid="editor-host"] .cm-content') as (HTMLElement & { cmTile?: { root?: { view?: CmViewM4 } } }) | null;
    const view = el?.cmTile?.root?.view;
    const lineNo = card ? Number(card.getAttribute('data-line')) : null;
    let lineMiddle: number | null = null;
    const fromAttr = card?.getAttribute('data-from');
    if (view && fromAttr != null) {
      const from = Number(fromAttr);
      const c = view.coordsAtPos(Math.min(from + 1, view.state.doc.length), -1) ?? view.coordsAtPos(from, 1);
      if (c) lineMiddle = (c.top + c.bottom) / 2;
    } else if (view && lineNo) {
      const l = view.state.doc.line(lineNo);
      const c = view.coordsAtPos(l.from);
      if (c) lineMiddle = (c.top + c.bottom) / 2;
    }
    const content = el?.getBoundingClientRect();
    const path = document.querySelector('[data-testid="codex-leader"]') as SVGPathElement | null;
    let leader = null;
    if (path && path.getTotalLength) {
      const len = path.getTotalLength();
      const m = path.getScreenCTM();
      const at = (d: number) => {
        const p = path.getPointAtLength(d);
        return m ? { x: p.x * m.a + p.y * m.c + m.e, y: p.x * m.b + p.y * m.d + m.f } : { x: p.x, y: p.y };
      };
      leader = { start: at(0), end: at(len) };
    }
    const inspector = document.querySelector('[data-testid="inspector"]');
    return {
      card: box(card),
      header: box(card?.firstElementChild),
      line: lineNo,
      lineMiddle,
      columnRight: content ? content.right : 0,
      leader,
      synopsis: box(document.querySelector('[data-testid="inspector-synopsis"]')),
      details: box(document.querySelector('[data-testid="margin-details-toggle"]')),
      inspectorBottom: inspector ? inspector.getBoundingClientRect().bottom : null,
      meter: box(document.querySelector('[data-testid="target-meter"]')),
      synopsisNote: box(document.querySelector('[data-testid="synopsis-note"]')),
    };
  });
}

interface Point {
  x: number;
  y: number;
}

export interface NoteGeom {
  id: string;
  kind: string;
  box: Box;
  hot: boolean;
  source: string | null;
  line: number | null;
  from: number | null;
  entry: string | null;
  anchorY: number | null;
  anchorTop: number | null;
  leaderTargetY: number | null;
  pinned: boolean;
  left: string;
  transform: string;
  ink: string;
  bodyColor: string | null;
}

export interface LeaderGeom {
  id: string;
  kind: string;
  start: Point;
  end: Point;
  stroke: string;
  strokeWidth: string;
  strokeOpacity: number;
  dot: Point | null;
  dotR: number | null;
  dotFill: string | null;
}

export interface NotesGeometry {
  notes: NoteGeom[];
  hiddenIds: string[];
  hiddenNotes: NoteGeom[];
  leaders: LeaderGeom[];
  title: Box | null;
  titleAnchorY: number | null;
  columnRight: number;
  meter: Box | null;
  scrollerBottom: number;
  synopsisNote: Box | null;
  layer: Box | null;
  inkColor: string;
}

function notesGeometryInPage(): NotesGeometry {
  type View = {
    coordsAtPos(pos: number, side?: number): { top: number; bottom: number } | null;
    posAtDOM(node: Node): number;
    state: { doc: { length: number; lineAt(pos: number): { from: number } } };
  };
  const box = (el: Element | null | undefined) => {
    if (!el) return null;
    const r = el.getBoundingClientRect();
    return r.width || r.height ? { x: r.x, y: r.y, width: r.width, height: r.height } : null;
  };
  const colorOf = (value: string) => {
    const probe = document.createElement('span');
    probe.style.color = value;
    probe.style.display = 'none';
    document.body.appendChild(probe);
    const c = getComputedStyle(probe).color;
    probe.remove();
    return c;
  };
  const content = document.querySelector('[data-testid="editor-host"] .cm-content') as (HTMLElement & { cmTile?: { root?: { view?: View } } }) | null;
  const view = content?.cmTile?.root?.view;
  const titleEl = document.querySelector('[data-testid="scene-title"]') ?? document.querySelector('[data-testid="scene-title-input"]');
  const title = box(titleEl);
  const titleAnchorY = titleEl && title ? title.y + 0.55 * Math.min(title.height, parseFloat(getComputedStyle(titleEl).lineHeight) || title.height) : null;
  const lineBox = (from: number) => {
    if (!view) return null;
    const at = Math.min(from + 1, view.state.doc.length);
    return view.coordsAtPos(at, -1) ?? view.coordsAtPos(from, 1);
  };
  const lineMiddle = (from: number) => {
    const c = lineBox(from);
    return c ? (c.top + c.bottom) / 2 : null;
  };
  const anchorBox = (noteId: string) => {
    const a = document.querySelector(`[data-testid="editor-host"] .cm-content [data-note-id="${CSS.escape(noteId)}"]`);
    const r = a?.getClientRects()[0];
    if (!a || !r) return null;
    if (view) {
      const pos = view.posAtDOM(a);
      const c = (view.state.doc.lineAt(pos).from < pos ? view.coordsAtPos(pos, -1) : null) ?? view.coordsAtPos(pos, 1);
      if (c) return { top: c.top, middle: (c.top + c.bottom) / 2 };
    }
    const line = a.closest('.cm-line')?.getBoundingClientRect();
    return line ? { top: line.top, middle: (line.top + line.bottom) / 2 } : { top: r.top, middle: (r.top + r.bottom) / 2 };
  };
  const rootStyle = getComputedStyle(document.documentElement);
  const inkColor = colorOf(rootStyle.getPropertyValue('--ink').trim());
  const notes: NoteGeom[] = [];
  const hiddenIds: string[] = [];
  const hiddenNotes: NoteGeom[] = [];
  for (const el of document.querySelectorAll<HTMLElement>('[data-testid="margin-notes"] .note')) {
    const cs = getComputedStyle(el);
    const b = box(el);
    const id = el.dataset.noteId ?? '';
    const shown = !!b && cs.visibility === 'visible' && cs.display !== 'none';
    if (!shown) hiddenIds.push(id);
    if (!b || cs.display === 'none') continue;
    const kind = el.dataset.noteKind ?? '';
    const fromAttr = el.getAttribute('data-from');
    const from = fromAttr === null ? null : Number(fromAttr);
    const lineAttr = el.getAttribute('data-line');
    let body: Element | null = el.querySelector('[data-testid="inspector-synopsis"]');
    if (!body) {
      let best = 0;
      for (const d of el.querySelectorAll('*')) {
        const own = [...d.childNodes].filter((n) => n.nodeType === 3).map((n) => n.textContent ?? '').join('').trim().length;
        if (own > best) {
          best = own;
          body = d;
        }
      }
    }
    const anchor = kind === 'footnote' ? anchorBox(id) : null;
    const leaderTarget = el.querySelector<HTMLElement>('[data-leader-target]');
    const lt = leaderTarget?.getBoundingClientRect();
    const leaderTargetY = lt && lt.height > 0 ? lt.top : null;
    (shown ? notes : hiddenNotes).push({
      id,
      kind,
      box: b,
      pinned: el.classList.contains('pinned'),
      hot: el.dataset.hot === 'true',
      source: el.getAttribute('data-source'),
      line: lineAttr === null ? null : Number(lineAttr),
      from,
      entry: el.getAttribute('data-entry-id'),
      anchorY: kind === 'synopsis' ? titleAnchorY : anchor ? anchor.middle : from !== null ? lineMiddle(from) : (anchorBox(id)?.middle ?? null),
      anchorTop: kind === 'synopsis' ? (title?.y ?? null) : anchor ? anchor.top : from !== null ? (lineBox(from)?.top ?? null) : (anchorBox(id)?.top ?? null),
      leaderTargetY,
      left: cs.left,
      transform: cs.transform,
      ink: colorOf(cs.getPropertyValue('--c').trim()),
      bodyColor: body ? getComputedStyle(body).color : null,
    });
  }
  const leaders: LeaderGeom[] = [];
  const svg = document.querySelector('[data-testid="margin-leaders"]');
  for (const path of svg ? svg.querySelectorAll<SVGPathElement>('path[data-note-id]') : []) {
    const m = path.getScreenCTM();
    const at = (d: number) => {
      const p = path.getPointAtLength(d);
      return m ? { x: p.x * m.a + p.y * m.c + m.e, y: p.x * m.b + p.y * m.d + m.f } : { x: p.x, y: p.y };
    };
    const id = path.dataset.noteId ?? '';
    const ps = getComputedStyle(path);
    const dot = svg!.querySelector<SVGCircleElement>(`circle[data-note-id="${CSS.escape(id)}"]`);
    let dotAt: Point | null = null;
    let dotR: number | null = null;
    if (dot) {
      const dm = dot.getScreenCTM();
      const ds = getComputedStyle(dot);
      const cx = parseFloat(ds.getPropertyValue('cx')) || dot.cx.baseVal.value;
      const cy = parseFloat(ds.getPropertyValue('cy')) || dot.cy.baseVal.value;
      dotAt = dm ? { x: cx * dm.a + cy * dm.c + dm.e, y: cx * dm.b + cy * dm.d + dm.f } : { x: cx, y: cy };
      dotR = parseFloat(ds.getPropertyValue('r'));
      if (!Number.isFinite(dotR)) dotR = dot.r.baseVal.value;
    }
    leaders.push({
      id,
      kind: (path.dataset.testid ?? '').replace(/-leader$/, ''),
      start: at(0),
      end: at(path.getTotalLength()),
      stroke: ps.stroke,
      strokeWidth: ps.strokeWidth,
      strokeOpacity: Number(ps.strokeOpacity),
      dot: dotAt,
      dotR,
      dotFill: dot ? getComputedStyle(dot).fill : null,
    });
  }
  return {
    notes,
    hiddenIds,
    hiddenNotes,
    leaders,
    title,
    titleAnchorY,
    columnRight: content ? content.getBoundingClientRect().right : 0,
    meter: box(document.querySelector('[data-testid="write-view"] [data-testid="target-meter"]')),
    scrollerBottom: document.querySelector('[data-testid="margin-notes"]')?.closest('.scroller')?.getBoundingClientRect().bottom ?? window.innerHeight,
    synopsisNote: box(document.querySelector('[data-testid="synopsis-note"]')),
    layer: box(document.querySelector('[data-testid="margin-notes"]')),
    inkColor,
  };
}

const NOTES_GEOMETRY_EXPR = `(${notesGeometryInPage.toString()})()`;

export async function notesGeometry(page: Page): Promise<NotesGeometry> {
  return page.evaluate(notesGeometryInPage);
}

export async function notesGeometryUnfolded(page: Page): Promise<NotesGeometry> {
  return page.evaluate<NotesGeometry>(`(() => {
    for (const a of document.getAnimations()) {
      const t = a.effect && a.effect.target;
      const note = t && t.closest && t.closest('[data-testid="synopsis-note"]');
      if (note && note !== t) a.finish();
    }
    return ${NOTES_GEOMETRY_EXPR};
  })()`);
}

export async function notesSettled(page: Page, timeout = 2000): Promise<void> {
  await page.waitForFunction(
    () =>
      document.getAnimations().every((a) => {
        const t = (a.effect as KeyframeEffect | null)?.target as Element | null;
        return a.playState !== 'running' || !t?.closest?.('[data-testid="margin-notes"], [data-testid="margin-leaders"], [data-testid="inspector"]');
      }),
    undefined,
    { timeout },
  );
  await frames(page, 2);
}

export async function frames(page: Page, n = 2): Promise<void> {
  await page.evaluate((k) => new Promise<void>((done) => {
    let left = k;
    const tick = () => (--left <= 0 ? done() : requestAnimationFrame(tick));
    requestAnimationFrame(tick);
  }), n);
}

export const noteOf = (g: NotesGeometry, kind: string): NoteGeom | undefined => g.notes.find((n) => n.kind === kind);
export const leaderOf = (g: NotesGeometry, id: string): LeaderGeom | undefined => g.leaders.find((l) => l.id === id);

type CmViewM5 = CmViewM4 & {
  state: CmViewM4['state'] & { doc: { line(n: number): { from: number; to: number; text: string }; lines: number; toString(): string } };
  contentDOM: HTMLElement;
};

async function edgesOfText(page: Page, text: string, nth = 0): Promise<{ from: { x: number; y: number }; to: { x: number; y: number } }> {
  return page.evaluate(
    ([t, n]) => {
      const el = document.querySelector('[data-testid="editor-host"] .cm-content') as (HTMLElement & { cmTile?: { root?: { view?: CmViewM5 } } }) | null;
      const view = el?.cmTile?.root?.view;
      if (!view) throw new Error('no editor view');
      const doc = view.state.sliceDoc();
      let at = -1;
      for (let i = 0; i <= (n as number); i++) at = doc.indexOf(t as string, at + 1);
      if (at < 0) throw new Error(`no #${n} "${t}"`);
      const a = view.coordsAtPos(at, 1);
      const b = view.coordsAtPos(at + (t as string).length, -1);
      if (!a || !b) throw new Error('not drawn');
      return { from: { x: a.left + 1, y: (a.top + a.bottom) / 2 }, to: { x: b.left - 1, y: (b.top + b.bottom) / 2 } };
    },
    [text, nth] as const,
  );
}

export async function selectByDrag(page: Page, text: string, nth = 0, opts: { release?: boolean } = {}): Promise<{ from: { x: number; y: number }; to: { x: number; y: number } }> {
  let e = await edgesOfText(page, text, nth);
  const edge = await page.evaluate(() => {
    const d = document.querySelector('[data-testid="write-view"]')?.getBoundingClientRect();
    return d ? { top: d.top, bottom: d.bottom } : { top: 0, bottom: window.innerHeight };
  });
  if (e.to.y > edge.bottom - Math.max(140, (edge.bottom - edge.top) * 0.16)) {
    await page.evaluate(
      ([t, n]) => {
        const el = document.querySelector('[data-testid="editor-host"] .cm-content') as (HTMLElement & { cmTile?: { root?: { view?: CmViewM5 } } }) | null;
        const view = el?.cmTile?.root?.view as unknown as { state: { sliceDoc(): string }; dispatch(t: unknown): void; constructor: { scrollIntoView(p: number, o: unknown): unknown } };
        const doc = view.state.sliceDoc();
        let at = -1;
        for (let i = 0; i <= (n as number); i++) at = doc.indexOf(t as string, at + 1);
        view.dispatch({ effects: view.constructor.scrollIntoView(at, { y: 'center' }) });
      },
      [text, nth] as const,
    );
    await frames(page, 2);
    e = await edgesOfText(page, text, nth);
  }
  await page.mouse.move(e.from.x, e.from.y);
  await page.mouse.down();
  await page.mouse.move(e.to.x, e.to.y, { steps: 5 });
  if (opts.release !== false) await page.mouse.up();
  return e;
}

export async function selectByShiftArrows(page: Page, n: number, key: 'ArrowRight' | 'ArrowLeft' = 'ArrowRight'): Promise<void> {
  for (let i = 0; i < n; i++) await page.keyboard.press(`Shift+${key}`);
}

export async function caretX(page: Page): Promise<number> {
  return page.evaluate(() => {
    const c = document.querySelector('[data-testid="editor-host"] .cm-cursor') as HTMLElement | null;
    return c ? c.getBoundingClientRect().left : NaN;
  });
}

export async function lineShown(page: Page): Promise<{ doc: string; shown: string }[]> {
  return page.evaluate(() => {
    const el = document.querySelector('[data-testid="editor-host"] .cm-content') as (HTMLElement & { cmTile?: { root?: { view?: { state: { doc: { lineAt(p: number): { text: string } } }; posAtDOM(n: Node): number } } } }) | null;
    const view = el?.cmTile?.root?.view;
    if (!view) throw new Error('no editor view');
    return [...document.querySelectorAll('[data-testid="editor-host"] .cm-line')].map((l) => ({
      doc: view.state.doc.lineAt(view.posAtDOM(l)).text,
      shown: l.textContent ?? '',
    }));
  });
}

export interface BubbleBox {
  left: number;
  right: number;
  top: number;
  bottom: number;
  centreX: number;
  width: number;
  height: number;
}

export async function bubbleBox(page: Page): Promise<BubbleBox | null> {
  return page.evaluate(() => {
    const b = document.querySelector('[data-testid="format-bubble"]') as HTMLElement | null;
    if (!b || !b.checkVisibility()) return null;
    const r = b.getBoundingClientRect();
    return { left: r.left, right: r.right, top: r.top, bottom: r.bottom, centreX: (r.left + r.right) / 2, width: r.width, height: r.height };
  });
}

export async function selectionRects(page: Page): Promise<{ from: number; to: number; first: { left: number; right: number; top: number; bottom: number }; last: { top: number; bottom: number }; centreX: number }> {
  return page.evaluate(() => {
    const el = document.querySelector('[data-testid="editor-host"] .cm-content') as (HTMLElement & { cmTile?: { root?: { view?: CmViewM5 } } }) | null;
    const view = el?.cmTile?.root?.view;
    if (!view) throw new Error('no editor view');
    const { from, to } = view.state.selection.main;
    const a = view.coordsAtPos(from, 1);
    const b = view.coordsAtPos(to, -1);
    if (!a || !b) throw new Error('selection not drawn');
    const firstLineEnd = view.state.doc.lineAt(from).to;
    const e = view.coordsAtPos(Math.min(to, firstLineEnd), -1) ?? b;
    const right = e.right;
    return {
      from,
      to,
      first: { left: a.left, right, top: a.top, bottom: a.bottom },
      last: { top: b.top, bottom: b.bottom },
      centreX: (a.left + right) / 2,
    };
  });
}

export async function countDispatches(page: Page): Promise<void> {
  await page.evaluate(() => {
    const el = document.querySelector('[data-testid="editor-host"] .cm-content') as (HTMLElement & { cmTile?: { root?: { view?: { dispatch: (...a: unknown[]) => void; __patched?: boolean } } } }) | null;
    const view = el?.cmTile?.root?.view;
    if (!view) throw new Error('no editor view');
    const w = window as unknown as { __dispatches: { userEvent: string | null; selection: boolean; changes: boolean }[] };
    w.__dispatches = [];
    if (view.__patched) return;
    view.__patched = true;
    const orig = view.dispatch.bind(view);
    view.dispatch = (...args: unknown[]) => {
      const a = args[0] as { userEvent?: string; selection?: unknown; changes?: unknown; annotations?: unknown } | undefined;
      const tr = a && typeof a === 'object' && 'state' in (a as object) ? null : a;
      w.__dispatches.push({ userEvent: tr?.userEvent ?? null, selection: !!tr?.selection, changes: !!tr?.changes });
      return orig(...args);
    };
  });
}

export async function dispatches(page: Page): Promise<{ userEvent: string | null; selection: boolean; changes: boolean }[]> {
  return page.evaluate(() => (window as unknown as { __dispatches?: { userEvent: string | null; selection: boolean; changes: boolean }[] }).__dispatches ?? []);
}

export async function openCompile(page: Page): Promise<Ui> {
  const u = ui(page);
  await u.compile.open.click();
  await expect(u.compile.sheet).toBeVisible();
  return u;
}

export async function sceneWith(page: Page, title: string, body: string, folder = 'Chapter 1: The Last Ferry'): Promise<Ui> {
  const u = ui(page);
  await page.evaluate(
    ([f, t, b]) => {
      const m = window.__kalemMock!;
      return m.externalAdd(m.findId(f)!, t, b);
    },
    [folder, title, body] as const,
  );
  await expect(u.node(title)).toBeVisible();
  await openScene(page, title);
  await setCaret(page, 0);
  await expect(u.editor).toBeFocused();
  return u;
}

export async function setFormattingMarks(page: Page, mode: 'active-line' | 'never'): Promise<void> {
  const u = ui(page);
  const wasOpen = await u.settingsSheet.isVisible();
  if (!wasOpen) await openWriting(page);
  await u.format.marksRadio(mode).scrollIntoViewIfNeeded();
  await u.format.marksRadio(mode).check();
  if (!wasOpen) {
    await page.keyboard.press('Escape');
    await expect(u.settingsSheet).toBeHidden();
  }
}

export function compileWalk(tree: BinderTree): { docs: string[]; excluded: number } {
  const docs: string[] = [];
  let excluded = 0;
  const walk = (n: BinderNode, skipped: boolean) => {
    const left = skipped || !n.compile;
    if (n.kind === 'folder') n.children.forEach((c) => walk(c, left));
    else if (left || n.doc_type === 'vn') excluded++;
    else docs.push(n.id);
  };
  tree.manuscript.children.forEach((c) => walk(c, false));
  return { docs, excluded };
}

export function folderOrder(tree: BinderTree): { id: string; depth: number; title: string }[] {
  const out: { id: string; depth: number; title: string }[] = [];
  const walk = (n: BinderNode, depth: number) => {
    for (const c of n.children) {
      if (c.kind !== 'folder') continue;
      out.push({ id: c.id, depth, title: c.title });
      walk(c, depth + 1);
    }
  };
  walk(tree.manuscript, 0);
  return out;
}

export async function openAnnotated(page: Page): Promise<Ui> {
  const u = await openSample(page);
  await openScene(page, 'Lanterns on the Water');
  await expect(u.editor).toBeVisible();
  await expect(u.review.highlight.first()).toBeVisible();
  await page.mouse.move(2, 2);
  return u;
}

export async function lineMiddleOfPos(page: Page, pos: number): Promise<number> {
  return page.evaluate((at) => {
    const el = document.querySelector('[data-testid="editor-host"] .cm-content') as (HTMLElement & { cmTile?: { root?: { view?: { coordsAtPos(p: number, s?: number): { top: number; bottom: number } | null; state: { doc: { length: number } } } } } }) | null;
    const view = el?.cmTile?.root?.view;
    if (!view) throw new Error('no editor view');
    const c = view.coordsAtPos(Math.min(at + 1, view.state.doc.length), -1) ?? view.coordsAtPos(at, 1);
    if (!c) throw new Error(`offset ${at} is not drawn`);
    return (c.top + c.bottom) / 2;
  }, pos);
}

export async function caretStops(page: Page, dir: 'right' | 'left', n: number): Promise<{ head: number; x: number }[]> {
  const out: { head: number; x: number }[] = [];
  for (let i = 0; i < n; i++) {
    await page.keyboard.press(dir === 'right' ? 'ArrowRight' : 'ArrowLeft');
    const sel = await cmSelection(page);
    await frames(page, 2);
    out.push({ head: sel.to === sel.from ? sel.from : sel.to, x: await caretX(page) });
  }
  return out;
}

export async function showResearch(page: Page): Promise<Ui> {
  const u = ui(page);
  await u.research.section.scrollIntoViewIfNeeded();
  await expect(u.research.section).toBeVisible();
  return u;
}

export async function openResearch(page: Page, title: string): Promise<Ui> {
  const u = ui(page);
  await showResearch(page);
  await u.research.row(title).first().click();
  return u;
}
