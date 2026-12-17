export type ShowPlace =
  | 'save-state'
  | 'contents'
  | 'contents-new'
  | 'trash'
  | 'format'
  | 'marks-setting'
  | 'language-packs'
  | 'corkboard'
  | 'status-chip'
  | 'codex'
  | 'names'
  | 'history'
  | 'conflicts'
  | 'snapshot'
  | 'plot'
  | 'plan'
  | 'timeline'
  | 'focus'
  | 'targets-setting'
  | 'research'
  | 'compile'
  | 'sync-settings'
  | 'sync-state'
  | 'publish-sheet'
  | 'settings-publish';

export interface ShowTarget {
  selector: string;
  needsProject: boolean;
  needsScene: boolean;
  focus: boolean;
  settingsPage?: 'general' | 'sync' | 'publish';
  focusSelector?: string;
}

export const SHOW_PLACES: Record<ShowPlace, ShowTarget> = {
  'save-state': { selector: '[data-testid="save-state"]', needsProject: true, needsScene: true, focus: false },
  contents: { selector: '[data-testid="binder-tree"]', needsProject: true, needsScene: false, focus: false },
  'contents-new': { selector: '[data-testid="new-scene"]', needsProject: true, needsScene: false, focus: true },
  trash: { selector: '[data-testid="binder-trash"]', needsProject: true, needsScene: false, focus: true },
  format: { selector: '[data-testid="format-menu-open"]', needsProject: true, needsScene: true, focus: true },
  'marks-setting': {
    selector: '[data-testid="settings-formatting-marks"]',
    needsProject: false,
    needsScene: false,
    focus: true,
    settingsPage: 'general',
    focusSelector: '[data-testid="settings-formatting-marks"] input:checked',
  },
  'language-packs': {
    selector: '[data-testid="settings-language-packs"]',
    needsProject: false,
    needsScene: false,
    focus: true,
    settingsPage: 'general',
    focusSelector: '[data-testid="settings-language-packs"] button, [data-testid="settings-language-packs"] input',
  },
  corkboard: { selector: '[data-testid="spine-board"]', needsProject: true, needsScene: false, focus: true },
  'status-chip': { selector: '[data-testid="status-chip"]', needsProject: true, needsScene: true, focus: true },
  codex: { selector: '[data-testid="codex-new"]', needsProject: true, needsScene: false, focus: true },
  names: { selector: '[data-testid="names-view"]', needsProject: true, needsScene: false, focus: false },
  history: { selector: '[data-testid="spine-history"]', needsProject: true, needsScene: false, focus: true },
  conflicts: { selector: '[data-testid="history-tab-conflicts"]', needsProject: true, needsScene: false, focus: true },
  snapshot: { selector: '[data-testid="snapshot-title"]', needsProject: true, needsScene: false, focus: true },
  plot: { selector: '[data-testid="spine-plot"]', needsProject: true, needsScene: false, focus: false },
  plan: { selector: '[data-testid="plan-view"]', needsProject: true, needsScene: false, focus: false },
  timeline: { selector: '[data-testid="timeline-view"]', needsProject: true, needsScene: false, focus: false },
  focus: { selector: '[data-testid="focus-toggle"]', needsProject: true, needsScene: false, focus: true },
  'targets-setting': { selector: '[data-testid="settings-project-target"]', needsProject: true, needsScene: false, focus: true, settingsPage: 'general' },
  research: { selector: '[data-testid="research-add"]', needsProject: true, needsScene: false, focus: true },
  compile: { selector: '[data-testid="compile-format"] input[data-format="docx"]', needsProject: true, needsScene: false, focus: true },
  'sync-settings': { selector: '#sync-settings-heading', needsProject: false, needsScene: false, focus: true, settingsPage: 'sync' },
  'sync-state': { selector: '[data-testid=sync-state]', needsProject: true, needsScene: false, focus: true },
  'publish-sheet': { selector: '[data-testid="publish-sheet"]', needsProject: true, needsScene: false, focus: true },
  'settings-publish': { selector: '[data-testid="settings-publish"]', needsProject: false, needsScene: false, focus: true, settingsPage: 'publish' },
};

export const SHOW_PLACE_NAMES: Record<Exclude<ShowPlace, 'sync-settings' | 'sync-state' | 'publish-sheet' | 'settings-publish'>, { en: string; id: string }> = {
  'save-state': { en: 'Save state', id: 'Status simpan' },
  contents: { en: 'Contents', id: 'Daftar Isi' },
  'contents-new': { en: 'New scene', id: 'Adegan baru' },
  trash: { en: 'Trash', id: 'Sampah' },
  format: { en: 'Format menu', id: 'Menu Format' },
  'marks-setting': { en: 'Formatting marks', id: 'Tanda format' },
  'language-packs': { en: 'Language packs', id: 'Paket bahasa' },
  corkboard: { en: 'Corkboard', id: 'Papan' },
  'status-chip': { en: 'Status chip', id: 'Chip status' },
  codex: { en: 'New Codex entry', id: 'Entri Kodeks baru' },
  names: { en: 'Name generator', id: 'Pembuat nama' },
  history: { en: 'History', id: 'Riwayat' },
  conflicts: { en: 'Conflicts', id: 'Konflik' },
  snapshot: { en: 'Take snapshot', id: 'Buat snapshot' },
  plot: { en: 'Plot', id: 'Alur' },
  plan: { en: 'Plan', id: 'Rencana' },
  timeline: { en: 'Timeline', id: 'Lini masa' },
  focus: { en: 'Focus mode', id: 'Mode fokus' },
  'targets-setting': { en: 'Project target', id: 'Target proyek' },
  research: { en: 'Research', id: 'Riset' },
  compile: { en: 'Compile', id: 'Kompilasi' },
};

export function isShowPlace(key: string): key is ShowPlace {
  return key in SHOW_PLACES;
}

export type CompactKind = 'phone' | 'tablet' | 'tablet-land' | null;

const MOBILE_NOT_YET_PLACES: ReadonlySet<ShowPlace> = new Set([
  'compile',
]);

export function isNotYetPlace(place: ShowPlace, compact: CompactKind): boolean {
  return compact !== null && MOBILE_NOT_YET_PLACES.has(place);
}

export function showTargetFor(place: ShowPlace, compact: CompactKind): ShowTarget {
  const base = SHOW_PLACES[place];
  if (!compact) return base;
  if (isNotYetPlace(place, compact)) {
    return { ...base, selector: '[data-testid="mobile-not-yet"]', focus: false, focusSelector: undefined };
  }
  if (compact === 'tablet-land') return base;
  if (place === 'focus') {
    return { ...base, needsScene: true };
  }
  if (place === 'format') {
    return { ...base, selector: '[data-testid="mobile-spine"]', focus: false, focusSelector: undefined };
  }
  if (compact === 'tablet' && place === 'corkboard') {
    return { ...base, selector: '[data-testid="view-tab-board"]', focus: true };
  }
  if (compact === 'tablet' && place === 'history') {
    return { ...base, selector: '[data-testid="view-tab-history"]', focus: true };
  }
  if (compact === 'tablet' && place === 'plot') {
    return { ...base, selector: '[data-testid="view-tab-plot"]', focus: false };
  }
  if (compact === 'phone' && place === 'corkboard') {
    return { ...base, selector: '[data-testid="corkboard"]', focus: false, focusSelector: undefined };
  }
  if (compact === 'phone' && place === 'history') {
    return { ...base, selector: '[data-testid="history-view"]', focus: false, focusSelector: undefined };
  }
  if (compact === 'phone' && place === 'plot') {
    return { ...base, selector: '[data-testid="plot-view"]', focus: false, focusSelector: undefined };
  }
  return base;
}
