import { GUIDE_CHAPTERS, TOPIC_NAMES } from '../lib/help/index';
import { stemFromTitle } from '../lib/naming';
import { openable } from '../lib/research/opens';
import { formatSheet, layoutStoryboard, parseStoryboard } from '../lib/storyboard/index';
import { localiseSample, type SampleLang } from './mock-sample-lang';
import type { ComicDocMeta } from '../lib/ipc/types/ComicDocMeta';
import type { ComicFormat } from '../lib/ipc/types/ComicFormat';
import type { PageSide } from '../lib/ipc/types/PageSide';
import type { PrevChapterEnd } from '../lib/ipc/types/PrevChapterEnd';
import type { ProjectTemplate } from '../lib/ipc/types/ProjectTemplate';
import type { PruneRoughsResult } from '../lib/ipc/types/PruneRoughsResult';
import type { RefreshApplyResult } from '../lib/ipc/types/RefreshApplyResult';
import type { RefreshDecision } from '../lib/ipc/types/RefreshDecision';
import type { RefreshScanPlan } from '../lib/ipc/types/RefreshScanPlan';
import type { RoughAttachInput } from '../lib/ipc/types/RoughAttachInput';
import type { RoughAttached } from '../lib/ipc/types/RoughAttached';
import type { ComicPdfOptions } from '../lib/ipc/types/ComicPdfOptions';
import type { ComicPdfResult } from '../lib/ipc/types/ComicPdfResult';
import type { SheetMode } from '../lib/ipc/types/SheetMode';
import type { StoryboardDefaults } from '../lib/ipc/types/StoryboardDefaults';
import type { UnusedRoughInfo } from '../lib/ipc/types/UnusedRoughInfo';
import type { CombineMode } from '../lib/ipc/types/CombineMode';
import type { DrawingExportOptions } from '../lib/ipc/types/DrawingExportOptions';
import type { DrawingExportResult } from '../lib/ipc/types/DrawingExportResult';
import type { DrawingShareResult } from '../lib/ipc/types/DrawingShareResult';
import type { SketchAspect } from '../lib/ipc/types/SketchAspect';
import type { SketchCreated } from '../lib/ipc/types/SketchCreated';
import type { SketchDoc } from '../lib/ipc/types/SketchDoc';
import type { SketchKind } from '../lib/ipc/types/SketchKind';
import type { SketchReadOutcome } from '../lib/ipc/types/SketchReadOutcome';
import type { SketchReadResult } from '../lib/ipc/types/SketchReadResult';
import type { SketchSaveResult } from '../lib/ipc/types/SketchSaveResult';
import type { SpreadSeed } from '../lib/ipc/types/SpreadSeed';
import type { BinderNode } from '../lib/ipc/types/BinderNode';
import type { CheckpointReason } from '../lib/ipc/types/CheckpointReason';
import type { Version } from '../lib/ipc/types/Version';
import type { ConflictDetail } from '../lib/ipc/types/ConflictDetail';
import type { ConflictResolved } from '../lib/ipc/types/ConflictResolved';
import type { ConflictSource } from '../lib/ipc/types/ConflictSource';
import type { DiffGranularity } from '../lib/ipc/types/DiffGranularity';
import type { DocChange } from '../lib/ipc/types/DocChange';
import type { HitRef } from '../lib/ipc/types/HitRef';
import type { HistoryLocation } from '../lib/ipc/types/HistoryLocation';
import type { ReplaceResult } from '../lib/ipc/types/ReplaceResult';
import type { Resolution } from '../lib/ipc/types/Resolution';
import type { RestoreResult } from '../lib/ipc/types/RestoreResult';
import type { SearchQuery } from '../lib/ipc/types/SearchQuery';
import type { SearchResults } from '../lib/ipc/types/SearchResults';
import type { SearchScope } from '../lib/ipc/types/SearchScope';
import type { StatsSeries } from '../lib/ipc/types/StatsSeries';
import type { TimerName } from '../lib/timers';
import type { SyncMockSeed } from './mock-sync';
import type { MockPublishDoc, MockPublishSeed } from './mock-publish';
import type { SystemFont } from '../lib/ipc/types/SystemFont';
import type { BinderTree } from '../lib/ipc/types/BinderTree';
import type { Collection } from '../lib/ipc/types/Collection';
import type { CollectionSaved } from '../lib/ipc/types/CollectionSaved';
import type { Counts } from '../lib/ipc/types/Counts';
import type { DocMeta } from '../lib/ipc/types/DocMeta';
import type { DocRead } from '../lib/ipc/types/DocRead';
import type { ErrorKind } from '../lib/ipc/types/ErrorKind';
import type { FieldDef } from '../lib/ipc/types/FieldDef';
import type { PlotConfig } from '../lib/ipc/types/PlotConfig';
import type { BookPatch } from '../lib/ipc/types/BookPatch';
import type { FamilyCreated } from '../lib/ipc/types/FamilyCreated';
import type { FamilyPlan } from '../lib/ipc/types/FamilyPlan';
import type { FamilyRelation } from '../lib/ipc/types/FamilyRelation';
import type { FamilyRequest } from '../lib/ipc/types/FamilyRequest';
import type { BoardData } from '../lib/ipc/types/BoardData';
import type { BoardEdge } from '../lib/ipc/types/BoardEdge';
import type { BoardInfo } from '../lib/ipc/types/BoardInfo';
import type { BoardNode } from '../lib/ipc/types/BoardNode';
import type { PlotlineDef } from '../lib/ipc/types/PlotlineDef';
import type { IpcError } from '../lib/ipc/types/IpcError';
import type { MetaPatch } from '../lib/ipc/types/MetaPatch';
import type { NodeKind } from '../lib/ipc/types/NodeKind';
import type { ProjectInfo } from '../lib/ipc/types/ProjectInfo';
import type { ConflictCompare } from '../lib/ipc/types/ConflictCompare';
import type { ConflictInfo } from '../lib/ipc/types/ConflictInfo';
import type { ConflictList } from '../lib/ipc/types/ConflictList';
import type { ConflictOrder } from '../lib/ipc/types/ConflictOrder';
import type { ConflictOutcome } from '../lib/ipc/types/ConflictOutcome';
import type { ProjectOpenContext } from '../lib/ipc/types/ProjectOpenContext';
import conflictOpenCases from '../../src-tauri/tests/fixtures/contract/conflict-open.json' with { type: 'json' };
import type { ProjectSnapshot } from '../lib/ipc/types/ProjectSnapshot';
import type { RecentProject } from '../lib/ipc/types/RecentProject';
import type { StartupOutcome } from '../lib/ipc/types/StartupOutcome';
import type { StartupProject } from '../lib/ipc/types/StartupProject';
import type { SmartQuery } from '../lib/ipc/types/SmartQuery';
import type { SessionMode } from '../lib/ipc/types/SessionMode';
import type { SessionStatus } from '../lib/ipc/types/SessionStatus';
import type { TagDef } from '../lib/ipc/types/TagDef';
import type { Targets } from '../lib/ipc/types/Targets';
import type { WriteResult } from '../lib/ipc/types/WriteResult';
import type { JsonValue } from '../lib/ipc/types/serde_json/JsonValue';
import type { CalendarConfig } from '../lib/ipc/types/CalendarConfig';
import type { DateInput } from '../lib/ipc/types/DateInput';
import type { TimelineCodexPatch } from '../lib/ipc/types/TimelineCodexPatch';
import type { TimelineEvent } from '../lib/ipc/types/TimelineEvent';
import type { TimelineEventPatch } from '../lib/ipc/types/TimelineEventPatch';
import type { TimelineScenePatch } from '../lib/ipc/types/TimelineScenePatch';
import type { TimelineSnapshot } from '../lib/ipc/types/TimelineSnapshot';
import { buildSnapshot, calendarOf, canonical as timelineCanonical, composeWhen, parseSortKey, parseWhen, patchedEvent, presets as calendarPresets, shiftEnd, sortKey, storedEvent, TimelineError, type MockTimelineState } from './mock-timeline';
import type { Alias } from '../lib/ipc/types/Alias';
import type { CodexCreated } from '../lib/ipc/types/CodexCreated';
import type { CodexEntry } from '../lib/ipc/types/CodexEntry';
import type { CodexKind } from '../lib/ipc/types/CodexKind';
import type { CodexPatch } from '../lib/ipc/types/CodexPatch';
import type { GeneratedName } from '../lib/ipc/types/GeneratedName';
import type { Ink } from '../lib/ipc/types/Ink';
import type { Mention } from '../lib/ipc/types/Mention';
import type { NameFilter } from '../lib/ipc/types/NameFilter';
import type { TemplateInfo } from '../lib/ipc/types/TemplateInfo';
import { COMMANDS, type CommandName } from '../lib/ipc/types/commands';
import { MockThemes, type MockThemeFileInit, type MockThemesDump, type RefusalMessages, type VibrancyMode } from './mock-themes';
import type { ReportDraft } from '../lib/ipc/types/ReportDraft';
import { MockReport } from './mock-report';
import { MockPacks, type MockPacksConfig, type MockPacksDump } from './mock-packs';
import type { PackId } from '../lib/ipc/types/PackId';
import { MockUpdate, type MockUpdateConfig, type MockUpdateDump } from './mock-update';
import { CONFLICT_ARRIVAL, CODEX_CHANGED, COLLECTIONS_CHANGED, EXTERNAL_CHANGE, MENTIONS_UPDATED, PACKS_CHANGED, PROJECT_RELOADED, RESEARCH_CHANGED, REVISIONS_CHANGED, SKETCH_SAVED, STYLE_CHANGED, SYNC_CONFLICT, TIMELINE_CHANGED, UPDATE_CHANGED } from '../lib/ipc/types/events';
import type { StyleReadResult } from '../lib/ipc/types/StyleReadResult';
import { cleanName, customId, isCustomId, nameProblem, pairOf, slugForName, templateKey } from '../lib/codex/kinds';
import type { CodexKindDef } from '../lib/ipc/types/CodexKindDef';
import type { CodexKindMade } from '../lib/ipc/types/CodexKindMade';
import type { CodexKindMove } from '../lib/ipc/types/CodexKindMove';
import type { CodexKindPatch } from '../lib/ipc/types/CodexKindPatch';
import {
  CODEX_KINDS,
  type MockKind,
  DOC_KEYS,
  MentionsIndex,
  entryPairs,
  compareEntries,
  compareTemplates,
  fillTemplate,
  flowValue,
  kindDir,
  kindOfPath,
  kindOfTrashedFrom,
  plain,
  readAliases,
  readEntry,
  readEntryName,
  readFamily,
  readPortrait,
  readPortraitFocus,
  readTemplate,
  readTint,
  renderEntry,
  templateFront,
  trashedFrom,
  type BuiltinTemplates,
  type CodexData,
} from './mock-codex';
import { generateNames, namesInfo, readShortlist, setShortlist, toggleShortlist, type NamesData } from './mock-names';
import { familyLinks, nativeOfParts, suggestFamily, type FamilyRulesData } from './mock-family';
import { appendFamilyLine, checkFamilyPlan, sharedFamilyTexts } from './mock-family-create';
import { cleanText } from '../lib/codex/patterns';
import { DOC_ORDER, ENTRY_ORDER, baseOf, patchFront, renderPairs, type RawFront } from './mock-front';
import {
  compileQuery,
  defaultQuery,
  normalizeQuery,
  liveCollections,
  readCollections,
  renderCollections,
  rustRegex,
  takenIds,
  type StoredCollection,
} from './mock-collections';
import { countBody } from './mock-counts';
import {
  RESERVED_FIELDS,
  checkFields,
  deriveFields,
  INKS,
  isObj,
  readFields,
  readPlotlines,
  readTags,
  renderFields,
  renderPlotlines,
  text,
  type FileField,
} from './mock-fields';
import {
  BUILTIN_TEMPLATES,
  carryOver,
  checkMetaPatch,
  plotSetText,
  plotlinesSetText,
  bookSetText,
  readPlot,
  setFieldsText,
  setTextEntry,
  withBeatField,
  withoutEntries,
  type BuiltinBeats,
} from './mock-plot';
import { flow, parseYaml, scalar } from './mock-yaml';
import {
  CONFLICTS_DIR,
  conflictName,
  detectConflict,
  fileKind,
  idInText,
  parseOwnCopy,
  splitFront,
} from './mock-conflicts';
import { diffTexts } from './mock-diff';
import {
  MockHistory,
  inSyncedFolder,
  iso,
  newHistory,
  seedVersion,
  type DocAt,
  type HistoryData,
  type HistoryHost,
  type ProjectState,
} from './mock-history';
import { planReplace, runSearch, type SearchableDoc } from './mock-search';
import { statsSeries } from './mock-stats';
import { scanDialect } from '../lib/editor/dialect/scan';
import { ANNOTATED_BODY, ANNOTATED_LONG_TITLE, annotateLong, TAGGED_APPLY_TITLE, TAGGED_BODY, TAGGED_OLDER } from './mock-annotated';
import { MOCKUP_BODY } from './mock-mockup-prose';
import {
  compileParts,
  insideProject,
  isAbsolutePath,
  normalizeCoverPath,
  readCompileConfig,
  validateConfig,
  walkTree,
  withCompileParts,
  writeCompileConfig,
  type WalkNode,
} from './mock-compile';
import type { CompileConfig } from '../lib/ipc/types/CompileConfig';
import type { CompilePreset } from '../lib/ipc/types/CompilePreset';
import type { CompileResult } from '../lib/ipc/types/CompileResult';
import type { CompileWarning } from '../lib/ipc/types/CompileWarning';
import { COMPILE_PROGRESS } from '../lib/ipc/types/events';
import { ASSETS_CHANGED, IMPORT_PROGRESS, OPEN_PROGRESS } from '../lib/ipc/types/events';
import { ASSETS_DIR, REFUSALS, assetFileName, relativeAsset, resolveAsset } from '../lib/assets';
import { IMPORT_REFUSALS } from '../lib/importRefusals';
import type { AssetAdded } from '../lib/ipc/types/AssetAdded';
import type { AssetInfo } from '../lib/ipc/types/AssetInfo';
import type { ImportKind } from '../lib/ipc/types/ImportKind';
import type { ImportReport } from '../lib/ipc/types/ImportReport';
import type { ImportResult } from '../lib/ipc/types/ImportResult';
import type { TrashDeleted } from '../lib/ipc/types/TrashDeleted';
import {
  MAX_ASSET_BYTES,
  MIME,
  decodeBase64,
  encodeBase64,
  hash12,
  hashOfName,
  imageSrcs,
  planAsset,
  refsOf,
  refusalOf,
  sniff,
  type MockAsset,
} from './mock-assets';
import { MOCK_IMAGES } from './mock-images';
import {
  IMPORT_REPORT_PATH,
  mockSourceKind,
  outlineNodes,
  reportText,
  tagsOf,
  type ImportContract,
  type Outline,
  type OutlineNode,
} from './mock-import';
import { subtreeIds } from './mock-trash';
import { ROUNDS_COMPARED, dropEvery, paragraphSet, revisionMarks, type MockRound } from './mock-revision';
import { LARGE_RESEARCH_BYTES, MAX_IMPORT_PATHS, MAX_RESEARCH_BYTES, adoptId, compareItems, extOf, kindOfPath as researchKind, refusal as researchRefusal, researchName, stemOf, stubBytes, utf8Text } from './mock-research';
import { clipExt, clipFileName, clipTitle, clipUrl, type ClipUrl, type MockWebPage } from './mock-webclip';
import { FERRY_PDF, INTERVIEW_DOCX } from './mock-research-files';
import type { ClipFailure } from '../lib/ipc/types/ClipFailure';
import type { ResearchAdded } from '../lib/ipc/types/ResearchAdded';
import type { ResearchCreated } from '../lib/ipc/types/ResearchCreated';
import type { ResearchItem } from '../lib/ipc/types/ResearchItem';
import type { ResearchListing } from '../lib/ipc/types/ResearchListing';
import type { ResearchRemoved } from '../lib/ipc/types/ResearchRemoved';
import type { ResearchSkip } from '../lib/ipc/types/ResearchSkip';
import type { RevisionEnded } from '../lib/ipc/types/RevisionEnded';
import type { RevisionMarks } from '../lib/ipc/types/RevisionMarks';
import type { RevisionStatus } from '../lib/ipc/types/RevisionStatus';
import type { WebClipResult } from '../lib/ipc/types/WebClipResult';
import type { Diff } from '../lib/ipc/types/Diff';
import type { DocxReviewApplyRequest } from '../lib/ipc/types/DocxReviewApplyRequest';
import type { CuttingCreateRequest } from '../lib/ipc/types/CuttingCreateRequest';
import type { CuttingDetail } from '../lib/ipc/types/CuttingDetail';
import type { MergeCompileChoice } from '../lib/ipc/types/MergeCompileChoice';
import type { MergeSeparator } from '../lib/ipc/types/MergeSeparator';
import type { WebCopyRequest } from '../lib/ipc/types/WebCopyRequest';
import type { SeriesPullRequest } from '../lib/ipc/types/SeriesPullRequest';
import type { SeriesRecord } from '../lib/ipc/types/SeriesRecord';
import {
  handleMockSeriesCommand,
  type MockSeriesHost,
  type MockSeriesProjectLike,
} from './mock-series';
import {
  mockCuttingCreate,
  mockCuttingDelete,
  mockCuttingRead,
  mockCuttingRename,
  mockCuttingRestore,
  mockCuttingsList,
  mockSceneSplit,
  mockScenesMerge,
  mockScenesMergePreview,
  mockSceneUndoLast,
  type MockCuttingStore,
  type MockSceneUndo,
} from './mock-batch4';
import {
  extraStringOf,
  mockDocxReviewApply,
  mockDocxReviewInspect,
  mockPdfPreview,
  mockWebCopyRender,
  validateAuthorNote,
  type StoredMockReview,
} from './mock-editorial';

export { countBody, RESERVED_FIELDS };

export interface MockNode {
  id: string;
  kind: NodeKind;
  title: string;
  name: string;
  parent: string | null;
  children: string[];
  label: string | null;
  status: string | null;
  synopsis: string | null;
  keywords: string[];
  target: number | null;
  meta: Record<string, JsonValue>;
  trashed_from: string | null;
  body: string;
  type: string | null;
  default_type: string | null;
  codex?: CodexData;
  extra?: [string, JsonValue][];
  raw?: RawFront;
  rust?: boolean;
  research?: boolean;
}

export interface MockResearchFile {
  b64: string;
  bytes: number;
  hash: string;
}

export interface MockProject {
  info: Omit<ProjectInfo, 'root'>;
  root: string;
  rootId: string;
  nodes: Map<string, MockNode>;
  trash: string[];
  conflicts: Map<string, string>;
  recovery: Map<string, string>;
  statsCsv: string | null;
  fieldsFile: FileField[] | null;
  collections: StoredCollection[] | null;
  collectionsBroken: string | null;
  otherStats: Record<string, string>;
  history: HistoryData | null;
  templates: Record<string, string> | null;
  shortlist: string | null;
  rustStyle?: boolean;
  yamlRaw?: string;
  yamlSig?: string;
  assets?: Record<string, MockAsset>;
  importReport?: string;
  revisions?: MockRound[];
  researchFiles?: Record<string, MockResearchFile>;
  aiFiles?: Record<string, string>;
  boards?: Record<string, string>;
  timeline?: MockTimelineState;
}

function fieldText(v: JsonValue | undefined): string | null {
  if (v === null || v === undefined) return null;
  const t = typeof v === 'string' ? v.trim() : Array.isArray(v) ? v.flatMap((x) => fieldText(x) ?? []).join('; ') : JSON.stringify(v);
  const one = t.split(/\s+/u).filter(Boolean).join(' ');
  return one || null;
}

export interface AiProjectView {
  id: string;
  root: string;
  title: string;
  logline: string;
  synopsis: string;
  scenes: { id: string; title: string; body: string; synopsis?: string | null }[];
  entries: { id: string; kind: string; title: string; aliases: string[]; summary: string; body: string; allAliases?: { text: string; disabled: boolean }[]; fields?: [string, string][]; link?: boolean }[];
  folders?: { id: string; title: string; synopsis: string | null; children: string[] }[];
  knownIds: Set<string>;
  mentionsOf(sceneId: string): string[];
  files: Record<string, string>;
}

export type ImportHold = 'writing' | number;

export interface ImportCall {
  kind: ImportKind;
  source: string;
  dest: string;
  lang: string;
  report: ImportReport;
}

export type CompileHold = 'read' | 'writing' | number;

export interface CompiledEntry {
  preset: CompilePreset;
  path: string;
  result: CompileResult;
  docIds: string[];
}

interface Bucket {
  minute: number;
  doc: string;
  chars: number;
  words: number;
}

const DUMP_VERSION = 6;

type LocalBinding = { projectId: string; binding: ProjectOpenContext['binding'] };

export interface MockDump {
  v: number;
  config: MockConfig;
  recents: RecentProject[];
  open: string | null;
  rootBindings?: [string, LocalBinding][];
  session: Session | null;
  idState: { s: number };
  clock: number;
  now: number;
  tzOffsetMin: number;
  projects: (Omit<MockProject, 'nodes' | 'conflicts' | 'recovery'> & {
    nodes: MockNode[];
    conflicts: [string, string][];
    recovery: [string, string][];
  })[];
  themes?: MockThemesDump;
  update?: MockUpdateDump;
  ai?: unknown;
  reopen?: MockReopen;
  openHeld?: boolean;
  packs?: MockPacksDump;
  sketches?: [string, string][];
  saveGeneration?: number;
  series?: SeriesRecord[];
}

interface Session {
  openedAt: number;
  sinceOpen: Counts;
  pending: Bucket[];
}

export type Emit = (event: string, payload: unknown) => void;

export interface ExternalMetaPatch {
  title?: string;
  status?: string | null;
  label?: string | null;
  synopsis?: string | null;
  keywords?: string[];
  target?: number | null;
  type?: string | null;
  meta?: Record<string, JsonValue | null>;
  compile?: boolean | null;
}

export interface CallRecord {
  cmd: string;
  args: unknown;
  ok: boolean;
}

export type SeedName = 'sample' | 'empty' | 'perf' | 'perf-large' | 'board' | 'contract' | 'series' | 'mockup' | 'illustrated' | 'annotated' | 'perf-annotated' | 'research' | 'revised' | 'perf-revised' | 'plot-empty' | 'plot' | 'plot-series' | 'plan-empty' | 'plan' | 'lore' | 'perf-lore' | 'ai-memory' | 'tagged' | 'timeline';

export const MOCKUP_SCENE = 'Lanterns on the Water';
export const MOCKUP_SYNOPSIS =
  'At the Obon lantern festival Mara waits for a ferry that stopped running years ago. Kai finds her. One lantern refuses to drift.';
export const MOCKUP_KEYWORDS = ['lanterns', 'reunion', 'omen'];
export const MOCKUP_META = { pov: 'Mara', story_date: '1989-08-14', location: 'Shiomi Harbour' };

export const ILLUSTRATED_CAPTION = 'Lanterns drifting on the harbour';
export const LANTERNS_ASSET = `${ASSETS_DIR}/${assetFileName('lanterns.png', hash12(decodeBase64(MOCK_IMAGES.lanterns.b64)!), 'png')}`;
export const MISSING_ASSET = `${ASSETS_DIR}/gone-000000000000.png`;

export interface MockConfig {
  seed?: SeedName;
  latencyMs?: number;
  tzOffsetMin?: number;
  settings?: Record<string, unknown>;
  historyLocation?: HistoryLocation | 'broken';
  oneDrive?: boolean;
  systemFonts?: SystemFont[];
  themeFiles?: MockThemeFileInit[];
  vibrancy?: VibrancyMode;
  update?: MockUpdateConfig;
  sampleLang?: SampleLang;
  reopenAtStart?: boolean;
  timers?: { run?: TimerName[]; hold?: TimerName[] };
  capabilities?: Partial<import('../lib/ipc').AppCapabilities>;
  sync?: SyncMockSeed;
  publish?: MockPublishSeed;
  packs?: MockPacksConfig;
}

export interface MockReopen {
  last: string | null;
  trying: string | null;
}

const MOCK_DEVICE = 'mock-device';
export const STATS_CSV = `.kalem/stats/${MOCK_DEVICE}.csv`;
export const STATS_HEADER = 'ts,doc_id,delta_chars,delta_words';
export const SHORTLIST = '.kalem/names-shortlist.yaml';
const MOCK_NOW_LOCAL = { y: 2026, mo: 10, d: 22, h: 21, mi: 14 };
export const SAMPLE_TODAY = { words: 216, chars: 1112 };
const SAMPLE_PROJECT_TARGET = 2000;

const MINUTE = 60_000;
const pad = (n: number, w = 2) => String(Math.abs(n)).padStart(w, '0');

export function isoLocal(ms: number, offsetMin: number): string {
  const d = new Date(ms + offsetMin * MINUTE);
  const off = `${offsetMin < 0 ? '-' : '+'}${pad(Math.trunc(offsetMin / 60))}:${pad(offsetMin % 60)}`;
  return (
    `${d.getUTCFullYear()}-${pad(d.getUTCMonth() + 1)}-${pad(d.getUTCDate())}` +
    `T${pad(d.getUTCHours())}:${pad(d.getUTCMinutes())}:${pad(d.getUTCSeconds())}${off}`
  );
}

function localMs(offsetMin: number, y: number, mo: number, d: number, h = 0, mi = 0): number {
  return Date.UTC(y, mo - 1, d, h, mi) - offsetMin * MINUTE;
}

const BASE32 = 'abcdefghijklmnopqrstuvwxyz234567';

function nextIdFrom(state: { s: number }): string {
  let out = '';
  for (let i = 0; i < 8; i++) {
    state.s = (Math.imul(state.s, 1664525) + 1013904223) >>> 0;
    out += BASE32[state.s >>> 27];
  }
  return out;
}

const hashEncoder = new TextEncoder();
let lastHashBody: string | null = null;
let lastHashValue = '';

export function hashBody(body: string): string {
  if (lastHashBody !== null && body === lastHashBody) return lastHashValue;
  const bytes = hashEncoder.encode(body);
  let h0 = 0x2325;
  let h1 = 0x8422;
  let h2 = 0x9ce4;
  let h3 = 0xcbf2;
  for (let i = 0; i < bytes.length; i++) {
    h0 ^= bytes[i];
    const t0 = h0 * 0x01b3;
    const t1 = h1 * 0x01b3 + (t0 >>> 16);
    const t2 = h2 * 0x01b3 + (t1 >>> 16) + ((h0 & 0xff) << 8);
    const t3 = h3 * 0x01b3 + (t2 >>> 16) + (h0 >>> 8) + ((h1 & 0xff) << 8);
    h0 = t0 & 0xffff;
    h1 = t1 & 0xffff;
    h2 = t2 & 0xffff;
    h3 = t3 & 0xffff;
  }
  const out =
    h3.toString(16).padStart(4, '0') +
    h2.toString(16).padStart(4, '0') +
    h1.toString(16).padStart(4, '0') +
    h0.toString(16).padStart(4, '0');
  lastHashBody = body;
  lastHashValue = out;
  return out;
}

export { stemFromTitle };

function safePart(s: string): string {
  return s.replace(/[^A-Za-z0-9_-]/g, '').slice(0, 32) || 'x';
}

const add = (a: Counts, b: Counts): Counts => ({ words: a.words + b.words, chars: a.chars + b.chars });
const clamp0 = (c: Counts): Counts => ({ words: Math.max(0, c.words), chars: Math.max(0, c.chars) });

const countCache = new Map<string, Counts>();
function countsOf(body: string): Counts {
  let c = countCache.get(body);
  if (!c) {
    c = countBody(body);
    if (countCache.size > 5000) countCache.clear();
    countCache.set(body, c);
  }
  return { ...c };
}

const yamlScalar = scalar;

const DEFAULT_STATUSES: TagDef[] = [
  { id: 'todo', name: null, color: 'nezumi' },
  { id: 'draft', name: null, color: 'ai' },
  { id: 'revised', name: null, color: 'fuji' },
  { id: 'done', name: null, color: 'koke' },
];
const DEFAULT_LABELS: TagDef[] = [
  { id: 'scene', name: null, color: 'nezumi' },
  { id: 'chapter', name: null, color: 'kuchiba' },
  { id: 'interlude', name: null, color: 'kaki' },
];

function err(kind: ErrorKind, message: string): IpcError {
  return { kind, message };
}

function clone<T>(v: T): T {
  return structuredClone(v);
}

const MUTATING = new Set([
  'node_create', 'node_move', 'node_rename', 'node_rename_file', 'node_trash', 'node_restore',
  'doc_write', 'doc_set_meta', 'targets_set', 'collection_save', 'collection_delete', 'fields_set',
  'codex_create', 'codex_set', 'codex_from_name', 'template_save', 'names_shortlist_set', 'names_shortlist_toggle',
  'compile_config_set', 'trash_delete', 'trash_empty', 'asset_add', 'asset_import',
  'revision_start', 'revision_end', 'research_import', 'research_add', 'research_note_create', 'research_remove', 'web_clip', 'web_clip_text',
  'family_create', 'codex_family_link', 'codex_family_unlink',
  'board_create', 'board_save', 'board_rename', 'board_delete',
  'timeline_calendar_set', 'timeline_event_create', 'timeline_event_update', 'timeline_event_delete', 'timeline_event_restore', 'timeline_scene_set', 'timeline_codex_set',
  'project_storyboard_set',
  'project_regenerate_id', 'series_pull_codex_entry', 'series_sync_open_book_meta',
]);

const NO_MENTIONS = new Set(['board_list', 'board_read', 'board_create', 'board_save', 'board_rename', 'board_delete', 'packs_status', 'pack_download', 'pack_cancel', 'pack_import', 'pack_remove', 'pack_wasm_bytes', 'pack_grammar_json', 'pack_dict_add', 'pack_dict_remove', 'pack_rule_ignore', 'pack_rule_restore', 'thesaurus_lookup', 'project_storyboard_set', 'storyboard_prev_chapter_end', 'storyboard_roughs_list', 'storyboard_attach_rough', 'storyboard_linked_folder_get', 'storyboard_pick_linked_folder', 'storyboard_clear_linked_folder', 'storyboard_scan_linked_folder', 'storyboard_scan_cancel', 'storyboard_apply_refresh', 'storyboard_commit_refresh', 'storyboard_unused_roughs', 'storyboard_prune_unused_roughs', 'storyboard_sheet_save', 'comic_export_pdf', 'storyboard_sketch_read', 'storyboard_sketch_create', 'storyboard_sketch_save', 'storyboard_sketch_keep_recovery', 'storyboard_sketch_combine', 'storyboard_sketch_resolve_live', 'storyboard_sketch_combine_recovery', 'storyboard_export_drawing_folder', 'storyboard_export_drawing_page', 'storyboard_share_drawing_page', 'quote_card_save', 'quote_card_share', 'report_details', 'report_send', 'update_status', 'update_settings_set', 'update_check', 'update_install', 'update_take_restart', 'family_suggest', 'themes_list', 'theme_import', 'theme_remove', 'window_vibrancy_set', 'pointer_show', 'names_info', 'names_generate', 'names_shortlist', 'names_shortlist_set', 'names_shortlist_toggle', 'fonts_list', 'regex_check', 'recent_projects', 'recent_remove', 'project_delete_preflight', 'project_delete_local', 'project_startup', 'project_startup_done', 'app_capabilities', 'series_list', 'series_overview', 'series_codex', 'series_codex_read', 'series_timeline', 'series_create', 'series_rename', 'series_delete', 'series_link_book', 'series_unlink_book', 'series_reorder_books', 'series_relocate_book', 'series_create_book']);

const CODEX_QUIET = new Set(['project_open', 'project_create', 'codex_list', 'codex_create', 'codex_set', 'codex_from_name', 'family_create', 'codex_family_link', 'codex_family_unlink']);

function granularity(g: unknown): DiffGranularity {
  if (g !== 'word' && g !== 'char') throw `invalid args \`granularity\`: ${JSON.stringify(g)}`;
  return g;
}

type StateFields = Pick<
  MockProject,
  'info' | 'rootId' | 'trash' | 'fieldsFile' | 'collections' | 'collectionsBroken' | 'statsCsv' | 'otherStats' | 'templates' | 'shortlist' | 'revisions' | 'researchFiles'
> & { nodes: MockNode[] };

export const SAMPLE_PROJECT_ID = (() => {
  const state = { s: 7 };
  nextIdFrom(state);
  return nextIdFrom(state);
})();
export const SAMPLE_ROOT = '/home/writer/kalem-projects/Kapal Lentera';
export const GUIDE_TIMELINE_SCENE = { en: 'The story in time', id: 'Cerita dalam waktu' } as const;
export const SAMPLE_TITLE = 'Kapal Lentera · The Lantern Ferry';
const SAMPLE_OPENED_AT = '2026-10-21T21:14:00+07:00';

interface SeedDoc {
  title: string;
  status?: string;
  label?: string;
  synopsis?: string;
  keywords?: string[];
  type?: string;
  body: string;
  meta?: Record<string, JsonValue>;
}
interface SeedFolder {
  title: string;
  label?: string;
  default_type?: string;
  children: (SeedDoc | SeedFolder)[];
}

const isFolder = (n: SeedDoc | SeedFolder): n is SeedFolder => 'children' in n;

interface FixtureNode {
  id: string;
  title: string;
  folder?: boolean;
  label?: string;
  status?: string;
  synopsis?: string;
  keywords?: string[];
  meta?: Record<string, unknown>;
  type?: string;
  default_type?: string;
  trashed_from?: string;
  body?: string;
  children?: FixtureNode[];
}

export interface Fixture {
  kalem_yaml: string;
  collections_yaml: string;
  manuscript: { id: string; title: string };
  tree: FixtureNode[];
  trash: FixtureNode[];
  codex?: { path: string; text: string }[];
}

const SAMPLE_LABELS: TagDef[] = [...DEFAULT_LABELS, { id: 'flashback', name: 'Flashback', color: 'fuji' }];

export const LANTERNS_BODY =
  '## The Harbour at Night\n\n' +
  'The harbour smelled of salt and kerosene. *Somewhere* out there, a bell.\n\n' +
  'Mara counted the lanterns: **seven**, then eight, then ~~nine~~ none. ' +
  'The map in her pocket was [Kai\'s old chart](https://example.com/chart "Kai\'s chart"), soft as cloth along the folds.\n\n' +
  '> Every light on the water is somebody waiting.\n\n' +
  '- a rope coiled on the pier\n' +
  '- a cup of cold tea\n' +
  '- her own reflection, broken\n\n' +
  '* * *\n\n' +
  'When the ferry horn sounded, she was already walking.\n';

const PLATFORM_P2 = 'The last ferry was a lantern on the water, small and patient. Behind her the kiosk shutters came down one by one';
const PLATFORM_BODY =
  'Rain drummed on the platform roof. Mara checked the timetable again, as if the ink might have changed.\n\n' +
  `${PLATFORM_P2}, and the smell of fried tofu drifted after the closing hour like a rumour.\n\n` +
  "She had written Kai's name on the back of her ticket. Not to remember it (she would never forget it) " +
  'but to have something to hold while she waited.\n\n' +
  '"He isn\'t coming," said the ticket clerk, not unkindly.\n\n' +
  '"I know," Mara said, and stayed.\n';
const TOKO_BODY_OLD =
  'Bel di atas pintu berbunyi pelan. Debu menari di cahaya sore, dan bau kertas tua menyambutnya seperti teman lama.\n\n' +
  '"Kamu pulang," kata Sumi tanpa menoleh.\n\n' +
  'Rak-rak pena masih tersusun menurut warna, persis seperti yang ayahnya suka. Mara menyentuh sebuah buku catatan ' +
  'bersampul biru. Halamannya kosong, tetapi terasa berat, seakan-akan menunggu sesuatu yang belum ditulis.\n';
const TOKO_BODY = TOKO_BODY_OLD + '\n"Aku cuma mampir," jawabnya.\n\n' + 'Sumi tertawa kecil. "Semua orang bilang begitu."\n';
const CAP_POS_OLDER = 'Surat itu tiba dengan cap pos dari kota yang tidak pernah ia kunjungi.\n';
const CAP_POS_OLD =
  CAP_POS_OLDER +
  '\nKai membolak-balik amplopnya di bawah lampu dapur. Tulisan tangannya miring ke kanan, terburu-buru, ' +
  'seperti seseorang yang menulis sambil berdiri di peron. Tidak ada nama pengirim. Hanya sebuah gambar kecil ' +
  'di sudut: perahu dengan satu lentera.\n';
const CAP_POS_BODY = CAP_POS_OLD + '\nIa tahu siapa yang menggambarnya.\n';

const PLATFORM_A = 'Rain on the platform roof. Mara checked the timetable.\n\nThe last ferry was a light on the water.\n';
const PLATFORM_B =
  'Rain drummed on the platform roof. Mara checked the timetable again.\n\n' +
  'The last ferry was a lantern on the water, small and patient.\n\n' +
  '"He isn\'t coming," said the clerk.\n';
const PLATFORM_C =
  'Rain drummed on the platform roof. Mara checked the timetable again.\n\n' +
  `${PLATFORM_P2}.\n\n` +
  "She had written Kai's name on her ticket.\n\n" +
  '"He isn\'t coming," said the clerk.\n\n' +
  '"I know," Mara said.\n';
const PLATFORM_D1 = PLATFORM_C.replace('again.', 'again, as if the ink might have changed.');
const PLATFORM_D2 = PLATFORM_D1.replace('her ticket.', 'her ticket. Not to remember it, but to have something to hold.');
const PLATFORM_D3 = PLATFORM_D2.replace('said the clerk.', 'said the ticket clerk, not unkindly.');
const PLATFORM_E = PLATFORM_BODY.replace(', and the smell of fried tofu drifted after the closing hour like a rumour', '').replace(
  ', and stayed.',
  '.',
);

export const SAMPLE_LAPTOP_CSV = 'laptop-2b9q.csv';
export const SAMPLE_SNAPSHOTS = ['First draft done', 'Before the rooftop rewrite'] as const;

interface HistoryStep {
  day: number;
  h: number;
  mi: number;
  kind: 'checkpoint' | 'snapshot';
  reason?: CheckpointReason;
  title?: string;
  bodies: Record<string, string>;
}

const OLD_OTHERS = { 'Toko Alat Tulis Kisaragi': TOKO_BODY_OLD, 'Cap Pos': CAP_POS_OLD, 'Lanterns on the Water': LANTERNS_BODY.replace(/\n\* \* \*\n[\s\S]*$/, '\n') };

const SAMPLE_HISTORY: HistoryStep[] = [
  { day: 4, h: 10, mi: 2, kind: 'checkpoint', reason: 'idle', bodies: { ...OLD_OTHERS, 'Cap Pos': CAP_POS_OLDER, 'Platform at Dusk': PLATFORM_A } },
  { day: 4, h: 10, mi: 41, kind: 'checkpoint', reason: 'idle', bodies: { ...OLD_OTHERS, 'Cap Pos': CAP_POS_OLDER, 'Platform at Dusk': PLATFORM_B } },
  { day: 3, h: 17, mi: 20, kind: 'snapshot', title: SAMPLE_SNAPSHOTS[0], bodies: { ...OLD_OTHERS, 'Cap Pos': CAP_POS_OLDER, 'Platform at Dusk': PLATFORM_C } },
  { day: 2, h: 9, mi: 12, kind: 'checkpoint', reason: 'interval', bodies: { ...OLD_OTHERS, 'Cap Pos': CAP_POS_OLDER, 'Platform at Dusk': PLATFORM_D1 } },
  { day: 2, h: 9, mi: 31, kind: 'checkpoint', reason: 'idle', bodies: { ...OLD_OTHERS, 'Cap Pos': CAP_POS_OLDER, 'Platform at Dusk': PLATFORM_D2 } },
  { day: 2, h: 11, mi: 5, kind: 'checkpoint', reason: 'idle', bodies: { ...OLD_OTHERS, 'Cap Pos': CAP_POS_OLDER, 'Platform at Dusk': PLATFORM_D3 } },
  { day: 2, h: 11, mi: 40, kind: 'checkpoint', reason: 'blur', bodies: { ...OLD_OTHERS, 'Platform at Dusk': PLATFORM_D3 } },
  { day: 1, h: 22, mi: 5, kind: 'snapshot', title: SAMPLE_SNAPSHOTS[1], bodies: { ...OLD_OTHERS, 'Platform at Dusk': PLATFORM_E } },
  { day: 1, h: 23, mi: 57, kind: 'checkpoint', reason: 'idle', bodies: { ...OLD_OTHERS, 'Lanterns on the Water': LANTERNS_BODY, 'Platform at Dusk': PLATFORM_E } },
  { day: 0, h: 8, mi: 9, kind: 'checkpoint', reason: 'idle', bodies: { 'Toko Alat Tulis Kisaragi': TOKO_BODY_OLD, 'Cap Pos': CAP_POS_OLD } },
  { day: 0, h: 13, mi: 46, kind: 'checkpoint', reason: 'idle', bodies: {} },
];

const SAMPLE_TREE: SeedFolder[] = [
  {
    title: 'Part One: Low Tide',
    children: [
      {
        title: 'Chapter 1: The Last Ferry',
        label: 'chapter',
        children: [
          {
            title: 'Platform at Dusk',
            status: 'done',
            synopsis: 'Mara waits for the last ferry. Kai never shows.',
            keywords: ['night', 'rain'],
            meta: {
              pov: 'Mara',
              location: 'Shiomi Harbour',
              story_date: '14 Aug 1989, dusk',
              story_sort: '1989-08-14T18',
              plotlines: ['main'],
              mood: 'Sendu',
              tension: 3,
              revised_on: '2026-10-20',
            },
            body: PLATFORM_BODY,
          },
          {
            title: 'Toko Alat Tulis Kisaragi',
            status: 'revised',
            synopsis: 'Mara membuka toko ayahnya untuk pertama kali.',
            keywords: ['toko', 'ayah'],
            meta: { pov: 'Mara', location: 'Toko Kisaragi', mood: 'Tenang' },
            body: TOKO_BODY,
          },
          {
            title: 'Lanterns on the Water',
            status: 'draft',
            label: 'interlude',
            synopsis: 'Mara counts the lanterns on the harbour and walks toward the ferry horn.',
            keywords: ['lanterns', 'night'],
            meta: { pov: 'Mara', story_date: '14 Aug 1989, night', location: 'Shiomi Harbour', plotlines: ['main'] },
            body: LANTERNS_BODY,
          },
        ],
      },
      {
        title: 'Bab 2: Surat Garam',
        label: 'chapter',
        children: [
          {
            title: 'Cap Pos',
            status: 'draft',
            label: 'flashback',
            synopsis: 'Kai menerima surat tanpa nama pengirim, hanya gambar perahu berlentera.',
            keywords: ['surat'],
            meta: { pov: 'Kai', location: 'Jakarta', mood: 'Tegang', plotlines: ['kai-letters'] },
            body: CAP_POS_BODY,
          },
          {
            title: 'Kai Returns',
            status: 'todo',
            synopsis: 'Kai comes back to Shiomi and goes straight to the harbour.',
            meta: { pov: 'Kai' },
            body: '',
          },
        ],
      },
    ],
  },
  { title: 'Part Two: Undertow', children: [] },
];

const SAMPLE_PLOTLINES: PlotlineDef[] = [
  { id: 'main', name: 'Main plot' },
  { id: 'kai-letters', name: "Kai's letters" },
];

const SAMPLE_FIELDS: FileField[] = [
  { key: 'pov', name: null, type: 'codex-ref', options: [], extra: { kind: 'character' } },
  { key: 'story_date', name: null, type: 'text', options: [], extra: {} },
  { key: 'story_sort', name: null, type: 'sort-key', options: [], extra: {} },
  { key: 'location', name: null, type: 'text', options: [], extra: {} },
  { key: 'plotlines', name: null, type: 'plotlines', options: [], extra: {} },
  { key: 'mood', name: 'Mood', type: 'choice', options: ['Tenang', 'Tegang', 'Sendu'], extra: {} },
  { key: 'tension', name: 'Tension', type: 'number', options: [], extra: {} },
  { key: 'revised_on', name: 'Revised on', type: 'date', options: [], extra: {} },
];

export const SAMPLE_COLLECTIONS = {
  manual: { id: 'needsrev', name: 'Needs revision', items: ['Cap Pos', 'Platform at Dusk'] },
  smart: { id: 'kaiscene', name: 'Scenes with Kai', query: { filters: { 'meta.pov': ['Kai'] } } },
} as const;

export const MOCK_SYSTEM_FONTS: SystemFont[] = [
  { family: 'Bitstream Charter', monospace: false },
  { family: 'DejaVu Sans', monospace: false },
  { family: 'DejaVu Sans Mono', monospace: true },
  { family: 'DejaVu Serif', monospace: false },
  { family: 'FreeSerif', monospace: false },
];

export const PLOT_EMPTY_ROOT = '/home/writer/kalem-projects/Hoshizora';
export const PLOT_EMPTY_TITLE = 'Hoshizora';
export const PLOT_LOGLINE = 'A woman waits for a ferry that stopped running, and the man who never came finds her.';
const PLOT_SYNOPSIS =
  'Mara comes home to Shiomi for Obon and waits on the pier. The ferry never runs, but Kai finds her there and the letters finally make sense.';
export const PLOT_PART_ONE_SYNOPSIS = 'Mara comes home to Shiomi for Obon.';
export const PLOT_CHAPTER_ONE_SYNOPSIS = 'The festival night; the ferry that never comes.';
export const PLOT_STUB = 'Letters in the Tide';
export const TIMELINE_FLASHBACK = 'The Last Crossing';
export const TIMELINE_BREAK_SCENE = 'Shinjuku Station';
const TIMELINE_LORE = 'The first lantern night';
export const PLOT_PLACEHOLDER = 'ph3chapr';
export const PLOT_STORY = { platform: '1989-08-14T18', lanterns: '1989-08-14T21', capPos: '1989-08-14T21', kai: '1989-08-15T06' };
const PLOT_SERIES_LINES: PlotlineDef[] = [
  { id: 'main', name: 'Main plot' },
  { id: 'kai-letters', name: "Kai's letters" },
  { id: 'harbour', name: 'The harbour' },
];

export const SERIES_PART = 'Part Four: The Long Series';
export const SERIES_CHAPTERS = 100;
export const SERIES_SCENES = 19;
export const SERIES_BIG_CHAPTER = 50;
export const SERIES_BIG_SCENES = 100;
export const SERIES_TOTAL = (SERIES_CHAPTERS - 1) * SERIES_SCENES + SERIES_BIG_SCENES;
export const seriesChapter = (c: number) => `Series Chapter ${c}`;
export const seriesScene = (c: number, i: number) => `Episode ${c}.${i}`;

export const BOARD_PART = 'Part Three: The Long Board';
export const BOARD_CHAPTERS = 10;
export const BOARD_SCENES = 20;

export interface SearchFixture {
  manuscript: { id: string; title: string };
  folders: { id: string; title: string }[];
  docs: { id: string; folder: string; title: string; synopsis: string | null; body: string }[];
  trash: { id: string; title: string; synopsis: string | null; body: string }[];
  collections_yaml: string;
}

export const CONTRACT_ROOT = '/home/writer/kalem-projects/Collections fixture';

export function longBody(targetBytes = 60_000): string {
  const en =
    'The ferry groaned against the pier while the lanterns swung in the wind, and Mara counted the seconds between each flash of the lighthouse. ';
  const id =
    'Angin laut membawa bau garam dan minyak tanah, dan Kai menulis surat yang tidak pernah ia kirimkan kepada siapa pun. ';
  const paras: string[] = [];
  let size = 0;
  for (let i = 0; size < targetBytes; i++) {
    const p = (i % 2 ? id : en).repeat(3).trim() + (i % 7 === 0 ? ' **Bold** and _soft_ words.' : '');
    paras.push(p);
    size += new TextEncoder().encode(p).length + 2;
  }
  return paras.join('\n\n') + '\n';
}

export const PERF_DOC_TITLE = 'Long Draft (60 KB)';
export const PERF_LARGE_TITLE = 'Long Draft (300 KB)';

const LORE_FEST_ALIAS = 'paper lanterns';
const LORE_FERRY_ALIAS = 'last ferry';
export const PERF_LORE_COUNT = 100;
const perfLoreTitle = (i: number) => `Edict ${String(i + 1).padStart(3, '0')}`;

function perfLoreBody(): string {
  const paras = longBody(52_000).trimEnd().split('\n\n');
  const lorePara = (t: string) => `${t} was read aloud. Nobody said ${t} twice. By dusk ${t} was forgotten.`;
  const out: string[] = [];
  let lore = 0;
  paras.forEach((para, i) => {
    out.push(para);
    while (lore < PERF_LORE_COUNT && ((i + 1) * PERF_LORE_COUNT) / paras.length >= lore + 1) out.push(lorePara(perfLoreTitle(lore++)));
  });
  while (lore < PERF_LORE_COUNT) out.push(lorePara(perfLoreTitle(lore++)));
  return out.join('\n\n') + '\n';
}

export interface MockResources {
  templates: BuiltinTemplates;
  names: NamesData;
  beats?: BuiltinBeats;
  family?: FamilyRulesData;
}

export interface SeedEntry {
  id: string;
  kind: CodexKind;
  title: string;
  aliases: (string | Partial<Alias> & { text: string })[];
  summary?: string;
  tint?: Ink;
  meta?: Record<string, JsonValue>;
  body?: string;
  link?: boolean;
  family?: { relation: string; of: string }[];
}

export const SAMPLE_CODEX: SeedEntry[] = [
  {
    id: 'maraksrg',
    kind: 'character',
    title: 'Mara Kisaragi',
    aliases: ['Mara', { text: 'Kisaragi', case: 'sensitive', disabled: true }],
    summary: 'Sumi\u2019s granddaughter. Back in Shiomi for the first time in eleven years.',
    meta: { age: '34', occupation: 'Illustrator', origin: 'Shiomi', role: 'Protagonist' },
    body: '## Appearance\n\nInk on her fingers, always. Wears her grandmother\u2019s cardigan in every weather.\n\n## Background\n\nLeft for the city at twenty-three. Came back for the funeral and stayed for the shop.\n',
  },
  {
    id: 'kaiasano',
    kind: 'character',
    title: 'Kai Asano',
    aliases: ['Kai'],
    summary: 'Mara\u2019s childhood friend; left Shiomi in 1978.',
    meta: { age: '35', occupation: 'Ferry mechanic', origin: 'Shiomi', role: '' },
    body: '## Background\n\nLeft Shiomi Harbour on the last ferry anyone remembers. Writes letters he never sends.\n',
  },
  {
    id: 'sumiksrg',
    kind: 'character',
    title: 'Sumi Kisaragi',
    aliases: ['Sumi', 'Nenek Sumi'],
    summary: 'Mara\u2019s grandmother. Kept the stationery shop; carried the brass lantern every Obon.',
    meta: { age: '81', occupation: 'Shopkeeper', origin: 'Shiomi', role: '' },
    body: '## Personality\n\nLaughs at her own jokes before the end. Never throws away a pen.\n',
  },
  {
    id: 'tokiofry',
    kind: 'character',
    title: 'Tokio',
    aliases: ['the ferryman'],
    summary: 'The ferryman. Remembers every crossing, reliably or not.',
    meta: { age: '', occupation: 'Ferryman', origin: '', role: '' },
    body: '',
  },
  {
    id: 'shiomihb',
    kind: 'place',
    title: 'Shiomi Harbour',
    aliases: ['Shiomi'],
    summary: 'Small fishing harbour; the lantern festival launches from the shrine steps.',
    meta: { era: '1989', region: 'Seto Inland Sea', setting: 'Harbour town' },
    body: '## Description\n\nA breakwater, a shrine, a ticket office that hasn\u2019t sold a ticket in years.\n',
  },
  {
    id: 'ksrgstat',
    kind: 'place',
    title: 'Kisaragi Stationery',
    aliases: ['Toko Alat Tulis Kisaragi'],
    summary: 'Sumi\u2019s shop by the station. Gum machine outside.',
    meta: { era: '', region: '', setting: 'Shop' },
    body: '',
  },
  {
    id: 'brasslnt',
    kind: 'item',
    title: 'The Brass Lantern',
    aliases: ['brass lantern', { text: 'lentera', case: 'insensitive' }],
    summary: 'Sumi\u2019s Obon lantern. Not lit since the funeral.',
    meta: { origin: 'Shiomi', owner: 'Sumi Kisaragi' },
    body: '',
  },
];

export const PERF_CODEX_SIZE = 200;
const PERF_CODEX_HITS: SeedEntry[] = [
  { id: 'pfferry1', kind: 'item', title: 'The Night Ferry', aliases: ['ferry'] },
  { id: 'pfpier01', kind: 'place', title: 'The Old Pier', aliases: ['pier'] },
  { id: 'pflight1', kind: 'place', title: 'Lighthouse Point', aliases: ['lighthouse'] },
  { id: 'pfsurat1', kind: 'item', title: 'Surat Kai', aliases: ['surat'] },
  { id: 'pfgaram1', kind: 'item', title: 'Garam Laut', aliases: ['garam'] },
];

export class MockBackend {
  readonly projects = new Map<string, MockProject>();
  recents: RecentProject[] = [];
  private deleteTokens = new Map<string, { path: string; title: string }>();
  reopen: MockReopen = { last: null, trying: null };
  open: MockProject | null = null;
  calls: CallRecord[] = [];
  latencyMs = 0;

  busyWrites = 0;
  conflictNext = false;
  busyReads = 0;
  failures: { cmd: string; error: IpcError }[] = [];
  dialogResults: (string | string[] | null)[] = [];
  compiled: CompiledEntry[] = [];
  revealed: string[] = [];
  private compileHolds = new Set<CompileHold>();
  private compileRelease: (() => void) | null = null;
  private compileJob = 0;
  private assetHeld = false;
  private assetRelease: (() => void) | null = null;
  private hostFiles = new Map<string, { b64: string; large: boolean }>();
  private importHolds = new Set<ImportHold>();
  private importRelease: (() => void) | null = null;
  private importJob = 0;
  private importCalls: ImportCall[] = [];
  private openHeld = false;
  private nextOpen = 0;
  private saveGeneration = 0;
  private conflictSequence = 0;
  private guardedConflicts = new Set<string>();
  openContext: ProjectOpenContext | null = null;
  private rootBindings = new Map<string, LocalBinding>();
  syncOpenBinding?: (root: string, projectId: string) => ProjectOpenContext['binding'];
  private conflictFixtureSeen = new Set<MockProject>();
  private heldFolderFiles = new WeakMap<MockProject, Set<string>>();
  private unsafeConflictTarget = false;

  holdMissingFolderFile(path: string): void {
    const p = this.need();
    const held = this.heldFolderFiles.get(p) ?? new Set<string>();
    held.add(path);
    this.heldFolderFiles.set(p, held);
  }

  makeConflictTargetUnsafe(): void { this.unsafeConflictTarget = true; }
  private openRelease: ((fail: boolean) => void) | null = null;
  private unheld = new Map<string, string[]>();
  private storyboardLinkedFolders = new Map<string, string>();
  private storyboardRefreshRecords = new Map<string, Map<string, { assetPath: string; sourceB64: string; width: number; height: number }>>();
  private storyboardScans = new Map<string, { docId: string; folder: string; entries: Array<{ fileName: string; path: string; b64: string; width: number; height: number; targetBlockIndex: number | null }> }>();
  private storyboardPendingTokens = new Map<string, { docId: string; folder: string; records: Map<string, { assetPath: string; sourceB64: string; width: number; height: number }> }>();
  private storyboardRoughMtimes = new Map<string, number>();
  private docxReviews = new Map<string, StoredMockReview>();
  private docxReviewSeq = 0;
  private cuttingsByProject = new WeakMap<MockProject, MockCuttingStore>();
  private sceneUndoByProject = new WeakMap<MockProject, MockSceneUndo | null>();
  private storyboardRoughArchive = new Map<string, MockAsset>();

  private cuttingsOf(p: MockProject): MockCuttingStore {
    let store = this.cuttingsByProject.get(p);
    if (!store) {
      store = { items: new Map(), seq: 0 };
      this.cuttingsByProject.set(p, store);
    }
    return store;
  }

  hostFileText(path: string): string | null {
    const f = this.hostFiles.get(path);
    if (!f) return null;
    const bytes = decodeBase64(f.b64);
    return bytes ? new TextDecoder().decode(bytes) : null;
  }

  tzOffsetMin = 0;
  now = 0;
  session: Session | null = null;
  onChange: () => void = () => {};
  systemFonts: SystemFont[] = MOCK_SYSTEM_FONTS;
  themes = new MockThemes();
  update = new MockUpdate();
  report = new MockReport(() => ({ version: this.update.version, flavour: this.update.flavour }));
  packs = new MockPacks((s) => this.emit(PACKS_CHANGED, s));
  aiState: unknown = null;
  private onResetHook: ((config: MockConfig) => void) | null = null;
  writeFault: { at: number; kind: ErrorKind } | null = null;
  private writes = 0;
  private hist!: MockHistory;

  private idState = { s: 7 };
  private clock = Date.parse('2026-10-22T09:00:00+07:00');
  private config: MockConfig = {};

  constructor(
    private emit: Emit = () => {},
    config: MockConfig = {},
    private fixtures: { contract?: Fixture; resources?: MockResources; imports?: ImportContract; themes?: RefusalMessages } = {},
  ) {
    this.themes = new MockThemes(fixtures.themes);
    this.reset(config);
  }

  private mentionsIndex: MentionsIndex | null = null;
  private codexSeen: string | null = null;
  private seriesRecords: SeriesRecord[] = [];

  reset(config: MockConfig = {}): void {
    this.config = config;
    this.seriesRecords = [];
    this.reopen = { last: null, trying: null };
    this.projects.clear();
    this.open = null;
    this.openContext = null;
    this.conflictFixtureSeen.clear();
    this.rootBindings.clear();
    this.session = null;
    this.codexSeen = null;
    this.calls = [];
    this.plotLog = [];
    this.familyLog = [];
    this.familyWrites = [];
    this.busyWrites = 0;
    this.conflictNext = false;
    this.busyReads = 0;
    this.failures = [];
    this.dialogResults = [];
    this.storyboardLinkedFolders.clear();
    this.storyboardRefreshRecords.clear();
    this.storyboardScans.clear();
    this.storyboardPendingTokens.clear();
    this.storyboardRoughMtimes.clear();
    this.storyboardRoughArchive.clear();
    this.compiled = [];
    this.revealed = [];
    this.compileHolds.clear();
    this.compileRelease?.();
    this.compileRelease = null;
    this.assetHeld = false;
    this.assetRelease?.();
    this.assetRelease = null;
    this.hostFiles.clear();
    this.importHolds.clear();
    this.importRelease?.();
    this.importRelease = null;
    this.openHeld = false;
    this.openRelease?.(false);
    this.openRelease = null;
    this.importJob = 0;
    this.importCalls = [];
    this.marksLog = [];
    this.marksHeld = false;
    this.marksWaiters.splice(0).forEach((r) => r());
    this.webPages.clear();
    this.clipLog = [];
    this.clipHeld = false;
    this.clipWaiters.splice(0).forEach((w) => w.resolve());
    this.hostResearch.clear();
    this.writeFault = null;
    this.aiState = null;
    this.sketchStore.clear();
    this.saveGeneration = 0;
    this.hist = new MockHistory(this.historyHost());
    this.idState = { s: 7 };
    this.latencyMs = config.latencyMs ?? 0;
    this.systemFonts = clone(config.systemFonts ?? MOCK_SYSTEM_FONTS);
    this.themes.reset(clone(config.themeFiles ?? []), config.vibrancy ?? 'none');
    this.#newUpdate(config.update);
    this.report = new MockReport(() => ({ version: this.update.version, flavour: this.update.flavour }));
    this.packs.reset(config.packs);
    const { y, mo, d, h, mi } = MOCK_NOW_LOCAL;
    const guess = Date.UTC(y, mo - 1, d, h, mi);
    this.tzOffsetMin = config.tzOffsetMin ?? -new Date(guess).getTimezoneOffset();
    this.now = localMs(this.tzOffsetMin, y, mo, d, h, mi);
    const seed = config.seed ?? 'sample';
    const mockup = seed === 'mockup' || seed === 'illustrated' || seed === 'annotated' || seed === 'research' || seed === 'revised' || seed === 'plot' || seed === 'plan' || seed === 'lore' || seed === 'ai-memory' || seed === 'tagged' || seed === 'timeline';
    const p = this.seedSample(mockup, seed === 'illustrated', seed === 'annotated' || seed === 'tagged');
    if (seed === 'tagged') this.seedTagged(p);
    if (seed === 'perf' || seed === 'perf-large' || seed === 'perf-annotated' || seed === 'perf-revised' || seed === 'perf-lore') {
      const ch1 = p.nodes.get(p.nodes.get(p.rootId)!.children[0])!.children[0];
      this.addNode(p, ch1, 'doc', PERF_DOC_TITLE, null, { body: seed === 'perf-lore' ? perfLoreBody() : longBody(), status: 'draft' });
      if (seed === 'perf-large') this.addNode(p, ch1, 'doc', PERF_LARGE_TITLE, null, { body: longBody(300_000), status: 'draft' });
      if (seed === 'perf-annotated') this.addNode(p, ch1, 'doc', ANNOTATED_LONG_TITLE, null, { body: annotateLong(longBody()), status: 'draft' });
      this.seedPerfCodex(p);
      if (seed === 'perf-lore') this.seedPerfLore(p);
    }
    if (seed === 'board') this.seedBoard(p);
    if (seed === 'series') this.seedSeries(p);
    if (seed === 'timeline') {
      this.seedPlot(p);
      this.seedTimeline(p);
    }
    if (seed === 'plot' || seed === 'plan') {
      this.seedPlot(p);
      if (seed === 'plan') this.seedPlan(p);
      for (const n of p.nodes.values()) n.rust = true;
      const last = p.history?.versions[p.history.versions.length - 1];
      if (last) last.state = clone(this.stateOf(p)) as unknown as ProjectState;
    }
    if (seed === 'plot-series') {
      this.seedSeries(p);
      this.seedPlotSeries(p);
      for (const n of p.nodes.values()) n.rust = true;
    }
    if (seed === 'lore' || seed === 'perf-lore') {
      if (seed === 'lore') this.seedLore(p);
      const last = p.history?.versions[p.history.versions.length - 1];
      if (last) last.state = clone(this.stateOf(p)) as unknown as ProjectState;
    }
    if (seed === 'ai-memory') {
      const crlf = [...p.nodes.values()].find((n) => n.title === 'Toko Alat Tulis Kisaragi');
      if (crlf) crlf.body = crlf.body.replace(/\r?\n/g, '\r\n');
      const last = p.history?.versions[p.history.versions.length - 1];
      if (last) last.state = clone(this.stateOf(p)) as unknown as ProjectState;
    }
    if (seed === 'research' || seed === 'revised') this.seedResearch(p);
    if (seed === 'revised') this.seedRevised(p);
    if (seed === 'perf-revised') this.seedPerfRevised(p);
    if (seed === 'research' || seed === 'revised' || seed === 'perf-revised') {
      const last = p.history?.versions[p.history.versions.length - 1];
      if (last) last.state = clone(this.stateOf(p)) as unknown as ProjectState;
    }
    this.recents = seed === 'empty' ? [] : [{ path: SAMPLE_ROOT, title: SAMPLE_TITLE, opened_at: SAMPLE_OPENED_AT, deletable: false }];
    if (seed === 'plot-empty' || seed === 'plan-empty') {
      this.projects.clear();
      const e = this.newProject(PLOT_EMPTY_ROOT, PLOT_EMPTY_TITLE);
      e.rustStyle = true;
      e.nodes.get(e.rootId)!.rust = true;
      this.recents = [{ path: PLOT_EMPTY_ROOT, title: e.info.title, opened_at: SAMPLE_OPENED_AT, deletable: false }];
    }
    if (seed === 'contract') {
      if (!this.fixtures.contract) throw new Error('the contract seed needs fixtures.contract (collections.json)');
      const f = this.seedFixture(this.fixtures.contract, CONTRACT_ROOT);
      this.recents.unshift({ path: CONTRACT_ROOT, title: f.info.title, opened_at: SAMPLE_OPENED_AT, deletable: false });
    }
    if (config.sampleLang) localiseSample(this.projects.values(), this.recents, config.sampleLang);
    this.onResetHook?.(config);
  }

  setResetHook(fn: (config: MockConfig) => void): void {
    this.onResetHook = fn;
    fn(this.config);
  }

  aiView(): AiProjectView | null {
    const p = this.open;
    if (!p) return null;
    const entries = this.liveEntries(p).map((n) => ({
      id: n.id,
      kind: customId(n.codex!.kind) ?? n.codex!.kind,
      title: n.title,
      aliases: n.codex!.aliases.filter((a) => !a.disabled).map((a) => a.text),
      summary: n.codex!.summary ?? '',
      body: n.body,
      allAliases: n.codex!.aliases.map((a) => ({ text: a.text, disabled: !!a.disabled })),
      fields: Object.keys(n.meta ?? {})
        .sort()
        .flatMap((k) => {
          const t = fieldText(n.meta[k]);
          return t === null ? [] : [[k, t] as [string, string]];
        }),
      link: n.codex!.link !== false,
    }));
    const folders: NonNullable<AiProjectView['folders']> = [];
    const walk = (id: string) => {
      const f = p.nodes.get(id);
      if (!f || f.kind !== 'folder') return;
      folders.push({ id: f.id, title: f.title, synopsis: f.synopsis ?? null, children: [...f.children] });
      f.children.forEach(walk);
    };
    walk(p.rootId);
    const idx = this.mentionsOf(p);
    return {
      id: p.info.id,
      root: p.root,
      title: p.info.title,
      logline: p.info.logline ?? '',
      synopsis: p.info.synopsis ?? '',
      scenes: this.manuscriptDocs(p).map((n) => ({ id: n.id, title: n.title, body: n.body, synopsis: n.synopsis ?? null })),
      entries,
      folders,
      knownIds: new Set(p.nodes.keys()),
      mentionsOf: (sceneId) => [...idx.entriesIn(sceneId)],
      files: (p.aiFiles ??= {}),
    };
  }

  publishDocs(): MockPublishDoc[] {
    if (!this.open) return [];
    return this.manuscriptDocs(this.open).map((n) => ({
      id: n.id,
      title: n.title,
      body: n.body,
      docType: (n.type ?? null) as MockPublishDoc['docType'],
      compile: n.meta.compile !== false,
    }));
  }

  private nextId(): string {
    return nextIdFrom(this.idState);
  }

  dump(): MockDump {
    return clone({
      v: DUMP_VERSION,
      config: this.config,
      recents: this.recents,
      open: this.open?.root ?? null,
      rootBindings: [...this.rootBindings],
      session: this.session,
      idState: this.idState,
      clock: this.clock,
      now: this.now,
      tzOffsetMin: this.tzOffsetMin,
      projects: [...this.projects.values()].map((p) => ({
        ...p,
        nodes: [...p.nodes.values()],
        conflicts: [...p.conflicts],
        recovery: [...p.recovery],
      })),
      themes: this.themes.dump(),
      ai: this.aiState,
      update: this.update.dump(),
      reopen: this.reopen,
      openHeld: this.openHeld,
      packs: this.packs.dump(),
      sketches: [...this.sketchStore],
      saveGeneration: this.saveGeneration,
      series: this.seriesRecords,
    });
  }

  restore(d: MockDump, config: MockConfig = {}): boolean {
    if (d?.v !== DUMP_VERSION || (d.config.seed ?? 'sample') !== (config.seed ?? 'sample')) return false;
    this.reset(config);
    this.projects.clear();
    for (const p of d.projects) {
      this.projects.set(p.root, {
        ...p,
        nodes: new Map(p.nodes.map((n) => [n.id, n])),
        conflicts: new Map(p.conflicts),
        recovery: new Map(p.recovery),
      });
    }
    this.recents = d.recents;
    this.rootBindings = new Map(d.rootBindings);
    this.open = d.open ? (this.projects.get(d.open) ?? null) : null;
    if (this.open) this.startOpenContext(this.open);
    this.session = this.open ? d.session : null;
    this.idState = d.idState;
    this.clock = d.clock;
    this.now = d.now;
    this.tzOffsetMin = config.tzOffsetMin ?? d.tzOffsetMin;
    if (d.themes) this.themes.restore(d.themes);
    this.aiState = d.ai ?? null;
    if (d.update) this.#newUpdate(config.update, d.update);
    this.reopen = d.reopen ?? { last: null, trying: null };
    this.openHeld = d.openHeld ?? false;
    if (d.packs) this.packs.restore(d.packs);
    this.sketchStore = new Map(d.sketches ?? []);
    this.saveGeneration = d.saveGeneration ?? 0;
    this.seriesRecords = clone(d.series ?? []);
    return true;
  }

  private async updateInstall(): Promise<unknown> {
    const reopen = this.open?.root ?? null;
    const status = this.update.install(reopen, false);
    this.closeProject();
    if (status.failure === 'install') return status;
    this.onChange();
    return new Promise(() => {});
  }

  #newUpdate(config?: MockUpdateConfig, dump?: MockUpdateDump): void {
    this.update = new MockUpdate(config ?? {}, dump);
    this.update.emit = (s) => {
      this.emit(UPDATE_CHANGED, s);
      this.onChange();
    };
  }

  advanceClock(ms: number): void {
    this.now += ms;
    if (this.open?.history) this.hist.tick(this.open.history);
    this.onChange();
  }

  async handle(cmd: string, args: Record<string, unknown> = {}): Promise<unknown> {
    if (this.latencyMs > 0) await new Promise((r) => setTimeout(r, this.latencyMs));
    try {
      const fail = this.failures.findIndex((f) => f.cmd === cmd);
      if (fail >= 0) throw this.failures.splice(fail, 1)[0].error;
      const result =
        cmd === 'compile'
          ? await this.compileRun(args)
          : cmd === 'asset_add'
            ? await this.assetAdd(args.name, args.data)
            : cmd === 'asset_import'
              ? await this.assetImport(args.path)
              : cmd === 'import_project'
                ? await this.importProject(args)
              : cmd === 'project_open' && this.openHeld
                ? await this.projectOpenHeld(args.path)
                : cmd === 'revision_marks'
                  ? await this.revisionMarksRun(args.id, args.body)
                  : cmd === 'web_clip'
                    ? await this.webClip(args.url, args.images, args.job)
                    : cmd === 'report_send'
                      ? await this.report.send(args.report as ReportDraft)
                      : cmd === 'update_check'
                        ? await this.update.check(args.manual === true)
                        : cmd === 'update_install'
                          ? await this.updateInstall()
                          : cmd === 'guide_open'
                            ? await this.guideOpen(String(args.lang))
                            : this.dispatch(cmd as CommandName, args);
      if (MUTATING.has(cmd)) this.touchOpen();
      if (!NO_MENTIONS.has(cmd)) {
        this.syncCodexSeen(!CODEX_QUIET.has(cmd));
        this.refreshMentions();
      }
      this.calls.push({ cmd, args, ok: true });
      if (cmd === 'family_suggest') this.familyLog.push({ cmd, request: clone(args.request), result: clone(result) });
      else if (cmd === 'family_create') this.familyLog.push({ cmd, request: clone(args.plan), result: clone(result) });
      this.onChange();
      return clone(result);
    } catch (e) {
      this.calls.push({ cmd, args, ok: false });
      throw e;
    }
  }

  static isCommand(cmd: string): cmd is CommandName {
    return (COMMANDS as readonly string[]).includes(cmd);
  }

  private dispatch(cmd: CommandName, a: Record<string, unknown>): unknown {
    const s = (k: string) => a[k] as string;
    switch (cmd) {
      case 'project_create':
        return this.projectCreate(
          s('path'),
          s('title'),
          (a.template ?? null) as ProjectTemplate | null,
          typeof a.lang === 'string' ? a.lang : null,
        );
      case 'project_open':
        return this.projectOpen(s('path'));
      case 'project_close':
        this.closeProject();
        this.reopen = { last: null, trying: null };
        return null;
      case 'project_flush':
        this.flushProject();
        return null;
      case 'project_export_backup': {
        this.need();
        const override = (globalThis as Record<string, unknown>).__kalemMockBackupExport as
          | (() => unknown)
          | undefined;
        if (override) return override();
        return { kind: 'saved' };
      }
      case 'project_import_backup': {
        const override = (globalThis as Record<string, unknown>).__kalemMockBackupImport as
          | ((create: (title?: string) => ProjectSnapshot) => unknown)
          | undefined;
        const makeCopy = (title = 'Restored Backup') =>
          this.projectCreate(`/mock/restored-${Date.now()}`, title, null, null);
        if (override) return override(makeCopy);
        return { kind: 'restored', snapshot: makeCopy() };
      }
      case 'recent_projects':
        return this.listRecentProjects();
      case 'recent_remove':
        return this.recentRemove(s('path'));
      case 'project_delete_preflight':
        return this.projectDeletePreflight(s('path'));
      case 'project_delete_local':
        return this.projectDeleteLocal(s('path'), s('token'));
      case 'project_startup':
        return this.projectStartup();
      case 'project_startup_done':
        this.reopen = { last: a.opened ? this.reopen.last : null, trying: null };
        return null;
      case 'app_capabilities':
        return { sync: false, publish: false, ...this.config.capabilities };
      case 'binder_tree':
        return this.tree(this.need());
      case 'node_create':
        return this.nodeCreate(s('parent'), a.kind as NodeKind, s('title'), a.index as number | null | undefined, (a.template ?? null) as string | null, a.meta as MetaPatch | undefined);
      case 'node_move':
        return this.nodeMove(s('id'), s('parent'), a.index as number);
      case 'node_rename':
        return this.nodeRename(s('id'), s('title'));
      case 'node_rename_file':
        return this.nodeRenameFile(s('id'));
      case 'node_trash':
        return this.nodeTrash(s('id'));
      case 'node_restore':
        return this.nodeRestore(s('id'));
      case 'doc_read':
        return this.docRead(s('id'));
      case 'doc_write':
        return this.docWrite(s('id'), s('body'), s('baseHash'));
      case 'doc_set_meta':
        return this.docSetMeta(s('id'), this.datesInStep(s('id'), (a.patch ?? {}) as MetaPatch));
      case 'recovery_save':
        return this.recoverySave(s('id'), s('title'), s('body'));
      case 'targets_set':
        return this.targetsSet(a.targets as Targets);
      case 'session_status':
        return this.sessionStatus(a.mode as SessionMode);
      case 'collections_list':
        return this.publicCollections(this.need());
      case 'collection_save':
        return this.collectionSave(a.collection as Collection);
      case 'collection_delete':
        return this.collectionDelete(s('id'));
      case 'collection_eval':
        return this.collectionEval(s('id'));
      case 'collection_preview':
        return this.preview(this.need(), a.query as SmartQuery);
      case 'fields_set':
        return this.fieldsSet(a.fields as FieldDef[]);
      case 'regex_check':
        return this.regexCheck(s('pattern'));
      case 'fonts_list':
        return this.systemFonts;
      case 'history_status':
        return this.hist.status(this.historyOf(this.need()));
      case 'history_list':
        return this.historyList((a.id ?? null) as string | null);
      case 'history_changes':
        return this.hist.changes(this.historyOf(this.need()), s('version'), (a.to ?? null) as string | null);
      case 'history_checkpoint':
        return this.historyCheckpoint(a.reason as CheckpointReason);
      case 'history_snapshot':
        return this.historySnapshot((a.title ?? null) as string | null);
      case 'history_compare':
        return this.hist.compare(this.historyOf(this.need()), s('id'), s('from'), (a.to ?? null) as string | null, granularity(a.granularity));
      case 'history_restore':
        return this.historyRestore((a.id ?? null) as string | null, s('version'));
      case 'stats_series':
        return this.statsSeries(a.days);
      case 'search':
        return this.search(a.query as SearchQuery, null);
      case 'replace_preview':
        return this.search(a.query as SearchQuery, s('replacement'));
      case 'replace_apply':
        return this.replaceApply(a.query as SearchQuery, s('replacement'), (a.hits ?? null) as HitRef[] | null);
      case 'conflicts_list':
        return this.conflictsList(this.need());
      case 'conflict_read':
        this.checkConflictOpen(a.instance);
        return this.conflictRead(s('id'), granularity(a.granularity));
      case 'conflict_resolve':
        this.checkConflictOpen(a.instance);
        if (this.guardedConflicts.has(s('id'))) throw err('conflict', 'The comparison changed');
        return this.conflictResolve(s('id'), a.resolution as Resolution);
      case 'conflicts_open':
        return this.scopedConflicts(s('instance'));
      case 'conflict_acknowledge': {
        const instance = s('instance');
        this.checkConflictOpen(instance);
        const project = this.need();
        const sidecar = `${CONFLICTS_DIR}${s('id')}.json`;
        const raw = project.conflicts.get(sidecar);
        if (raw && project.conflicts.has(`${CONFLICTS_DIR}${s('id')}`)) {
          project.conflicts.set(sidecar, JSON.stringify({ ...JSON.parse(raw), notice_read: true }));
          this.conflictSequence++;
        }
        return this.scopedConflicts(instance);
      }
      case 'conflict_compare': {
        const result = this.conflictCompare(s('instance'), s('id'), granularity(a.granularity));
        this.guardedConflicts.add(s('id'));
        return result;
      }
      case 'conflict_choose':
        return this.conflictChoose(s('instance'), s('id'), s('revision'), a.resolution as Resolution, a.preparedOnly === true);
      case 'conflict_discard':
        return this.conflictDiscard(s('instance'), s('id'), s('revision'), a.resolution as Resolution);
      case 'codex_list':
        return this.codexList(this.need());
      case 'codex_create':
        return this.codexCreate(this.kindKeyOf(a.kind, a.customKind, 'codex_create'), s('title'), a.aliases as Alias[], (a.template ?? null) as string | null);
      case 'codex_kind_create':
        return this.codexKindCreate(a.name, a.color);
      case 'codex_kind_set':
        return this.codexKindSet(s('id'), (a.patch ?? {}) as CodexKindPatch);
      case 'codex_kind_delete':
        return this.codexKindDelete(s('id'), (a.moveTo ?? null) as CodexKindMove | null);
      case 'codex_set':
        return this.codexSet(s('id'), (a.patch ?? {}) as CodexPatch);
      case 'codex_from_name':
        return this.codexFromName(a.name as GeneratedName);
      case 'codex_patterns':
        return this.mentionsOf(this.need()).patterns;
      case 'mentions':
        return this.mentionsList(s('entryId'));
      case 'templates_list':
        return this.templatesList(this.need());
      case 'template_save':
        return this.templateSave(s('from'), s('title'));
      case 'names_info':
        return namesInfo(this.resources().names);
      case 'names_generate':
        return generateNames(this.resources().names, a.filter as NameFilter, () => this.now + this.clock++);
      case 'names_shortlist':
        return readShortlist(this.need().shortlist);
      case 'names_shortlist_set':
        return this.shortlistSet(a.names as GeneratedName[]);
      case 'names_shortlist_toggle':
        return this.shortlistToggle(a.name as GeneratedName, a.on as boolean);
      case 'compile_config':
        return readCompileConfig(this.projectYaml(this.need()));
      case 'compile_config_set':
        return this.compileConfigSet(a.config as CompileConfig);
      case 'compile_pdf_preview':
        return mockPdfPreview(a.preset as CompilePreset);
      case 'compile_reveal':
        return this.compileReveal(s('path'));
      case 'compile':
        throw err('invalid', 'compile runs through compileRun');
      case 'assets_list':
        return this.assetList();
      case 'trash_delete':
        return this.trashDelete(a.id);
      case 'trash_empty':
        return this.trashEmpty();
      case 'asset_add':
      case 'asset_import':
      case 'import_project':
        throw err('invalid', `${cmd} runs through handle`);
      case 'themes_list':
        return this.themes.list();
      case 'theme_import':
        return this.themes.import(s('path'), a.replace === true);
      case 'theme_remove':
        return this.themes.remove(s('file'));
      case 'window_vibrancy_set':
        return this.themes.setVibrancy(s('effect'), !!a.dark);
      case 'pointer_show':
        return null;
      case 'update_status':
        return this.update.status();
      case 'update_settings_set':
        return this.update.settingsSet((a.patch ?? {}) as { auto?: boolean; note_seen?: boolean });
      case 'update_check':
        throw err('invalid', 'update_check runs through handle');
      case 'update_install':
        throw err('invalid', 'update_install runs through handle');
      case 'update_take_restart':
        return this.update.takeRestart();
      case 'report_details':
        return this.report.details();
      case 'report_send':
        throw err('invalid', 'report_send runs through handle');
      case 'packs_status':
        return this.packs.status();
      case 'pack_download':
        return this.packs.download(s('id') as PackId);
      case 'pack_cancel':
        return this.packs.cancel(s('id') as PackId);
      case 'pack_import':
        return this.packs.importLocal(s('id') as PackId, s('path'));
      case 'pack_remove':
        return this.packs.remove(s('id') as PackId);
      case 'pack_wasm_bytes':
        return this.packs.readWasmBase64(s('id') as PackId);
      case 'pack_grammar_json':
        return this.packs.readGrammarJson(s('id') as PackId);
      case 'pack_dict_add':
        return this.packs.addCustomWord(s('word'));
      case 'pack_dict_remove':
        return this.packs.removeCustomWord(s('word'));
      case 'pack_rule_ignore':
        return this.packs.ignoreRule(s('rule'));
      case 'pack_rule_restore':
        return this.packs.restoreRule(s('rule'));
      case 'thesaurus_lookup':
        return this.packs.lookupThesaurus(s('word'), typeof a.lang === 'string' ? a.lang : null);
      case 'project_storyboard_set':
        return this.projectStoryboardSet(a.defaults as StoryboardDefaults);
      case 'storyboard_prev_chapter_end':
        return this.storyboardPrevChapterEnd(s('docId'));
      case 'storyboard_roughs_list':
        return this.storyboardRoughsList();
      case 'storyboard_attach_rough':
        return this.storyboardAttachRough(s('docId'), a.input as RoughAttachInput);
      case 'storyboard_linked_folder_get':
        return this.storyboardLinkedFolders.get(s('docId')) ?? null;
      case 'storyboard_pick_linked_folder':
        return this.storyboardPickLinkedFolder(s('docId'));
      case 'storyboard_clear_linked_folder':
        this.storyboardLinkedFolders.delete(s('docId'));
        return null;
      case 'storyboard_scan_linked_folder':
        return this.storyboardScanLinkedFolder(s('docId'));
      case 'storyboard_scan_cancel':
        return null;
      case 'storyboard_apply_refresh':
        return this.storyboardApplyRefresh(
          s('docId'),
          s('scanId'),
          (a.decisions as RefreshDecision[]) ?? [],
        );
      case 'storyboard_commit_refresh':
        return this.storyboardCommitRefresh(s('token'));
      case 'storyboard_unused_roughs':
        return this.storyboardUnusedRoughs((a.exclude as string[]) ?? []);
      case 'storyboard_prune_unused_roughs':
        return this.storyboardPruneUnusedRoughs(
          (a.paths as string[]) ?? [],
          (a.exclude as string[]) ?? [],
        );
      case 'storyboard_sheet_save':
        return this.storyboardSheetSave(
          s('docId'),
          a.mode as SheetMode,
          s('outPath'),
          Boolean(a.includeSfx),
        );
      case 'comic_export_pdf':
        return this.comicExportPdf(s('docId'), a.options as ComicPdfOptions, s('outPath'));
      case 'storyboard_sketch_read':
        return this.storyboardSketchRead(s('relPath'));
      case 'storyboard_sketch_create':
        return this.storyboardSketchCreate(
          a.kind as SketchKind,
          a.aspect as SketchAspect,
          typeof a.underlay === 'string' ? a.underlay : null,
          (a.seedFrom as SpreadSeed | null | undefined) ?? null,
          typeof a.cloneFrom === 'string' ? a.cloneFrom : null,
        );
      case 'storyboard_sketch_save':
        return this.storyboardSketchSave(s('relPath'), a.sketch as SketchDoc, s('expectedHash'));
      case 'storyboard_sketch_keep_recovery':
        return this.storyboardSketchKeepRecovery(s('relPath'), a.localSketch as SketchDoc);
      case 'storyboard_sketch_combine':
        return this.storyboardSketchCombine(
          s('relPath'),
          s('conflictId'),
          typeof a.revision === 'string' ? a.revision : null,
          a.mode as CombineMode,
          (a.localSketch as SketchDoc | null | undefined) ?? null,
        );
      case 'storyboard_sketch_resolve_live':
        return this.storyboardSketchResolveLive(
          s('relPath'),
          a.localSketch as SketchDoc,
          s('diskHash'),
          a.mode as CombineMode,
        );
      case 'storyboard_sketch_combine_recovery':
        return this.storyboardSketchCombineRecovery(
          s('relPath'),
          s('recoveryName'),
          (a.localSketch as SketchDoc | null | undefined) ?? null,
        );
      case 'storyboard_export_drawing_folder':
        return this.storyboardExportDrawingFolder(
          s('docId'),
          a.options as DrawingExportOptions,
          typeof a.lang === 'string' ? a.lang : null,
        );
      case 'storyboard_export_drawing_page':
        return this.storyboardExportDrawingPage(
          s('docId'),
          Number(a.blockIndex),
          a.options as DrawingExportOptions,
          s('outPath'),
        );
      case 'storyboard_share_drawing_page':
        return this.storyboardShareDrawingPage(
          s('docId'),
          Number(a.blockIndex),
          a.options as DrawingExportOptions,
        );
      case 'quote_card_save':
        return this.quoteCardSave(s('outPath'), s('pngBase64'));
      case 'quote_card_share':
        return this.quoteCardShare(s('fileName'), s('pngBase64'));
      case 'plotlines_set':
        return this.plotlinesSet(a.plotlines as PlotlineDef[]);
      case 'plot_set':
        return this.plotSet(a.plot as PlotConfig);
      case 'book_set':
        return this.bookSet(a.patch as BookPatch);
      case 'timeline_snapshot':
        if (typeof a.lang === 'string' && a.lang.trim()) this.timelineState(this.need()).lang = a.lang.trim();
        return this.timelineSnapshot();
      case 'style_read':
        return this.styleRead();
      case 'style_write':
        return this.styleWrite(
          s('expectedInstance'),
          typeof a.expectedRev === 'string' ? a.expectedRev : null,
          Array.isArray(a.words) ? a.words.filter((w): w is string => typeof w === 'string') : [],
        );
      case 'docx_review_inspect': {
        const p = this.need();
        const instance = this.openContext?.instance ?? `open-${this.nextOpen}`;
        const token = `mock-review-${++this.docxReviewSeq}`;
        const stored = mockDocxReviewInspect(p, instance, s('path'), token);
        this.docxReviews.set(token, stored);
        return stored.plan;
      }
      case 'docx_review_apply': {
        const p = this.need();
        const req = a.req as DocxReviewApplyRequest;
        const stored = this.docxReviews.get(req.review_token);
        if (!stored) throw err('invalid', 'review_session_inactive');
        const res = mockDocxReviewApply(p, stored, req, () => this.tree(p));
        this.docxReviews.delete(req.review_token);
        return res;
      }
      case 'docx_review_discard':
        this.docxReviews.delete(s('reviewToken'));
        return null;
      case 'web_copy_render':
        return mockWebCopyRender(this.need(), a.req as WebCopyRequest);
      case 'scene_split': {
        const p = this.need();
        if (a.expectedInstance && this.openContext && s('expectedInstance') !== this.openContext.instance) throw err('invalid', 'project_changed');
        const { result, undo } = mockSceneSplit(
          p,
          s('id'),
          Number(a.splitUtf16 ?? 0),
          s('newTitle'),
          s('expectedBodyHash'),
          hashBody,
          (parent, title, index, body, orig) => {
            const created = this.addNode(p, parent, 'doc', title, index, {
              label: orig.label,
              status: orig.status,
              keywords: [...orig.keywords],
            });
            created.body = body;
            return created;
          },
          () => this.tree(p),
        );
        this.sceneUndoByProject.set(p, undo);
        return result;
      }
      case 'scenes_merge_preview': {
        const p = this.need();
        return mockScenesMergePreview(
          p,
          Array.isArray(a.ids) ? a.ids.map(String) : [],
          hashBody,
          (node) => hashBody(`file:${node.id}:${node.body}`),
        );
      }
      case 'scenes_merge': {
        const p = this.need();
        if (a.expectedInstance && this.openContext && s('expectedInstance') !== this.openContext.instance) throw err('invalid', 'project_changed');
        const { result, undo } = mockScenesMerge(
          p,
          Array.isArray(a.ids) ? a.ids.map(String) : [],
          (a.separator as MergeSeparator) ?? 'blank_line',
          (a.compileChoice as MergeCompileChoice | null) ?? null,
          hashBody,
          (node) => hashBody(`file:${node.id}:${node.body}`),
          (id) => void this.nodeTrash(id),
          () => this.tree(p),
          a.expectedBodyHashes as Record<string, string> | undefined,
          a.expectedFileHashes as Record<string, string> | undefined,
        );
        this.sceneUndoByProject.set(p, undo);
        return result;
      }
      case 'scene_undo_last': {
        const p = this.need();
        if (a.expectedInstance && this.openContext && s('expectedInstance') !== this.openContext.instance) throw err('invalid', 'project_changed');
        const undo = this.sceneUndoByProject.get(p) ?? null;
        const res = mockSceneUndoLast(p, undo, s('undoToken'), hashBody, () => this.tree(p));
        this.sceneUndoByProject.set(p, null);
        return res;
      }
      case 'cuttings_list':
        return mockCuttingsList(this.cuttingsOf(this.need()));
      case 'cutting_read':
        return mockCuttingRead(this.cuttingsOf(this.need()), s('id'));
      case 'cutting_create': {
        const p = this.need();
        if (a.expectedInstance && this.openContext && s('expectedInstance') !== this.openContext.instance) throw err('invalid', 'project_changed');
        return mockCuttingCreate(this.cuttingsOf(p), a.req as CuttingCreateRequest);
      }
      case 'cutting_rename': {
        const p = this.need();
        if (a.expectedInstance && this.openContext && s('expectedInstance') !== this.openContext.instance) throw err('invalid', 'project_changed');
        return mockCuttingRename(this.cuttingsOf(p), s('id'), s('title'));
      }
      case 'cutting_delete': {
        const p = this.need();
        if (a.expectedInstance && this.openContext && s('expectedInstance') !== this.openContext.instance) throw err('invalid', 'project_changed');
        return mockCuttingDelete(this.cuttingsOf(p), s('id'));
      }
      case 'cutting_restore': {
        const p = this.need();
        if (a.expectedInstance && this.openContext && s('expectedInstance') !== this.openContext.instance) throw err('invalid', 'project_changed');
        return mockCuttingRestore(this.cuttingsOf(p), a.detail as CuttingDetail);
      }
      case 'timeline_parse':
        return this.timelineRun(() => parseWhen(this.timelineState(this.need()), this.timelineLang(this.need()), s('text')));
      case 'timeline_compose':
        return this.timelineRun(() => composeWhen(this.timelineState(this.need()), this.timelineLang(this.need()), a.input as DateInput));
      case 'timeline_format':
        return this.timelineRun(() => {
          const cal = calendarOf(a.calendar as CalendarConfig, this.timelineLang(this.need()));
          return (a.whens as string[]).map((w) => {
            try {
              return cal.format(cal.parse(w));
            } catch {
              return '';
            }
          });
        });
      case 'timeline_presets':
        return calendarPresets();
      case 'timeline_calendar_set':
        return this.timelineCalendarSet(a.calendar as CalendarConfig, (a.secondary ?? null) as CalendarConfig | null);
      case 'timeline_event_create':
        return this.timelineEventSave(a.event as TimelineEvent);
      case 'timeline_event_update':
        return this.timelineEventPatch(s('id'), (a.patch ?? {}) as TimelineEventPatch);
      case 'timeline_event_delete':
        return this.timelineEventDelete(s('id'));
      case 'timeline_event_restore':
        return this.timelineEventRestore(s('id'));
      case 'timeline_scene_set':
        return this.timelineSceneSet(s('id'), (a.patch ?? {}) as TimelineScenePatch);
      case 'timeline_codex_set':
        return this.timelineCodexSet(s('id'), (a.patch ?? {}) as TimelineCodexPatch);
      case 'family_suggest':
        return suggestFamily(this.resources().names, this.familyRules(), a.request as FamilyRequest, () => this.now + this.clock++);
      case 'family_create':
        return this.familyCreate(a.plan as FamilyPlan);
      case 'codex_family_link':
        return this.codexFamilyLink(s('fromId'), a.relation as FamilyRelation, s('ofId'));
      case 'codex_family_unlink':
        return this.codexFamilyUnlink(s('aId'), s('bId'), (a.relation as FamilyRelation | null | undefined) ?? null);
      case 'board_list':
        return this.boardList();
      case 'board_read':
        return this.boardRead(s('id'));
      case 'board_create':
        return this.boardCreate(s('name'), (a.nodes as BoardNode[] | null | undefined) ?? [], (a.edges as BoardEdge[] | null | undefined) ?? []);
      case 'board_save':
        return this.boardSave(s('id'), (a.nodes as BoardNode[]) ?? [], (a.edges as BoardEdge[]) ?? [], (a.expectedRev as string | null | undefined) ?? null);
      case 'board_rename':
        return this.boardRename(s('id'), s('name'));
      case 'board_delete':
        this.boardDelete(s('id'));
        return null;
      case 'project_regenerate_id':
        return this.projectRegenerateId(s('expectedInstance'));
      case 'series_list':
      case 'series_overview':
      case 'series_codex':
      case 'series_codex_read':
      case 'series_timeline':
      case 'series_create':
      case 'series_rename':
      case 'series_delete':
      case 'series_link_book':
      case 'series_unlink_book':
      case 'series_reorder_books':
      case 'series_relocate_book':
      case 'series_sync_open_book_meta':
      case 'series_pull_codex_entry':
      case 'series_create_book':
        return handleMockSeriesCommand(this.seriesHost(), cmd, a);
      case 'revision_status':
        return this.revisionStatus();
      case 'revision_start':
        return this.revisionStart();
      case 'revision_end':
        return this.revisionEnd();
      case 'revision_marks':
      case 'web_clip':
        throw err('invalid', `${cmd} runs through handle`);
      case 'revision_compare':
        return this.revisionCompare(a.id, a.round, granularity(a.granularity));
      case 'research_list':
        return this.researchListing(this.need());
      case 'research_import':
        return this.researchImport(a.paths);
      case 'research_add':
        return this.researchAdd(a.name, a.data, a.instance);
      case 'research_note_create':
        return this.researchNoteCreate(a.title);
      case 'research_remove':
        return this.researchRemove(a.path);
      case 'research_open':
      case 'research_reveal':
        return this.researchLaunch(cmd, a.path);
      case 'web_clip_cancel':
        return this.webClipCancel(a.job);
      case 'web_clip_text':
        return this.webClipText(a.url, a.title, a.text);
    }
    throw `command ${cmd} not found`;
  }

  private regexCheck(pattern: string): string | null {
    try {
      rustRegex(pattern, true);
      return null;
    } catch (e) {
      return (e as IpcError).message ?? String(e);
    }
  }

  private historyHost(): HistoryHost {
    // eslint-disable-next-line @typescript-eslint/no-this-alias
    const self = this;
    return {
      get now() {
        return self.now;
      },
      get tzOffsetMin() {
        return self.tzOffsetMin;
      },
      device: MOCK_DEVICE,
      current: () => this.stateOf(this.need()),
      files: (st) => this.historyFiles(this.viewOf(st)),
      docs: (st) => this.docsAt(this.viewOf(st)),
      emit: (event, payload) => this.emit(event, payload),
    };
  }

  private historyOf(p: MockProject): HistoryData {
    if (!p.history) {
      const loc = this.config.historyLocation ?? (inSyncedFolder(p.root) ? 'device' : 'project');
      p.history = newHistory(loc, p.root, p.info.id);
    }
    return p.history;
  }

  private touchOpen(): void {
    if (this.open) this.hist.touch(this.historyOf(this.open));
  }

  private stateOf(p: MockProject): ProjectState {
    const st: StateFields = {
      info: p.info,
      rootId: p.rootId,
      nodes: [...p.nodes.values()],
      trash: p.trash,
      fieldsFile: p.fieldsFile,
      collections: p.collections,
      collectionsBroken: p.collectionsBroken,
      statsCsv: p.statsCsv,
      otherStats: p.otherStats,
      templates: p.templates,
      shortlist: p.shortlist,
      revisions: p.revisions,
      researchFiles: p.researchFiles,
    };
    return st as unknown as ProjectState;
  }

  private viewOf(st: ProjectState): MockProject {
    const f = st as unknown as StateFields;
    return {
      ...f,
      root: '',
      nodes: new Map(f.nodes.map((n) => [n.id, n])),
      conflicts: new Map(),
      recovery: new Map(),
      history: null,
    };
  }

  private docsAt(p: MockProject): DocAt[] {
    const out: DocAt[] = [];
    const walk = (id: string, manuscript: boolean) => {
      const n = p.nodes.get(id);
      if (!n) return;
      if (n.kind === 'doc') {
        out.push({ id: n.id, title: n.title, path: this.path(p, n), body: n.body, file: this.render(n), counts: countsOf(n.body), manuscript });
      } else n.children.forEach((c) => walk(c, manuscript));
    };
    walk(p.rootId, true);
    for (const n of this.liveEntries(p)) walk(n.id, false);
    for (const n of this.researchNotes(p)) walk(n.id, false);
    p.trash.forEach((t) => walk(t, false));
    return out;
  }

  private applyState(p: MockProject, st: ProjectState): void {
    const f = clone(st as unknown as StateFields);
    p.info = f.info;
    p.rootId = f.rootId;
    p.nodes = new Map(f.nodes.map((n) => [n.id, n]));
    p.trash = f.trash;
    p.fieldsFile = f.fieldsFile;
    p.collections = f.collections;
    p.collectionsBroken = f.collectionsBroken;
    p.templates = f.templates ?? null;
    p.shortlist = f.shortlist ?? null;
    p.revisions = f.revisions;
    p.researchFiles = f.researchFiles;
  }

  private enabledHistory(p: MockProject): HistoryData {
    const h = this.historyOf(p);
    if (!h.enabled) throw err('io', h.error ?? 'history is not available');
    return h;
  }

  private historyList(id: string | null) {
    const p = this.need();
    const h = this.enabledHistory(p);
    if (id !== null) {
      const n = p.nodes.get(id);
      if (n && n.kind !== 'doc') throw err('invalid', `not a doc: ${id}`);
      return this.hist.list(h, id, !!n);
    }
    return this.hist.list(h, null, true);
  }

  private historyCheckpoint(reason: CheckpointReason) {
    const reasons: CheckpointReason[] = ['idle', 'interval', 'blur', 'close', 'before_replace', 'before_restore', 'before_resolve', 'manual', 'before_delete', 'before_revision_end', 'before_research_remove', 'before_apply', 'before_sync', 'before_series_update'];
    if (!reasons.includes(reason)) throw `invalid args \`reason\` for command \`history_checkpoint\`: ${JSON.stringify(reason)}`;
    const h = this.enabledHistory(this.need());
    return this.hist.asVersion(h, this.hist.checkpoint(h, reason));
  }

  private historySnapshot(title: string | null) {
    if (title !== null && typeof title !== 'string') throw `invalid args \`title\` for command \`history_snapshot\``;
    const h = this.enabledHistory(this.need());
    return this.hist.asVersion(h, this.hist.commit(h, 'snapshot', null, title?.trim() ? title.trim() : null));
  }

  applyBody(id: string, baseHash: string, body: string, version: { origin: string; title: string } | null): { change: DocChange | null; version: Version | null } {
    const p = this.need();
    const n = this.doc(p, id);
    if (typeof body !== 'string') throw `invalid args \`body\``;
    if (hashBody(n.body) !== baseHash) throw err('conflict', 'the file changed on disk since it was read');
    const h = this.historyOf(p);
    if (version && h.enabled) this.hist.checkpoint(h, 'before_apply');
    const changed = n.body !== body;
    if (changed) {
      n.body = body;
      this.hist.touch(h);
    }
    const v = version && h.enabled ? this.hist.commit(h, 'apply', null, version.title, undefined, false, version.origin) : null;
    return { change: changed ? this.docChange(n) : null, version: this.hist.asVersion(h, v) };
  }

  commitApply(origin: string, title: string): Version | null {
    const h = this.historyOf(this.need());
    if (!h.enabled) return null;
    return this.hist.asVersion(h, this.hist.commit(h, 'apply', null, title, undefined, false, origin));
  }

  docBody(id: string): string | null {
    const n = this.open?.nodes.get(id);
    return n && n.kind === 'doc' ? n.body : null;
  }

  checkpointBeforeApply(): Version | null {
    const h = this.historyOf(this.need());
    return h.enabled ? this.hist.asVersion(h, this.hist.checkpoint(h, 'before_apply')) : null;
  }

  private fileWrite(): void {
    this.writes++;
    if (this.writeFault && this.writes >= this.writeFault.at) {
      const kind = this.writeFault.kind;
      this.writeFault = null;
      throw err(kind, kind === 'busy' ? 'the file is locked by another program' : 'injected write failure');
    }
  }

  private docChange(n: MockNode): DocChange {
    return { id: n.id, hash: hashBody(n.body), counts: countsOf(n.body) };
  }

  private changedDocs(p: MockProject, before: Map<string, string>): DocChange[] {
    return [...p.nodes.values()].filter((n) => n.kind === 'doc' && before.get(n.id) !== n.body).map((n) => this.docChange(n));
  }

  private bodies(p: MockProject): Map<string, string> {
    return new Map([...p.nodes.values()].filter((n) => n.kind === 'doc').map((n) => [n.id, n.body]));
  }

  private historyRestore(id: string | null, version: string): RestoreResult {
    const p = this.need();
    const h = this.enabledHistory(p);
    const st = this.hist.stateAt(h, version);
    const n = id === null ? null : this.doc(p, id);
    if (n && this.hist.bodyAt(h, version, n.id) === null) throw err('not_found', 'not found: this scene in that version');
    const checkpoint = this.hist.checkpoint(h, 'before_restore');
    const before = this.bodies(p);
    this.writes = 0;
    if (n) {
      const body = this.hist.bodyAt(h, version, n.id) ?? '';
      if (body !== n.body) {
        this.fileWrite();
        n.body = body;
      }
      const docPath = this.path(p, n);
      const assets = this.assetsOf(p);
      let restoredRough = false;
      for (const src of imageSrcs(n.body)) {
        const resolved = resolveAsset(docPath, src);
        if (resolved && resolved.startsWith(`${ASSETS_DIR}/roughs/`) && !assets[resolved]) {
          const archived = this.storyboardRoughArchive.get(resolved);
          if (archived) {
            assets[resolved] = { ...archived };
            restoredRough = true;
          }
        }
      }
      if (restoredRough) this.emit(ASSETS_CHANGED, this.assetList(p));
    } else {
      this.fileWrite();
      this.applyState(p, st);
    }
    const v = this.hist.commit(h, 'restore', null, this.hist.label(h, version));
    return {
      checkpoint: this.hist.asVersion(h, checkpoint),
      version: this.hist.asVersion(h, v),
      changed: this.changedDocs(p, before),
      tree: this.tree(p),
    };
  }

  private statsSeries(days: unknown): StatsSeries {
    const p = this.need();
    if (typeof days !== 'number' || !Number.isInteger(days) || days < 0) throw `invalid args \`days\` for command \`stats_series\`: ${JSON.stringify(days)}`;
    if (days < 1 || days > 366) throw err('invalid', `days must be 1–366, not ${days}`);
    const csvs: Record<string, string> = { ...(p.statsCsv !== null ? { [`${MOCK_DEVICE}.csv`]: p.statsCsv } : {}), ...(p.otherStats ?? {}) };
    const pending = (this.session?.pending ?? []).map((b) => ({
      date: isoLocal(b.minute, this.tzOffsetMin).slice(0, 10),
      words: b.words,
      chars: b.chars,
    }));
    return statsSeries(csvs, pending, this.now, this.tzOffsetMin, days);
  }

  private scopeDocs(p: MockProject, scope: SearchScope): SearchableDoc[] {
    const all: MockNode[] = [];
    const walk = (id: string) => {
      const n = p.nodes.get(id)!;
      if (n.kind === 'doc') all.push(n);
      else n.children.forEach(walk);
    };
    walk(p.rootId);
    let pick: MockNode[];
    if (!scope || typeof scope !== 'object') throw `invalid args \`scope\`: ${JSON.stringify(scope)}`;
    if (scope.kind === 'manuscript') pick = all;
    else if (scope.kind === 'folders' || scope.kind === 'docs') {
      const ids = new Set(scope.ids);
      for (const id of ids) this.node(p, id);
      const inside = (n: MockNode): boolean => {
        for (let cur: MockNode | undefined = n; cur; cur = cur.parent ? p.nodes.get(cur.parent) : undefined) {
          if (ids.has(cur.id)) return true;
          if (scope.kind === 'docs') break;
        }
        return false;
      };
      pick = all.filter(inside);
    } else if (scope.kind === 'collection') {
      const ids = new Set(this.collectionEval(scope.id));
      pick = all.filter((n) => ids.has(n.id));
    } else throw `invalid args \`scope\`: ${JSON.stringify(scope)}`;
    return pick.map((n) => ({ id: n.id, title: n.title, path: this.path(p, n), synopsis: n.synopsis, body: n.body }));
  }

  private checkQuery(q: SearchQuery): void {
    if (!q || typeof q !== 'object' || typeof q.text !== 'string' || !Array.isArray(q.fields)) {
      throw `invalid args \`query\`: ${JSON.stringify(q)}`;
    }
  }

  private search(q: SearchQuery, replacement: string | null): SearchResults {
    const p = this.need();
    this.checkQuery(q);
    return runSearch(this.scopeDocs(p, q.scope), q, replacement);
  }

  private replaceApply(q: SearchQuery, replacement: string, hits: HitRef[] | null): ReplaceResult {
    const p = this.need();
    this.checkQuery(q);
    const plan = planReplace(this.scopeDocs(p, q.scope), q, replacement, hits);
    const h = this.historyOf(p);
    if (!plan.edits.length) {
      return {
        replaced: 0,
        skipped: plan.skipped,
        skipped_ruby_boundary: plan.skippedRubyBoundary,
        checkpoint: null,
        version: null,
        changed: [],
        tree: this.tree(p),
      };
    }
    const checkpoint = h.enabled ? this.hist.checkpoint(h, 'before_replace') : null;
    const before = this.bodies(p);
    this.writes = 0;
    const byDoc = new Map<string, typeof plan.edits>();
    for (const e of plan.edits) byDoc.set(e.doc, [...(byDoc.get(e.doc) ?? []), e]);
    for (const [id, edits] of byDoc) {
      this.fileWrite();
      this.hist.touch(h);
      const n = this.doc(p, id);
      for (const e of edits) {
        if (e.field === 'body') n.body = e.after;
        else if (e.field === 'title') n.title = e.after;
        else n.synopsis = e.after;
      }
    }
    const version = h.enabled ? this.hist.commit(h, 'replace', null, `${q.text} → ${replacement}`) : null;
    return {
      replaced: plan.replaced,
      skipped: plan.skipped,
      skipped_ruby_boundary: plan.skippedRubyBoundary,
      checkpoint: this.hist.asVersion(h, checkpoint),
      version: this.hist.asVersion(h, version),
      changed: this.changedDocs(p, before),
      tree: this.tree(p),
    };
  }

  private projectRegenerateId(expectedInstance: string): ProjectInfo {
    const p = this.need();
    if (!this.openContext || this.openContext.instance !== expectedInstance) {
      throw err('conflict', 'project_changed');
    }
    const fresh = `proj_${this.nextId()}`;
    p.info.id = fresh;
    return { ...p.info, root: p.root };
  }

  private wrapSeriesProject(p: MockProject): MockSeriesProjectLike {
    return {
      info: { ...p.info, root: p.root },
      path: p.root,
      entries: () => this.codexList(p),
      readBody: (id) => p.nodes.get(id)?.body ?? '',
      wordsAndChars: () => {
        let words = 0;
        let chars = 0;
        for (const n of this.manuscriptDocs(p)) {
          const c = countsOf(n.body);
          words += c.words;
          chars += c.chars;
        }
        return { words, chars };
      },
      timelineItems: () => {
        const scenes = this.manuscriptDocs(p).map((n) => ({
          id: n.id,
          title: n.title,
          parent: n.parent ?? '',
          status: n.status,
          label: n.label,
          synopsis: n.synopsis,
          meta: n.meta,
        }));
        const snap = buildSnapshot(this.timelineState(p), this.timelineLang(p), scenes, this.codexList(p));
        return snap.items.map((it) => ({
          id: it.id,
          kind: it.source === 'scene' ? 'scene' : it.source === 'event' ? 'event' : it.codex_field === 'born' ? 'born' : it.codex_field === 'died' ? 'died' : 'date',
          title: it.title,
          when_display: it.display,
          when_end_display: it.display_end ?? undefined,
          order_day: it.start.day,
          circa: it.start.circa,
          is_memory: it.is_memory,
          notes: it.notes ?? undefined,
        }));
      },
      calendarSig: () => {
        const st = this.timelineState(p);
        const cal = st.calendar ?? { system: 'gregorian' as const };
        return {
          sig: JSON.stringify(cal),
          name: cal.system === 'gregorian' ? 'Gregorian' : cal.system,
        };
      },
    };
  }

  private seriesHost(): MockSeriesHost {
    return {
      records: this.seriesRecords,
      openProjectId: () => this.open?.info.id ?? null,
      openInstance: () => this.openContext?.instance ?? null,
      projectByPath: (path) => {
        const found = this.projects.get(path);
        return found ? this.wrapSeriesProject(found) : null;
      },
      projectById: (id) => {
        for (const p of this.projects.values()) {
          if (p.info.id === id) return this.wrapSeriesProject(p);
        }
        return null;
      },
      setOpenSeriesMeta: (series, num, seriesId) => {
        const p = this.need();
        p.info.series = series ?? undefined;
        p.info.series_number = num ?? undefined;
        p.info.series_id = seriesId ?? undefined;
        return { ...p.info, root: p.root };
      },
      createProject: (path, title, lang) => {
        if (!path || !title.trim()) throw err('invalid', 'path or title is empty');
        if (this.projects.has(path)) throw err('already_exists', `folder is not empty: ${path}`);
        const p = this.newProject(path, title.trim());
        if (lang) p.info.lang = lang.trim() === 'id' ? 'id' : 'en';
        this.touchRecent(p);
        return this.wrapSeriesProject(p);
      },
      copyOrUpdateEntry: (src, entryId, req: SeriesPullRequest) => {
        const target = this.need();
        const srcEntry = src.entries().find((e) => e.id === entryId);
        if (!srcEntry) throw err('not_found', `source entry ${entryId}`);
        const srcBody = src.readBody(entryId);
        const h = this.historyOf(target);
        if (h.enabled) this.hist.checkpoint(h, 'before_series_update');
        let kindRegistered = false;
        const kindKey: MockKind = srcEntry.kind === 'custom' && srcEntry.custom_kind
          ? (`custom:${srcEntry.custom_kind}` as MockKind)
          : (srcEntry.kind as MockKind);
        if (srcEntry.kind === 'custom' && srcEntry.custom_kind) {
          const existing = (target.info.codex_kinds ?? []).some((k) => k.id === srcEntry.custom_kind);
          if (!existing) {
            target.info.codex_kinds = [
              ...(target.info.codex_kinds ?? []),
              { id: srcEntry.custom_kind, name: srcEntry.custom_kind, color: 'ai', listed: true },
            ];
            kindRegistered = true;
          }
        }
        const f = req.fields;
        if (req.mode === 'copy') {
          const created = this.codexCreate(kindKey, srcEntry.title, f.aliases ? clone(srcEntry.aliases) : [], null);
          const node = target.nodes.get(created.id)!;
          if (f.body) node.body = srcBody;
          if (f.summary) node.codex!.summary = srcEntry.summary ?? null;
          if (f.meta) node.meta = clone(srcEntry.meta);
          if (f.link) node.codex!.link = srcEntry.link;
          const entry = this.codexList(target).find((e) => e.id === created.id)!;
          this.emit(CODEX_CHANGED, null);
          return { entry, docChange: this.docChange(node), kindRegistered };
        }
        const targetId = req.target_entry_id;
        if (!targetId) throw err('invalid', 'missing target_entry_id');
        const targetNode = target.nodes.get(targetId);
        if (!targetNode || !targetNode.codex) throw err('not_found', `target entry ${targetId}`);
        if (req.expected_target_file_hash) {
          const targetEntry = this.codexList(target).find((e) => e.id === targetId);
          if (targetEntry) {
            const actualHash = hashBody(`${targetEntry.id}:${targetEntry.title}:${targetEntry.summary ?? ''}:${targetNode.body}:${JSON.stringify(targetEntry.aliases)}`);
            if (actualHash !== req.expected_target_file_hash) throw err('conflict', 'target_entry_changed');
          }
        }
        if (f.title) targetNode.title = srcEntry.title;
        if (f.aliases) targetNode.codex.aliases = clone(srcEntry.aliases);
        if (f.summary) targetNode.codex.summary = srcEntry.summary ?? null;
        if (f.body) targetNode.body = srcBody;
        if (f.meta) targetNode.meta = clone(srcEntry.meta);
        if (f.link) targetNode.codex.link = srcEntry.link;
        this.hist.touch(h);
        const entry = this.codexList(target).find((e) => e.id === targetId)!;
        this.emit(CODEX_CHANGED, null);
        return { entry, docChange: this.docChange(targetNode), kindRegistered };
      },
      hashText: (text) => hashBody(text),
      throwErr: (kind, message) => {
        throw err(kind, message);
      },
    };
  }

  private conflictsList(p: MockProject): ConflictInfo[] {
    const out: ConflictInfo[] = [];
    for (const [key] of p.conflicts) {
      if ((key.endsWith('.json') && !p.conflicts.has(`${key}.json`)) || !key.startsWith(CONFLICTS_DIR)) continue;
      const name = key.slice(CONFLICTS_DIR.length);
      const side = p.conflicts.get(`${key}.json`);
      let path: string;
      let source: ConflictSource;
      let found_at: string;
      let docId: string | null = null;
      let owner: ConflictInfo['owner'];
      let cause: ConflictInfo['cause'];
      let unread = false;
      let kind: ConflictInfo['kind'];
      let goneStem: string | null = null;
      if (side) {
        const j = JSON.parse(side) as Pick<ConflictInfo, 'path' | 'source' | 'found_at' | 'owner' | 'cause'> & { id?: string; notice_read?: boolean };
        unread = !j.notice_read;
        ({ path, source, found_at, owner, cause } = j);
        kind = fileKind(path);
        docId = j.id ?? null;
        path = this.followed(p, j.path, j.id);
      } else {
        const own = parseOwnCopy(name);
        if (!own) continue;
        docId = own.docId;
        const n = p.nodes.get(own.docId);
        path = n ? this.path(p, n) : '';
        if (!n) goneStem = own.stem;
        source = 'kalem';
        kind = 'doc';
        owner = 'other';
        cause = 'clash';
        found_at = iso(own.secs * 1000, this.tzOffsetMin);
      }
      const node = docId ? p.nodes.get(docId) : this.nodeAtPath(p, path);
      out.push({
        id: name,
        path,
        doc_id: node?.id ?? docId,
        title: node?.title ?? goneStem ?? (path === 'kalem.yaml' ? p.info.title : path.split('/').pop()!),
        kind,
        source,
        found_at,
        ...(owner ? { owner } : {}),
        ...(cause ? { cause } : {}),
        ...(unread ? { notice_unread: true } : {}),
      });
    }
    return out.sort((a, b) => Date.parse(a.found_at) - Date.parse(b.found_at) || (a.id < b.id ? -1 : 1));
  }

  private followed(p: MockProject, path: string, id: string | undefined): string {
    if (!id) return path;
    const folder = fileKind(path) === 'folder';
    const n = p.nodes.get(id);
    if (n) return folder ? `${this.path(p, n)}/_folder.yaml` : this.path(p, n);
    const atOld = this.nodeAtPath(p, path);
    return atOld && atOld.id !== id ? '' : path;
  }

  private nodeAtPath(p: MockProject, path: string): MockNode | undefined {
    const target = path.endsWith('/_folder.yaml') ? path.slice(0, -'/_folder.yaml'.length) : path;
    for (const n of p.nodes.values()) if (this.path(p, n) === target) return n;
    return undefined;
  }

  private conflict(p: MockProject, id: string): { info: ConflictInfo; text: string } {
    const info = this.conflictsList(p).find((c) => c.id === id);
    if (!info) throw err('not_found', `no such conflict: ${id}`);
    return { info, text: p.conflicts.get(CONFLICTS_DIR + id)! };
  }

  private conflictRead(id: string, g: DiffGranularity): ConflictDetail {
    const p = this.need();
    const { info, text } = this.conflict(p, id);
    let mine: string | null;
    let theirs: string;
    if (info.kind === 'doc') {
      const n = info.doc_id ? p.nodes.get(info.doc_id) : undefined;
      mine = n ? n.body : null;
      theirs = splitFront(text).body;
    } else if (info.kind === 'sketch') {
      mine = this.sketchStore.get(`${p.root}::${info.path}`) ?? null;
      theirs = text;
      return {
        info,
        mine,
        theirs,
        diff: { ops: [], inserted: { words: 0, chars: 0 }, deleted: { words: 0, chars: 0 } },
      };
    } else {
      mine = this.trackedFiles(p)[info.path] ?? null;
      theirs = text;
    }
    return { info, mine, theirs, diff: diffTexts(mine ?? '', theirs, g) };
  }

  private checkConflictOpen(instance: unknown): void {
    if (instance !== undefined && instance !== this.openContext?.instance) {
      throw err('no_project', 'This book is no longer open');
    }
  }

  private scopedConflicts(instance: string): ConflictList {
    this.checkConflictOpen(instance);
    return { instance, sequence: this.conflictSequence, conflicts: this.conflictsList(this.need()) };
  }

  private emitConflict(key: string): ConflictInfo | null {
    this.conflictSequence++;
    const list = this.scopedConflicts(this.openContext!.instance);
    const fresh = list.conflicts.filter((row) => CONFLICTS_DIR + row.id === key);
    this.emit(SYNC_CONFLICT, list.conflicts);
    this.emit(CONFLICT_ARRIVAL, { list, fresh });
    return fresh[0] ?? null;
  }

  private pendingConflict(p: MockProject, id: string): { resolution: Resolution; revision: string; result?: ConflictResolved } | null {
    const data = p.conflicts.get(`${CONFLICTS_DIR}.pending-${id}.json`);
    return data ? JSON.parse(data) : null;
  }

  private conflictCompare(instance: string, id: string, g: DiffGranularity): ConflictCompare {
    this.checkConflictOpen(instance);
    const p = this.need();
    const detail = this.conflictRead(id, g);
    const { info } = detail;
    const raw = this.trackedFiles(p)[info.path] ?? null;
    const saved = p.conflicts.get(CONFLICTS_DIR + id)!;
    const node = info.doc_id ? p.nodes.get(info.doc_id) : null;
    const members = node?.children.map((id) => ({ id, title: p.nodes.get(id)!.title })) ?? [];
    const parseOrder = (bytes: string | null): { order: ConflictOrder; rest?: unknown } => {
      if (bytes === null) return { order: { kind: 'missing' } };
      try {
        const parsed = parseYaml(bytes);
        if (!isObj(parsed)) return { order: { kind: 'invalid' } };
        const { order = [], ...rest } = parsed;
        if (!Array.isArray(order) || !order.every((id): id is string => typeof id === 'string')) return { order: { kind: 'invalid' } };
        return { rest, order: { kind: 'order', entries: order.map((id, index) => {
          const matches = members.filter((member) => member.id === id);
          return { id, position: index + 1, title: matches.length === 1 ? matches[0].title : null, status: matches.length === 1 ? 'found' : matches.length === 0 ? 'missing' : 'ambiguous' };
        }) } };
      } catch {
        return { order: { kind: 'invalid' } };
      }
    };
    const pending = this.pendingConflict(p, id);
    const { notice_unread: _unread, ...copyInfo } = info;
    const revision = hashBody(JSON.stringify([instance, copyInfo, raw, saved, node?.parent, members]));
    let folder: ConflictCompare['folder'] = null;
    if (info.kind === 'folder') {
      const current = parseOrder(raw);
      const copy = parseOrder(saved);
      folder = { current: current.order, saved: copy.order, metadata_changed: JSON.stringify(current.rest) !== JSON.stringify(copy.rest) };
    }
    const savedId = idInText(saved);
    const saved_refusal = folder && raw === null && this.heldFolderFiles.get(p)?.has(info.path) ? 'deferred' :
      (!info.path || this.unsafeConflictTarget) ? 'unsafe_target' : folder?.saved.kind === 'invalid'
      ? 'invalid' : folder && savedId && savedId !== info.doc_id ? 'unsafe_target' : null;
    return { instance, detail, revision, folder, saved_refusal, cleanup_pending: pending?.result !== undefined, pending_finishable: pending?.revision === revision && pending?.result === undefined, pending_resolution: pending?.resolution ?? null };
  }

  private conflictDiscard(instance: string, id: string, revision: string, resolution: Resolution): ConflictCompare {
    const compare = this.conflictCompare(instance, id, 'word');
    if (compare.revision !== revision || compare.cleanup_pending ||
      JSON.stringify(compare.pending_resolution) !== JSON.stringify(resolution)) {
      throw err('invalid', 'The conflict changed');
    }
    this.need().conflicts.delete(`${CONFLICTS_DIR}.pending-${id}.json`);
    return this.conflictCompare(instance, id, 'word');
  }

  private conflictChoose(instance: string, id: string, revision: string, resolution: Resolution, preparedOnly = false): ConflictOutcome {
    if (!this.open || instance !== this.openContext?.instance) return { kind: 'refused', instance, reason: 'wrong_open' };
    const p = this.open;
    const pending = this.pendingConflict(p, id);
    const refused = (reason: Extract<ConflictOutcome, { kind: 'refused' }>['reason']): ConflictOutcome =>
      ({ kind: 'refused', instance, reason });
    try {
      const compare = this.conflictCompare(instance, id, 'word');
      if (compare.revision !== revision && pending?.revision !== revision) return refused('stale');
      if (preparedOnly && (!pending || pending.result || pending.revision !== compare.revision ||
        JSON.stringify(pending.resolution) !== JSON.stringify(resolution))) return refused('stale');
      if (pending?.result && JSON.stringify(pending.resolution) !== JSON.stringify(resolution)) return refused('stale');
      if (!pending?.result && resolution.kind !== 'mine') {
        if (compare.folder && resolution.kind === 'merged') return refused('unsafe_target');
        if (resolution.kind === 'theirs' && compare.saved_refusal) return refused(compare.saved_refusal);
      }
      const marker = `${CONFLICTS_DIR}.pending-${id}.json`;
      let first: ConflictResolved;
      try {
        first = pending?.result ?? this.conflictResolve(id, resolution, true);
      } catch (error) {
        if (resolution.kind !== 'mine' && (error as IpcError)?.kind === 'io') {
          p.conflicts.set(marker, JSON.stringify({ resolution, revision }));
        }
        throw error;
      }
      const { info } = compare.detail;
      const doc = info.kind === 'doc' && info.doc_id ? p.nodes.get(info.doc_id) : undefined;
      const changed = first.wrote_target && doc ? [this.docChange(doc)] : [];
      const result = { ...first, instance, changed, tree: this.tree(p) };
      this.conflictSequence++;
      try {
        this.fileWrite();
      } catch {
        p.conflicts.set(marker, JSON.stringify({ resolution, revision, result }));
        const list = this.scopedConflicts(instance);
        return { kind: 'cleanup_pending', list, result: { ...result, sequence: list.sequence, conflicts: list.conflicts } };
      }
      p.conflicts.delete(marker);
      p.conflicts.delete(CONFLICTS_DIR + id);
      p.conflicts.delete(`${CONFLICTS_DIR}${id}.json`);
      this.guardedConflicts.delete(id);
      const list = this.scopedConflicts(instance);
      return { kind: 'applied', list, result: { ...result, sequence: list.sequence, conflicts: list.conflicts } };
    } catch (error) {
      const kind = (error as IpcError)?.kind;
      return refused(kind === 'not_found' ? 'stale' : kind === 'invalid' || kind === 'format' ? 'invalid' : 'retry');
    }
  }

  private conflictResolve(id: string, res: Resolution, guarded = false): ConflictResolved {
    const p = this.need();
    if (!res || (res.kind !== 'mine' && res.kind !== 'theirs' && res.kind !== 'merged')) {
      throw `invalid args \`resolution\` for command \`conflict_resolve\`: ${JSON.stringify(res)}`;
    }
    const { info, text } = this.conflict(p, id);
    let next = info.path === '' ? null : res.kind === 'theirs' ? text : res.kind === 'merged' ? res.text : null;
    if (next !== null && info.kind === 'folder' && info.doc_id && !idInText(next)) {
      next = `id: ${info.doc_id}\n${next}`;
    }
    if (res.kind === 'merged' && ['project', 'folder', 'collections'].includes(info.kind)) {
      try {
        parseYaml(res.text);
      } catch (e) {
        throw err('invalid', `${info.path} would not be valid YAML: ${(e as Error).message}`);
      }
    }
    const h = this.historyOf(p);
    if (h.enabled) this.hist.checkpoint(h, 'before_resolve');
    const before = this.bodies(p);
    this.writes = 0;
    const current = this.trackedFiles(p)[info.path];
    if (next !== null && next !== current) {
      this.fileWrite();
      if (current !== undefined && !h.enabled) p.recovery.set(`.kalem/recovery/previous-${id}`, current);
      this.hist.touch(h);
      this.applyFile(p, info, next, res.kind === 'merged');
    }
    if (!guarded) {
      p.conflicts.delete(CONFLICTS_DIR + id);
      p.conflicts.delete(`${CONFLICTS_DIR}${id}.json`);
      this.conflictSequence++;
    }
    if (next === null || res.kind === 'merged') {
      const dot = id.lastIndexOf('.');
      const [stem, ext] = dot > 0 ? [id.slice(0, dot), id.slice(dot)] : [id, ''];
      let to = `.kalem/recovery/${stem}${ext}`;
      for (let i = 2; p.recovery.has(to); i++) to = `.kalem/recovery/${stem}-${i}${ext}`;
      p.recovery.set(to, text);
    }
    const version = next !== null && next !== current && h.enabled ? this.hist.commit(h, 'resolve', null, info.title) : null;
    return {
      instance: this.openContext?.instance, sequence: this.conflictSequence, wrote_target: next !== null && next !== current,
      conflicts: this.conflictsList(p), version: this.hist.asVersion(h, version), changed: this.changedDocs(p, before), tree: this.tree(p) };
  }

  private applyFile(p: MockProject, info: ConflictInfo, text: string, bodyOnly: boolean): void {
    if (info.kind === 'doc') {
      const n = info.doc_id ? p.nodes.get(info.doc_id) : undefined;
      if (!n) throw err('not_found', `the scene is gone: ${info.path}`);
      if (bodyOnly) {
        n.body = text;
        return;
      }
      const { front, body } = splitFront(text);
      n.body = body;
      if (front !== null) this.applyFront(n, parseYaml(front));
    } else if (info.kind === 'folder') {
      const n = info.doc_id ? p.nodes.get(info.doc_id) : undefined;
      const y = parseYaml(text);
      if (!n || !isObj(y)) return;
      this.applyFront(n, y);
      if (Array.isArray(y.order)) {
        const listed = [...new Set(y.order.map(String).filter((c) => n.children.includes(c)))];
        n.children = [...listed, ...n.children.filter((c) => !listed.includes(c))];
      }
      const eol = text.includes('\r\n') ? '\r\n' : '\n';
      n.raw = { lines: text.replace(/\r?\n$/, '').split(eol), eol, finalEol: text.endsWith('\n'), base: baseOf(this.pairsOf(n)) };
    } else if (info.kind === 'project') this.applyProjectYaml(p, text);
    else if (info.kind === 'collections') this.setCollectionsText(p, text);
    else if (info.kind === 'sketch') {
      this.sketchStore.set(`${p.root}::${info.path}`, text);
      this.emit(ASSETS_CHANGED, this.assetList(p));
      this.emit(SKETCH_SAVED, { path: info.path, rev_hash: hashBody(text) });
    }
  }

  private applyFront(n: MockNode, y: unknown): void {
    if (!isObj(y)) return;
    const t = (v: unknown) => text(v);
    if (t(y.title)) n.title = t(y.title)!;
    n.label = t(y.label);
    n.status = t(y.status);
    n.synopsis = t(y.synopsis);
    n.keywords = Array.isArray(y.keywords) ? y.keywords.map(t).filter((k): k is string => k !== null) : [];
    n.target = typeof y.target === 'number' ? y.target : null;
    n.meta = isObj(y.meta) ? (clone(y.meta) as Record<string, JsonValue>) : {};
    if (n.kind === 'doc') n.type = t(y.type);
    else n.default_type = t(y.default_type);
  }

  dropConflict(relPath: string, body: string): ConflictInfo | null {
    this.onChange();
    const p = this.need();
    const files = this.trackedFiles(p);
    const found = detectConflict(
      relPath,
      (x) => x in files,
      (x) => idInText(x === relPath ? body : (files[x] ?? '')),
      this.config.oneDrive ?? p.root.split('/').some((seg) => seg.startsWith('OneDrive')),
    );
    if (!found && kindOfPath(relPath)) {
      this.externalCodexEdit(relPath, body);
      return null;
    }
    if (!found) {
      const dir = relPath.slice(0, relPath.lastIndexOf('/'));
      const folder = dir === 'manuscript' ? p.nodes.get(p.rootId) : this.nodeAtPath(p, dir);
      if (!folder || folder.kind !== 'folder' || !relPath.endsWith('.md')) throw new Error(`not a conflict copy, and no folder for ${relPath}`);
      const { front, body: b } = splitFront(body);
      const y = front !== null ? parseYaml(front) : null;
      const title = (isObj(y) ? text(y.title) : null) ?? relPath.slice(dir.length + 1, -3);
      this.addNode(p, folder.id, 'doc', title, null, { body: b });
      this.touchOpen();
      this.emit(EXTERNAL_CHANGE, { kind: 'tree_changed' });
      this.refreshMentions();
      return null;
    }
    let secs = Math.floor(this.now / 1000);
    for (const [k, v] of p.conflicts) if (k.endsWith('.json')) secs = Math.max(secs, Date.parse(JSON.parse(v).found_at) / 1000 + 1);
    while (p.conflicts.has(conflictName(found.original, found.source, secs))) secs++;
    const key = conflictName(found.original, found.source, secs);
    p.conflicts.set(key, body);
    const kind = fileKind(found.original);
    const origId = kind === 'doc' || kind === 'folder' ? (idInText(files[found.original] ?? '') ?? idInText(body)) : null;
    p.conflicts.set(
      `${key}.json`,
      JSON.stringify({ path: found.original, source: found.source, cause: 'clash', found_at: iso(secs * 1000, this.tzOffsetMin), ...(origId ? { id: origId } : {}) }),
    );
    return this.emitConflict(key);
  }

  conflictCopy(id: string, source: Exclude<ConflictSource, 'kalem'>, body?: string): { path: string; text: string } {
    const p = this.need();
    const n = this.doc(p, id);
    const path = this.path(p, n);
    const stem = path.slice(0, -3);
    const copy =
      source === 'syncthing'
        ? `${stem}.sync-conflict-20261022-101500-ABCDEFG.md`
        : source === 'dropbox'
          ? `${stem} (Kai's conflicted copy 2026-10-22).md`
          : `${stem}-LAPTOP7.md`;
    return { path: copy, text: this.render({ ...n, body: body ?? `${n.body}\nA line written on the laptop.\n` }) };
  }

  historyRaw(): { id: string; parent: string | null; kind: string; reason: string | null; title: string | null; at: string; tag: string | null; origin: string | null }[] {
    const h = this.historyOf(this.current());
    return h.versions.map((v) => ({
      id: v.id,
      parent: v.parent,
      kind: v.kind,
      reason: v.reason,
      title: v.title,
      origin: v.origin ?? null,
      at: iso(v.at, this.tzOffsetMin),
      tag: v.tag,
    }));
  }

  setOneDrive(on: boolean | null): void {
    const { oneDrive: _, ...rest } = this.config;
    this.config = on === null ? rest : { ...rest, oneDrive: on };
  }

  setHistoryLocation(loc: HistoryLocation | 'broken'): void {
    this.config = { ...this.config, historyLocation: loc };
  }

  private projectCreate(
    path: string,
    title: string,
    template: ProjectTemplate | null = null,
    lang: string | null = null,
  ): ProjectSnapshot {
    if (!path) throw err('invalid', 'path is empty');
    if (!title?.trim()) throw err('invalid', 'title is empty');
    if (this.projects.has(path)) throw err('already_exists', `folder is not empty: ${path}`);
    const p = this.newProject(path, title.trim());
    const resolvedLang = lang?.trim() === 'id' ? 'id' : 'en';
    if (lang) p.info.lang = resolvedLang;
    if (template === 'comic') {
      p.info.storyboard = { format: 'manga', first_page_side: 'left', page_target: 16 };
      p.info.statuses = [
        { id: 'outline', name: null, color: 'nezumi' },
        { id: 'rough', name: null, color: 'kaki' },
        { id: 'pencils', name: null, color: 'ai' },
        { id: 'inks', name: null, color: 'fuji' },
        { id: 'lettered', name: null, color: 'kuchiba' },
        { id: 'done', name: null, color: 'koke' },
      ];
      const chTitle = resolvedLang === 'id' ? 'Bab 1' : 'Chapter 1';
      const body =
        resolvedLang === 'id'
          ? '\n## Page — Pembuka\n\n### Panel\n[wide] Adegan pembuka bab.\n\n## Page\n\n### Panel\n\n'
          : '\n## Page — Opening\n\n### Panel\n[wide] Opening beat of the chapter.\n\n## Page\n\n### Panel\n\n';
      const ch = this.addNode(p, p.rootId, 'doc', chTitle, null, {
        status: 'outline',
        type: 'comic',
        extra: [['compile', false]],
        body,
      });
      ch.name = resolvedLang === 'id' ? 'bab-1.md' : 'chapter-1.md';
    }
    this.touchRecent(p);
    this.openProject(p);
    return this.snapshot(p);
  }

  private projectStoryboardSet(defaults: StoryboardDefaults): StoryboardDefaults {
    const p = this.need();
    if (!defaults || defaults.page_target < 1 || defaults.page_target > 500) {
      throw err('invalid', 'storyboard page_target must be between 1 and 500');
    }
    p.info.storyboard = { ...defaults };
    return { ...defaults };
  }

  private storyboardPrevChapterEnd(docId: string): PrevChapterEnd | null {
    const p = this.need();
    this.node(p, docId);
    const docs: BinderNode[] = [];
    const walk = (n: BinderNode) => {
      if (n.kind === 'doc') docs.push(n);
      else n.children.forEach(walk);
    };
    walk(this.binderNode(p, p.rootId));
    const idx = docs.findIndex((d) => d.id === docId);
    if (idx <= 0) return null;
    let prev: BinderNode | null = null;
    for (let i = idx - 1; i >= 0; i--) {
      if (docs[i].doc_type === 'comic') {
        prev = docs[i];
        break;
      }
    }
    if (!prev) return null;
    const node = this.node(p, prev.id);
    const defaults = p.info.storyboard;
    const format: ComicFormat = prev.comic?.format ?? defaults?.format ?? 'manga';
    const firstSide: PageSide =
      prev.comic?.first_page_side ?? defaults?.first_page_side ?? (format === 'manga' ? 'left' : 'right');
    const firstFolio = prev.comic?.first_folio ?? 1;
    const parsed = parseStoryboard(node.body);
    const laid = layoutStoryboard(parsed, format, firstSide, firstFolio, null);
    return { title: prev.title, side: laid.next_chapter.side, folio: laid.next_chapter.folio };
  }

  private storyboardRoughsList(): AssetInfo[] {
    const p = this.need();
    const refs = this.assetRefs(p);
    const out: AssetInfo[] = Object.keys(this.assetsOf(p))
      .filter((path) => path.startsWith(`${ASSETS_DIR}/roughs/`))
      .map((path) => this.assetInfo(p, path, refs));
    const prefix = `${p.root}::${ASSETS_DIR}/roughs/`;
    for (const [key, raw] of this.sketchStore) {
      if (!key.startsWith(prefix)) continue;
      const relPath = key.slice(p.root.length + 2);
      try {
        const doc = JSON.parse(raw) as SketchDoc;
        out.push({
          path: relPath,
          bytes: new TextEncoder().encode(raw).length,
          width: doc.vb[0],
          height: doc.vb[1],
          format: 'ksketch',
          refs: refs.get(relPath) ?? 0,
        });
      } catch {
      }
    }
    return out.sort((a, b) => (a.path < b.path ? -1 : a.path > b.path ? 1 : 0));
  }

  private relativeRoughPath(docPath: string, assetPath: string): string {
    const docDir = docPath.split('/').slice(0, -1);
    const assetParts = assetPath.split('/');
    const assetDir = assetParts.slice(0, -1);
    let common = 0;
    while (common < docDir.length && common < assetDir.length && docDir[common] === assetDir[common]) {
      common++;
    }
    const ups = Array.from({ length: docDir.length - common }, () => '..');
    return [...ups, ...assetParts.slice(common)].join('/');
  }

  private storeMockRough(p: MockProject, name: string, bytes: Uint8Array): { path: string; asset: AssetInfo; deduped: boolean } {
    const plan = planAsset(bytes);
    if (!plan) throw err('invalid', REFUSALS[refusalOf(bytes) ?? 'format']);
    const assets = this.assetsOf(p);
    const existing = Object.keys(assets).find(
      (k) => k.startsWith(`${ASSETS_DIR}/roughs/`) && hashOfName(k) === plan.hash,
    );
    if (existing) {
      return { path: existing, asset: this.assetInfo(p, existing), deduped: true };
    }
    const path = `${ASSETS_DIR}/roughs/${assetFileName(name, plan.hash, 'jpg')}`;
    assets[path] = {
      b64: encodeBase64(bytes),
      mime: 'image/jpeg',
      width: Math.min(plan.width, 1600),
      height: Math.min(plan.height, 1600),
      bytes: bytes.length,
      ext: 'jpg',
    };
    this.storyboardRoughMtimes.set(path, this.now);
    return { path, asset: this.assetInfo(p, path), deduped: false };
  }

  private storyboardAttachRough(docId: string, input: RoughAttachInput): RoughAttached {
    const p = this.need();
    const n = this.node(p, docId);
    const docPath = this.path(p, n);
    let name: string;
    let bytes: Uint8Array;
    if (input.kind === 'bytes') {
      if (input.data_b64.length > Math.ceil((MAX_ASSET_BYTES * 4) / 3) + 4) {
        throw err('invalid', REFUSALS.too_big);
      }
      const decoded = decodeBase64(input.data_b64);
      if (!decoded) throw err('invalid', REFUSALS.bad_data);
      name = input.name;
      bytes = decoded;
    } else {
      if (!isAbsolutePath(input.path)) throw err('invalid', `the path must be absolute: ${input.path}`);
      const f = this.hostFiles.get(input.path);
      if (!f) throw err('not_found', `no such file: ${input.path}`);
      bytes = decodeBase64(f.b64) ?? new Uint8Array();
      name = input.path.split(/[\\/]/).pop() ?? 'rough';
    }
    const stored = this.storeMockRough(p, name, bytes);
    this.emit(ASSETS_CHANGED, this.assetList(p));
    return {
      asset: stored.asset,
      rel_path: this.relativeRoughPath(docPath, stored.path),
      deduped: stored.deduped,
    };
  }

  private storyboardPickLinkedFolder(docId: string): string | null {
    const p = this.need();
    this.node(p, docId);
    const next = this.dialogResults.shift();
    if (typeof next !== 'string' || !next) return null;
    if (next === p.root || next.startsWith(`${p.root}/`)) {
      throw err('invalid', 'linked folder cannot be inside the project folder');
    }
    if (this.storyboardLinkedFolders.get(docId) !== next) {
      this.storyboardLinkedFolders.set(docId, next);
      this.storyboardRefreshRecords.delete(docId);
    }
    return next;
  }

  private storyboardScanLinkedFolder(docId: string): RefreshScanPlan {
    const p = this.need();
    const n = this.node(p, docId);
    const folder = this.storyboardLinkedFolders.get(docId);
    if (!folder) throw err('invalid', 'no linked folder configured for this chapter');
    const bn = this.binderNode(p, docId);
    const parsed = parseStoryboard(n.body);
    const defaults = p.info.storyboard;
    const format: ComicFormat = bn.comic?.format ?? defaults?.format ?? 'manga';
    const firstSide: PageSide =
      bn.comic?.first_page_side ?? defaults?.first_page_side ?? (format === 'manga' ? 'left' : 'right');
    const firstFolio = bn.comic?.first_folio ?? 1;
    const laid = layoutStoryboard(parsed, format, firstSide, firstFolio, null);
    const prefix = folder.endsWith('/') ? folder : `${folder}/`;
    const records = this.storyboardRefreshRecords.get(docId) ?? new Map();
    const assets = this.assetsOf(p);
    const files = [...this.hostFiles.entries()]
      .filter(([fp]) => fp.startsWith(prefix) && !fp.slice(prefix.length).includes('/'))
      .sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0));

    const scanId = `scan-${++this.saveGeneration}`;
    const entries: RefreshScanPlan['entries'] = [];
    const heldEntries: Array<{ fileName: string; path: string; b64: string; width: number; height: number; targetBlockIndex: number | null }> = [];
    for (let i = 0; i < files.length; i++) {
      const [fp, img] = files[i];
      const fileName = fp.slice(prefix.length);
      const bytes = decodeBase64(img.b64) ?? new Uint8Array();
      const s = sniff(bytes);
      const width = s?.width ?? 800;
      const height = s?.height ?? 1100;
      const rec = records.get(fileName);
      const anchoredBlock = rec
        ? parsed.blocks.find((b) => b.rough && b.rough.path.endsWith(rec.assetPath.split('/').pop() ?? ''))
        : undefined;
      let status: RefreshScanPlan['entries'][number]['status'] = 'unmatched';
      let targetBlockIndex: number | null = null;
      if (rec && anchoredBlock && assets[rec.assetPath] && rec.sourceB64 === img.b64) {
        status = 'unchanged';
        targetBlockIndex = anchoredBlock.index;
      } else {
        const m = fileName.match(/(\d+)(?!.*\d)/);
        if (m) {
          const num = Number.parseInt(m[1], 10);
          for (const row of laid.rows) {
            for (const slot of row.slots) {
              if (slot.kind === 'block' && slot.folio_start === num && slot.folio_end === num) {
                targetBlockIndex = slot.block_index;
                status = 'matched';
              }
            }
          }
        }
      }
      const targetBlock = targetBlockIndex !== null ? parsed.blocks[targetBlockIndex] : undefined;
      entries.push({
        entry_index: i,
        file_name: fileName,
        status,
        target_block_index: targetBlockIndex,
        width,
        height,
        orientation: 1,
        oriented_landscape: Boolean(targetBlock && targetBlock.kind === 'page' && width / Math.max(height, 1) > 1.15),
        reason: null,
      });
      heldEntries.push({ fileName, path: fp, b64: img.b64, width, height, targetBlockIndex });
    }
    this.storyboardScans.set(scanId, { docId, folder, entries: heldEntries });
    return { scan_id: scanId, doc_id: docId, folder, truncated: false, entries };
  }

  private storyboardApplyRefresh(
    docId: string,
    scanId: string,
    decisions: RefreshDecision[],
  ): RefreshApplyResult {
    const p = this.need();
    const n = this.node(p, docId);
    const docPath = this.path(p, n);
    const scan = this.storyboardScans.get(scanId);
    if (!scan || scan.docId !== docId) {
      throw err('invalid', 'scan result expired; run Refresh roughs again');
    }
    const parsed = parseStoryboard(n.body);
    const replacements: RefreshApplyResult['replacements'] = [];
    const nextRecords = new Map<string, { assetPath: string; sourceB64: string; width: number; height: number }>();
    for (const dec of decisions) {
      const held = scan.entries[dec.entry_index];
      if (!held) throw err('invalid', 'invalid scan entry index');
      const live = this.hostFiles.get(held.path);
      if (!live || live.b64 !== held.b64) {
        throw err('invalid', `${held.fileName} changed since scan; run Refresh roughs again`);
      }
      const block = parsed.blocks[dec.target_block_index];
      if (!block || block.kind === 'blank') throw err('invalid', 'invalid target page block index');
      const bytes = decodeBase64(live.b64) ?? new Uint8Array();
      const stored = this.storeMockRough(p, held.fileName, bytes);
      const oldAsset = block.rough
        ? `${ASSETS_DIR}/roughs/${block.rough.path.split('/').pop() ?? ''}`
        : null;
      nextRecords.set(held.fileName, {
        assetPath: stored.path,
        sourceB64: held.b64,
        width: held.width,
        height: held.height,
      });
      replacements.push({
        target_block_index: dec.target_block_index,
        old_asset_path: oldAsset,
        new_asset_path: stored.path,
        rel_path: this.relativeRoughPath(docPath, stored.path),
        file_name: held.fileName,
        expected_block_count: parsed.blocks.length,
        expected_label: block.label ?? null,
      });
    }
    const token = `tok-${++this.saveGeneration}`;
    this.storyboardPendingTokens.set(token, { docId, folder: scan.folder, records: nextRecords });
    return { token, replacements };
  }

  private storyboardCommitRefresh(token: string): null {
    this.need();
    const entry = this.storyboardPendingTokens.get(token);
    if (!entry) throw err('invalid', 'refresh token invalid or expired');
    this.storyboardPendingTokens.delete(token);
    const cur = this.storyboardRefreshRecords.get(entry.docId) ?? new Map();
    for (const [k, v] of entry.records) cur.set(k, v);
    this.storyboardRefreshRecords.set(entry.docId, cur);
    return null;
  }

  private storyboardUnusedRoughs(exclude: string[]): UnusedRoughInfo[] {
    const p = this.need();
    const refs = this.assetRefs(p);
    const excluded = new Set(exclude);
    const assets = this.assetsOf(p);
    const out: UnusedRoughInfo[] = [];
    for (const path of Object.keys(assets).sort()) {
      if (!path.startsWith(`${ASSETS_DIR}/roughs/`)) continue;
      if ((refs.get(path) ?? 0) > 0 || excluded.has(path)) continue;
      const mtime = this.storyboardRoughMtimes.get(path) ?? 0;
      const ageSecs = Math.max(0, Math.floor((this.now - mtime) / 1000));
      out.push({ path, bytes: assets[path].bytes, age_secs: ageSecs, eligible: ageSecs >= 86400 });
    }
    return out;
  }

  private storyboardPruneUnusedRoughs(paths: string[], exclude: string[]): PruneRoughsResult {
    const p = this.need();
    const refs = this.assetRefs(p);
    const excluded = new Set(exclude);
    const assets = this.assetsOf(p);
    const deleted: string[] = [];
    const kept: string[] = [];
    const skipped: string[] = [];
    const histOn = this.historyOf(p).enabled;
    for (const path of paths) {
      if (!path.startsWith(`${ASSETS_DIR}/roughs/`) || !assets[path]) {
        skipped.push(path);
        continue;
      }
      if ((refs.get(path) ?? 0) > 0 || excluded.has(path)) {
        skipped.push(path);
        continue;
      }
      const mtime = this.storyboardRoughMtimes.get(path) ?? 0;
      const ageSecs = Math.max(0, Math.floor((this.now - mtime) / 1000));
      if (ageSecs < 86400) {
        skipped.push(path);
        continue;
      }
      this.storyboardRoughArchive.set(path, { ...assets[path] });
      delete assets[path];
      if (histOn) {
        deleted.push(path);
      } else {
        kept.push(`.kalem/kept/${path}`);
      }
    }
    if (deleted.length > 0 || kept.length > 0) {
      this.emit(ASSETS_CHANGED, this.assetList(p));
    }
    return { deleted, kept, skipped, history_on: histOn, checkpoint: null };
  }

  private storyboardSheetSave(
    docId: string,
    mode: SheetMode,
    outPath: string,
    includeSfx = false,
  ): string {
    const p = this.need();
    const n = this.node(p, docId);
    if (!isAbsolutePath(outPath)) throw err('invalid', `the path must be absolute: ${outPath}`);
    if (insideProject(outPath, p.root)) {
      throw err('invalid', 'exported files cannot go inside protected project folders or config files');
    }
    const finalPath = outPath.toLowerCase().endsWith('.txt') ? outPath : `${outPath}.txt`;
    if (insideProject(finalPath, p.root)) {
      throw err('invalid', 'exported files cannot go inside protected project folders or config files');
    }
    const bn = this.binderNode(p, docId);
    const defaults = p.info.storyboard;
    const format: ComicFormat = bn.comic?.format ?? defaults?.format ?? 'manga';
    const firstSide: PageSide =
      bn.comic?.first_page_side ?? defaults?.first_page_side ?? (format === 'manga' ? 'left' : 'right');
    const firstFolio = bn.comic?.first_folio ?? 1;
    const codexNames = this.liveEntries(p)
      .map((en) => this.entryOf(p, en))
      .filter((e) => e.kind === 'character')
      .flatMap((e) => [e.title, ...e.aliases.filter((a) => !a.disabled).map((a) => a.text)]);
    const parsed = parseStoryboard(n.body, codexNames);
    const laid = layoutStoryboard(parsed, format, firstSide, firstFolio, null);
    const content = formatSheet(parsed, laid, mode, includeSfx);
    const text =
      mode === 'balloons' || !bn.title.trim() ? content : `${bn.title}\n\n${content}`;
    this.hostFiles.set(finalPath, { b64: encodeBase64(new TextEncoder().encode(text)), large: false });
    return finalPath;
  }

  private comicExportPdf(docId: string, options: ComicPdfOptions, outPath: string): ComicPdfResult {
    const p = this.need();
    const n = this.node(p, docId);
    if (!isAbsolutePath(outPath)) throw err('invalid', `the path must be absolute: ${outPath}`);
    if (insideProject(outPath, p.root)) {
      throw err('invalid', 'exported files cannot go inside protected project folders or config files');
    }
    const finalPath = outPath.toLowerCase().endsWith('.pdf') ? outPath : `${outPath}.pdf`;
    if (insideProject(finalPath, p.root)) {
      throw err('invalid', 'exported files cannot go inside protected project folders or config files');
    }
    const bn = this.binderNode(p, docId);
    const defaults = p.info.storyboard;
    const format: ComicFormat = bn.comic?.format ?? defaults?.format ?? 'manga';
    const firstSide: PageSide =
      bn.comic?.first_page_side ?? defaults?.first_page_side ?? (format === 'manga' ? 'left' : 'right');
    const firstFolio = bn.comic?.first_folio ?? 1;
    const parsed = parseStoryboard(n.body);
    const laid = layoutStoryboard(parsed, format, firstSide, firstFolio, null);
    const warnings: CompileWarning[] = [];
    if (options.mode === 'rough_storyboard') {
      const assets = this.assetsOf(p);
      const docPath = this.path(p, n);
      let skipped = 0;
      for (const blk of parsed.blocks) {
        if (!blk.rough) continue;
        const resolved = resolveAsset(docPath, blk.rough.path);
        if (!resolved || !assets[resolved]) skipped++;
      }
      if (skipped > 0) warnings.push({ kind: 'images_skipped', count: skipped });
    }
    const pages = Math.max(1, options.mode === 'rough_storyboard' ? laid.rows.length : laid.page_count);
    this.hostFiles.set(finalPath, {
      b64: encodeBase64(new TextEncoder().encode(`%PDF-1.7\n% mock comic pdf ${pages} pages\n`)),
      large: false,
    });
    return { path: finalPath, pages, warnings };
  }

  private sketchStore = new Map<string, string>();

  private expectedSketchVb(kind: SketchKind, aspect: SketchAspect): [number, number] {
    if (kind === 'spread') return aspect === 'comic_us' ? [2000, 1500] : [2000, 1414];
    return aspect === 'comic_us' ? [1000, 1500] : [1000, 1414];
  }

  private storyboardSketchRead(relPath: string): SketchReadOutcome {
    const p = this.need();
    const m = /^_assets\/roughs\/(sk-[0-9a-f]{12})\.ksketch\.json$/.exec(relPath);
    if (!m) throw err('invalid', `invalid sketch path: ${relPath}`);
    const stem = m[1];
    const conflictCopies = this.conflictsList(p)
      .filter((c) => c.kind === 'sketch' && c.path === relPath)
      .map((c) => ({ id: c.id, source: c.source, found_at: c.found_at }));
    const recoveryCopies = [...p.recovery.keys()]
      .filter((k) => k.startsWith(`.kalem/recovery/live-${stem}-`) && k.endsWith('.json'))
      .sort()
      .map((path) => ({ path, name: path.split('/').pop() ?? path }));
    const raw = this.sketchStore.get(`${p.root}::${relPath}`);
    if (raw === undefined) {
      return {
        status: 'missing',
        rel_path: relPath,
        conflict_copies: conflictCopies,
        recovery_copies: recoveryCopies,
      };
    }
    const sketch = JSON.parse(raw) as SketchDoc;
    let refCount = 0;
    for (const n of p.nodes.values()) {
      if (n.kind !== 'doc') continue;
      const docPath = this.path(p, n);
      const re = /!\[[^\]]*\]\(([^)]+)\)/g;
      let hit: RegExpExecArray | null;
      while ((hit = re.exec(n.body)) !== null) {
        if (resolveAsset(docPath, hit[1]) === relPath) refCount++;
      }
    }
    return {
      status: 'loaded',
      sketch,
      rev_hash: hashBody(raw),
      ref_count: refCount,
      conflict_copies: conflictCopies,
      recovery_copies: recoveryCopies,
    };
  }

  getSketch(relPath: string): SketchDoc | null {
    const p = this.need();
    const raw = this.sketchStore.get(`${p.root}::${relPath}`);
    return raw ? (JSON.parse(raw) as SketchDoc) : null;
  }

  externalSketchEdit(relPath: string, next: SketchDoc): string {
    const p = this.need();
    const raw = JSON.stringify(next, null, 2);
    this.sketchStore.set(`${p.root}::${relPath}`, raw);
    this.emit(ASSETS_CHANGED, this.assetList(p));
    return hashBody(raw);
  }

  plantSketchConflict(relPath: string, theirs: SketchDoc, source: ConflictSource = 'kalem-sync'): ConflictInfo | null {
    const p = this.need();
    const stem = relPath.split('/').pop() ?? 'sketch.ksketch.json';
    const name = `${stem.replace(/\.ksketch\.json$/, '')}-${++this.saveGeneration}.ksketch.json`;
    const key = CONFLICTS_DIR + name;
    p.conflicts.set(key, JSON.stringify(theirs, null, 2));
    p.conflicts.set(
      `${key}.json`,
      JSON.stringify({
        path: relPath,
        source,
        found_at: iso(this.now, this.tzOffsetMin),
        owner: 'other',
        cause: 'clash',
      }),
    );
    return this.emitConflict(key);
  }

  private mergeMockSketches(mine: SketchDoc, theirs: SketchDoc): SketchDoc {
    if (mine.v !== 1 || theirs.v !== 1 || mine.kind !== theirs.kind || mine.vb[0] !== theirs.vb[0] || mine.vb[1] !== theirs.vb[1]) {
      throw err('invalid', 'sketches are incompatible for combine');
    }
    let tombs = [...new Set([...mine.tombstones, ...theirs.tombstones])].sort();
    if (tombs.length > 8000) tombs = tombs.slice(tombs.length - 8000);
    const tombSet = new Set(tombs);

    const mergeList = <T extends { id: string }>(prefix: 's' | 'f', aList: T[], bList: T[]): T[] => {
      const aMap = new Map(aList.filter((x) => !tombSet.has(x.id)).map((x) => [x.id, x]));
      const bMap = new Map(bList.filter((x) => !tombSet.has(x.id)).map((x) => [x.id, x]));
      const out: T[] = [];
      const ids = [...new Set([...aMap.keys(), ...bMap.keys()])].sort();
      for (const id of ids) {
        const a = aMap.get(id);
        const b = bMap.get(id);
        if (a && !b) {
          out.push(a);
        } else if (!a && b) {
          out.push(b);
        } else if (a && b) {
          const sa = JSON.stringify({ ...a, id: '' });
          const sb = JSON.stringify({ ...b, id: '' });
          if (sa === sb) {
            out.push(a);
          } else {
            const ha = hashBody(sa);
            const hb = hashBody(sb);
            const [first, second, secondStr] = ha <= hb ? [a, b, sb] : [b, a, sa];
            out.push(first);
            const ts12 = /^[sf]-([0-9a-f]{12})/.exec(id)?.[1] ?? '000000000000';
            const suffix = hashBody(`${id}${secondStr}`).slice(0, 12);
            out.push({ ...second, id: `${prefix}-${ts12}${suffix}` });
          }
        }
      }
      return out.sort((x, y) => (x.id < y.id ? -1 : x.id > y.id ? 1 : 0));
    };

    const underlayWin =
      theirs.underlay_rev > mine.underlay_rev
        ? theirs
        : mine.underlay_rev > theirs.underlay_rev
          ? mine
          : (theirs.underlay ?? '') > (mine.underlay ?? '')
            ? theirs
            : mine;

    return {
      ...mine,
      underlay: underlayWin.underlay,
      underlay_rev: Math.max(mine.underlay_rev, theirs.underlay_rev),
      strokes: mergeList('s', mine.strokes, theirs.strokes),
      frames: mergeList('f', mine.frames, theirs.frames),
      tombstones: tombs,
    };
  }

  private storyboardSketchCreate(
    kind: SketchKind,
    aspect: SketchAspect,
    underlay: string | null,
    seedFrom: SpreadSeed | null,
    cloneFrom: string | null,
  ): SketchCreated {
    const p = this.need();
    if (seedFrom && cloneFrom) throw err('invalid', 'seed_from and clone_from cannot both be set');
    const id = `sk-${(++this.saveGeneration).toString(16).padStart(12, '0').slice(-12)}`;
    const relPath = `${ASSETS_DIR}/roughs/${id}.ksketch.json`;
    let sketch: SketchDoc;
    if (cloneFrom) {
      const src = this.sketchStore.get(`${p.root}::${cloneFrom}`);
      if (!src) throw err('not_found', cloneFrom);
      sketch = { ...(JSON.parse(src) as SketchDoc), id };
    } else if (seedFrom) {
      const vb = this.expectedSketchVb('spread', aspect ?? 'manga_b5');
      const halfW = vb[0] / 2;
      const leadDx = seedFrom.is_rtl ? halfW : 0;
      const trailDx = seedFrom.is_rtl ? 0 : halfW;
      const strokes: SketchDoc['strokes'] = [];
      const frames: SketchDoc['frames'] = [];
      let itemSeq = 0;
      const appendHalf = (srcRel: string | null, dx: number) => {
        if (!srcRel) return;
        const srcRaw = this.sketchStore.get(`${p.root}::${srcRel}`);
        if (!srcRaw) return;
        const src = JSON.parse(srcRaw) as SketchDoc;
        const scaleX = src.vb[0] > 0 ? halfW / src.vb[0] : 1;
        const scaleY = src.vb[1] > 0 ? vb[1] / src.vb[1] : 1;
        for (const s of src.strokes) {
          const ts = (this.now + itemSeq++).toString(16).padStart(12, '0').slice(-12);
          const rand = (this.saveGeneration * 997 + itemSeq).toString(16).padStart(12, '0').slice(-12);
          strokes.push({
            id: `s-${ts}${rand}`,
            layer: s.layer,
            color: s.color,
            size: s.size,
            pts: s.pts.map(([x, y, pr]) => [
              Math.max(-200, Math.min(vb[0] + 200, Math.round(x * scaleX) + dx)),
              Math.max(-200, Math.min(vb[1] + 200, Math.round(y * scaleY))),
              pr,
            ]),
          });
        }
        for (const f of src.frames) {
          const ts = (this.now + itemSeq++).toString(16).padStart(12, '0').slice(-12);
          const rand = (this.saveGeneration * 997 + itemSeq).toString(16).padStart(12, '0').slice(-12);
          const scaledPoly = f.poly
            ? f.poly.map(([px, py]): [number, number] => [
                Math.max(-200, Math.min(vb[0] + 200, Math.round(px * scaleX) + dx)),
                Math.max(-200, Math.min(vb[1] + 200, Math.round(py * scaleY))),
              ])
            : undefined;
          frames.push({
            id: `f-${ts}${rand}`,
            layer: f.layer,
            x: Math.max(-200, Math.min(vb[0] + 200, Math.round(f.x * scaleX) + dx)),
            y: Math.max(-200, Math.min(vb[1] + 200, Math.round(f.y * scaleY))),
            w: Math.max(20, Math.round(f.w * scaleX)),
            h: Math.max(20, Math.round(f.h * scaleY)),
            ...(scaledPoly ? { poly: scaledPoly } : {}),
          });
        }
      };
      appendHalf(seedFrom.leading, leadDx);
      appendHalf(seedFrom.trailing, trailDx);
      sketch = {
        v: 1,
        id,
        kind: 'spread',
        aspect: aspect ?? 'manga_b5',
        vb,
        underlay: null,
        underlay_opacity: 25,
        underlay_visible: true,
        underlay_rev: 0,
        layers: { rough: { visible: true, opacity: 70 }, ink: { visible: true, opacity: 100 } },
        strokes,
        frames,
        tombstones: [],
      };
    } else {
      sketch = {
        v: 1,
        id,
        kind: kind ?? 'page',
        aspect: aspect ?? 'manga_b5',
        vb: this.expectedSketchVb(kind ?? 'page', aspect ?? 'manga_b5'),
        underlay,
        underlay_opacity: 25,
        underlay_visible: true,
        underlay_rev: underlay ? 1 : 0,
        layers: { rough: { visible: true, opacity: 70 }, ink: { visible: true, opacity: 100 } },
        strokes: [],
        frames: [],
        tombstones: [],
      };
    }
    const raw = JSON.stringify(sketch, null, 2);
    this.sketchStore.set(`${p.root}::${relPath}`, raw);
    const revHash = hashBody(raw);
    this.emit(ASSETS_CHANGED, this.assetList(p));
    this.emit(SKETCH_SAVED, { path: relPath, rev_hash: revHash });
    return { rel_path: relPath, rev_hash: revHash, sketch };
  }

  private storyboardSketchSave(relPath: string, sketch: SketchDoc, expectedHash: string): SketchSaveResult {
    const p = this.need();
    const m = /^_assets\/roughs\/(sk-[0-9a-f]{12})\.ksketch\.json$/.exec(relPath);
    if (!m) throw err('invalid', `invalid sketch path: ${relPath}`);
    if (sketch.id !== m[1]) throw err('invalid', `invalid sketch id: ${sketch.id}`);
    const key = `${p.root}::${relPath}`;
    const current = this.sketchStore.get(key);
    if (current === undefined) throw err('not_found', relPath);
    if (hashBody(current) !== expectedHash) throw err('conflict', 'sketch changed on disk');
    const raw = JSON.stringify(sketch, null, 2);
    this.sketchStore.set(key, raw);
    const revHash = hashBody(raw);
    this.emit(SKETCH_SAVED, { path: relPath, rev_hash: revHash });
    return { rev_hash: revHash, bytes: new TextEncoder().encode(raw).length };
  }

  private storyboardSketchKeepRecovery(relPath: string, localSketch: SketchDoc): string {
    const p = this.need();
    const m = /^_assets\/roughs\/(sk-[0-9a-f]{12})\.ksketch\.json$/.exec(relPath);
    if (!m) throw err('invalid', `invalid sketch path: ${relPath}`);
    if (localSketch.id !== m[1]) throw err('invalid', `invalid sketch id: ${localSketch.id}`);
    const secs = Math.floor(this.now / 1000);
    const body = JSON.stringify(localSketch, null, 2);
    const base = `.kalem/recovery/live-${m[1]}-${secs}.ksketch`;
    let to = `${base}.json`;
    for (let n = 2; ; n++) {
      const existing = p.recovery.get(to);
      if (existing === undefined || existing === body) break;
      to = `${base}-${n}.json`;
    }
    p.recovery.set(to, body);
    return to;
  }

  private storyboardSketchCombine(
    relPath: string,
    conflictId: string,
    _revision: string | null,
    mode: CombineMode,
    localSketch: SketchDoc | null,
  ): SketchReadResult {
    const p = this.need();
    const c = this.conflict(p, conflictId);
    const key = `${p.root}::${relPath}`;
    const theirs = JSON.parse(c.text) as SketchDoc;
    const currentRaw = this.sketchStore.get(key);
    const mine = localSketch ?? (currentRaw ? (JSON.parse(currentRaw) as SketchDoc) : theirs);
    let finalDoc: SketchDoc;
    if (mode === 'keep_theirs') {
      if (localSketch) this.storyboardSketchKeepRecovery(relPath, localSketch);
      finalDoc = theirs;
    } else if (mode === 'keep_mine') {
      finalDoc = mine;
    } else {
      finalDoc = this.mergeMockSketches(mine, theirs);
    }
    const raw = JSON.stringify(finalDoc, null, 2);
    this.sketchStore.set(key, raw);
    p.conflicts.delete(CONFLICTS_DIR + conflictId);
    p.conflicts.delete(`${CONFLICTS_DIR}${conflictId}.json`);
    this.conflictSequence++;
    this.emit(ASSETS_CHANGED, this.assetList(p));
    this.emit(SKETCH_SAVED, { path: relPath, rev_hash: hashBody(raw) });
    this.emit(SYNC_CONFLICT, this.conflictsList(p));
    const loaded = this.storyboardSketchRead(relPath);
    if (loaded.status !== 'loaded') throw err('not_found', relPath);
    return {
      sketch: loaded.sketch,
      rev_hash: loaded.rev_hash,
      ref_count: loaded.ref_count,
      conflict_copies: loaded.conflict_copies,
      recovery_copies: loaded.recovery_copies,
    };
  }

  private storyboardSketchCombineRecovery(
    relPath: string,
    recoveryName: string,
    localSketch: SketchDoc | null,
  ): SketchReadResult {
    const p = this.need();
    const recPath = `.kalem/recovery/${recoveryName}`;
    const recRaw = p.recovery.get(recPath);
    if (recRaw === undefined) throw err('not_found', recoveryName);
    const recDoc = JSON.parse(recRaw) as SketchDoc;
    const key = `${p.root}::${relPath}`;
    const diskRaw = this.sketchStore.get(key);
    let merged = diskRaw ? this.mergeMockSketches(JSON.parse(diskRaw) as SketchDoc, recDoc) : recDoc;
    if (localSketch) {
      merged = this.mergeMockSketches(localSketch, merged);
    }
    const raw = JSON.stringify(merged, null, 2);
    this.sketchStore.set(key, raw);
    p.recovery.delete(recPath);
    if (diskRaw === undefined) {
      this.emit(ASSETS_CHANGED, this.assetList(p));
    }
    this.emit(SKETCH_SAVED, { path: relPath, rev_hash: hashBody(raw) });
    const loaded = this.storyboardSketchRead(relPath);
    if (loaded.status !== 'loaded') throw err('not_found', relPath);
    return {
      sketch: loaded.sketch,
      rev_hash: loaded.rev_hash,
      ref_count: loaded.ref_count,
      conflict_copies: loaded.conflict_copies,
      recovery_copies: loaded.recovery_copies,
    };
  }

  private storyboardSketchResolveLive(
    relPath: string,
    localSketch: SketchDoc,
    diskHash: string,
    mode: CombineMode,
  ): SketchReadResult {
    const p = this.need();
    const key = `${p.root}::${relPath}`;
    const currentRaw = this.sketchStore.get(key);
    if (currentRaw === undefined) throw err('not_found', relPath);
    if (hashBody(currentRaw) !== diskHash) throw err('conflict', 'sketch changed on disk');
    if (mode === 'keep_theirs') {
      this.storyboardSketchKeepRecovery(relPath, localSketch);
    } else {
      const diskDoc = JSON.parse(currentRaw) as SketchDoc;
      const finalDoc = mode === 'keep_mine' ? localSketch : this.mergeMockSketches(localSketch, diskDoc);
      const raw = JSON.stringify(finalDoc, null, 2);
      this.sketchStore.set(key, raw);
      this.emit(SKETCH_SAVED, { path: relPath, rev_hash: hashBody(raw) });
    }
    const loaded = this.storyboardSketchRead(relPath);
    if (loaded.status !== 'loaded') throw err('not_found', relPath);
    return {
      sketch: loaded.sketch,
      rev_hash: loaded.rev_hash,
      ref_count: loaded.ref_count,
      conflict_copies: loaded.conflict_copies,
      recovery_copies: loaded.recovery_copies,
    };
  }

  private drawingFolioFileName(
    folioStart: number,
    folioEnd: number,
    pad: number,
    format: DrawingExportOptions['format'],
  ): string {
    const f0 = String(folioStart).padStart(pad, '0');
    const f1 = String(folioEnd).padStart(pad, '0');
    const stem = folioStart === folioEnd ? `p${f0}` : `p${f0}-${f1}`;
    return format === 'psd' ? `${stem}.psd` : `${stem}-rough.png`;
  }

  private storyboardExportDrawingFolder(
    docId: string,
    options: DrawingExportOptions,
    lang: string | null,
  ): DrawingExportResult | null {
    const p = this.need();
    const n = this.node(p, docId);
    const bn = this.binderNode(p, docId);
    const parent = this.dialogResults.shift();
    if (typeof parent !== 'string' || !parent) return null;
    if (parent === p.root || parent.startsWith(`${p.root}/`) || parent === '/') {
      throw err('invalid', 'Choose a folder inside your home directory, outside this Kalem project');
    }
    const defaults = p.info.storyboard;
    const format: ComicFormat = bn.comic?.format ?? defaults?.format ?? 'manga';
    const firstSide: PageSide =
      bn.comic?.first_page_side ?? defaults?.first_page_side ?? (format === 'manga' ? 'left' : 'right');
    const firstFolio = bn.comic?.first_folio ?? 1;
    const parsed = parseStoryboard(n.body, []);
    const laid = layoutStoryboard(parsed, format, firstSide, firstFolio, null);
    const isId = (lang ?? p.info.lang).toLowerCase() === 'id';
    const cleanTitle = bn.title.replace(/[/\\:*?"<>|]/g, '').replace(/\s+/g, ' ').trim();
    const baseTitle = cleanTitle || (isId ? 'Bab' : 'Chapter');
    const suffix = options.format === 'psd' ? 'PSDs' : isId ? 'Draf' : 'Roughs';
    const folderName = `${baseTitle} - ${suffix}`;
    const outDir = `${parent.replace(/\/+$/, '')}/${folderName}`;

    const slots: Array<{ blockIndex: number; f0: number; f1: number }> = [];
    let maxFolio = 10;
    for (const row of laid.rows) {
      for (const slot of row.slots) {
        if (slot.kind !== 'block') continue;
        const blk = parsed.blocks[slot.block_index];
        if (!blk || blk.kind === 'blank') continue;
        maxFolio = Math.max(maxFolio, slot.folio_end);
        if (blk.rough || options.include_empty_pages) {
          slots.push({ blockIndex: slot.block_index, f0: slot.folio_start, f1: slot.folio_end });
        }
      }
    }
    if (slots.length === 0) throw err('invalid', 'nothing_to_export');
    const pad = String(maxFolio).length;
    let written = 0;
    let existing = 0;
    let firstWritten: string | null = null;
    let firstExisting: string | null = null;
    for (const sl of slots) {
      const fname = this.drawingFolioFileName(sl.f0, sl.f1, pad, options.format);
      const fullPath = `${outDir}/${fname}`;
      if (options.folder_mode === 'add_missing' && this.hostFiles.has(fullPath)) {
        existing += 1;
        firstExisting ??= fullPath;
      } else {
        this.hostFiles.set(fullPath, { b64: encodeBase64(new Uint8Array([56, 66, 80, 83])), large: false });
        written += 1;
        firstWritten ??= fullPath;
      }
    }
    return {
      output_path: outDir,
      folder_name: folderName,
      first_file: firstWritten ?? firstExisting,
      written,
      existing,
      skipped: 0,
    };
  }

  private storyboardExportDrawingPage(
    docId: string,
    blockIndex: number,
    options: DrawingExportOptions,
    outPath: string,
  ): DrawingExportResult {
    const p = this.need();
    const n = this.node(p, docId);
    if (!isAbsolutePath(outPath)) throw err('invalid', `the path must be absolute: ${outPath}`);
    if (insideProject(outPath, p.root)) {
      throw err('invalid', 'Choose a folder inside your home directory, outside this Kalem project');
    }
    const parsed = parseStoryboard(n.body, []);
    const blk = parsed.blocks[blockIndex];
    if (!blk) throw err('not_found', `page block ${blockIndex}`);
    if (blk.kind === 'blank') throw err('invalid', 'cannot export a blank spacer page');
    if (!blk.rough && !options.include_empty_pages) throw err('invalid', 'nothing_to_export');
    const ext = options.format === 'psd' ? '.psd' : '.png';
    const finalPath = outPath.toLowerCase().endsWith(ext) ? outPath : `${outPath}${ext}`;
    if (insideProject(finalPath, p.root)) {
      throw err('invalid', 'Choose a folder inside your home directory, outside this Kalem project');
    }
    this.hostFiles.set(finalPath, { b64: encodeBase64(new Uint8Array([56, 66, 80, 83])), large: false });
    const leaf = finalPath.split(/[\\/]/).pop() ?? finalPath;
    return {
      output_path: finalPath,
      folder_name: leaf,
      first_file: finalPath,
      written: 1,
      existing: 0,
      skipped: 0,
    };
  }

  private validateQuoteCardPng(pngBase64: string): void {
    const trimmed = pngBase64.trim();
    if (!trimmed || trimmed.length > 22_369_624) throw err('invalid', 'quote card image is invalid');
    let raw: string;
    try {
      raw = atob(trimmed);
    } catch {
      throw err('invalid', 'quote card base64 is invalid');
    }
    if (raw.length < 33 || raw.length > 16 * 1024 * 1024) throw err('invalid', 'quote card PNG is invalid');
    const sig = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
    for (let i = 0; i < sig.length; i++) {
      if (raw.charCodeAt(i) !== sig[i]) throw err('invalid', 'quote card must be a valid PNG');
    }
    const w =
      ((raw.charCodeAt(16) << 24) |
        (raw.charCodeAt(17) << 16) |
        (raw.charCodeAt(18) << 8) |
        raw.charCodeAt(19)) >>>
      0;
    const h =
      ((raw.charCodeAt(20) << 24) |
        (raw.charCodeAt(21) << 16) |
        (raw.charCodeAt(22) << 8) |
        raw.charCodeAt(23)) >>>
      0;
    const allowed =
      (w === 1080 && h === 1080) ||
      (w === 1080 && h === 1350) ||
      (w === 1600 && h === 900);
    if (!allowed) throw err('invalid', `unsupported quote card dimensions ${w}x${h}`);
  }

  private quoteCardSave(outPath: string, pngBase64: string): string {
    this.validateQuoteCardPng(pngBase64);
    const trimmed = outPath.trim();
    if (!trimmed) throw err('invalid', 'output path is empty');
    const extForced = !trimmed.toLowerCase().endsWith('.png');
    const finalPath = extForced ? `${trimmed}.png` : trimmed;
    const p = this.open;
    if (p && (insideProject(trimmed, p.root) || insideProject(finalPath, p.root))) {
      throw err('invalid', 'Cannot save inside a Kalem project folder');
    }
    if (extForced && this.hostFiles.has(finalPath)) {
      throw err('already_exists', 'a file already exists at that path');
    }
    this.hostFiles.set(finalPath, { b64: pngBase64.trim(), large: false });
    return finalPath;
  }

  private quoteCardShare(fileName: string, pngBase64: string): string {
    this.validateQuoteCardPng(pngBase64);
    const base = (fileName.split(/[\\/]/).pop() ?? '').replace(/\.png$/i, '').replace(/[^A-Za-z0-9._-]/g, '-').slice(0, 64) || 'kalem-quote';
    const safeName = `${base}.png`;
    this.hostFiles.set(`share://${safeName}`, { b64: pngBase64.trim(), large: false });
    return safeName;
  }

  private storyboardShareDrawingPage(
    docId: string,
    blockIndex: number,
    options: DrawingExportOptions,
  ): DrawingShareResult {
    const p = this.need();
    const n = this.node(p, docId);
    const bn = this.binderNode(p, docId);
    const defaults = p.info.storyboard;
    const format: ComicFormat = bn.comic?.format ?? defaults?.format ?? 'manga';
    const firstSide: PageSide =
      bn.comic?.first_page_side ?? defaults?.first_page_side ?? (format === 'manga' ? 'left' : 'right');
    const firstFolio = bn.comic?.first_folio ?? 1;
    const parsed = parseStoryboard(n.body, []);
    const laid = layoutStoryboard(parsed, format, firstSide, firstFolio, null);
    const blk = parsed.blocks[blockIndex];
    if (!blk) throw err('not_found', `page block ${blockIndex}`);
    if (blk.kind === 'blank' || !blk.rough) throw err('invalid', 'nothing_to_export');
    let f0 = blockIndex + 1;
    let f1 = blockIndex + 1;
    let maxFolio = 10;
    for (const row of laid.rows) {
      for (const slot of row.slots) {
        if (slot.kind !== 'block') continue;
        maxFolio = Math.max(maxFolio, slot.folio_end);
        if (slot.block_index === blockIndex) {
          f0 = slot.folio_start;
          f1 = slot.folio_end;
        }
      }
    }
    const fileName = this.drawingFolioFileName(f0, f1, String(maxFolio).length, options.format);
    const rel = blk.rough.path.replace(/^\.\.\//, '');
    const skRaw = this.sketchStore.get(`${p.root}::${rel}`);
    const sk = skRaw ? (JSON.parse(skRaw) as SketchDoc) : null;
    const clamped =
      blk.kind === 'spread' &&
      options.include_underlay &&
      Boolean(sk?.underlay) &&
      options.size === 'print300';
    return { file_name: fileName, bytes: 4096, clamped_to_screen: clamped };
  }

  stageSyncDownload(root: string, title: string, projectId: string | null): boolean {
    if (!root || this.projects.has(root)) return false;
    const project = this.newProject(root, title);
    if (projectId !== null) project.info.id = projectId;
    return true;
  }

  private projectOpen(path: string): ProjectSnapshot {
    const p = this.projects.get(path);
    if (!p) throw err('not_a_project', `no kalem.yaml in ${path}`);
    this.openProject(p);
    this.touchRecent(p);
    return this.snapshot(p);
  }

  private async guideOpen(lang: string): Promise<ProjectSnapshot> {
    const id = lang === 'id';
    const path = `guide/${id ? 'id' : 'en'}`;
    const key = id ? 'id' : 'en';
    let scenes = TOPIC_NAMES[key];
    if (this.config.capabilities?.sync) {
      const { default: syncHelp } = await import('../lib/help/entries-sync.json');
      scenes = [...scenes, syncHelp.topic[key]];
    }
    if (this.config.capabilities?.publish) {
      const { default: publishHelp } = await import('../lib/help/entries-publish.json');
      scenes = [...scenes, publishHelp.topic[key]];
    }
    scenes = [...scenes, GUIDE_TIMELINE_SCENE[key]];
    let p = this.projects.get(path);
    if (!p) {
      const fresh = this.newProject(path, id ? 'Belajar Kalem' : 'Learn Kalem');
      const chapters = GUIDE_CHAPTERS[key];
      chapters.forEach((chapter, n) => {
        const folder = this.addNode(fresh, fresh.rootId, 'folder', chapter, null, {});
        for (const scene of scenes.slice(n * 3, n + 1 === chapters.length ? undefined : (n + 1) * 3)) {
          this.addNode(fresh, folder.id, 'doc', scene, null, {
            body: id ? `Latihan: ${scene}.\n` : `Practice: ${scene}.\n`,
          });
        }
      });
      p = fresh;
    }
    this.openProject(p);
    this.touchRecent(p);
    return this.snapshot(p);
  }

  holdOpen(on: boolean, fail = false): void {
    this.openHeld = on;
    if (!on) {
      this.openRelease?.(fail);
      this.openRelease = null;
    }
    this.onChange();
  }

  openProgress(done: number, total: number): void {
    this.emit(OPEN_PROGRESS, { done, total });
  }

  private async projectOpenHeld(path: unknown): Promise<ProjectSnapshot> {
    if (typeof path !== 'string') throw 'invalid args `path` for command `project_open`';
    const fail = await new Promise<boolean>((r) => (this.openRelease = r));
    if (fail) throw err('io', `${path}: the folder stopped answering`);
    return this.projectOpen(path);
  }

  private openProject(p: MockProject): void {
    this.closeProject();
    this.historyOf(p);
    this.open = p;
    this.startOpenContext(p);
    this.seedConflictFixture(p);
    this.session = { openedAt: this.now, sinceOpen: { words: 0, chars: 0 }, pending: [] };
    this.mentionsIndex = null;
    this.codexSeen = null;
  }

  setBinding(root: string, projectId: string, binding: ProjectOpenContext['binding']): void {
    this.rootBindings.set(root, { projectId, binding });
    this.onChange?.();
  }

  private startOpenContext(p: MockProject): void {
    const seed = this.config.sync;
    const rootCase = seed?.rootOpen && (!seed.rootOpenPath || seed.rootOpenPath === p.root)
      ? conflictOpenCases.roots[seed.rootOpen] : null;
    const local = this.rootBindings.get(p.root);
    this.openContext = {
      instance: String(++this.nextOpen),
      binding: !this.config.capabilities?.sync ? 'unknown'
        : local ? local.projectId === p.info.id ? local.binding : 'mismatched'
        : rootCase ? rootCase.binding as ProjectOpenContext['binding']
        : this.syncOpenBinding?.(p.root, p.info.id) ?? 'unknown',
    };
    this.conflictSequence = 0;
    this.guardedConflicts.clear();
  }

  private seedConflictFixture(p: MockProject): void {
    const seed = this.config.sync;
    if (!this.config.capabilities?.sync || !seed?.conflict || this.conflictFixtureSeen.has(p)) return;
    this.conflictFixtureSeen.add(p);
    const row = conflictOpenCases.conflicts[seed.conflict];
    const scene = [...p.nodes.values()].find((node) => node.kind === 'doc' && !node.codex && !node.research);
    const parent = scene?.parent ? p.nodes.get(scene.parent) : null;
    const files = this.trackedFiles(p);
    const folder = row.target.startsWith('folder');
    const target = row.target === 'internal' ? 'kalem.yaml' : folder && parent
      ? `${this.path(p, parent)}/_folder.yaml` : scene ? this.path(p, scene) : 'kalem.yaml';
    const current = files[target];
    if (current === undefined) return;
    let bytes = `${current}
Saved version.
`;
    if (folder && parent) {
      const ids = [...parent.children].reverse();
      if (row.target === 'folder_missing') ids.splice(1, 0, 'missing1');
      bytes = current.replace(/^order:.*$/m, `order:
${ids.map((id) => `  - ${id} # saved position`).join('\n')}`);
      if (seed.conflict === 'sync-folder-orders') bytes = bytes.replace(/^title:.*$/m, 'title: Saved folder');
      if (row.target === 'folder_invalid') bytes = current.replace(/^order:.*$/m, 'order: [');
    } else if (row.target === 'internal') {
      bytes = current.replace(/^title:.*$/m, 'title: Saved version');
    }
    const key = conflictName(target, 'kalem-sync', Math.floor(this.now / 1000));
    if (p.conflicts.has(key)) return;
    p.conflicts.set(key, bytes);
    p.conflicts.set(`${key}.json`, JSON.stringify({
      path: target, ...(row.target === 'internal' ? {} : { id: idInText(current) }),
      source: 'kalem-sync', found_at: iso(this.now, this.tzOffsetMin),
      owner: row.owner ?? undefined, cause: row.cause ?? undefined,
    }));
    if (seed.conflictArrival === 'fresh') this.emitConflict(key);
  }

  private flushProject(): void {
    if (!this.open) return;
    this.flushStats(this.open);
    const h = this.open.history;
    if (h?.enabled) this.hist.checkpoint(h, 'blur');
  }

  private closeProject(): void {
    if (this.open) {
      this.flushStats(this.open);
      const h = this.open.history;
      if (h?.enabled) this.hist.checkpoint(h, 'close');
    }
    this.open = null;
    this.openContext = null;
    this.session = null;
    this.mentionsIndex = null;
    this.codexSeen = null;
  }

  private syncCodexSeen(announce: boolean, before?: string): void {
    if (!this.open) {
      this.codexSeen = null;
      return;
    }
    const list = this.codexList(this.open);
    const now = JSON.stringify(list);
    const had = this.codexSeen ?? before ?? null;
    this.codexSeen = now;
    if (announce && had !== null && had !== now) this.emit(CODEX_CHANGED, list);
  }

  private resources(): MockResources {
    if (!this.fixtures.resources) throw err('io', 'the mock was built without its resources (templates, names.v1.json)');
    return this.fixtures.resources;
  }

  private isLiveEntry(p: MockProject, n: MockNode): boolean {
    return !!n.codex && n.parent === null && !p.trash.includes(n.id);
  }

  private liveEntries(p: MockProject): MockNode[] {
    return [...p.nodes.values()].filter((n) => this.isLiveEntry(p, n));
  }

  private entryIds(p: MockProject, kind: MockKind): string[] {
    return this.liveEntries(p)
      .filter((n) => n.codex!.kind === kind)
      .map((n) => n.id);
  }

  private entry(p: MockProject, id: string): MockNode {
    const n = this.node(p, id);
    if (!this.isLiveEntry(p, n)) throw err('invalid', `not a Codex entry: ${id}`);
    return n;
  }

  private entryOf(p: MockProject, n: MockNode): CodexEntry {
    const c = n.codex!;
    const pair = pairOf(c.kind);
    return {
      id: n.id,
      kind: pair.kind,
      ...(pair.custom_kind !== null ? { custom_kind: pair.custom_kind } : {}),
      title: n.title,
      aliases: clone(c.aliases),
      summary: c.summary,
      tint: c.tint,
      ...(c.portrait ? { portrait: c.portrait } : {}),
      ...(c.portrait && c.portrait_focus ? { portrait_focus: [c.portrait_focus[0], c.portrait_focus[1]] as [number, number] } : {}),
      meta: clone(n.meta),
      path: this.path(p, n),
      link: c.link,
      family: readFamily(c.family),
      name: readEntryName(c.name),
    };
  }

  codexList(p: MockProject = this.current()): CodexEntry[] {
    const kinds = this.customKinds(p);
    return this.liveEntries(p)
      .map((n) => this.entryOf(p, n))
      .sort((a, b) => compareEntries(a, b, kinds));
  }

  private customKinds(p: MockProject): CodexKindDef[] {
    const listed = p.info.codex_kinds ?? [];
    const seen = new Set(listed.map((k) => k.id));
    const adopted = [...new Set(this.liveEntries(p).map((n) => customId(n.codex!.kind)).filter((x): x is string => x !== null && !seen.has(x)))].sort();
    return [...listed, ...adopted.map((id) => ({ id, name: id, color: 'nezumi' as Ink, listed: false }))];
  }

  private kindKeyOf(kind: unknown, custom: unknown, cmd: string): MockKind {
    if (kind === 'custom') {
      if (typeof custom !== 'string' || !isCustomId(custom)) throw err('invalid', `kind_unknown: a custom kind needs its id (${cmd})`);
      return `custom:${custom}`;
    }
    if (custom !== undefined && custom !== null) throw err('invalid', `kind_unknown: \`custom_kind\` with ${String(kind)} (${cmd})`);
    if (!CODEX_KINDS.includes(kind as CodexKind)) throw `invalid args \`kind\` for command \`${cmd}\`: ${JSON.stringify(kind)}`;
    return kind as CodexKind;
  }

  private infoOut(p: MockProject): ProjectInfo {
    return { ...clone(p.info), root: p.root, codex_kinds: this.customKinds(p) };
  }

  private codexKindCreate(name: unknown, color: unknown): CodexKindMade {
    const p = this.need();
    if (typeof name !== 'string') throw `invalid args \`name\` for command \`codex_kind_create\`: ${JSON.stringify(name)}`;
    if (!INKS.includes(color as Ink)) throw `invalid args \`color\` for command \`codex_kind_create\`: ${JSON.stringify(color)}`;
    const all = this.customKinds(p);
    const problem = nameProblem(name, all);
    if (problem) throw err('invalid', `kind_name_${problem}`);
    const id = slugForName(cleanName(name), all.map((k) => k.id));
    p.info.codex_kinds = [...(p.info.codex_kinds ?? []), { id, name: cleanName(name), color: color as Ink, listed: true }];
    this.touchOpen();
    return { id, project: this.infoOut(p) };
  }

  private codexKindSet(id: string, patch: CodexKindPatch): ProjectInfo {
    const p = this.need();
    if (CODEX_KINDS.includes(id as CodexKind)) throw err('invalid', `kind_builtin: ${id}`);
    const all = this.customKinds(p);
    const def = all.find((k) => k.id === id);
    if (!def) throw err('not_found', `Codex kind ${id}`);
    const next = { ...def, listed: true };
    if (patch.name !== undefined) {
      const problem = nameProblem(patch.name, all.filter((k) => k.id !== id));
      if (problem) throw err('invalid', `kind_name_${problem}`);
      next.name = cleanName(patch.name);
    }
    if (patch.color !== undefined) next.color = patch.color;
    const listed = p.info.codex_kinds ?? [];
    p.info.codex_kinds = listed.some((k) => k.id === id) ? listed.map((k) => (k.id === id ? next : k)) : [...listed, next];
    this.touchOpen();
    return this.infoOut(p);
  }

  private codexKindDelete(id: string, moveTo: CodexKindMove | null): ProjectInfo {
    const p = this.need();
    if (CODEX_KINDS.includes(id as CodexKind)) throw err('invalid', `kind_builtin: ${id}`);
    if (!this.customKinds(p).some((k) => k.id === id)) throw err('not_found', `Codex kind ${id}`);
    const key = `custom:${id}`;
    const live = this.liveEntries(p).filter((n) => n.codex!.kind === key);
    const trashed = [...p.nodes.values()].filter((n) => n.codex && this.inTrash(p, n) && n.trashed_from === trashedFrom(key));
    if (!moveTo) {
      if (live.length || trashed.length) throw err('invalid', `kind_not_empty: ${live.length} entries, ${trashed.length} in the trash`);
    } else {
      const to = this.kindKeyOf(moveTo.kind, moveTo.custom_kind, 'codex_kind_delete');
      if (to === key) throw err('invalid', 'kind_unknown: the same kind');
      if (customId(to) !== null && !this.customKinds(p).some((k) => k.id === customId(to))) throw err('invalid', `kind_unknown: ${to}`);
      for (const n of live) this.codexSet(n.id, { ...pairOf(to) } as CodexPatch);
      for (const n of trashed) {
        n.trashed_from = trashedFrom(to);
        n.codex!.kind = to;
      }
    }
    for (const [name, txt] of Object.entries(p.templates ?? {})) {
      if (readTemplate(`templates/${name}`, txt)?.info.custom_kind !== id) continue;
      const to = moveTo ? this.kindKeyOf(moveTo.kind, moveTo.custom_kind, 'codex_kind_delete') : null;
      const tFor = to === null ? 'scene' : (customId(to) !== null ? 'custom' : to);
      p.templates![name] = txt
        .replace(/^template_for:.*$/m, `template_for: ${tFor}`)
        .replace(/^template_kind:.*(\r?\n)?/m, customId(to ?? '') !== null ? `template_kind: ${customId(to!)}$1` : '');
    }
    p.info.codex_kinds = (p.info.codex_kinds ?? []).filter((k) => k.id !== id);
    this.touchOpen();
    this.onChange();
    return this.infoOut(p);
  }

  private checkAliases(v: unknown, cmd: string): Alias[] {
    if (!Array.isArray(v)) throw `invalid args \`aliases\` for command \`${cmd}\`: ${JSON.stringify(v)}`;
    for (const a of v) {
      if (!a || typeof a !== 'object' || typeof a.text !== 'string' || !['auto', 'sensitive', 'insensitive'].includes(a.case) || typeof a.disabled !== 'boolean') {
        throw `invalid args \`aliases\` for command \`${cmd}\`: ${JSON.stringify(a)}`;
      }
      if (!a.text.trim()) throw err('invalid', 'an alias is blank');
    }
    return (v as Alias[]).map((a) => ({ text: cleanText(a.text), case: a.case, disabled: a.disabled }));
  }

  private today(): string {
    return isoLocal(this.now, this.tzOffsetMin).slice(0, 10);
  }

  private ensureTemplates(p: MockProject): void {
    if (p.templates !== null) return;
    const res = this.resources().templates;
    const lang = res[p.info.lang] ? p.info.lang : 'en';
    p.templates = {};
    for (const k of CODEX_KINDS) {
      const t = res[lang]?.[k] ?? res.en?.[k];
      if (t !== undefined) p.templates[`${k}.md`] = t;
    }
  }

  private addBuiltinLore(p: MockProject): string {
    const res = this.resources().templates;
    const lang = res[p.info.lang] ? p.info.lang : 'en';
    const t = res[lang]?.lore ?? res.en?.lore;
    if (t === undefined || p.templates === null) return 'templates/lore.md';
    let name = 'lore.md';
    for (let i = 2; name in p.templates; i++) name = `lore-${i}.md`;
    p.templates[name] = t;
    return `templates/${name}`;
  }

  private templateFiles(p: MockProject): { id: string; text: string; builtin: boolean }[] {
    if (p.templates === null) {
      const res = this.fixtures.resources?.templates ?? {};
      const lang = res[p.info.lang] ? p.info.lang : 'en';
      return CODEX_KINDS.flatMap((k) => {
        const t = res[lang]?.[k] ?? res.en?.[k];
        return t === undefined ? [] : [{ id: `builtin:${k}`, text: t, builtin: true }];
      });
    }
    return Object.entries(p.templates).map(([name, text]) => ({ id: `templates/${name}`, text, builtin: false }));
  }

  private templatesList(p: MockProject): TemplateInfo[] {
    return this.templateFiles(p)
      .map((f) => readTemplate(f.id, f.text, f.builtin)?.info)
      .filter((i): i is TemplateInfo => !!i)
      .sort(compareTemplates);
  }

  private template(p: MockProject, id: string) {
    if (typeof id !== 'string') throw `invalid args \`template\`: ${JSON.stringify(id)}`;
    const f = this.templateFiles(p).find((x) => x.id === id);
    const t = f ? readTemplate(f.id, f.text, f.builtin) : null;
    if (!t) throw err('not_found', `no template ${id}`);
    return t;
  }

  private fromTemplate(front: Record<string, unknown>, body: string, title: string, entryKind?: MockKind): Partial<MockNode> {
    const f = templateFront(front);
    const out: Partial<MockNode> = { body: fillTemplate(body, title, this.today()) };
    if (entryKind) {
      out.meta = isObj(f.meta) ? (clone(f.meta) as Record<string, JsonValue>) : {};
      out.codex = readEntry(f, entryKind);
      return out;
    }
    const t = (v: unknown) => text(v);
    if ('label' in f) out.label = t(f.label);
    if ('status' in f) out.status = t(f.status);
    if ('synopsis' in f) out.synopsis = t(f.synopsis);
    if (Array.isArray(f.keywords)) out.keywords = f.keywords.map(t).filter((k): k is string => k !== null);
    if (typeof f.target === 'number') out.target = f.target;
    if ('type' in f) out.type = t(f.type);
    out.meta = isObj(f.meta) ? (clone(f.meta) as Record<string, JsonValue>) : {};
    const known = ['meta', ...DOC_KEYS];
    const extra = Object.entries(f).filter(([k]) => !known.includes(k)) as [string, JsonValue][];
    if (extra.length) out.extra = extra;
    return out;
  }

  private codexCreate(kind: MockKind, title: string, aliases: Alias[], template: string | null, name?: Record<string, JsonValue>): CodexCreated {
    const p = this.need();
    const custom = customId(kind);
    if (custom === null && !CODEX_KINDS.includes(kind as CodexKind)) throw `invalid args \`kind\` for command \`codex_create\`: ${JSON.stringify(kind)}`;
    if (custom !== null && !this.customKinds(p).some((k) => k.id === custom)) throw err('invalid', `kind_unknown: no Codex kind \`${custom}\``);
    const list = this.checkAliases(aliases, 'codex_create');
    const clean = typeof title === 'string' ? title.trim() : '';
    if (!clean) throw err('invalid', 'title is empty');
    let t: ReturnType<MockBackend['template']> | null = null;
    if (template === '') t = null;
    else if (template !== null) {
      t = this.template(p, template);
      if (templateKey(t.info) !== kind) throw err('invalid', `${template} is a ${t.info.for} template`);
    } else if (custom !== null) {
      const own = `templates/${custom}.md`;
      t = p.templates !== null && this.templateFiles(p).some((f) => f.id === own) ? this.template(p, own) : null;
      if (t && templateKey(t.info) !== kind) t = null;
    } else {
      let dflt = p.templates === null ? `builtin:${kind}` : `templates/${kind}.md`;
      if (kind === 'lore' && p.templates !== null && !this.templateFiles(p).some((f) => readTemplate(f.id, f.text, false)?.info.for === 'lore')) dflt = this.addBuiltinLore(p);
      t = this.templateFiles(p).some((f) => f.id === dflt) ? this.template(p, dflt) : null;
    }
    if (custom === null) this.ensureTemplates(p);
    const fields = t ? this.fromTemplate(t.front, t.body, clean, kind) : { body: '', meta: {}, codex: readEntry({}, kind) };
    const codex = fields.codex!;
    const own = codex.aliases.filter((a) => !list.some((x) => x.text === a.text));
    codex.aliases = [...list, ...own];
    if (name) codex.name = name;
    const id = this.uniqueId(p);
    const n: MockNode = { ...this.blank(id, 'doc', clean, '', null), ...(p.rustStyle ? { rust: true } : {}), ...fields, codex };
    n.name = this.uniqueName(p, this.entryIds(p, kind), this.fileName(clean, 'doc'), 'doc');
    p.nodes.set(id, n);
    return { id, entries: this.codexList(p) };
  }

  private uniqueId(p: MockProject): string {
    let id = this.nextId();
    while (p.nodes.has(id)) id = this.nextId();
    return id;
  }

  private codexSet(id: string, patch: CodexPatch): CodexEntry {
    const p = this.need();
    const n = this.entry(p, id);
    if (!patch || typeof patch !== 'object') throw `invalid args \`patch\` for command \`codex_set\`: ${JSON.stringify(patch)}`;
    const c = n.codex!;
    const aliases = patch.aliases !== undefined ? this.checkAliases(patch.aliases, 'codex_set') : null;
    if (patch.tint !== undefined && patch.tint !== null && readTint(patch.tint) !== patch.tint) throw `invalid args \`tint\`: ${JSON.stringify(patch.tint)}`;
    const toKind = patch.kind !== undefined || patch.custom_kind !== undefined ? this.kindKeyOf(patch.kind, patch.custom_kind, 'codex_set') : null;
    if (toKind && customId(toKind) !== null && !this.customKinds(p).some((k) => k.id === customId(toKind))) throw err('invalid', `kind_unknown: ${toKind}`);
    if (patch.link !== undefined && typeof patch.link !== 'boolean') throw `invalid args \`link\`: ${JSON.stringify(patch.link)}`;
    if (aliases) c.aliases = aliases;
    if (patch.link !== undefined) c.link = patch.link;
    if (patch.summary !== undefined) c.summary = patch.summary?.trim() ? patch.summary.trim().replace(/\s*[\r\n]+\s*/g, ' ') : null;
    if (patch.tint !== undefined) c.tint = patch.tint;
    if (patch.portrait !== undefined) {
      if (patch.portrait === null || !patch.portrait.trim()) {
        c.portrait = null;
      } else {
        const clean = readPortrait(patch.portrait);
        if (!clean) throw err('invalid', 'portrait must be an image inside _assets/');
        c.portrait = clean;
      }
    }
    if (patch.portrait_focus !== undefined) {
      if (patch.portrait_focus === null) {
        c.portrait_focus = null;
      } else {
        const focus = readPortraitFocus(patch.portrait_focus);
        if (!focus) throw err('invalid', 'portrait_focus must be finite coordinates');
        c.portrait_focus = c.portrait ? focus : null;
      }
    } else if (!c.portrait) {
      c.portrait_focus = null;
    }
    if (toKind !== null && toKind !== c.kind) {
      c.kind = toKind;
      n.name = this.uniqueName(p, this.entryIds(p, toKind), n.name.slice(n.name.lastIndexOf('/') + 1), 'doc', id);
    }
    return this.entryOf(p, n);
  }

  private codexFromName(g: GeneratedName, sharedFamily: Set<string> = new Set()): CodexCreated {
    if (!g || typeof g !== 'object' || typeof g.display !== 'string' || !Array.isArray(g.parts)) {
      throw `invalid args \`name\` for command \`codex_from_name\`: ${JSON.stringify(g)}`;
    }
    const title = g.display.trim();
    const parts = [...g.parts.filter((x) => x.kind === 'given' || x.kind === 'single'), ...g.parts.filter((x) => x.kind === 'family')];
    const aliases: Alias[] = [];
    for (const x of parts) {
      const t = x.text.trim();
      if (t === title || [...t].filter((c) => /\p{L}/u.test(c)).length < 2 || aliases.some((a) => a.text === t)) continue;
      if (x.kind === 'family' && sharedFamily.has(t)) continue;
      aliases.push({ text: t, case: 'auto', disabled: false });
    }
    const name: Record<string, JsonValue> = { culture: g.culture };
    const given = g.parts.some((x) => x.kind === 'given');
    const single = g.parts.find((x) => x.kind === 'single');
    const patronym = g.parts.find((x) => x.kind === 'patronym');
    const family = g.parts.filter((x) => x.kind === 'family');
    if (given) name.given = g.parts.filter((x) => x.kind === 'given').map((x) => x.text).join(' ');
    if (family.length) name.family = family.map((x) => x.text).join(' ');
    if (single) name.single = single.text;
    if (patronym) name.patronym = patronym.text;
    const native = nativeOfParts(g.parts);
    if (native !== undefined) name.native = native;
    return this.codexCreate('character', title, aliases, null, name);
  }

  private mentionsOf(p: MockProject): MentionsIndex {
    if (!this.mentionsIndex) {
      this.mentionsIndex = new MentionsIndex();
      this.syncIndex(p, this.mentionsIndex);
    } else if (p === this.open) this.refreshMentions();
    return this.mentionsIndex;
  }

  private syncIndex(p: MockProject, idx: MentionsIndex): string[] {
    const entries = this.liveEntries(p).map((n) => ({ id: n.id, title: n.title, aliases: n.codex!.aliases, link: n.codex!.link }));
    return idx.sync(entries, this.manuscriptDocs(p).map((n) => ({ id: n.id, body: n.body })));
  }

  private manuscriptDocs(p: MockProject): MockNode[] {
    const out: MockNode[] = [];
    const walk = (id: string) => {
      const n = p.nodes.get(id);
      if (!n) return;
      if (n.kind === 'doc') out.push(n);
      else n.children.forEach(walk);
    };
    walk(p.rootId);
    return out;
  }

  private refreshMentions(): void {
    if (!this.open || !this.mentionsIndex) {
      if (this.open) this.mentionsOf(this.open);
      return;
    }
    const changed = this.syncIndex(this.open, this.mentionsIndex);
    if (changed.length) this.emit(MENTIONS_UPDATED, { entries: changed });
  }

  private mentionsList(entryId: string): Mention[] {
    const p = this.need();
    const e = p.nodes.get(entryId);
    if (!e || !this.isLiveEntry(p, e)) throw err('not_found', `no Codex entry ${entryId}`);
    const docs = this.manuscriptDocs(p);
    const byId = new Map(docs.map((d) => [d.id, d]));
    return this.mentionsOf(p)
      .of(entryId, docs.map((d) => d.id))
      .map(({ id, c }) => {
        const d = byId.get(id)!;
        return { doc: id, title: d.title, path: this.path(p, d), count: c.count, first_start: c.first_start, first_end: c.first_end };
      });
  }

  private mentionedIn(id: string): Set<string> {
    return this.open ? this.mentionsOf(this.open).entriesIn(id) : new Set();
  }

  private templateSave(from: string, title: string): TemplateInfo[] {
    const p = this.need();
    const n = this.node(p, from);
    if (n.kind !== 'doc') throw err('invalid', 'a folder can\'t be a template');
    const clean = typeof title === 'string' ? title.trim() : '';
    if (!clean) throw err('invalid', 'the template title is blank');
    this.ensureTemplates(p);
    const file = this.render(n);
    const front = (splitFront(file).front ?? '').split(/\r?\n/).filter((l) => l !== '');
    const drop = n.codex ? /^(id|title|trashed_from|kind|aliases|name|family):/ : /^(id|title|trashed_from):/;
    const kept: string[] = [];
    let skipping = false;
    for (const l of front) {
      if (/^\S/.test(l)) skipping = drop.test(l);
      if (!skipping) kept.push(l);
    }
    const custom = n.codex ? customId(n.codex.kind) : null;
    const tFor = n.codex ? (custom !== null ? `custom\ntemplate_kind: ${custom}` : n.codex.kind) : 'scene';
    const text = `---\ntitle: ${plain(clean)}\ntemplate_for: ${tFor}\n${kept.length ? kept.join('\n') + '\n' : ''}---\n${n.body}`;
    const taken = new Set(Object.keys(p.templates!).map((k) => k.toLowerCase()));
    const stem = stemFromTitle(clean);
    let name = `${stem}.md`;
    for (let i = 2; taken.has(name.toLowerCase()); i++) name = `${stem}-${i}.md`;
    p.templates![name] = text;
    return this.templatesList(p);
  }

  private shortlistSet(names: GeneratedName[]): GeneratedName[] {
    const p = this.need();
    if (!Array.isArray(names)) throw `invalid args \`names\` for command \`names_shortlist_set\`: ${JSON.stringify(names)}`;
    const seen = new Set<string>();
    const keep = names.filter((g) => g && typeof g.display === 'string' && !seen.has(g.display) && seen.add(g.display));
    p.shortlist = setShortlist(p.shortlist, keep);
    return readShortlist(p.shortlist);
  }

  private shortlistToggle(name: GeneratedName, on: boolean): GeneratedName[] {
    const p = this.need();
    if (!name || typeof name.display !== 'string') throw `invalid args \`name\` for command \`names_shortlist_toggle\`: ${JSON.stringify(name)}`;
    if (typeof on !== 'boolean') throw `invalid args \`on\` for command \`names_shortlist_toggle\`: ${JSON.stringify(on)}`;
    const next = toggleShortlist(p.shortlist, name, on);
    if (next !== null) p.shortlist = next;
    return readShortlist(p.shortlist);
  }

  externalCodexEdit(relPath: string, fileText: string | null): void {
    this.onChange();
    this.touchOpen();
    const p = this.need();
    const before = JSON.stringify(this.codexList(p));
    const kind = kindOfPath(relPath);
    const n = this.liveEntries(p).find((e) => this.path(p, e) === relPath);
    if (fileText === null) {
      if (!n) throw new Error(`no entry at ${relPath}`);
      p.nodes.delete(n.id);
      this.emit(EXTERNAL_CHANGE, { kind: 'doc_removed', id: n.id });
    } else {
      if (!kind) throw new Error(`not an entry path: ${relPath}`);
      const { front, body } = splitFront(fileText);
      let y: unknown = {};
      try {
        y = front === null ? {} : (parseYaml(front) ?? {});
      } catch {
        y = null;
      }
      if (!isObj(y)) return;
      const fields: Partial<MockNode> = {
        body,
        meta: isObj(y.meta) ? (clone(y.meta) as Record<string, JsonValue>) : {},
        label: text(y.label),
        status: text(y.status),
        synopsis: text(y.synopsis),
        keywords: Array.isArray(y.keywords) ? y.keywords.map(text).filter((k): k is string => k !== null) : [],
        target: typeof y.target === 'number' ? y.target : null,
        codex: readEntry(y, kind),
      };
      const name = relPath.slice(relPath.lastIndexOf('/') + 1);
      if (n) {
        const hashBefore = hashBody(n.body) + this.render(n);
        Object.assign(n, fields, { title: text(y.title)?.trim() || n.title });
        if (hashBody(n.body) + this.render(n) !== hashBefore) this.emit(EXTERNAL_CHANGE, { kind: 'doc_modified', id: n.id, hash: hashBody(n.body) });
      } else {
        const fileId = text(y.id);
        const id = fileId && /^[A-Za-z0-9_-]{1,64}$/.test(fileId) && !p.nodes.has(fileId) ? fileId : this.uniqueId(p);
        const title = text(y.title)?.trim() || name.replace(/\.md$/, '');
        p.nodes.set(id, { ...this.blank(id, 'doc', title, name, null), ...fields });
      }
    }
    this.syncCodexSeen(true, before);
    this.refreshMentions();
  }

  private fieldsSet(defs: FieldDef[]): ProjectInfo {
    const p = this.need();
    const cur = this.projectYaml(p);
    const was = p.fieldsFile ? renderFields(p.fieldsFile) : null;
    const structured = !!p.info.plot.structure;
    const old = structured ? p.fieldsFile?.map((f) => (f.key === 'beat' ? { ...f, skipped: true } : f)) ?? null : p.fieldsFile;
    const input = structured && Array.isArray(defs) ? defs.filter((d) => d?.key !== 'beat') : defs;
    p.fieldsFile = checkFields(input, old).map((f) => (structured && f.key === 'beat' && f.skipped ? { ...f, skipped: undefined } : f));
    p.info.fields = this.fieldList(p);
    const now = renderFields(p.fieldsFile);
    if (p.yamlRaw !== undefined && now !== was) this.setYaml(p, setFieldsText(cur, now));
    return this.infoOut(p);
  }

  private fieldList(p: MockProject): FieldDef[] {
    return withBeatField(deriveFields(p.fieldsFile), p.info.plot.structure);
  }

  private builtinBeats(): BuiltinBeats | null {
    return this.fixtures.resources?.beats ?? null;
  }

  private readPlotInto(p: MockProject, yaml: string): void {
    const r = readPlot(yaml, this.builtinBeats());
    p.info.logline = r.logline;
    p.info.synopsis = r.synopsis;
    p.info.plot = r.plot;
    p.info.fields = this.fieldList(p);
  }

  private setYaml(p: MockProject, yaml: string): void {
    p.info.plotlines = readPlot(yaml, null).plotlines;
    this.readPlotInto(p, yaml);
    p.yamlRaw = yaml;
    p.yamlSig = this.baseProjectYaml(p);
  }

  private plotlinesSet(list: PlotlineDef[]): ProjectInfo {
    const p = this.need();
    const cur = this.projectYaml(p);
    const next = plotlinesSetText(cur, list);
    if (next !== cur) this.setYaml(p, next);
    this.plotLog.push({ cmd: 'plotlines_set', args: clone(list), kalemYaml: this.projectYaml(p) });
    return this.infoOut(p);
  }

  private plotSet(plot: PlotConfig): ProjectInfo {
    const p = this.need();
    if (plot?.structure && !BUILTIN_TEMPLATES.includes(plot.structure.template) && plot.structure.template !== 'custom') throw err('invalid', `unknown structure: ${plot.structure.template}`);
    const folders = [...p.nodes.values()].filter((n) => n.kind === 'folder' && !n.codex && !n.research && !this.inTrash(p, n) && this.isManuscript(p, n)).map((n) => n.id);
    const cur = this.projectYaml(p);
    const next = plotSetText(cur, plot, folders, () => this.nextId(), this.builtinBeats());
    if (next !== cur) this.setYaml(p, next);
    this.plotLog.push({ cmd: 'plot_set', args: clone(plot), kalemYaml: this.projectYaml(p) });
    return this.infoOut(p);
  }

  private bookSet(patch: BookPatch): ProjectInfo {
    const p = this.need();
    if (!patch || typeof patch !== 'object') throw `invalid args \`patch\` for command \`book_set\`: ${JSON.stringify(patch)}`;
    for (const k of ['logline', 'synopsis'] as const) {
      const v = patch[k];
      if (v !== undefined && v !== null && typeof v !== 'string') throw `invalid args \`${k}\`: ${JSON.stringify(v)}`;
    }
    const cur = this.projectYaml(p);
    const next = bookSetText(cur, patch);
    if (next !== cur) this.setYaml(p, next);
    return this.infoOut(p);
  }

  private familyRules(): FamilyRulesData {
    const r = this.fixtures.resources?.family;
    if (!r) throw err('io', 'the mock was built without family.v1.json');
    return r;
  }

  familyWrites: string[] = [];
  familyLog: { cmd: 'family_suggest' | 'family_create'; request: unknown; result: unknown }[] = [];

  private familyCreate(plan: FamilyPlan): FamilyCreated {
    const p = this.need();
    checkFamilyPlan(plan);
    let person: MockNode | null = null;
    if (plan.person.entry !== null) {
      person = p.nodes.get(plan.person.entry) ?? null;
      if (!person || !this.isLiveEntry(p, person)) throw err('not_found', `no Codex entry ${plan.person.entry}`);
      if (person.codex!.kind !== 'character') throw err('invalid', 'the person must be a character entry');
    }
    const names = [plan.person.name, ...plan.members.map((m) => m.name)];
    const shared = sharedFamilyTexts(names);
    const ids: string[] = [];
    names.forEach((g, i) => {
      if (i === 0 && person) return void ids.push(person.id);
      ids.push(this.codexFromName(g, shared).id);
    });
    const links = familyLinks(plan, ids);
    ids.forEach((id, i) => {
      const n = p.nodes.get(id)!;
      const c = n.codex!;
      const add = links[i] ?? [];
      if (i === 0 && person) {
        const have = new Set(readFamily(c.family).map((l) => `${l.relation}\u0000${l.of}`));
        const fresh = add.filter((l) => !have.has(`${l.relation}\u0000${l.of}`));
        if (!fresh.length) return;
        {
          const at = n.raw?.lines.findIndex((l) => /^family:(\s|$)/.test(l)) ?? -1;
          const appended = at >= 0 ? appendFamilyLine(n.raw!.lines[at], fresh) : null;
          let parsed: JsonValue | null = null;
          try {
            parsed = appended ? ((parseYaml(appended) as { family?: JsonValue } | null)?.family ?? null) : null;
          } catch {
            parsed = null;
          }
          if (appended && parsed !== null) {
            n.raw!.lines[at] = appended;
            c.family = parsed;
            n.raw!.base.family = JSON.stringify(parsed);
          } else c.family = [...readFamily(c.family), ...fresh].map((l) => ({ ...l })) as JsonValue;
        }
      } else if (add.length) c.family = add.map((l) => ({ ...l })) as JsonValue;
      this.familyWrites.push(this.path(p, n));
    });
    return { ids, entries: this.codexList(p) };
  }

  private codexFamilyLink(fromId: string, relation: FamilyRelation, ofId: string): CodexEntry[] {
    const p = this.need();
    if (fromId === ofId) throw err('invalid', 'a character cannot be their own relative');
    const from = p.nodes.get(fromId);
    if (!from || !this.isLiveEntry(p, from)) throw err('not_found', `no Codex entry ${fromId}`);
    if (from.codex!.kind !== 'character') throw err('invalid', `${fromId} is not a character entry`);
    const of = p.nodes.get(ofId);
    if (!of || !this.isLiveEntry(p, of)) throw err('not_found', `no Codex entry ${ofId}`);
    if (of.codex!.kind !== 'character') throw err('invalid', `${ofId} is not a character entry`);
    const symmetric = relation === 'sibling' || relation === 'spouse' || relation === 'cousin';
    if (symmetric && readFamily(of.codex!.family).some((l) => l.relation === relation && l.of === fromId)) {
      return this.codexList(p);
    }
    const existing = readFamily(from.codex!.family);
    if (!existing.some((l) => l.relation === relation && l.of === ofId)) {
      from.codex!.family = [...existing, { relation, of: ofId }].map((l) => ({ ...l })) as JsonValue;
      delete from.raw;
    }
    return this.codexList(p);
  }

  private codexFamilyUnlink(aId: string, bId: string, relation: FamilyRelation | null): CodexEntry[] {
    const p = this.need();
    const a = p.nodes.get(aId);
    if (!a || !this.isLiveEntry(p, a)) throw err('not_found', `no Codex entry ${aId}`);
    if (a.codex!.kind !== 'character') throw err('invalid', `${aId} is not a character entry`);
    const inverses: Record<FamilyRelation, FamilyRelation[]> = {
      father: ['child'],
      mother: ['child'],
      parent: ['child'],
      child: ['father', 'mother', 'parent'],
      sibling: ['sibling'],
      spouse: ['spouse'],
      grandparent: ['grandchild'],
      grandchild: ['grandparent'],
      cousin: ['cousin'],
      aunt: ['nibling'],
      uncle: ['nibling'],
      nibling: ['aunt', 'uncle'],
    };
    const matches = (l: { relation: FamilyRelation; of: string }, target: string) =>
      l.of === target && (relation === null || l.relation === relation || inverses[relation].includes(l.relation));
    const filterNode = (n: MockNode, target: string) => {
      const old = readFamily(n.codex!.family);
      const kept = old.filter((l) => !matches(l, target));
      if (kept.length !== old.length) {
        n.codex!.family = kept.length ? (kept.map((l) => ({ ...l })) as JsonValue) : null;
        delete n.raw;
      }
    };
    filterNode(a, bId);
    const b = p.nodes.get(bId);
    if (b && this.isLiveEntry(p, b) && b.codex!.kind === 'character') {
      filterNode(b, aId);
    }
    return this.codexList(p);
  }

  private checkBoardId(id: string): string {
    const clean = id.trim();
    if (!clean || clean.startsWith('.') || clean.includes('/') || clean.includes('\\') || clean.includes('..') || clean.endsWith('.canvas') || /[\x00-\x1f]/.test(clean)) {
      throw err('invalid', `invalid board id: ${id}`);
    }
    return clean;
  }

  private serializeCanvas(nodes: BoardNode[], edges: BoardEdge[]): string {
    const normNode = (n: BoardNode): BoardNode => ({
      ...n,
      x: Math.round(n.x),
      y: Math.round(n.y),
      width: Math.round(n.width),
      height: Math.round(n.height),
    });
    const nodeLines = nodes.map((n) => `    ${JSON.stringify(normNode(n))}`).join(',\n');
    const edgeLines = edges.map((e) => `    ${JSON.stringify(e)}`).join(',\n');
    const nPart = nodes.length ? `\n${nodeLines}\n  ` : '';
    const ePart = edges.length ? `\n${edgeLines}\n  ` : '';
    return `{\n  "nodes": [${nPart}],\n  "edges": [${ePart}]\n}\n`;
  }

  private parseCanvas(path: string, raw: string): { nodes: BoardNode[]; edges: BoardEdge[] } {
    try {
      const parsed = JSON.parse(raw) as { nodes?: BoardNode[]; edges?: BoardEdge[] };
      return {
        nodes: Array.isArray(parsed.nodes) ? parsed.nodes : [],
        edges: Array.isArray(parsed.edges) ? parsed.edges : [],
      };
    } catch (e) {
      throw err('format', `${path}: ${String(e)}`);
    }
  }

  private boardInfo(p: MockProject, id: string, raw: string, nodes: BoardNode[], edges: BoardEdge[]): BoardInfo {
    const path = `codex/boards/${id}.canvas`;
    const hasConflict = [...p.conflicts.entries()].some(([k, v]) => {
      if (!k.endsWith('.json')) return false;
      try {
        return (JSON.parse(v) as { path?: string }).path === path;
      } catch {
        return false;
      }
    });
    return {
      id,
      name: id,
      path,
      node_count: nodes.length,
      edge_count: edges.length,
      rev: hashBody(raw),
      has_conflict: hasConflict,
    };
  }

  private boardList(): BoardInfo[] {
    const p = this.need();
    const out: BoardInfo[] = [];
    for (const [path, raw] of Object.entries(p.boards ?? {})) {
      if (!path.startsWith('codex/boards/') || !path.endsWith('.canvas')) continue;
      const id = path.slice('codex/boards/'.length, -'.canvas'.length);
      if (!id || id.includes('/')) continue;
      try {
        const { nodes, edges } = this.parseCanvas(path, raw);
        out.push(this.boardInfo(p, id, raw, nodes, edges));
      } catch {
        continue;
      }
    }
    out.sort((a, b) => a.name.toLowerCase().localeCompare(b.name.toLowerCase()) || a.name.localeCompare(b.name));
    return out;
  }

  private boardRead(id: string): BoardData {
    const p = this.need();
    const clean = this.checkBoardId(id);
    const path = `codex/boards/${clean}.canvas`;
    const raw = p.boards?.[path];
    if (raw === undefined) throw err('not_found', path);
    const { nodes, edges } = this.parseCanvas(path, raw);
    return { info: this.boardInfo(p, clean, raw, nodes, edges), nodes, edges };
  }

  private boardCreate(name: string, nodes: BoardNode[], edges: BoardEdge[]): BoardData {
    const p = this.need();
    const trimmed = name.trim();
    if (!trimmed) throw err('invalid', 'board name is blank');
    const stem = stemFromTitle(trimmed);
    const boards = (p.boards ??= {});
    const taken = new Set(Object.keys(boards).map((k) => k.slice('codex/boards/'.length).toLowerCase()));
    let id = stem;
    let n = 2;
    while (taken.has(`${id}.canvas`.toLowerCase())) {
      id = `${stem}-${n++}`;
    }
    const path = `codex/boards/${id}.canvas`;
    const raw = this.serializeCanvas(nodes, edges);
    boards[path] = raw;
    const parsed = this.parseCanvas(path, raw);
    return { info: this.boardInfo(p, id, raw, parsed.nodes, parsed.edges), nodes: parsed.nodes, edges: parsed.edges };
  }

  private boardSave(id: string, nodes: BoardNode[], edges: BoardEdge[], expectedRev: string | null): BoardData {
    const p = this.need();
    const clean = this.checkBoardId(id);
    const path = `codex/boards/${clean}.canvas`;
    const existing = p.boards?.[path];
    if (existing === undefined) throw err('not_found', path);
    if (expectedRev !== null && hashBody(existing) !== expectedRev) {
      throw err('conflict', path);
    }
    const raw = this.serializeCanvas(nodes, edges);
    p.boards![path] = raw;
    const parsed = this.parseCanvas(path, raw);
    return { info: this.boardInfo(p, clean, raw, parsed.nodes, parsed.edges), nodes: parsed.nodes, edges: parsed.edges };
  }

  private boardRename(id: string, name: string): BoardInfo {
    const p = this.need();
    const clean = this.checkBoardId(id);
    const oldPath = `codex/boards/${clean}.canvas`;
    const raw = p.boards?.[oldPath];
    if (raw === undefined) throw err('not_found', oldPath);
    const trimmed = name.trim();
    if (!trimmed) throw err('invalid', 'board name is blank');
    const newId = stemFromTitle(trimmed);
    const newPath = `codex/boards/${newId}.canvas`;
    if (newPath !== oldPath) {
      const sameCi = oldPath.toLowerCase() === newPath.toLowerCase();
      const collision = !sameCi && Object.keys(p.boards ?? {}).some((k) => k.toLowerCase() === newPath.toLowerCase());
      if (collision) throw err('already_exists', newPath);
      delete p.boards![oldPath];
      p.boards![newPath] = raw;
    }
    const { nodes, edges } = this.parseCanvas(newPath, raw);
    return this.boardInfo(p, newId, raw, nodes, edges);
  }

  private boardDelete(id: string): void {
    const p = this.need();
    const clean = this.checkBoardId(id);
    const path = `codex/boards/${clean}.canvas`;
    if (!p.boards || p.boards[path] === undefined) throw err('not_found', path);
    delete p.boards[path];
  }

  private isManuscript(p: MockProject, n: MockNode): boolean {
    for (let cur: MockNode | undefined = n; cur; cur = cur.parent ? p.nodes.get(cur.parent) : undefined) if (cur.id === p.rootId) return true;
    return false;
  }

  plotLog: { cmd: 'plotlines_set' | 'plot_set'; args: unknown; kalemYaml: string }[] = [];

  externalProjectFile(yaml: string): void {
    this.onChange();
    this.touchOpen();
    const p = this.need();
    this.applyProjectYaml(p, yaml, true);
    this.emit(PROJECT_RELOADED, this.snapshot(p));
  }

  private publicCollections(p: MockProject): Collection[] {
    return liveCollections(p.collections ?? []).map((c) => ({
      id: c.id, name: c.name, kind: c.kind, color: c.color, items: clone(c.items), query: clone(c.query),
    }));
  }

  private writableCollections(p: MockProject): StoredCollection[] {
    if (p.collectionsBroken !== null) throw err('format', 'collections.yaml is not readable; fix or delete it');
    return p.collections ?? [];
  }

  private collectionSave(c: Collection): CollectionSaved {
    const p = this.need();
    if (!c || typeof c !== 'object' || (c.kind !== 'manual' && c.kind !== 'smart')) {
      throw `invalid args \`collection\` for command \`collection_save\`: ${JSON.stringify(c)}`;
    }
    const list = [...this.writableCollections(p)];
    if (!c.name?.trim()) throw err('invalid', 'the collection name is blank');
    const query = c.kind === 'smart' ? normalizeQuery(c.query ?? defaultQuery()) : null;
    if (query) compileQuery(query);
    const at = c.id ? list.findIndex((x) => x.skipped === undefined && x.id === c.id) : -1;
    if (c.id && at < 0) throw err('not_found', `no collection ${c.id}`);
    let id = c.id;
    if (!id) do id = this.nextId(); while (takenIds(list).includes(id));
    const stored: StoredCollection = {
      ...(at >= 0 ? list[at] : { extra: {} }),
      id,
      name: c.name,
      kind: c.kind,
      color: c.color ?? 'fuji',
      items: c.kind === 'manual' ? [...(c.items ?? [])] : [],
      query,
    };
    if (at >= 0) list[at] = stored;
    else list.push(stored);
    p.collections = list;
    return { id, collections: this.publicCollections(p) };
  }

  private collectionDelete(id: string): Collection[] {
    const p = this.need();
    const list = this.writableCollections(p);
    if (!liveCollections(list).some((c) => c.id === id)) throw err('not_found', `no collection ${id}`);
    p.collections = list.filter((c) => c.skipped !== undefined || c.id !== id);
    return this.publicCollections(p);
  }

  private collectionEval(id: string): string[] {
    const p = this.need();
    const c = liveCollections(p.collections ?? []).find((x) => x.id === id);
    if (!c) throw err('not_found', `no collection ${id}`);
    if (c.kind === 'smart') return this.preview(p, c.query ?? defaultQuery());
    return c.items.filter((i) => {
      const n = p.nodes.get(i);
      return !!n && n.kind === 'doc' && !this.inTrash(p, n);
    });
  }

  private preview(p: MockProject, q: SmartQuery): string[] {
    if (!q || typeof q !== 'object') throw `invalid args \`query\` for command \`collection_preview\`: ${JSON.stringify(q)}`;
    const names = new Map(this.liveEntries(p).map((n) => this.entryOf(p, n)).map((e) => [e.id, [e.title, ...e.aliases.filter((a) => !a.disabled).map((a) => a.text)]]));
    const match = compileQuery(normalizeQuery(q), (id) => this.mentionedIn(id), (id) => names.get(id));
    const out: string[] = [];
    const walk = (id: string) => {
      const n = p.nodes.get(id)!;
      if (n.kind === 'doc') {
        if (match(n)) out.push(n.id);
      } else n.children.forEach(walk);
    };
    walk(p.rootId);
    return out;
  }

  private targetsSet(t: Targets): ProjectInfo {
    const p = this.need();
    const bad = (v: unknown) => v !== null && !(Number.isInteger(v) && (v as number) >= 0 && (v as number) <= 0xffffffff);
    if (!t || typeof t !== 'object' || bad(t.project) || bad(t.session) || (t.unit !== 'words' && t.unit !== 'chars')) {
      throw `invalid args \`targets\` for command \`targets_set\`: ${JSON.stringify(t)}`;
    }
    if (t.project === 0 || t.session === 0) throw err('invalid', 'a target must be greater than 0');
    p.info.targets = { project: t.project, session: t.session, unit: t.unit };
    return this.infoOut(p);
  }

  private sessionStatus(mode: SessionMode): SessionStatus {
    const p = this.need();
    const s = this.session!;
    const project = this.countsBelow(p, p.rootId);
    if (mode === 'app_opened') {
      return { project, session: clamp0(s.sinceOpen), mode, since: isoLocal(s.openedAt, this.tzOffsetMin) };
    }
    if (mode !== 'midnight') throw `invalid args \`mode\` for command \`session_status\`: ${JSON.stringify(mode)}`;
    const midnight = this.midnight();
    let sum: Counts = { words: 0, chars: 0 };
    const next = midnight + 24 * 60 * MINUTE;
    for (const row of this.csvRows(p)) {
      if (row.ms >= midnight && row.ms < next) sum = add(sum, row);
    }
    for (const b of s.pending) if (b.minute >= midnight) sum = add(sum, b);
    return { project, session: clamp0(sum), mode, since: isoLocal(midnight, this.tzOffsetMin) };
  }

  private countsBelow(p: MockProject, id: string): Counts {
    const n = p.nodes.get(id)!;
    if (n.kind === 'doc') return countsOf(n.body);
    return n.children.reduce((sum, c) => add(sum, this.countsBelow(p, c)), { words: 0, chars: 0 });
  }

  private midnight(): number {
    const d = new Date(this.now + this.tzOffsetMin * MINUTE);
    return Date.UTC(d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate()) - this.tzOffsetMin * MINUTE;
  }

  private csvRows(p: MockProject): (Counts & { ms: number; doc: string })[] {
    return (p.statsCsv ?? '')
      .split('\n')
      .map((line) => line.replace(/\r$/, '').split(','))
      .filter((f) => f.length === 4 && /^\d{4}-\d\d-\d\dT/.test(f[0]) && /^-?\d+$/.test(f[2].trim()) && /^-?\d+$/.test(f[3].trim()))
      .map(([ts, doc, chars, words]) => ({ ms: Date.parse(ts), doc, chars: Number(chars), words: Number(words) }))
      .filter((r) => !Number.isNaN(r.ms));
  }

  private recordWrite(p: MockProject, doc: string, before: string, after: string): void {
    const s = this.session;
    if (!s || before === after) return;
    const a = countsOf(before);
    const b = countsOf(after);
    const delta = { words: b.words - a.words, chars: b.chars - a.chars };
    const minute = this.now - (((this.now % MINUTE) + MINUTE) % MINUTE);
    this.flushStats(p, (m) => m !== minute);
    if (!delta.words && !delta.chars) return;
    let bucket = s.pending.find((x) => x.doc === doc);
    if (!bucket) s.pending.push((bucket = { minute, doc, words: 0, chars: 0 }));
    bucket.words += delta.words;
    bucket.chars += delta.chars;
    s.sinceOpen = add(s.sinceOpen, delta);
  }

  private flushStats(p: MockProject, pick: (minute: number) => boolean = () => true): void {
    const s = this.session;
    if (!s) return;
    const out = s.pending.filter((b) => pick(b.minute));
    s.pending = s.pending.filter((b) => !pick(b.minute));
    const rows = out
      .filter((b) => b.words || b.chars)
      .sort((x, y) => x.minute - y.minute || (x.doc < y.doc ? -1 : x.doc > y.doc ? 1 : 0))
      .map((b) => `${isoLocal(b.minute, this.tzOffsetMin)},${b.doc},${b.chars},${b.words}\n`);
    if (!rows.length) return;
    let csv = p.statsCsv ?? '';
    if (!csv.trim()) csv += `${STATS_HEADER}\n`;
    else if (!csv.endsWith('\n')) csv += '\n';
    p.statsCsv = csv + rows.join('');
  }

  private projectStartup(): StartupProject | null {
    if (!this.config.reopenAtStart) return null;
    const { last, trying } = this.reopen;
    const answer = (path: string, outcome: StartupOutcome): StartupProject => {
      const title = this.recents.find((r) => r.path === path)?.title ?? path.replace(/[\\/]+$/, '').split(/[\\/]/).pop() ?? path;
      return { path, title, outcome };
    };
    if (trying) {
      this.reopen = { last: null, trying: null };
      return answer(trying, 'crashed');
    }
    if (!last) return null;
    if (!this.projects.has(last)) {
      this.reopen = { last: null, trying: null };
      return answer(last, 'missing');
    }
    this.reopen = { last, trying: last };
    return answer(last, 'open');
  }

  private isAndroidEnv(): boolean {
    if (typeof document !== 'undefined' && document.documentElement.dataset.platform === 'android') return true;
    const g = globalThis as unknown as Record<string, unknown>;
    if (g.__KALEM_OS === 'android') return true;
    return false;
  }

  private isGuidePath(path: string): boolean {
    return path.startsWith('/mock/guide') || path.includes('/guide-');
  }

  private listRecentProjects(): RecentProject[] {
    const android = this.isAndroidEnv();
    return this.recents
      .filter((r) => this.projects.has(r.path))
      .map((r) => ({ ...r, deletable: android && !this.isGuidePath(r.path) }));
  }

  private recentRemove(path: string): RecentProject[] {
    if (this.isAndroidEnv() && !this.isGuidePath(path) && this.projects.has(path)) {
      throw err('invalid', 'local Android books must be deleted instead of removed from recents');
    }
    this.recents = this.recents.filter((r) => r.path !== path);
    if (this.reopen.last === path) this.reopen.last = null;
    if (this.reopen.trying === path) this.reopen.trying = null;
    return this.listRecentProjects();
  }

  private projectDeletePreflight(path: string): { token: string; title: string } {
    if (!this.isAndroidEnv()) {
      throw err('invalid', 'local book deletion is only available on mobile');
    }
    if (!path || this.isGuidePath(path)) {
      throw err('invalid', 'the built-in guide cannot be deleted');
    }
    const p = this.projects.get(path);
    if (!p) throw err('not_found', 'the book was not found');
    if (this.open?.root === path) throw err('busy', 'close the book before deleting it');
    const token = `tok-${(++this.clock).toString(16)}`;
    this.deleteTokens.set(token, { path, title: p.info.title });
    return { token, title: p.info.title };
  }

  private projectDeleteLocal(path: string, token: string): RecentProject[] {
    if (!this.isAndroidEnv()) {
      throw err('invalid', 'local book deletion is only available on mobile');
    }
    const entry = this.deleteTokens.get(token);
    if (!entry || entry.path !== path) {
      throw err('invalid', 'delete confirmation has expired; try again');
    }
    this.deleteTokens.delete(token);
    if (this.open?.root === path) throw err('busy', 'close the book before deleting it');
    if (!this.projects.has(path)) throw err('not_found', 'the book was not found');
    this.projects.delete(path);
    this.recents = this.recents.filter((r) => r.path !== path);
    if (this.reopen.last === path) this.reopen.last = null;
    if (this.reopen.trying === path) this.reopen.trying = null;
    return this.listRecentProjects();
  }

  private touchRecent(p: MockProject): void {
    this.reopen = { last: p.root, trying: this.reopen.trying === p.root ? p.root : null };
    this.recents = this.recents.filter((r) => r.path !== p.root);
    this.recents.unshift({ path: p.root, title: p.info.title, opened_at: this.stamp(), deletable: false });
    this.recents = this.recents.slice(0, 10);
  }

  private stamp(): string {
    this.clock += 60_000;
    return new Date(this.clock).toISOString().replace('Z', '+00:00');
  }

  private need(): MockProject {
    if (!this.open) throw err('no_project', 'no project is open');
    return this.open;
  }

  private node(p: MockProject, id: string): MockNode {
    const n = p.nodes.get(id);
    if (!n) throw err('not_found', `not found: ${id}`);
    return n;
  }

  private inTrash(p: MockProject, n: MockNode): boolean {
    let cur: MockNode | undefined = n;
    while (cur) {
      if (cur.parent === null) return p.trash.includes(cur.id);
      cur = p.nodes.get(cur.parent);
    }
    return false;
  }

  private nodeCreate(parentId: string, kind: NodeKind, title: string, index?: number | null, template: string | null = null, meta?: MetaPatch | null) {
    const p = this.need();
    if (meta !== undefined && meta !== null) checkMetaPatch(meta);
    if (kind !== 'doc' && kind !== 'folder') throw err('invalid', `bad kind: ${kind}`);
    if (!title?.trim()) throw err('invalid', 'title is empty');
    const parent = this.node(p, parentId);
    if (parent.kind !== 'folder') throw err('invalid', 'cannot create inside a doc');
    if (this.inTrash(p, parent)) throw err('invalid', 'cannot create inside the trash');
    let extra: Partial<MockNode> = {};
    if (template !== null) {
      if (kind !== 'doc') throw err('invalid', 'a folder has no template');
      const t = this.template(p, template);
      if (t.info.for !== 'scene') throw err('invalid', `not a scene template: ${template}`);
      extra = this.fromTemplate(t.front, t.body, title.trim());
    }
    const n = this.addNode(p, parentId, kind, title.trim(), index ?? null, extra);
    if (meta) this.applyPatch(n, meta);
    if (kind === 'doc') {
      const inherited = this.inheritedTypeOf(p, parentId);
      const explicitDocType = meta !== undefined && meta !== null && 'doc_type' in meta;
      if (!explicitDocType && inherited === 'comic') {
        n.type = 'comic';
      }
      if (n.type?.trim() === 'comic') {
        if (!meta || !('compile' in meta)) {
          this.setCompileFlag(n, true);
        }
        if (template === null) {
          n.body = '## Page\n\n### Panel\n\n';
        }
      }
    }
    return { id: n.id, tree: this.tree(p) };
  }

  private nodeMove(id: string, parentId: string, index: number): BinderTree {
    const p = this.need();
    const n = this.node(p, id);
    const parent = this.node(p, parentId);
    if (n.codex || parent.codex) throw err('invalid', 'a Codex entry is not in the binder');
    if (n.research || parent.research) throw err('invalid', 'a research note is not in the binder (use research_remove)');
    if (id === p.rootId) throw err('invalid', 'cannot move the manuscript root');
    if (this.inTrash(p, n)) throw err('invalid', 'restore it from the trash first');
    if (parent.kind !== 'folder') throw err('invalid', 'cannot move into a doc');
    if (this.inTrash(p, parent)) throw err('invalid', 'cannot move into the trash');
    for (let cur: MockNode | undefined = parent; cur; cur = cur.parent ? p.nodes.get(cur.parent) : undefined) {
      if (cur.id === id) throw err('invalid', 'cannot move a folder into itself');
    }
    const old = p.nodes.get(n.parent!)!;
    old.children = old.children.filter((c) => c !== id);
    const at = Math.max(0, Math.min(index ?? parent.children.length, parent.children.length));
    parent.children.splice(at, 0, id);
    if (old.id !== parent.id) {
      n.parent = parent.id;
      n.name = this.uniqueName(p, parent.children, n.name, n.kind, id);
    }
    return this.tree(p);
  }

  private nodeRename(id: string, title: string): BinderTree {
    const p = this.need();
    if (!title?.trim()) throw err('invalid', 'title is empty');
    this.node(p, id).title = title.trim();
    return this.tree(p);
  }

  private nodeRenameFile(id: string): BinderTree {
    const p = this.need();
    const n = this.node(p, id);
    if (id === p.rootId) throw err('invalid', 'cannot rename the manuscript folder');
    if (n.research) {
      const others = this.researchPaths(p).filter((x) => x !== `research/${n.name}`);
      n.name = researchName(`${n.title}.md`, others, stemFromTitle).slice('research/'.length);
      return this.tree(p);
    }
    const siblings = this.isLiveEntry(p, n) ? this.entryIds(p, n.codex!.kind) : n.parent ? p.nodes.get(n.parent)!.children : p.trash;
    n.name = this.uniqueName(p, siblings, this.fileName(n.title, n.kind), n.kind, id);
    return this.tree(p);
  }

  private nodeTrash(id: string): BinderTree {
    const p = this.need();
    this.trashIn(p, id);
    return this.tree(p);
  }

  private trashIn(p: MockProject, id: string): void {
    const n = this.node(p, id);
    if (id === p.rootId) throw err('invalid', 'cannot trash the manuscript root');
    if (n.research) throw err('invalid', 'a research note is removed with research_remove');
    if (this.inTrash(p, n)) throw err('invalid', 'already in the trash');
    if (n.codex) {
      n.trashed_from = trashedFrom(n.codex.kind);
      n.name = this.uniqueName(p, p.trash, n.name, n.kind, id);
      p.trash.push(id);
      return;
    }
    const parent = p.nodes.get(n.parent!)!;
    parent.children = parent.children.filter((c) => c !== id);
    n.trashed_from = parent.id;
    n.parent = null;
    n.name = this.uniqueName(p, p.trash, n.name, n.kind, id);
    p.trash.push(id);
  }

  private nodeRestore(id: string): BinderTree {
    const p = this.need();
    const n = this.node(p, id);
    if (n.research) throw err('invalid', 'a research note is not in the trash');
    if (!p.trash.includes(id)) throw err('invalid', 'not a top-level trash node');
    const kind = n.codex ? (kindOfTrashedFrom(n.trashed_from) ?? n.codex.kind) : null;
    if (n.codex && kind) {
      p.trash = p.trash.filter((t) => t !== id);
      n.codex.kind = kind;
      n.trashed_from = null;
      n.name = this.uniqueName(p, this.entryIds(p, kind), n.name, n.kind, id);
      return this.tree(p);
    }
    const from = n.trashed_from ? p.nodes.get(n.trashed_from) : undefined;
    const target = from && !this.inTrash(p, from) ? from : p.nodes.get(p.rootId)!;
    p.trash = p.trash.filter((t) => t !== id);
    n.parent = target.id;
    n.trashed_from = null;
    n.name = this.uniqueName(p, target.children, n.name, n.kind, id);
    target.children.push(id);
    return this.tree(p);
  }

  private doc(p: MockProject, id: string): MockNode {
    const n = this.node(p, id);
    if (n.kind !== 'doc') throw err('invalid', `not a doc: ${id}`);
    return n;
  }

  private docRead(id: string): DocRead {
    const p = this.need();
    const n = this.doc(p, id);
    if (this.busyReads > 0) {
      this.busyReads--;
      throw err('busy', `file is busy (held by another program): ${this.path(p, n)}`);
    }
    return { meta: this.metaOf(p, n), body: n.body, hash: hashBody(n.body) };
  }

  private docWrite(id: string, body: string, baseHash: string): WriteResult {
    const p = this.need();
    const n = this.doc(p, id);
    if (typeof body !== 'string') throw `invalid args \`body\` for command \`doc_write\``;
    if (this.busyWrites > 0) {
      this.busyWrites--;
      return { kind: 'busy' };
    }
    if (this.conflictNext) {
      this.conflictNext = false;
      n.body = n.body + '\n(edited on another device)\n';
    }
    if (body === n.body) return { kind: 'written', hash: hashBody(body), counts: countsOf(body) };
    const theirs = hashBody(n.body);
    if (baseHash !== theirs) {
      const stem = this.path(p, n).split('/').pop()!.replace(/\.md$/, '');
      const saved_to = `.kalem/conflicts/${stem}.${safePart(id)}.${Math.floor(this.clock / 1000)}.theirs.md`;
      this.clock += 1000;
      p.conflicts.set(saved_to, this.render(n));
      this.emitConflict(saved_to);
      return { kind: 'conflict', theirs_hash: theirs, saved_to };
    }
    const before = n.body;
    n.body = body;
    if (!n.codex && !n.research) this.recordWrite(p, id, before, body);
    const sync_save = this.config.capabilities?.sync &&
      (this.openContext?.binding === 'matching_on' || this.config.sync?.book === 'synced') && this.openContext
      ? { instance: this.openContext.instance, generation: ++this.saveGeneration } : undefined;
    return { kind: 'written', hash: hashBody(body), counts: countsOf(body), ...(sync_save ? { sync_save } : {}) };
  }

  private docSetMeta(id: string, patch: MetaPatch): DocMeta {
    const p = this.need();
    const n = this.node(p, id);
    if (n.codex) {
      const extra = new Map(n.codex.extra);
      for (const k of ['label', 'status', 'synopsis', 'target'] as const) {
        if (!(k in patch)) continue;
        const v = patch[k];
        if (v === null || v === undefined || v === '') extra.delete(k);
        else extra.set(k, v);
      }
      if (patch.keywords) {
        if (patch.keywords.length) extra.set('keywords', [...patch.keywords]);
        else extra.delete('keywords');
      }
      n.codex.extra = [...extra];
    }
    const effectivePatch: MetaPatch = n.kind === 'folder'
      ? { ...patch, doc_type: undefined, comic: undefined }
      : { ...patch };
    if (n.kind === 'folder') {
      delete effectivePatch.doc_type;
      delete effectivePatch.comic;
    } else if ('doc_type' in effectivePatch && effectivePatch.doc_type === null) {
      const inherited = this.inheritedTypeOf(p, n.parent);
      if (inherited) effectivePatch.doc_type = 'prose';
    }
    this.applyPatch(n, effectivePatch);
    return this.metaOf(p, n);
  }

  private applyPatch(n: MockNode, patch: MetaPatch): void {
    if ('label' in patch) n.label = patch.label ?? null;
    if ('status' in patch) n.status = patch.status ?? null;
    if ('synopsis' in patch) n.synopsis = patch.synopsis ?? null;
    if (patch.keywords) n.keywords = [...patch.keywords];
    if ('target' in patch) n.target = patch.target ?? null;
    for (const [k, v] of Object.entries(patch.meta ?? {})) {
      if (v === null || v === undefined) delete n.meta[k];
      else n.meta[k] = clone(v);
    }
    const wasComic = n.type?.trim() === 'comic';
    if ('doc_type' in patch) {
      n.type = patch.doc_type?.trim() || null;
    }
    const isComic = n.type?.trim() === 'comic';
    if ('compile' in patch) this.setCompileFlag(n, patch.compile === false);
    else if (!wasComic && isComic) this.setCompileFlag(n, true);
    else if (wasComic && !isComic) this.setCompileFlag(n, false);
    if ('author_note_before' in patch) {
      const cleaned = validateAuthorNote(patch.author_note_before, n.kind === 'folder');
      if (cleaned !== undefined) this.setExtraKey(n, 'author_note_before', cleaned);
    }
    if ('author_note_after' in patch) {
      const cleaned = validateAuthorNote(patch.author_note_after, n.kind === 'folder');
      if (cleaned !== undefined) this.setExtraKey(n, 'author_note_after', cleaned);
    }
    if (patch.comic) {
      const c = patch.comic;
      if ('format' in c) this.setExtraKey(n, 'comic_format', c.format ?? null);
      if ('first_page_side' in c) this.setExtraKey(n, 'first_page_side', c.first_page_side ?? null);
      if ('first_folio' in c) {
        this.setExtraKey(
          n,
          'first_folio',
          c.first_folio && c.first_folio >= 1 && c.first_folio <= 9999 ? c.first_folio : null,
        );
      }
      if ('page_target' in c) {
        this.setExtraKey(
          n,
          'page_target',
          c.page_target && c.page_target >= 1 && c.page_target <= 500 ? c.page_target : null,
        );
      }
    }
  }

  private setExtraKey(n: MockNode, key: string, value: JsonValue | null): void {
    const extra = (n.extra ?? []).filter(([k]) => k !== key);
    if (value !== null) extra.push([key, value]);
    n.extra = extra.length ? extra : undefined;
  }

  private comicMetaOf(n: MockNode): ComicDocMeta | undefined {
    const get = (k: string) => n.extra?.find(([ek]) => ek === k)?.[1];
    const fmt = get('comic_format');
    const side = get('first_page_side');
    const folio = get('first_folio');
    const target = get('page_target');
    const out: ComicDocMeta = {};
    if (fmt === 'manga' || fmt === 'comic' || fmt === 'webtoon') out.format = fmt;
    if (side === 'left' || side === 'right') out.first_page_side = side;
    if (typeof folio === 'number' && Number.isInteger(folio) && folio >= 1 && folio <= 9999) out.first_folio = folio;
    if (typeof target === 'number' && Number.isInteger(target) && target >= 1 && target <= 500) out.page_target = target;
    return Object.keys(out).length ? out : undefined;
  }

  private inheritedTypeOf(p: MockProject, folderId: string | null): string | null {
    const chain: MockNode[] = [];
    let cur = folderId ? p.nodes.get(folderId) : undefined;
    while (cur) {
      chain.push(cur);
      cur = cur.parent ? p.nodes.get(cur.parent) : undefined;
    }
    let inherited: string | null = null;
    for (let i = chain.length - 1; i >= 0; i--) {
      if (chain[i].kind === 'folder' && chain[i].default_type?.trim()) {
        inherited = chain[i].default_type!.trim();
      }
    }
    return inherited;
  }

  private setCompileFlag(n: MockNode, off: boolean): void {
    const cur = (n.extra ?? []).filter(([k]) => k === 'compile');
    if (off ? cur.length === 1 && cur[0][1] === false : cur.length === 0) return;
    const extra = (n.extra ?? []).filter(([k]) => k !== 'compile');
    if (off) extra.push(['compile', false]);
    n.extra = extra.length ? extra : undefined;
  }

  private compileLine(n: MockNode): string[] {
    return n.extra?.some(([k, v]) => k === 'compile' && v === false) ? ['compile: false'] : [];
  }

  extraCompileWarnings: CompileWarning[] = [];

  holdCompile(on: boolean, at: CompileHold = 'read'): void {
    if (on) return void this.compileHolds.add(at);
    if (this.compileRelease) {
      this.compileRelease();
      this.compileRelease = null;
    } else this.compileHolds.clear();
  }

  private async compileHoldAt(at: CompileHold): Promise<void> {
    if (!this.compileHolds.delete(at)) return;
    await new Promise<void>((r) => (this.compileRelease = r));
  }

  private compileConfigSet(cfg: CompileConfig): CompileConfig {
    const p = this.need();
    const cur = this.projectYaml(p);
    validateConfig(cfg, readCompileConfig(cur).cover ?? null);
    const next = writeCompileConfig(cur, cfg);
    if (next !== cur) {
      p.yamlRaw = next;
      p.yamlSig = this.baseProjectYaml(p);
    }
    return readCompileConfig(next);
  }

  private compileReveal(path: string): null {
    if (!this.compiled.some((c) => c.result.path === path)) throw err('not_found', `no such file: ${path}`);
    this.revealed.push(path);
    return null;
  }

  private walkRoot(p: MockProject): { root: WalkNode; find: (id: string) => WalkNode | undefined } {
    const byId = new Map<string, WalkNode>();
    const mk = (b: BinderNode): WalkNode => {
      const w: WalkNode = { id: b.id, folder: b.kind === 'folder', skip: !b.compile, vn: b.doc_type === 'vn' || b.doc_type === 'comic', children: b.children.map(mk) };
      byId.set(w.id, w);
      return w;
    };
    return { root: mk(this.binderNode(p, p.rootId)), find: (id) => byId.get(id) };
  }

  compileWalk(scope: CompilePreset['scope']): { docs: string[]; excluded: number } {
    const p = this.need();
    const { root, find } = this.walkRoot(p);
    return walkTree(root, find, scope, (id) => this.collectionEval(id));
  }

  private async compileRun(a: Record<string, unknown>): Promise<CompileResult> {
    const p = this.need();
    const preset = a.preset as CompilePreset;
    const path = a.path as string;
    if (!preset || typeof preset !== 'object' || typeof path !== 'string') throw `invalid args \`preset\` for command \`compile\``;
    if (!isAbsolutePath(path)) throw err('invalid', `the path must be absolute: ${path}`);
    if (insideProject(path, p.root)) throw err('invalid', 'compiled files cannot go inside manuscript/, trash/, codex/ or templates/');
    const t0 = performance.now();
    const { docs, excluded } = this.compileWalk(preset.scope);
    if (!docs.length) throw err('invalid', 'nothing to compile');
    const job = ++this.compileJob;
    const total = docs.length;
    const progress = (stage: 'reading' | 'writing' | 'done', done: number) => this.emit(COMPILE_PROGRESS, { job, stage, done, total });
    for (let i = 0; i <= total; i++) {
      progress('reading', i);
      await this.compileHoldAt(i);
      await new Promise((r) => setTimeout(r, 5));
    }
    await this.compileHoldAt('read');
    progress('writing', total);
    await this.compileHoldAt('writing');
    const bodies = docs.map((id) => p.nodes.get(id)!.body);
    const words = bodies.reduce((n, b) => n + countsOf(b).words, 0);
    const titlePage = preset.front_matter ? `# ${p.info.title}\n\n${this.compileConfigAuthor(p) ? `*${this.compileConfigAuthor(p)}*\n\n` : ''}` : '';
    const bytes =
      preset.format === 'md' ? new TextEncoder().encode(titlePage + bodies.join('\n')).length : 1024 + 40 * words;
    const installed = ['Libertinus Serif', 'Times New Roman', ...this.systemFonts.map((f) => f.family)];
    const warnings: CompileWarning[] = [];
    if (preset.format !== 'md' && !installed.includes(preset.font)) warnings.push({ kind: 'font_missing', font: preset.font });
    const assets = this.assetsOf(p);
    const used = new Set<string>();
    let skipped = 0;
    for (const id of docs) {
      const n = p.nodes.get(id)!;
      for (const src of imageSrcs(n.body)) {
        const r = resolveAsset(this.path(p, n), src);
        if (r && r in assets) used.add(r);
        else skipped++;
      }
    }
    if (preset.format === 'epub') {
      const cover = readCompileConfig(this.projectYaml(p)).cover;
      if (cover) {
        const norm = normalizeCoverPath(cover);
        if (!norm || !(norm in assets)) skipped++;
      }
    }
    if (skipped > 0) warnings.push({ kind: 'images_skipped', count: skipped });
    if (preset.format === 'docx' && preset.comments === 'keep') {
      let inNotes = 0;
      for (const id of docs) {
        const scan = scanDialect(p.nodes.get(id)!.body);
        for (const c of scan.critic) if (c.kind === 'comment' && scan.defs.some((d) => c.from >= d.from && c.to <= d.to)) inNotes++;
      }
      if (inNotes > 0) warnings.push({ kind: 'comments_skipped', count: inNotes });
    }
    warnings.push(...this.extraCompileWarnings.map((w) => clone(w)));
    const result: CompileResult = {
      path,
      format: preset.format,
      bytes,
      docs: total,
      excluded,
      pages: preset.format === 'pdf' ? (preset.front_matter ? 1 : 0) + Math.max(1, Math.ceil(words / 250)) : null,
      warnings,
      files: preset.format === 'md' ? 1 + used.size : 1,
      ms: Math.round(performance.now() - t0),
    };
    this.compiled.push({ preset: clone(preset), path, result: clone(result), docIds: docs });
    progress('done', total);
    return result;
  }

  private compileConfigAuthor(p: MockProject): string | null {
    return readCompileConfig(this.projectYaml(p)).author;
  }

  private recoverySave(id: string, title: string, body: string): string {
    const p = this.need();
    if (typeof body !== 'string') throw `invalid args \`body\` for command \`recovery_save\``;
    let path = `.kalem/recovery/${stemFromTitle(title)}.${safePart(id)}.${Math.floor(this.clock / 1000)}.md`;
    for (let i = 2; p.recovery.has(path); i++) path = path.replace(/(-\d+)?\.md$/, `-${i}.md`);
    this.clock += 1000;
    p.recovery.set(path, body);
    return path;
  }

  private assetsOf(p: MockProject): Record<string, MockAsset> {
    return (p.assets ??= {});
  }

  private textsOf(p: MockProject): { path: string; body: string }[] {
    const out = [...p.nodes.values()].filter((n) => n.kind === 'doc').map((n) => ({ path: this.path(p, n), body: n.body }));
    for (const [name, t] of Object.entries(p.templates ?? {})) out.push({ path: `templates/${name}`, body: t });
    return out;
  }

  private assetRefs(p: MockProject): Map<string, number> {
    const refs = new Map<string, number>();
    for (const t of this.textsOf(p)) for (const r of refsOf(t.path, t.body)) refs.set(r, (refs.get(r) ?? 0) + 1);
    for (const n of p.nodes.values()) {
      const portrait = n.codex?.portrait;
      if (portrait && !refsOf(this.path(p, n), n.body).includes(portrait)) refs.set(portrait, (refs.get(portrait) ?? 0) + 1);
    }
    const rawCover = readCompileConfig(this.projectYaml(p)).cover;
    const cover = rawCover ? normalizeCoverPath(rawCover) : null;
    if (cover && cover.startsWith(`${ASSETS_DIR}/`)) refs.set(cover, (refs.get(cover) ?? 0) + 1);
    return refs;
  }

  private assetInfo(p: MockProject, path: string, refs: Map<string, number> = this.assetRefs(p)): AssetInfo {
    const a = this.assetsOf(p)[path];
    return { path, bytes: a.bytes, width: a.width, height: a.height, format: a.ext, refs: refs.get(path) ?? 0 };
  }

  assetList(p: MockProject = this.need()): AssetInfo[] {
    const refs = this.assetRefs(p);
    return Object.keys(this.assetsOf(p))
      .filter((path) => !path.startsWith(`${ASSETS_DIR}/roughs/`))
      .sort((a, b) => (a < b ? -1 : a > b ? 1 : 0))
      .map((path) => this.assetInfo(p, path, refs));
  }

  holdAsset(on: boolean): void {
    if (on) return void (this.assetHeld = true);
    this.assetHeld = false;
    this.assetRelease?.();
    this.assetRelease = null;
  }

  private async assetWait(): Promise<void> {
    if (!this.assetHeld) return;
    this.assetHeld = false;
    await new Promise<void>((r) => (this.assetRelease = r));
  }

  hostFile(path: string, image: { b64: string; large?: boolean }): void {
    this.hostFiles.set(path, { b64: image.b64, large: !!image.large });
  }

  private async assetAdd(name: unknown, data: unknown): Promise<AssetAdded> {
    const p = this.need();
    if (typeof name !== 'string') throw `invalid args \`name\` for command \`asset_add\``;
    if (typeof data !== 'string') throw `invalid args \`data\` for command \`asset_add\``;
    await this.assetWait();
    if (data.length > Math.ceil((MAX_ASSET_BYTES * 4) / 3) + 4) throw err('invalid', REFUSALS.too_big);
    const bytes = decodeBase64(data);
    if (!bytes) throw err('invalid', REFUSALS.bad_data);
    return this.assetStore(p, name, bytes, false);
  }

  private async assetImport(path: unknown): Promise<AssetAdded> {
    const p = this.need();
    if (typeof path !== 'string') throw `invalid args \`path\` for command \`asset_import\``;
    await this.assetWait();
    if (!isAbsolutePath(path)) throw err('invalid', `the path must be absolute: ${path}`);
    const f = this.hostFiles.get(path);
    if (!f) throw err('not_found', `no such file: ${path}`);
    const bytes = decodeBase64(f.b64) ?? new Uint8Array();
    return this.assetStore(p, path.split(/[\\/]/).pop()!, bytes, f.large);
  }

  private assetStore(p: MockProject, name: string, bytes: Uint8Array, large: boolean): AssetAdded {
    const plan = planAsset(bytes);
    if (!plan) throw err('invalid', REFUSALS[refusalOf(bytes) ?? 'format']);
    const assets = this.assetsOf(p);
    const same = Object.keys(assets).find(
      (k) => !k.startsWith(`${ASSETS_DIR}/roughs/`) && hashOfName(k) === plan.hash,
    );
    if (same) return { asset: this.assetInfo(p, same), deduped: true, converted: false, large: false };
    const path = `${ASSETS_DIR}/${assetFileName(name, plan.hash, plan.ext)}`;
    assets[path] = { b64: encodeBase64(bytes), mime: plan.mime, width: plan.width, height: plan.height, bytes: bytes.length, ext: plan.ext };
    return { asset: this.assetInfo(p, path), deduped: false, converted: plan.converted, large };
  }

  externalAsset(path: string, image: { b64: string } | null): void {
    const p = this.need();
    if (!path.startsWith(`${ASSETS_DIR}/`) || path.slice(ASSETS_DIR.length + 1).includes('/')) throw new Error(`not directly in ${ASSETS_DIR}/: ${path}`);
    const assets = this.assetsOf(p);
    if (image === null) delete assets[path];
    else {
      const bytes = decodeBase64(image.b64) ?? new Uint8Array();
      const s = sniff(bytes);
      const ext = path.split('.').pop()!.toLowerCase();
      assets[path] = { b64: image.b64, mime: MIME[ext] ?? 'application/octet-stream', width: s?.width ?? 0, height: s?.height ?? 0, bytes: bytes.length, ext };
    }
    this.onChange();
    this.touchOpen();
    this.emit(ASSETS_CHANGED, this.assetList(p));
  }

  assetData(path: string): { mime: string; b64: string } | null {
    const a = this.open?.assets?.[path];
    return a ? { mime: a.mime, b64: a.b64 } : null;
  }

  private roundsOf(p: MockProject): MockRound[] {
    return (p.revisions ??= []);
  }

  revisionStatus(p: MockProject = this.need()): RevisionStatus {
    const rounds = this.roundsOf(p).map((r) => ({ n: r.n, started: r.started, docs: Object.keys(r.baselines).length }));
    return { rounds, current: rounds.length ? rounds[rounds.length - 1].n : null };
  }

  private revisionStart(): RevisionStatus {
    const p = this.need();
    const rounds = this.roundsOf(p);
    const n = (rounds[rounds.length - 1]?.n ?? 0) + 1;
    rounds.push({ n, started: isoLocal(this.now, this.tzOffsetMin), baselines: Object.fromEntries(this.manuscriptDocs(p).map((d) => [d.id, d.body])) });
    return this.revisionStatus(p);
  }

  private revisionEnd(): RevisionEnded {
    const p = this.need();
    if (!this.roundsOf(p).length) return { checkpoint: null, status: this.revisionStatus(p) };
    const h = this.historyOf(p);
    const checkpoint = h.enabled ? this.hist.asVersion(h, this.hist.checkpoint(h, 'before_revision_end', undefined, true)) : null;
    p.revisions = [];
    return { checkpoint, status: this.revisionStatus(p) };
  }

  private marksLog: { id: string; body: string; at: number }[] = [];
  private marksHeld = false;
  private marksWaiters: (() => void)[] = [];
  private othersCache = new WeakMap<MockRound, Set<string>>();

  revisionMarksCalls(): { id: string; body: string; at: number }[] {
    return this.marksLog.map((c) => ({ ...c }));
  }

  holdRevisionMarks(on: boolean): void {
    this.marksHeld = on;
    if (on) return;
    const waiting = this.marksWaiters.splice(0);
    waiting.forEach((r) => r());
  }

  releaseOneRevisionMarks(): boolean {
    const next = this.marksWaiters.shift();
    next?.();
    return !!next;
  }

  private async revisionMarksRun(id: unknown, body: unknown): Promise<RevisionMarks> {
    if (typeof id !== 'string') throw `invalid args \`id\` for command \`revision_marks\``;
    if (typeof body !== 'string') throw `invalid args \`body\` for command \`revision_marks\``;
    const p = this.need();
    this.marksLog.push({ id, body, at: Date.now() });
    const answer = this.revisionMarksOf(p, id, body);
    if (this.marksHeld) await new Promise<void>((r) => this.marksWaiters.push(r));
    return answer;
  }

  private revisionMarksOf(p: MockProject, id: string, body: string): RevisionMarks {
    const n = this.node(p, id);
    if (n.kind !== 'doc' || !this.manuscriptDocs(p).some((d) => d.id === id)) return { id, rounds: [], marks: [] };
    const compared = this.roundsOf(p).slice(-ROUNDS_COMPARED);
    const inputs = compared.map((r) => {
      let others = this.othersCache.get(r);
      if (!others) this.othersCache.set(r, (others = paragraphSet(Object.values(r.baselines))));
      return { n: r.n, thisText: r.baselines[id] ?? null, others };
    });
    return { id, rounds: compared.map((r) => r.n), marks: revisionMarks(body, inputs) };
  }

  private revisionCompare(id: unknown, round: unknown, g: DiffGranularity): Diff {
    if (typeof id !== 'string') throw `invalid args \`id\` for command \`revision_compare\``;
    if (typeof round !== 'number') throw `invalid args \`round\` for command \`revision_compare\``;
    const p = this.need();
    const r = this.roundsOf(p).find((x) => x.n === round);
    if (!r) throw err('not_found', `no revision round ${round}`);
    const n = this.node(p, id);
    if (n.kind !== 'doc') throw err('invalid', `not a doc: ${id}`);
    return diffTexts(r.baselines[id] ?? '', n.body, g);
  }

  externalRound(n: number, baselines: Record<string, string> | null, started?: string, delayMs = 300): void {
    this.onChange();
    this.touchOpen();
    const p = this.need();
    const rest = this.roundsOf(p).filter((r) => r.n !== n);
    if (baselines) rest.push({ n, started: started ?? isoLocal(this.now, this.tzOffsetMin), baselines: clone(baselines) });
    p.revisions = rest.sort((a, b) => a.n - b.n);
    setTimeout(() => this.emit(REVISIONS_CHANGED, this.revisionStatus(p)), delayMs);
  }

  private researchNotes(p: MockProject): MockNode[] {
    return [...p.nodes.values()].filter((n) => n.research);
  }

  private researchFilesOf(p: MockProject): Record<string, MockResearchFile> {
    return (p.researchFiles ??= {});
  }

  private researchPaths(p: MockProject): string[] {
    return [...this.researchNotes(p).map((n) => `research/${n.name}`), ...Object.keys(this.researchFilesOf(p))];
  }

  private noteItem(n: MockNode): ResearchItem {
    const bytes = Math.min(new TextEncoder().encode(this.render(n)).length, 0xffffffff);
    const extra = (k: string) => {
      const v = n.extra?.find(([key]) => key === k)?.[1];
      return typeof v === 'string' ? v : null;
    };
    return { path: `research/${n.name}`, kind: 'note', title: n.title, id: n.id, bytes, large: bytes > LARGE_RESEARCH_BYTES, source: extra('source'), fetched: extra('fetched') };
  }

  private fileItem(path: string, f: MockResearchFile): ResearchItem {
    return { path, kind: researchKind(path), title: stemOf(path), id: null, bytes: Math.min(f.bytes, 0xffffffff), large: f.bytes > LARGE_RESEARCH_BYTES, source: null, fetched: null };
  }

  researchListing(p: MockProject = this.need()): ResearchListing {
    const items = [
      ...this.researchNotes(p).map((n) => this.noteItem(n)),
      ...Object.entries(this.researchFilesOf(p)).map(([path, f]) => this.fileItem(path, f)),
    ];
    return { items: items.sort(compareItems) };
  }

  private itemAt(p: MockProject, path: string): ResearchItem | null {
    return this.researchListing(p).items.find((i) => i.path === path) ?? null;
  }

  private addNote(p: MockProject, name: string, fileText: string, stem: string): MockNode {
    const hasId = /^---\r?\n(?:[\s\S]*?\n)?id:\s*\S/.test(fileText);
    const adopted = hasId ? fileText : adoptId(fileText, this.uniqueId(p), stem, plain);
    const { front, body } = splitFront(adopted);
    let y: Record<string, unknown> = {};
    try {
      const v = front === null ? {} : parseYaml(front);
      if (isObj(v)) y = v;
    } catch {
    }
    const fileId = text(y.id);
    const id = fileId && /^[A-Za-z0-9_-]{1,64}$/.test(fileId) && !p.nodes.has(fileId) ? fileId : this.uniqueId(p);
    const known = ['id', 'title', 'label', 'status', 'synopsis', 'keywords', 'target', 'meta', 'trashed_from', 'type', 'default_type', 'order'];
    const extra = Object.entries(y).filter(([k]) => !known.includes(k)) as [string, JsonValue][];
    const n: MockNode = {
      ...this.blank(id, 'doc', text(y.title)?.trim() || stem, name, null),
      meta: isObj(y.meta) ? (clone(y.meta) as Record<string, JsonValue>) : {},
      body,
      rust: true,
      research: true,
      ...(extra.length ? { extra } : {}),
    };
    p.nodes.set(n.id, n);
    if (front !== null) n.raw = { lines: front.split(/\r?\n/), eol: adopted.includes('\r\n') ? '\r\n' : '\n', base: baseOf(this.pairsOf(n)) };
    return n;
  }

  private newNote(p: MockProject, name: string, title: string, body: string, extra: [string, JsonValue][] = []): MockNode {
    const n: MockNode = { ...this.blank(this.uniqueId(p), 'doc', title, name, null), body, rust: true, research: true, ...(extra.length ? { extra } : {}) };
    p.nodes.set(n.id, n);
    return n;
  }

  private researchOne(p: MockProject, name: string, bytes: Uint8Array | null, size: number): { item: ResearchItem } | { skip: ResearchSkip } {
    const reason = size > MAX_RESEARCH_BYTES || size === 0 || !bytes ? researchRefusal(name, new Uint8Array(), size) : researchRefusal(name, bytes, size);
    if (reason) return { skip: { name, reason } };
    const e = extOf(name);
    const existing = this.researchPaths(p);
    if (e === 'md' || e === 'markdown' || e === 'txt') {
      const src = utf8Text(bytes!)!;
      const same = this.researchNotes(p).find((n) => this.render(n) === src);
      if (same) return { item: this.noteItem(same) };
      const path = researchName(name, existing, stemFromTitle);
      const n = this.addNote(p, path.slice('research/'.length), src, stemOf(name));
      return { item: this.noteItem(n) };
    }
    const hash = hash12(bytes!);
    const same = Object.entries(this.researchFilesOf(p)).find(([, f]) => f.hash === hash && f.bytes === size);
    if (same) return { item: this.fileItem(same[0], same[1]) };
    const path = researchName(name, existing, stemFromTitle);
    const f = { b64: encodeBase64(bytes!), bytes: size, hash };
    this.researchFilesOf(p)[path] = f;
    return { item: this.fileItem(path, f) };
  }

  private researchResult(p: MockProject, outs: ({ item: ResearchItem } | { skip: ResearchSkip })[]): ResearchAdded {
    return {
      added: outs.flatMap((o) => ('item' in o ? [o.item] : [])),
      skipped: outs.flatMap((o) => ('skip' in o ? [o.skip] : [])),
      listing: this.researchListing(p),
    };
  }

  private hostResearch = new Map<string, { b64: string; bytes?: number; dir?: boolean }>();

  hostResearchFile(absPath: string, file: { b64?: string; text?: string; bytes?: number; dir?: boolean }): void {
    const b64 = file.b64 ?? (file.text !== undefined ? encodeBase64(new TextEncoder().encode(file.text)) : stubBytes(absPath, file.bytes));
    this.hostResearch.set(absPath, { b64, ...(file.bytes !== undefined ? { bytes: file.bytes } : {}), ...(file.dir ? { dir: true } : {}) });
  }

  private researchImport(paths: unknown): ResearchAdded {
    const p = this.need();
    if (!Array.isArray(paths) || paths.some((x) => typeof x !== 'string')) throw `invalid args \`paths\` for command \`research_import\``;
    if (paths.length > MAX_IMPORT_PATHS) throw err('invalid', `at most ${MAX_IMPORT_PATHS} files at a time`);
    const outs = (paths as string[]).map((path) => {
      const name = path.split(/[\\/]/).pop() ?? path;
      const f = this.hostResearch.get(path);
      if (!f) return { skip: { name, reason: 'not_found' as const } };
      if (f.dir) return { skip: { name, reason: 'folder' as const } };
      const bytes = decodeBase64(f.b64) ?? new Uint8Array();
      const size = f.bytes ?? bytes.length;
      return this.researchOne(p, name, size > MAX_RESEARCH_BYTES ? null : bytes, size);
    });
    return this.researchResult(p, outs);
  }

  private researchAdd(name: unknown, data: unknown, instance?: unknown): ResearchAdded {
    const p = this.need();
    this.checkConflictOpen(instance);
    if (typeof name !== 'string') throw `invalid args \`name\` for command \`research_add\``;
    if (typeof data !== 'string') throw `invalid args \`data\` for command \`research_add\``;
    const bytes = decodeBase64(data);
    if (!bytes) throw err('invalid', 'the data is not base64');
    return this.researchResult(p, [this.researchOne(p, name, bytes, bytes.length)]);
  }

  private researchNoteCreate(title: unknown): ResearchCreated {
    const p = this.need();
    if (typeof title !== 'string') throw `invalid args \`title\` for command \`research_note_create\``;
    if (!title.trim()) throw err('invalid', 'title is empty');
    const path = researchName(`${title.trim()}.md`, this.researchPaths(p), stemFromTitle);
    const n = this.newNote(p, path.slice('research/'.length), title.trim(), '');
    return { id: n.id, listing: this.researchListing(p) };
  }

  private researchLaunch(cmd: string, path: unknown): null {
    const p = this.need();
    if (typeof path !== 'string') throw `invalid args \`path\` for command \`${cmd}\``;
    if (!path.startsWith('research/') || path.includes('\\') || path.split('/').some((s) => s === '..' || s === '.') || isAbsolutePath(path)) {
      throw err('invalid', `not a research path: ${path}`);
    }
    if (!this.itemAt(p, path)) throw err('not_found', path);
    if (cmd === 'research_open' && !openable(path)) throw err('invalid', `${path} is not a kind that opens`);
    return null;
  }

  private researchRemove(path: unknown): ResearchRemoved {
    const p = this.need();
    if (typeof path !== 'string') throw `invalid args \`path\` for command \`research_remove\``;
    if (!path.startsWith('research/') || path.includes('\\') || path.split('/').some((s) => s === '..' || s === '.') || isAbsolutePath(path)) {
      throw err('invalid', `not a research path: ${path}`);
    }
    const item = this.itemAt(p, path);
    if (!item) throw err('not_found', `not found: ${path}`);
    const h = this.historyOf(p);
    const checkpoint = h.enabled ? this.hist.asVersion(h, this.hist.checkpoint(h, 'before_research_remove', undefined, true)) : null;
    const kept: string[] = [];
    if (checkpoint && item.large) {
      const t = new Date(this.clock + this.tzOffsetMin * 60_000).toISOString();
      kept.push(`.kalem/kept/${t.slice(0, 10)} ${t.slice(11, 19).replaceAll(':', '.')}/${path}`);
    }
    if (item.kind === 'note') p.nodes.delete(item.id!);
    else delete this.researchFilesOf(p)[path];
    return { checkpoint, kept, listing: this.researchListing(p) };
  }

  externalResearch(path: string, file: { b64?: string; text?: string; bytes?: number } | null): void {
    if (!path.startsWith('research/')) throw new Error(`not below research/: ${path}`);
    this.onChange();
    this.touchOpen();
    const p = this.need();
    const rel = path.slice('research/'.length);
    const note = this.researchNotes(p).find((n) => n.name === rel);
    if (file === null) {
      if (note) {
        p.nodes.delete(note.id);
        this.emit(EXTERNAL_CHANGE, { kind: 'doc_removed', id: note.id });
      } else if (this.researchFilesOf(p)[path]) delete this.researchFilesOf(p)[path];
      else throw new Error(`no research file at ${path}`);
    } else if (researchKind(path) === 'note') {
      const fileText = file.text ?? (file.b64 !== undefined ? (utf8Text(decodeBase64(file.b64) ?? new Uint8Array()) ?? '') : '');
      if (note) {
        const before = this.render(note);
        const fresh = this.addNote(p, '\u0000tmp', fileText, stemOf(rel));
        p.nodes.delete(fresh.id);
        Object.assign(note, { title: fresh.title, body: fresh.body, meta: fresh.meta, raw: fresh.raw, extra: fresh.extra });
        if (this.render(note) !== before) this.emit(EXTERNAL_CHANGE, { kind: 'doc_modified', id: note.id, hash: hashBody(note.body) });
      } else this.addNote(p, rel, fileText, stemOf(rel));
    } else {
      const bytes = file.b64 !== undefined ? (decodeBase64(file.b64) ?? new Uint8Array()) : file.text !== undefined ? new TextEncoder().encode(file.text) : (decodeBase64(stubBytes(path, file.bytes)) ?? new Uint8Array());
      this.researchFilesOf(p)[path] = { b64: encodeBase64(bytes), bytes: file.bytes ?? bytes.length, hash: hash12(bytes) };
    }
    this.emit(RESEARCH_CHANGED, this.researchListing(p));
  }

  researchData(path: string): { mime: string; b64: string } | null {
    const f = this.open?.researchFiles?.[path];
    if (!f) return null;
    const e = extOf(path);
    return { mime: e === 'pdf' ? 'application/pdf' : (MIME[e] ?? 'application/octet-stream'), b64: f.b64 };
  }

  private webPages = new Map<string, MockWebPage>();
  private clipLog: { url: string; images: boolean; job: number; cancelled: boolean }[] = [];
  private clipHeld = false;
  private clipWaiters: { rec: { cancelled: boolean }; resolve: () => void }[] = [];

  webPage(url: string, page: MockWebPage): void {
    this.webPages.set(clipUrl(url)?.url ?? url, clone(page));
  }

  webClips(): { url: string; images: boolean; job: number; cancelled: boolean }[] {
    return this.clipLog.map((c) => ({ ...c }));
  }

  holdClip(on: boolean): void {
    this.clipHeld = on;
    if (on) return;
    this.clipWaiters.splice(0).forEach((w) => w.resolve());
  }

  private failed(reason: ClipFailure, detail: string | null = null): WebClipResult {
    return { kind: 'failed', reason, detail };
  }

  private async webClip(url: unknown, images: unknown, job: unknown): Promise<WebClipResult> {
    if (typeof url !== 'string') throw `invalid args \`url\` for command \`web_clip\``;
    if (typeof images !== 'boolean') throw `invalid args \`images\` for command \`web_clip\``;
    if (typeof job !== 'number') throw `invalid args \`job\` for command \`web_clip\``;
    const p = this.need();
    const rec = { url, images, job, cancelled: false };
    this.clipLog.push(rec);
    const parsed = clipUrl(url);
    if (!parsed) return this.failed('bad_url');
    if (this.clipHeld) await new Promise<void>((resolve) => this.clipWaiters.push({ rec, resolve }));
    if (rec.cancelled) return this.failed('cancelled');
    const page = this.webPages.get(parsed.url);
    if (!page) return this.failed('offline');
    if (page.failure) return this.failed(page.failure, page.detail ?? null);
    return this.clipSave(p, parsed, page, images);
  }

  private webClipCancel(job: unknown): null {
    this.need();
    if (typeof job !== 'number') throw `invalid args \`job\` for command \`web_clip_cancel\``;
    for (const c of this.clipLog) if (c.job === job) c.cancelled = true;
    for (const w of this.clipWaiters.filter((x) => x.rec.cancelled)) w.resolve();
    this.clipWaiters = this.clipWaiters.filter((x) => !x.rec.cancelled);
    return null;
  }

  private clipNote(p: MockProject, title: string, body: string, source: string | null, byline?: string, site?: string): ResearchItem {
    const path = researchName(`${title}.md`, this.researchPaths(p), stemFromTitle);
    const extra: [string, JsonValue][] = [];
    if (source) extra.push(['source', source]);
    extra.push(['fetched', isoLocal(this.now, this.tzOffsetMin)]);
    if (byline) extra.push(['byline', byline]);
    if (site) extra.push(['site', site]);
    const n = this.newNote(p, path.slice('research/'.length), title, body, extra);
    return this.noteItem(n);
  }

  private clipSave(p: MockProject, u: ClipUrl, page: MockWebPage, wantImages: boolean): WebClipResult {
    const type = (page.type ?? 'text/html').toLowerCase();
    const source = page.finalUrl ?? u.url;
    const title = clipTitle(page.title ?? '') || u.host;
    const done = (item: ResearchItem, images = 0, skipped = 0): WebClipResult => ({ kind: 'saved', item, listing: this.researchListing(p), images, images_skipped: skipped });
    if (type === 'text/html' || type === 'application/xhtml+xml') {
      let md = page.markdown ?? '';
      const path = researchName(`${title}.md`, this.researchPaths(p), stemFromTitle);
      let saved = 0;
      let skipped = 0;
      if (wantImages) {
        const refs = imageSrcs(md).filter((s) => /^(https?:|data:image\/)/i.test(s));
        const table = new Map((page.images ?? []).map((i) => [i.src, i.b64]));
        let count = 0;
        for (const src of new Set(refs)) {
          const b64 = table.get(src);
          const bytes = b64 ? decodeBase64(b64) : null;
          if (!bytes || ++count > 20) continue;
          try {
            const asset = this.assetStore(p, src.split('?')[0].split('/').pop() || 'image', bytes, false).asset.path;
            md = md.split(`(${src})`).join(`(${relativeAsset(path, asset)})`);
          } catch {
          }
        }
        const rest = new Set(imageSrcs(md).filter((s) => /^(https?:|data:image\/)/i.test(s)));
        saved = refs.length - refs.filter((s) => rest.has(s)).length;
        skipped = refs.length - saved;
      }
      const body = `${md.replace(/\r\n/g, '\n').replace(/\n*$/, '')}\n`;
      const n = this.newNote(p, path.slice('research/'.length), title, body, [
        ['source', source],
        ['fetched', isoLocal(this.now, this.tzOffsetMin)],
        ...(page.byline ? ([['byline', page.byline]] as [string, JsonValue][]) : []),
        ...(page.site ? ([['site', page.site]] as [string, JsonValue][]) : []),
      ]);
      return done(this.noteItem(n), saved, skipped);
    }
    if (type === 'text/plain') {
      const body = `${(page.markdown ?? '').replace(/\r\n/g, '\n').replace(/\n*$/, '')}\n`;
      const path = researchName(`${title}.md`, this.researchPaths(p), stemFromTitle);
      const n = this.newNote(p, path.slice('research/'.length), title, body, [['source', source], ['fetched', isoLocal(this.now, this.tzOffsetMin)]]);
      return done(this.noteItem(n));
    }
    const ext = clipExt(type);
    if (!ext || ext === 'md') return this.failed('unsupported', type);
    const bytes = decodeBase64(page.b64 ?? '') ?? new Uint8Array();
    const name = clipFileName(u.url, type);
    const out = this.researchOne(p, name, bytes, bytes.length);
    if ('skip' in out) return this.failed('unsupported', type);
    return done(out.item);
  }

  private webClipText(url: unknown, title: unknown, text: unknown): WebClipResult {
    const p = this.need();
    if (typeof url !== 'string') throw `invalid args \`url\` for command \`web_clip_text\``;
    if (typeof title !== 'string') throw `invalid args \`title\` for command \`web_clip_text\``;
    if (typeof text !== 'string') throw `invalid args \`text\` for command \`web_clip_text\``;
    if (!text.trim()) throw err('invalid', 'the text is empty');
    const u = url.trim() ? clipUrl(url) : null;
    if (url.trim() && !u) return this.failed('bad_url');
    const name = clipTitle(title) || u?.host || 'Web clip';
    const body = `${text.replace(/\r\n/g, '\n').replace(/\n*$/, '')}\n`;
    const item = this.clipNote(p, name, body, u?.url ?? null);
    return { kind: 'saved', item, listing: this.researchListing(p), images: 0, images_skipped: 0 };
  }

  private trashDelete(id: unknown): TrashDeleted {
    const p = this.need();
    if (typeof id !== 'string') throw `invalid args \`id\` for command \`trash_delete\``;
    const n = this.node(p, id);
    if (id === p.rootId) throw err('invalid', 'cannot delete the manuscript root');
    if (!p.trash.includes(id)) throw err('invalid', this.inTrash(p, n) ? 'a node inside a trashed folder goes with it' : 'move it to the trash first');
    return this.trashRemove(p, [id]);
  }

  private trashEmpty(): TrashDeleted {
    const p = this.need();
    return this.trashRemove(p, [...p.trash]);
  }

  private trashRemove(p: MockProject, tops: string[]): TrashDeleted {
    if (!tops.length) return { removed: [], checkpoint: null, unused_assets: [], kept: [], tree: this.tree(p) };
    const h = this.historyOf(p);
    const checkpoint = h.enabled ? this.hist.asVersion(h, this.hist.checkpoint(h, 'before_delete', undefined, true)) : null;
    const removed = tops.flatMap((t) => subtreeIds(p.nodes, t));
    const gone = new Set(removed);
    const kept: string[] = [];
    if (checkpoint) {
      const t = new Date(this.clock + this.tzOffsetMin * 60_000).toISOString();
      const stamp = `${t.slice(0, 10)} ${t.slice(11, 19).replaceAll(':', '.')}`;
      for (const id of removed) {
        const names = this.unheld.get(id);
        if (!names) continue;
        const n = p.nodes.get(id)!;
        const dir = n.kind === 'folder' ? this.path(p, n) : this.path(p, n).replace(/\/[^/]*$/, '');
        for (const name of names) kept.push(`.kalem/kept/${stamp}/${dir.replace(/^trash\/?/, '')}/${name}`.replace('//', '/'));
      }
    }
    for (const id of removed) this.unheld.delete(id);
    const used = new Set<string>();
    for (const id of removed) {
      const n = p.nodes.get(id)!;
      if (n.kind === 'doc') {
        for (const r of refsOf(this.path(p, n), n.body)) used.add(r);
        if (n.codex?.portrait) used.add(n.codex.portrait);
      }
    }
    for (const id of removed) p.nodes.delete(id);
    p.trash = p.trash.filter((t) => !gone.has(t));
    const refs = this.assetRefs(p);
    const assets = this.assetsOf(p);
    const unused_assets = [...used]
      .filter((r) => !r.startsWith(`${ASSETS_DIR}/roughs/`) && r in assets && !refs.get(r))
      .sort();
    return { removed, checkpoint, unused_assets, kept: kept.sort(), tree: this.tree(p) };
  }

  unheldFiles(id: string, names: string[]): void {
    this.node(this.need(), id);
    this.unheld.set(id, [...names]);
  }

  externalTrash(id: string): void {
    this.onChange();
    this.touchOpen();
    this.trashIn(this.need(), id);
    this.emit(EXTERNAL_CHANGE, { kind: 'tree_changed' });
    this.refreshMentions();
  }

  holdImport(on: boolean, at: ImportHold = 0): void {
    if (on) return void this.importHolds.add(at);
    if (this.importRelease) {
      this.importRelease();
      this.importRelease = null;
    } else this.importHolds.clear();
  }

  private async importHoldAt(at: ImportHold): Promise<void> {
    if (!this.importHolds.delete(at)) return;
    await new Promise<void>((r) => (this.importRelease = r));
  }

  imported(): ImportCall[] {
    return clone(this.importCalls);
  }

  private async importProject(a: Record<string, unknown>): Promise<ImportResult> {
    const { kind, source, dest, lang } = a as { kind: ImportKind; source: string; dest: string; lang: string };
    if (kind !== 'scrivener' && kind !== 'markdown' && kind !== 'docx') throw `invalid args \`kind\` for command \`import_project\``;
    if (typeof source !== 'string' || typeof dest !== 'string') throw `invalid args \`source\` for command \`import_project\``;
    if (!this.fixtures.imports) throw err('io', 'the mock was built without import.json');
    const found = mockSourceKind(source);
    if (!found) throw err('not_found', `no such source: ${source}`);
    if (found !== kind) {
      const code = kind === 'scrivener' ? 'not_scrivener' : kind === 'docx' ? 'not_docx' : 'not_folder';
      throw err('invalid', IMPORT_REFUSALS[code]);
    }
    if (!isAbsolutePath(dest)) throw err('invalid', IMPORT_REFUSALS.not_absolute);
    const norm = (s: string) => s.replace(/\/+$/, '');
    if (norm(dest) === norm(source) || norm(dest).startsWith(`${norm(source)}/`) || norm(source).startsWith(`${norm(dest)}/`)) {
      throw err('invalid', IMPORT_REFUSALS.nested);
    }
    if (this.projects.has(dest)) throw err('already_exists', `folder is not empty: ${dest}`);
    const outline = this.fixtures.imports[kind];
    const job = ++this.importJob;
    const total = outlineNodes(outline);
    const progress = (stage: 'reading' | 'writing' | 'done', done: number) => this.emit(IMPORT_PROGRESS, { job, stage, done, total });
    for (let i = 0; i <= total; i++) {
      progress('reading', i);
      await this.importHoldAt(i);
      await new Promise((r) => setTimeout(r, 5));
    }
    progress('writing', total);
    await this.importHoldAt('writing');
    const p = this.newProject(dest, outline.title);
    this.buildImport(p, outline);
    const r = outline.report;
    const report: ImportReport = {
      kind,
      source,
      title: outline.title,
      docs: r.docs,
      folders: r.folders,
      images: r.images,
      trashed: r.trashed,
      research_files: r.research_files,
      collections: r.collections ?? 0,
      custom_fields: r.custom_fields ?? 0,
      snapshots: r.snapshots ?? 0,
      issues: r.issues.map((i) => ({ ...i })),
      saved_to: IMPORT_REPORT_PATH,
    };
    p.importReport = reportText(lang === 'id' ? 'id' : 'en', report);
    this.touchRecent(p);
    this.openProject(p);
    this.importCalls.push({ kind, source, dest, lang, report: clone(report) });
    progress('done', total);
    return { snapshot: this.snapshot(p), report };
  }

  private buildImport(p: MockProject, outline: Outline): void {
    if (outline.labels) p.info.labels = tagsOf(outline.labels);
    if (outline.statuses) p.info.statuses = tagsOf(outline.statuses);
    let asset: string | null = null;
    const image = (): string => {
      if (asset) return asset;
      const bytes = decodeBase64(MOCK_IMAGES.lanterns.b64)!;
      const plan = planAsset(bytes)!;
      asset = `${ASSETS_DIR}/${assetFileName('rain.png', plan.hash, plan.ext)}`;
      this.assetsOf(p)[asset] = { b64: MOCK_IMAGES.lanterns.b64, mime: plan.mime, width: plan.width, height: plan.height, bytes: bytes.length, ext: plan.ext };
      return asset;
    };
    const add = (parent: string, o: OutlineNode): MockNode => {
      const n = this.addNode(p, parent, o.kind, o.title, null, {
        label: o.label ?? null,
        status: o.status ?? null,
        synopsis: o.synopsis ?? null,
        keywords: [...(o.keywords ?? [])],
      });
      if (o.compile === false) this.setCompileFlag(n, true);
      if (o.kind === 'doc' && o.body_contains?.length) {
        const docPath = this.path(p, n);
        const parts = o.body_contains.map((s) => (s.includes('_assets/') ? `${s.slice(0, s.indexOf('](') + 2)}${relativeAsset(docPath, image())})` : s));
        n.body = `${parts.join('\n\n')}\n`;
      }
      for (const c of o.children ?? []) add(n.id, c);
      return n;
    };
    for (const o of outline.manuscript) add(p.rootId, o);
    for (const o of outline.trash) this.trashIn(p, add(p.rootId, o).id);
  }

  externalEdit(id: string, body: string): void {
    this.onChange();
    this.touchOpen();
    const p = this.need();
    const n = this.doc(p, id);
    const before = countsOf(n.body);
    n.body = body;
    this.emit(EXTERNAL_CHANGE, { kind: 'doc_modified', id, hash: hashBody(body) });
    const after = countsOf(body);
    if (after.words !== before.words || after.chars !== before.chars) this.emit(EXTERNAL_CHANGE, { kind: 'tree_changed' });
    this.refreshMentions();
  }

  externalMetaEdit(id: string, patch: ExternalMetaPatch): void {
    this.onChange();
    this.touchOpen();
    const p = this.need();
    const n = this.node(p, id);
    const before = JSON.stringify(this.binderNode(p, id));
    const codexBefore = n.codex ? JSON.stringify(this.codexList(p)) : '';
    if (patch.title !== undefined) n.title = patch.title;
    if (patch.status !== undefined) n.status = patch.status;
    if (patch.label !== undefined) n.label = patch.label;
    if (patch.synopsis !== undefined) n.synopsis = patch.synopsis;
    if (patch.keywords !== undefined) n.keywords = [...patch.keywords];
    if (patch.target !== undefined) n.target = patch.target;
    if (patch.type !== undefined) n[n.kind === 'doc' ? 'type' : 'default_type'] = patch.type;
    for (const [k, v] of Object.entries(patch.meta ?? {})) {
      if (v === null) delete n.meta[k];
      else n.meta[k] = clone(v);
    }
    if (patch.compile !== undefined) this.setCompileFlag(n, patch.compile === false);
    if (n.kind === 'doc') this.emit(EXTERNAL_CHANGE, { kind: 'doc_modified', id, hash: hashBody(n.body) });
    if (n.codex) {
      this.syncCodexSeen(true, codexBefore);
    } else if (JSON.stringify(this.binderNode(p, id)) !== before) this.emit(EXTERNAL_CHANGE, { kind: 'tree_changed' });
    this.refreshMentions();
  }

  externalCollectionsEdit(next: (Collection & { extra?: Record<string, JsonValue> })[] | string | null): void {
    this.onChange();
    this.touchOpen();
    const p = this.need();
    if (typeof next === 'string') this.setCollectionsText(p, next);
    else {
      p.collectionsBroken = null;
      p.collections = next === null ? null : next.map((c) => ({ ...clone(c), extra: clone(c.extra ?? {}) }));
    }
    this.emit(COLLECTIONS_CHANGED, this.publicCollections(p));
  }

  externalRemove(id: string): void {
    this.onChange();
    this.touchOpen();
    const p = this.need();
    const n = this.node(p, id);
    const entry = this.isLiveEntry(p, n);
    const codexBefore = JSON.stringify(this.codexList(p));
    if (!entry) {
      const siblings = n.parent ? p.nodes.get(n.parent)!.children : p.trash;
      siblings.splice(siblings.indexOf(id), 1);
    }
    p.nodes.delete(id);
    this.emit(EXTERNAL_CHANGE, { kind: 'doc_removed', id });
    if (entry) this.syncCodexSeen(true, codexBefore);
    else this.emit(EXTERNAL_CHANGE, { kind: 'tree_changed' });
    this.refreshMentions();
  }

  externalAdd(parentId: string, title: string, body = ''): string {
    this.onChange();
    this.touchOpen();
    const p = this.need();
    const n = this.addNode(p, parentId, 'doc', title, null, { body });
    this.emit(EXTERNAL_CHANGE, { kind: 'tree_changed' });
    this.refreshMentions();
    return n.id;
  }

  externalProjectChange(patch: Partial<Omit<ProjectInfo, 'root'>>): void {
    this.onChange();
    this.touchOpen();
    const p = this.need();
    Object.assign(p.info, clone(patch));
    if (patch.fields) {
      p.fieldsFile = patch.fields.map((f) => ({ key: f.key, name: f.name, type: f.type, options: [...f.options], extra: {} }));
      p.info.fields = this.fieldList(p);
    }
    this.emit(PROJECT_RELOADED, this.snapshot(p));
  }

  snapshot(p: MockProject): ProjectSnapshot {
    return { project: this.infoOut(p), tree: this.tree(p), ...(this.openContext ? { open: { ...this.openContext } } : {}) };
  }

  tree(p: MockProject): BinderTree {
    return { manuscript: this.binderNode(p, p.rootId), trash: p.trash.map((id) => this.binderNode(p, id)) };
  }

  private binderNode(p: MockProject, id: string, inherited: string | null = null): BinderNode {
    const n = p.nodes.get(id)!;
    const own = (v: string | null) => (v?.trim() ? v : null);
    const below = n.kind === 'folder' ? (own(n.default_type) ?? inherited) : inherited;
    const children = n.children.map((c) => this.binderNode(p, c, below));
    const counts = n.kind === 'doc' ? countsOf(n.body) : children.reduce((sum, c) => add(sum, c.counts), { words: 0, chars: 0 });
    const comic = n.kind === 'doc' ? this.comicMetaOf(n) : undefined;
    const authorNoteBefore = n.kind === 'doc' ? extraStringOf(n, 'author_note_before') : null;
    const authorNoteAfter = n.kind === 'doc' ? extraStringOf(n, 'author_note_after') : null;
    return {
      id: n.id,
      kind: n.kind,
      title: n.title,
      path: this.path(p, n),
      label: n.label,
      status: n.status,
      trashed_from: n.trashed_from,
      counts,
      synopsis: n.synopsis,
      keywords: [...n.keywords],
      meta: clone(n.meta),
      doc_type: n.kind === 'doc' ? (own(n.type) ?? inherited) : null,
      compile: !n.extra?.some(([k, v]) => k === 'compile' && v === false),
      ...(comic ? { comic } : {}),
      ...(authorNoteBefore ? { author_note_before: authorNoteBefore } : {}),
      ...(authorNoteAfter ? { author_note_after: authorNoteAfter } : {}),
      children,
    };
  }

  private path(p: MockProject, n: MockNode): string {
    if (n.research) return `research/${n.name}`;
    if (n.codex && n.parent === null && !p.trash.includes(n.id)) return `${kindDir(n.codex.kind)}/${n.name}`;
    const parts: string[] = [];
    let cur: MockNode | undefined = n;
    while (cur && cur.id !== p.rootId) {
      parts.unshift(cur.name);
      if (cur.parent === null) {
        parts.unshift('trash');
        break;
      }
      cur = p.nodes.get(cur.parent);
    }
    if (cur?.id === p.rootId) parts.unshift('manuscript');
    return parts.join('/');
  }

  private metaOf(p: MockProject, n: MockNode): DocMeta {
    const docType = n.kind === 'doc' ? (n.type?.trim() || this.inheritedTypeOf(p, n.parent)) : null;
    const comic = n.kind === 'doc' ? this.comicMetaOf(n) : undefined;
    const authorNoteBefore = n.kind === 'doc' ? extraStringOf(n, 'author_note_before') : null;
    const authorNoteAfter = n.kind === 'doc' ? extraStringOf(n, 'author_note_after') : null;
    return {
      id: n.id,
      title: n.title,
      label: n.label,
      status: n.status,
      synopsis: n.synopsis,
      keywords: [...n.keywords],
      target: n.target,
      meta: clone(n.meta),
      trashed_from: n.trashed_from,
      ...(docType ? { doc_type: docType } : {}),
      compile: !n.extra?.some(([k, v]) => k === 'compile' && v === false),
      ...(comic ? { comic } : {}),
      ...(authorNoteBefore ? { author_note_before: authorNoteBefore } : {}),
      ...(authorNoteAfter ? { author_note_after: authorNoteAfter } : {}),
    };
  }

  disk(): Record<string, string> {
    const p = this.current();
    const out = this.trackedFiles(p);
    for (const [k, v] of p.conflicts) out[k] = v;
    for (const [k, v] of p.recovery) out[k] = v;
    if (p.importReport !== undefined) out[IMPORT_REPORT_PATH] = p.importReport;
    for (const [k, v] of Object.entries(p.aiFiles ?? {})) out[k] = v;
    return out;
  }

  private historyFiles(p: MockProject): Record<string, string> {
    const out = this.trackedFiles(p);
    for (const [path, f] of Object.entries(p.researchFiles ?? {})) out[path] = `binary ${f.hash} ${f.bytes}`;
    return out;
  }

  private trackedFiles(p: MockProject): Record<string, string> {
    const out: Record<string, string> = { 'kalem.yaml': this.projectYaml(p) };
    for (const n of p.nodes.values()) {
      const path = this.path(p, n);
      if (n.kind === 'doc') out[path] = this.render(n);
      else if (!this.heldFolderFiles.get(p)?.has(`${path}/_folder.yaml`)) out[`${path}/_folder.yaml`] = this.folderYaml(n);
    }
    if (p.statsCsv !== null) out[STATS_CSV] = p.statsCsv;
    for (const [name, csv] of Object.entries(p.otherStats ?? {})) out[`.kalem/stats/${name}`] = csv;
    if (p.collectionsBroken !== null) out['collections.yaml'] = p.collectionsBroken;
    else if (p.collections !== null) out['collections.yaml'] = renderCollections(p.collections);
    for (const [name, t] of Object.entries(p.templates ?? {})) out[`templates/${name}`] = t;
    for (const [path, raw] of Object.entries(p.boards ?? {})) out[path] = raw;
    if (p.shortlist !== null) out[SHORTLIST] = p.shortlist;
    for (const r of p.revisions ?? []) {
      for (const [id, body] of Object.entries(r.baselines)) out[`.kalem/revisions/r${r.n}/${id}.md`] = body;
      out[`.kalem/revisions/r${r.n}/round.yaml`] = `round: ${r.n}\nstarted: ${r.started}\ndocs: ${Object.keys(r.baselines).length}\n`;
    }
    return out;
  }

  private frontLines(n: MockNode): string[] {
    const fm = [`id: ${n.id}`, `title: ${JSON.stringify(n.title)}`];
    if (n.type) fm.push(`type: ${yamlScalar(n.type)}`);
    if (n.default_type) fm.push(`default_type: ${yamlScalar(n.default_type)}`);
    if (n.label) fm.push(`label: ${n.label}`);
    if (n.status) fm.push(`status: ${n.status}`);
    if (n.synopsis) fm.push(`synopsis: ${JSON.stringify(n.synopsis)}`);
    if (n.keywords.length) fm.push(`keywords: ${flow(n.keywords)}`);
    if (n.target !== null) fm.push(`target: ${n.target}`);
    const meta = Object.entries(n.meta).sort(([a], [b]) => (a < b ? -1 : 1));
    const value = (v: JsonValue) => (typeof v === 'string' ? JSON.stringify(v) : flow(v));
    if (meta.length) fm.push('meta:', ...meta.map(([k, v]) => `  ${k}: ${value(v)}`));
    for (const [k, v] of n.extra ?? []) if (k !== 'compile') fm.push(`${k}: ${typeof v === 'string' ? plain(v) : flowValue(v)}`);
    if (n.trashed_from) fm.push(`trashed_from: ${n.trashed_from}`);
    return fm;
  }

  private render(n: MockNode): string {
    if (n.raw) {
      const { eol } = n.raw;
      const front = patchFront(n.raw, this.pairsOf(n), n.codex ? ENTRY_ORDER : DOC_ORDER);
      return `---${eol}${front.join(eol)}${eol}---${eol}${n.body}`;
    }
    if (n.codex) return renderEntry(n);
    if (n.rust) return `---\n${renderPairs(this.pairsOf(n)).join('\n')}\n---\n${n.body}`;
    return `---\n${[...this.frontLines(n), ...this.compileLine(n)].join('\n')}\n---\n${n.body}`;
  }

  private folderYaml(n: MockNode): string {
    if (n.raw) return `${patchFront(n.raw, this.pairsOf(n), DOC_ORDER).join(n.raw.eol)}${n.raw.finalEol === false ? '' : n.raw.eol}`;
    if (n.rust) return `${renderPairs(this.pairsOf(n)).join('\n')}\n`;
    return `${this.frontLines(n).join('\n')}\norder: [${n.children.join(', ')}]\n${this.compileLine(n).map((l) => `${l}\n`).join('')}`;
  }

  private pairsOf(n: MockNode): [string, JsonValue][] {
    if (n.codex) return entryPairs(n);
    const out: [string, JsonValue][] = [['id', n.id], ['title', n.title]];
    if (n.label) out.push(['label', n.label]);
    if (n.status) out.push(['status', n.status]);
    if (n.synopsis) out.push(['synopsis', n.synopsis]);
    if (n.keywords.length) out.push(['keywords', [...n.keywords]]);
    if (n.target !== null) out.push(['target', n.target]);
    if (Object.keys(n.meta).length) out.push(['meta', n.meta]);
    if (n.trashed_from) out.push(['trashed_from', n.trashed_from]);
    if (n.kind === 'doc' && n.type) out.push(['type', n.type]);
    if (n.kind === 'folder' && n.default_type) out.push(['default_type', n.default_type]);
    out.push(...(n.extra ?? []).filter(([k]) => k !== 'compile'));
    if (n.kind === 'folder') out.push(['order', [...n.children]]);
    out.push(...(n.extra ?? []).filter(([k]) => k === 'compile'));
    return out;
  }

  private projectYaml(p: MockProject): string {
    const base = this.baseProjectYaml(p);
    if (p.yamlRaw === undefined) return base;
    if (p.yamlSig === base) return p.yamlRaw;
    return withCompileParts(carryOver(base, p.yamlRaw), compileParts(p.yamlRaw));
  }

  private baseProjectYaml(p: MockProject): string {
    const t = p.info.targets;
    const tags = (defs: TagDef[], defaults: TagDef[]) =>
      defs
        .map((d) => {
          const plain = !d.name && (defaults.find((x) => x.id === d.id)?.color ?? 'nezumi') === d.color;
          if (plain) return yamlScalar(d.id);
          return `{id: ${yamlScalar(d.id)}${d.name ? `, name: ${yamlScalar(d.name)}` : ''}, color: ${d.color}}`;
        })
        .join(', ');
    return (
      `format: ${p.info.format}\nid: ${p.info.id}\ntitle: ${JSON.stringify(p.info.title)}\nlang: ${p.info.lang}\n` +
      `targets: {project: ${t.project ?? 'null'}, session: ${t.session ?? 'null'}, unit: ${t.unit}}\n` +
      `labels: [${tags(p.info.labels, DEFAULT_LABELS)}]\n` +
      `statuses: [${tags(p.info.statuses, DEFAULT_STATUSES)}]\n` +
      (p.info.plotlines.length ? renderPlotlines(p.info.plotlines) : '') +
      (p.fieldsFile ? renderFields(p.fieldsFile) : '') +
      ((p.info.codex_kinds ?? []).filter((k) => k.listed).length
        ? `codex_kinds:\n${p.info.codex_kinds.filter((k) => k.listed).map((k) => `  - { id: ${k.id}, name: ${yamlScalar(k.name)}, color: ${k.color} }\n`).join('')}`
        : '')
    );
  }

  private fileName(title: string, kind: NodeKind): string {
    return stemFromTitle(title) + (kind === 'doc' ? '.md' : '');
  }

  private uniqueName(p: MockProject, siblings: string[], name: string, kind: NodeKind, self?: string): string {
    const taken = new Set(siblings.filter((s) => s !== self).map((s) => p.nodes.get(s)!.name.toLowerCase()));
    const ext = kind === 'doc' ? '.md' : '';
    const stem = ext ? name.slice(0, -ext.length) : name;
    let candidate = name;
    for (let i = 2; taken.has(candidate.toLowerCase()); i++) candidate = `${stem}-${i}${ext}`;
    return candidate;
  }

  private newProject(root: string, title: string): MockProject {
    const rootId = this.nextId();
    const p: MockProject = {
      info: {
        id: this.nextId(),
        title,
        format: 1,
        codex_kinds: [],
        lang: 'en',
        targets: { project: null, session: null, unit: 'words' },
        labels: clone(DEFAULT_LABELS),
        statuses: clone(DEFAULT_STATUSES),
        fields: clone(RESERVED_FIELDS),
        plotlines: [],
        logline: null,
        synopsis: null,
        plot: { structure: null, columns: [] },
      },
      root,
      rootId,
      nodes: new Map(),
      trash: [],
      conflicts: new Map(),
      recovery: new Map(),
      statsCsv: null,
      fieldsFile: null,
      collections: null,
      collectionsBroken: null,
      otherStats: {},
      history: null,
      templates: null,
      shortlist: null,
    };
    p.nodes.set(rootId, this.blank(rootId, 'folder', 'Manuscript', 'manuscript', null));
    this.projects.set(root, p);
    return p;
  }

  private blank(id: string, kind: NodeKind, title: string, name: string, parent: string | null): MockNode {
    return {
      id,
      kind,
      title,
      name,
      parent,
      children: [],
      label: null,
      status: null,
      synopsis: null,
      keywords: [],
      target: null,
      meta: {},
      trashed_from: null,
      body: '',
      type: null,
      default_type: null,
    };
  }

  private addNode(
    p: MockProject,
    parentId: string,
    kind: NodeKind,
    title: string,
    index: number | null,
    extra: Partial<MockNode>,
  ): MockNode {
    const parent = p.nodes.get(parentId)!;
    let id = extra.id ?? this.nextId();
    while (!extra.id && p.nodes.has(id)) id = this.nextId();
    const name = this.uniqueName(p, parent.children, this.fileName(title, kind), kind);
    const n = { ...this.blank(id, kind, title, name, parentId), ...(p.rustStyle ? { rust: true } : {}), ...extra };
    p.nodes.set(id, n);
    const at = index === null ? parent.children.length : Math.max(0, Math.min(index, parent.children.length));
    parent.children.splice(at, 0, id);
    return n;
  }

  private seedSample(mockup = false, illustrated = false, annotated = false): MockProject {
    const p = this.newProject(SAMPLE_ROOT, SAMPLE_TITLE);
    p.info.lang = 'en';
    p.info.targets = { project: SAMPLE_PROJECT_TARGET, session: 1000, unit: 'words' };
    p.info.labels = clone(SAMPLE_LABELS);
    p.info.plotlines = clone(SAMPLE_PLOTLINES);
    p.fieldsFile = clone(SAMPLE_FIELDS);
    p.info.fields = deriveFields(p.fieldsFile);
    SAMPLE_TREE.forEach((f) => this.addSeed(p, p.rootId, f));
    if (mockup) {
      const n = [...p.nodes.values()].find((x) => x.title === MOCKUP_SCENE)!;
      Object.assign(n, { body: MOCKUP_BODY, synopsis: MOCKUP_SYNOPSIS, keywords: [...MOCKUP_KEYWORDS], meta: { ...MOCKUP_META } });
      if (illustrated) {
        const asset = LANTERNS_ASSET;
        this.assetsOf(p)[asset] = { b64: MOCK_IMAGES.lanterns.b64, mime: 'image/png', width: 1600, height: 900, bytes: decodeBase64(MOCK_IMAGES.lanterns.b64)!.length, ext: 'png' };
        const paras = MOCKUP_BODY.split('\n\n');
        paras.splice(2, 0, `![${ILLUSTRATED_CAPTION}](${relativeAsset(this.path(p, n), asset)})`);
        paras.splice(7, 0, `![](${relativeAsset(this.path(p, n), MISSING_ASSET)})`);
        n.body = paras.join('\n\n');
      }
      if (annotated) n.body = ANNOTATED_BODY;
    }
    const old = this.addNode(p, p.rootId, 'doc', 'Old Opening', null, { body: 'It was a dark and stormy night.\n' });
    this.trashIn(p, old.id);
    const id = (title: string) => [...p.nodes.values()].find((n) => n.title === title)!.id;
    const { y, mo, d } = MOCK_NOW_LOCAL;
    const at = (day: number, h: number, mi: number) => isoLocal(localMs(this.tzOffsetMin, y, mo, day, h, mi), this.tzOffsetMin);
    const rows: [string, string, number, number][] = [
      [at(d - 1, 23, 52), id('Lanterns on the Water'), 326, 73],
      [at(d, 8, 2), id('Platform at Dusk'), 352, 70],
      [at(d, 8, 3), id('Platform at Dusk'), 79, 28],
      [at(d, 13, 40), id('Toko Alat Tulis Kisaragi'), 384, 65],
      [at(d, 13, 41), id('Cap Pos'), 297, 53],
    ];
    p.statsCsv = `${STATS_HEADER}\n${rows.map((r) => r.join(',')).join('\n')}\n`;
    const { manual, smart } = SAMPLE_COLLECTIONS;
    p.collections = [
      { id: manual.id, name: manual.name, kind: 'manual', color: 'shu', items: manual.items.map(id), query: null, extra: {} },
      { id: smart.id, name: smart.name, kind: 'smart', color: 'fuji', items: [], query: normalizeQuery(smart.query), extra: {} },
    ];
    SAMPLE_CODEX.forEach((e) => this.addEntry(p, e));
    p.otherStats = { [SAMPLE_LAPTOP_CSV]: this.laptopCsv([id('Platform at Dusk'), id('Cap Pos')]) };
    this.seedHistory(p);
    return p;
  }

  private laptopCsv(docs: string[]): string {
    const { y, mo, d } = MOCK_NOW_LOCAL;
    const rows: string[] = [STATS_HEADER];
    for (let back = 30; back >= 1; back--) {
      if (back % 7 === 3) continue;
      const words = back === 12 ? -140 : 120 + ((back * 37) % 260);
      const chars = Math.round(words * 5.4);
      const morning = Math.round(words * 0.4);
      const day = (h: number, mi: number) => isoLocal(localMs(this.tzOffsetMin, y, mo, d - back, h, mi), this.tzOffsetMin);
      const doc = docs[back % 2];
      rows.push(`${day(7, 40)},${doc},${Math.round(chars * 0.4)},${morning}`);
      rows.push(`${day(22, 15)},${doc},${chars - Math.round(chars * 0.4)},${words - morning}`);
    }
    return `${rows.join('\n')}\n`;
  }

  private seedHistory(p: MockProject): void {
    const h = this.historyOf(p);
    if (!h.enabled) return;
    const final = clone(this.stateOf(p)) as unknown as StateFields;
    const idOf = (title: string) => final.nodes.find((n) => n.title === title)!.id;
    const { y, mo, d } = MOCK_NOW_LOCAL;
    const at = (day: number, hh: number, mi: number) => localMs(this.tzOffsetMin, y, mo, d - day, hh, mi);
    const csvUntil = (csv: string | null, t: number) =>
      csv === null
        ? null
        : csv
            .split('\n')
            .filter((l, i) => i === 0 || (l && Date.parse(l.split(',')[0]) <= t))
            .join('\n') + '\n';
    for (const step of SAMPLE_HISTORY) {
      const t = at(step.day, step.h, step.mi);
      const st = clone(final);
      for (const [title, body] of Object.entries(step.bodies)) st.nodes.find((n) => n.id === idOf(title))!.body = body;
      st.statsCsv = csvUntil(final.statsCsv, t);
      st.otherStats = Object.fromEntries(Object.entries(final.otherStats).map(([k, v]) => [k, csvUntil(v, t)!]));
      seedVersion(h, st as unknown as ProjectState, {
        kind: step.kind,
        reason: step.reason,
        title: step.title,
        at: t,
        device: MOCK_DEVICE,
        tzOffsetMin: this.tzOffsetMin,
      });
    }
  }

  private seedTagged(p: MockProject): void {
    const n = [...p.nodes.values()].find((x) => x.title === MOCKUP_SCENE)!;
    const h = this.historyOf(p);
    if (h.enabled) {
      const last = h.versions[h.versions.length - 1];
      const older = clone(last.state) as unknown as StateFields;
      older.nodes.find((x) => x.id === n.id)!.body = TAGGED_OLDER;
      last.state = older as unknown as ProjectState;
      const { y, mo, d } = MOCK_NOW_LOCAL;
      const at = (hh: number, mi: number) => localMs(this.tzOffsetMin, y, mo, d, hh, mi);
      const v = { device: MOCK_DEVICE, tzOffsetMin: this.tzOffsetMin };
      seedVersion(h, clone(this.stateOf(p)) as unknown as ProjectState, { ...v, kind: 'checkpoint', reason: 'before_apply', at: at(20, 58) });
      n.body = TAGGED_BODY;
      seedVersion(h, clone(this.stateOf(p)) as unknown as ProjectState, { ...v, kind: 'apply', title: TAGGED_APPLY_TITLE, origin: 'ai', at: at(21, 0) });
    } else n.body = TAGGED_BODY;
  }

  private addSeed(p: MockProject, parent: string, item: SeedDoc | SeedFolder): void {
    if (isFolder(item)) {
      const f = this.addNode(p, parent, 'folder', item.title, null, {
        label: item.label ?? null,
        default_type: item.default_type ?? null,
      });
      item.children.forEach((c) => this.addSeed(p, f.id, c));
    } else {
      this.addNode(p, parent, 'doc', item.title, null, {
        label: item.label ?? null,
        status: item.status ?? null,
        synopsis: item.synopsis ?? null,
        keywords: [...(item.keywords ?? [])],
        type: item.type ?? null,
        meta: clone(item.meta ?? {}),
        body: item.body,
      });
    }
  }

  private seedResearch(p: MockProject): void {
    const files = this.researchFilesOf(p);
    const put = (name: string, b64: string) => {
      const bytes = decodeBase64(b64)!;
      files[`research/${name}`] = { b64, bytes: bytes.length, hash: hash12(bytes) };
    };
    put('Shiomi map.png', MOCK_IMAGES.shiomi.b64);
    put('Ferry timetable 1989.pdf', FERRY_PDF);
    put('Interview.docx', INTERVIEW_DOCX);
    const note = this.newNote(
      p,
      'Lantern festival notes.md',
      'Lantern festival notes',
      'The festival runs for three nights. On the last one the lanterns go out on the water at dusk, one for each name.\n\n' +
        'Paper lanterns are made at the community hall in the week before. A candle stub goes inside, never a bulb.\n\n' +
        'Remember: the shrine steps are the best vantage point, but the ferry crew asks everyone to keep the pier clear.\n',
    );
    note.id = 'rnotelan';
    p.nodes.delete(this.nodeIdOf(p, note));
    p.nodes.set(note.id, note);
    const lanterns = decodeBase64(MOCK_IMAGES.lanterns.b64)!;
    const asset = `${ASSETS_DIR}/${assetFileName('toro.png', hash12(lanterns), 'png')}`;
    this.assetsOf(p)[asset] = { b64: MOCK_IMAGES.lanterns.b64, mime: 'image/png', width: 1600, height: 900, bytes: lanterns.length, ext: 'png' };
    const clip = this.newNote(
      p,
      'Toro nagashi.md',
      'Tōrō nagashi: floating lanterns',
      `Tōrō nagashi is the custom of floating paper lanterns down a river or out to sea at the end of Obon.\n\n![Lanterns at dusk](${relativeAsset('research/Toro nagashi.md', asset)})\n\n` +
        'Each lantern carries a name or a wish. By nightfall the water is covered in small flames drifting slowly away from the shore.\n',
      [
        ['source', 'https://example.org/obon/toro-nagashi'],
        ['fetched', '2026-10-20T19:04:00+07:00'],
      ],
    );
    p.nodes.delete(this.nodeIdOf(p, clip));
    clip.id = 'rclipoba';
    p.nodes.set(clip.id, clip);
  }

  private nodeIdOf(p: MockProject, n: MockNode): string {
    for (const [id, x] of p.nodes) if (x === n) return id;
    return n.id;
  }

  private seedRevised(p: MockProject): void {
    const docs = this.manuscriptDocs(p);
    const lantern = docs.find((d) => d.title === MOCKUP_SCENE)!;
    const platform = docs.find((d) => d.title === 'Platform at Dusk')!;
    const paras = lantern.body.split('\n\n');
    const moved = paras[3];
    const p5r2 = paras[4].replace('like it owed him money', '');
    const p5r1 = p5r2.replace('He smelled of diesel and the cheap mint gum they used to buy from the machine outside Kisaragi Stationery. ', '');
    const own = (p5: string) => [...paras.slice(0, 3), p5, ...paras.slice(5)].join('\n\n');
    const round = (n: number, started: string, pick: (d: MockNode) => string): MockRound => ({
      n,
      started,
      baselines: Object.fromEntries(docs.map((d) => [d.id, pick(d)])),
    });
    const pick = (own5: string) => (d: MockNode) => (d.id === lantern.id ? own(own5) : d.id === platform.id ? `${d.body}\n${moved}\n` : d.body);
    p.revisions = [round(1, '2026-10-01T21:00:00+07:00', pick(p5r1)), round(2, '2026-10-20T22:15:00+07:00', pick(p5r2))];
  }

  private seedPerfRevised(p: MockProject): void {
    const docs = this.manuscriptDocs(p);
    const long = docs.find((d) => d.title === PERF_DOC_TITLE)!;
    long.body = long.body.split('\n\n').map((para, i) => `Part ${i + 1}. ${para}`).join('\n\n');
    const round = (n: number, started: string, every: number): MockRound => ({
      n,
      started,
      baselines: Object.fromEntries(docs.map((d) => [d.id, d.id === long.id ? dropEvery(d.body, every) : d.body])),
    });
    p.revisions = [round(1, '2026-10-01T21:00:00+07:00', 20), round(2, '2026-10-20T22:15:00+07:00', 50)];
  }

  private addEntry(p: MockProject, e: SeedEntry): MockNode {
    const aliases = readAliases(e.aliases.map((a) => (typeof a === 'string' ? a : { case: 'auto', disabled: false, ...a })));
    const n: MockNode = {
      ...this.blank(e.id, 'doc', e.title, '', null),
      meta: clone(e.meta ?? {}),
      body: e.body ?? '',
      codex: { kind: e.kind, aliases, summary: e.summary ?? null, tint: e.tint ?? null, link: e.link !== false, family: e.family ? clone(e.family) : null, name: null, portrait: null, portrait_focus: null, extra: [] },
    };
    n.name = this.uniqueName(p, this.entryIds(p, e.kind), this.fileName(e.title, 'doc'), 'doc');
    p.nodes.set(n.id, n);
    return n;
  }

  private seedPerfCodex(p: MockProject): void {
    PERF_CODEX_HITS.forEach((e) => this.addEntry(p, e));
    const given = ['Aiko', 'Bima', 'Citra', 'Dimas', 'Eko', 'Fajar', 'Gita', 'Hana', 'Indah', 'Joko', 'Kenji', 'Lestari'];
    const family = ['Abe', 'Wibowo', 'Kato', 'Siregar', 'Mori', 'Halim', 'Ueda', 'Nasution', 'Ono', 'Tanoto', 'Sato', 'Gunawan', 'Ikeda', 'Pratama', 'Noda', 'Sinaga'];
    const kinds: CodexKind[] = ['character', 'character', 'place', 'item'];
    for (let i = 0; i < PERF_CODEX_SIZE - SAMPLE_CODEX.length - PERF_CODEX_HITS.length; i++) {
      const title = `${given[i % given.length]} ${family[Math.floor(i / given.length) % family.length]}`;
      this.addEntry(p, {
        id: `pf${String(i).padStart(3, '0')}xyz`.replace(/[0189]/g, (d) => 'abcd'['0189'.indexOf(d)]),
        kind: kinds[i % kinds.length],
        title,
        aliases: [title.split(' ')[0] + 'ku', { text: title.split(' ')[1], case: 'sensitive' }],
        summary: `Perf entry ${i + 1}.`,
      });
    }
  }

  private seedSeries(p: MockProject): void {
    const statuses = ['todo', 'draft', 'revised', 'done'];
    const povs = ['Mara', 'Kai', 'Sumi', 'Tokio'];
    const paras = [
      'The ferry groaned against the pier while the lanterns swung in the wind, and Mara counted the seconds between each flash of the lighthouse, the way her grandmother had taught her on the long nights before the festival.',
      'Kai kept his hands in his pockets and said nothing for a long time. Di pelabuhan, angin membawa bau garam dan minyak tanah, dan lampu-lampu kertas bergoyang pelan di atas air yang gelap.',
      'Nobody on the island remembered when the last ferry had stopped running, only that the timetable still hung in the waiting room, yellow at the edges, as if it expected to be useful again one day.',
      'She folded the letter twice and slid it under the lantern. Besok pagi, pikirnya, semuanya akan terasa lebih sederhana, atau setidaknya lebih mudah untuk tidak dipikirkan.',
      'The tide turned. Somewhere past the breakwater a bell rang once, then again, and the gulls lifted off the harbour wall all at the same moment, like a held breath let go.',
      'Sumi had always said that a lantern only matters once it is lit, and that the lighting is the part people forget to practise.',
    ];
    this.addSeed(p, p.rootId, {
      title: SERIES_PART,
      children: Array.from({ length: SERIES_CHAPTERS }, (_, c0) => {
        const c = c0 + 1;
        const n = c === SERIES_BIG_CHAPTER ? SERIES_BIG_SCENES : SERIES_SCENES;
        return {
          title: seriesChapter(c),
          label: 'chapter',
          children: Array.from({ length: n }, (_, i0) => {
            const i = i0 + 1;
            const count = 3 + ((c * 7 + i) % 4);
            const body = Array.from({ length: count }, (_, k) => paras[(c + i + k) % paras.length]);
            return {
              title: seriesScene(c, i),
              status: statuses[(c + i) % 4],
              synopsis: `Episode ${i} of chapter ${c}: the ferry, the lanterns and one more letter.`,
              meta: { pov: povs[(c * 3 + i) % 4] },
              body: `${seriesScene(c, i)}. ${body.join('\n\n')}\n`,
            };
          }),
        };
      }),
    });
  }

  private seedPlot(p: MockProject): void {
    const node = (title: string) => [...p.nodes.values()].find((n) => n.title === title)!;
    Object.assign(node('Part One: Low Tide'), { synopsis: PLOT_PART_ONE_SYNOPSIS });
    Object.assign(node('Chapter 1: The Last Ferry'), { synopsis: PLOT_CHAPTER_ONE_SYNOPSIS });
    const meta = (title: string, m: Record<string, JsonValue>) => Object.assign(node(title).meta, m);
    meta('Platform at Dusk', { beat: 'opening-image' });
    meta('Toko Alat Tulis Kisaragi', { plotlines: ['main', 'harbour'] });
    meta('Lanterns on the Water', { plotlines: ['main'], story_sort: PLOT_STORY.lanterns, beat: 'catalyst' });
    meta('Cap Pos', { story_sort: PLOT_STORY.capPos, beat: 'midpoint' });
    meta('Kai Returns', { story_sort: PLOT_STORY.kai, beat: 'break-into-three' });
    this.addNode(p, node('Bab 2: Surat Garam').id, 'doc', PLOT_STUB, null, { status: 'idea', body: '', meta: { plotlines: ['kai-letters'] } });
    p.info.plotlines.push({ id: 'harbour', name: 'The harbour' });
    const base = this.baseProjectYaml(p);
    let yaml = setTextEntry(setTextEntry(base, 'logline', PLOT_LOGLINE), 'synopsis', PLOT_SYNOPSIS);
    const columns = [{ id: PLOT_PLACEHOLDER, title: 'Chapter 3', parent: node('Part Two: Undertow').id, after: null }];
    yaml = plotSetText(yaml, { structure: { template: 'save-the-cat', beats: [] }, columns }, this.folderIds(p), () => this.nextId(), this.builtinBeats());
    p.yamlRaw = yaml;
    p.yamlSig = base;
    this.readPlotInto(p, yaml);
  }

  private timelineState(p: MockProject): MockTimelineState {
    return (p.timeline ??= { calendar: null, secondary: null, events: [] });
  }

  private timelineLang(p: MockProject): string {
    return this.timelineState(p).lang ?? p.info.lang;
  }

  private timelineRun<T>(f: () => T): T {
    try {
      return f();
    } catch (e) {
      if (e instanceof TimelineError) throw err('invalid', `date: ${e.message}`);
      throw e;
    }
  }

  private styleStates = new WeakMap<MockProject, { status: 'ok' | 'invalid'; words: string[]; rev: string | null; seq: number; error?: string }>();

  private styleState(p: MockProject) {
    let st = this.styleStates.get(p);
    if (!st) {
      st = { status: 'ok', words: [], rev: null, seq: 0 };
      this.styleStates.set(p, st);
    }
    return st;
  }

  private styleRead(): StyleReadResult {
    const st = this.styleState(this.need());
    return {
      status: st.status,
      words: [...st.words],
      rev: st.rev,
      ...(st.error ? { error: st.error } : {}),
    };
  }

  private styleWrite(expectedInstance: string, expectedRev: string | null, words: string[]): StyleReadResult {
    const p = this.need();
    if (this.openContext?.instance !== expectedInstance) throw err('no_project', 'no project is open');
    const st = this.styleState(p);
    if (st.rev !== expectedRev) throw err('conflict', 'changed on disk since it was read: style.yaml');
    if (st.status === 'invalid') throw err('format', 'cannot parse style.yaml');
    const seen = new Set<string>();
    const cleaned: string[] = [];
    for (const raw of words) {
      const trimmed = raw.trim();
      if (!trimmed) continue;
      if (trimmed.length > 80) throw err('invalid', 'style.yaml word too long');
      const k = trimmed.toLowerCase();
      if (!seen.has(k)) {
        seen.add(k);
        cleaned.push(trimmed);
      }
    }
    if (cleaned.length > 500) throw err('invalid', 'style.yaml allows at most 500 words');
    if (cleaned.length === 0 && st.rev === null) {
      return { status: 'ok', words: [], rev: null };
    }
    st.words = cleaned;
    st.seq += 1;
    st.rev = `style-${st.seq}`;
    return { status: 'ok', words: [...st.words], rev: st.rev };
  }

  styleFromOutside(next: { status?: 'ok' | 'invalid'; words?: string[]; error?: string; remove?: boolean }): void {
    const st = this.styleState(this.need());
    if (next.remove) {
      st.status = 'ok';
      st.words = [];
      st.rev = null;
      st.error = undefined;
    } else {
      st.status = next.status ?? 'ok';
      st.words = next.words ? [...next.words] : [];
      st.seq += 1;
      st.rev = `style-ext-${st.seq}`;
      st.error = next.error;
    }
    this.emit(STYLE_CHANGED, null);
  }

  private timelineSnapshot(): TimelineSnapshot {
    const p = this.need();
    const scenes = this.manuscriptDocs(p).map((n) => ({ id: n.id, title: n.title, parent: n.parent ?? '', status: n.status, label: n.label, synopsis: n.synopsis, meta: n.meta }));
    return buildSnapshot(this.timelineState(p), this.timelineLang(p), scenes, this.codexList(p));
  }

  private timelineCalendarSet(calendar: CalendarConfig, secondary: CalendarConfig | null): TimelineSnapshot {
    const p = this.need();
    this.timelineRun(() => {
      calendarOf(calendar, this.timelineLang(p));
      if (secondary) calendarOf(secondary, this.timelineLang(p));
    });
    const st = this.timelineState(p);
    st.calendar = calendar.system === 'gregorian' ? null : clone(calendar);
    st.secondary = secondary ? clone(secondary) : null;
    return this.timelineSnapshot();
  }

  timelineFromOutside(edit: (state: MockTimelineState) => void): void {
    edit(this.timelineState(this.need()));
    this.emit(TIMELINE_CHANGED, null);
  }

  private timelineEventSave(ev: TimelineEvent): TimelineSnapshot {
    const p = this.need();
    const st = this.timelineState(p);
    let fresh = this.nextId();
    while (st.events.some((e) => e.id === fresh)) fresh = this.nextId();
    st.events.push(this.timelineRun(() => storedEvent(st, this.timelineLang(p), ev, fresh)));
    return this.timelineSnapshot();
  }

  private timelineEventPatch(id: string, patch: TimelineEventPatch): TimelineSnapshot {
    const p = this.need();
    const st = this.timelineState(p);
    const i = st.events.findIndex((e) => e.id === id);
    if (i < 0) throw err('not_found', `timeline event ${id}`);
    st.events[i] = this.timelineRun(() => patchedEvent(st, this.timelineLang(p), st.events[i], patch));
    return this.timelineSnapshot();
  }

  private timelineEventDelete(id: string): TimelineSnapshot {
    const st = this.timelineState(this.need());
    const index = st.events.findIndex((e) => e.id === id);
    if (index < 0) throw err('not_found', `timeline event ${id}`);
    const [gone] = st.events.splice(index, 1);
    (st.trash ??= []).push({ index, event: gone });
    if (st.trash.length > 30) st.trash.shift();
    return this.timelineSnapshot();
  }

  private timelineEventRestore(id: string): TimelineSnapshot {
    const st = this.timelineState(this.need());
    const trash = st.trash ?? [];
    let at = trash.length - 1;
    while (at >= 0 && trash[at].event.id !== id) at--;
    if (at < 0) throw err('not_found', `deleted timeline event ${id}`);
    if (st.events.some((e) => e.id === id)) throw err('invalid', `timeline event ${id} is already there`);
    const [back] = st.trash!.splice(at, 1);
    st.events.splice(Math.min(back.index, st.events.length), 0, back.event);
    return this.timelineSnapshot();
  }

  private datesInStep(id: string, patch: MetaPatch): MetaPatch {
    const meta = patch.meta;
    if (!meta || 'when' in meta || !('story_sort' in meta || 'story_date' in meta)) return patch;
    const p = this.need();
    const n = p.nodes.get(id);
    const was = n?.meta.when;
    if (!n || typeof was !== 'string' || !was.trim()) return patch;
    const cal = calendarOf(this.timelineState(p).calendar, this.timelineLang(p));
    const read = (t: string) => {
      try {
        return cal.parse(t, true);
      } catch {
        return null;
      }
    };
    const text = (k: string): string | null => {
      const v = k in meta ? meta[k] : n.meta[k];
      return typeof v === 'string' && v.trim() ? v.trim() : null;
    };
    const old = read(was);
    const sortMoved = 'story_sort' in meta;
    const labelOurs = !!old && n.meta.story_date === cal.format(old);
    let at = null;
    if (sortMoved) {
      const key = text('story_sort');
      const parsed = key ? parseSortKey(key) : null;
      at = parsed ? { ...parsed, circa: !!old?.circa } : null;
    } else {
      const label = text('story_date');
      try {
        at = label ? cal.parse(label) : null;
      } catch {
        at = null;
      }
    }
    const out: Record<string, JsonValue | null> = { ...meta };
    if (at) {
      out.when = timelineCanonical(at);
      if (!sortMoved) out.story_sort = sortKey(at);
      else if (!('story_date' in meta) && labelOurs) out.story_date = cal.format(at);
      const endText = n.meta.when_end;
      const end = typeof endText === 'string' ? read(endText) : null;
      if (end && old) {
        const shifted = shiftEnd(end, old, at, cal.hoursPerDay);
        const kept = shifted.day * 10_000 + (shifted.minute ?? 0) >= at.day * 10_000 + (at.minute ?? 0);
        out.when_end = kept ? timelineCanonical(shifted) : null;
      }
    } else {
      out.when = null;
      out.when_end = null;
      if (sortMoved && !('story_date' in meta) && labelOurs) out.story_date = null;
    }
    return { ...patch, meta: out };
  }

  private timelineSceneSet(id: string, patch: TimelineScenePatch): TimelineSnapshot {
    const p = this.need();
    if (!this.manuscriptDocs(p).some((n) => n.id === id)) throw err('invalid', `${id} is not a scene in the manuscript`);
    const st = this.timelineState(p);
    const cal = calendarOf(st.calendar, this.timelineLang(p));
    const n = this.node(p, id);
    const meta: Record<string, JsonValue | null> = {};
    let start = typeof n.meta.when === 'string' ? this.timelineRun(() => cal.parse(n.meta.when as string, true)) : null;
    if ('when' in patch) {
      const t = patch.when?.trim();
      if (!t) {
        start = null;
        for (const k of ['when', 'when_end', 'story_date', 'story_sort']) meta[k] = null;
      } else {
        const at = this.timelineRun(() => cal.parse(t));
        meta.when = timelineCanonical(at);
        meta.story_date = cal.format(at);
        meta.story_sort = sortKey(at);
        start = at;
      }
    }
    if ('when_end' in patch) {
      const t = patch.when_end?.trim();
      if (!t) meta.when_end = null;
      else {
        if (!start) throw err('invalid', 'set the start before the end');
        const e = this.timelineRun(() => cal.parse(t));
        if (e.day * 10_000 + (e.minute ?? 0) < start.day * 10_000 + (start.minute ?? 0)) throw err('invalid', 'the end comes before the start');
        meta.when_end = timelineCanonical({ ...e, circa: false });
      }
    } else if (start && 'when' in patch && typeof n.meta.when_end === 'string') {
      const e = this.timelineRun(() => cal.parse(n.meta.when_end as string, true));
      if (e.day * 10_000 + (e.minute ?? 0) < start.day * 10_000 + (start.minute ?? 0)) throw err('invalid', 'the end comes before the start');
    }
    if (patch.is_memory !== undefined) meta.is_memory = patch.is_memory ? true : null;
    for (const key of ['participants', 'plotlines'] as const) {
      const list = patch[key];
      if (list) {
        const clean = [...new Set(list.map((x) => x.trim()).filter(Boolean))];
        meta[key] = clean.length ? clean : null;
      }
    }
    if ('location' in patch) meta.location = patch.location?.trim() || null;
    const metaPatch: MetaPatch = {};
    if (Object.keys(meta).length) metaPatch.meta = meta;
    if ('synopsis' in patch) metaPatch.synopsis = patch.synopsis?.trim() || null;
    this.docSetMeta(id, metaPatch);
    return this.timelineSnapshot();
  }

  private timelineCodexSet(id: string, patch: TimelineCodexPatch): TimelineSnapshot {
    const p = this.need();
    const n = this.entry(p, id);
    const cal = calendarOf(this.timelineState(p).calendar, this.timelineLang(p));
    const meta: Record<string, JsonValue | null> = {};
    for (const key of ['born', 'died', 'date', 'date_end'] as const) {
      if (!(key in patch)) continue;
      if ((key === 'born' || key === 'died') && n.codex!.kind !== 'character') throw err('invalid', 'only characters are born and die');
      const t = patch[key]?.trim();
      meta[key] = t ? timelineCanonical(this.timelineRun(() => cal.parse(t))) : null;
    }
    const value = (k: string) => {
      const v = k in meta ? meta[k] : n.meta[k];
      if (typeof v !== 'string') return null;
      try {
        return cal.parse(v, true);
      } catch {
        return null;
      }
    };
    for (const [from, to, what] of [['born', 'died', 'death comes before birth'], ['date', 'date_end', 'the end comes before the start']] as const) {
      if (!(from in meta) && !(to in meta)) continue;
      const a = value(from);
      const b = value(to);
      if (a && b && b.day * 10_000 + (b.minute ?? 0) < a.day * 10_000 + (a.minute ?? 0)) throw err('invalid', what);
    }
    if (Object.keys(meta).length) this.docSetMeta(id, { meta });
    return this.timelineSnapshot();
  }

  private seedTimeline(p: MockProject): void {
    const node = (title: string) => [...p.nodes.values()].find((n) => n.title === title)!;
    const meta = (title: string, m: Record<string, JsonValue>) => Object.assign(node(title).meta, m);
    meta('Platform at Dusk', { when: '1989-08-14T18:00', story_sort: '1989-08-14T18:00' });
    meta('Toko Alat Tulis Kisaragi', { when: '1987-11-09', story_date: '9 Nov 1987', story_sort: '1987-11-09' });
    meta('Lanterns on the Water', { when: '1989-08-14T21:00', story_sort: '1989-08-14T21:00', participants: ['Kai'] });
    meta('Cap Pos', { when: '1989-08-14T21:00', story_date: '14 Aug 1989, 21:00', story_sort: '1989-08-14T21:00' });
    meta('Kai Returns', { when: '1989-08-15T06:00', story_date: '15 Aug 1989, 06:00', story_sort: '1989-08-15T06:00', plotlines: ['main'], participants: ['Mara'] });
    const part = node('Part Two: Undertow');
    const ch3 = this.addNode(p, part.id, 'folder', 'Chapter 3: Undertow', null, { id: 'tlch3und', label: 'chapter' });
    this.addNode(p, ch3.id, 'doc', TIMELINE_FLASHBACK, null, {
      id: 'tlferry1',
      status: 'draft',
      label: 'flashback',
      synopsis: 'Kai rides the last ferry out of Shiomi.',
      body: 'The horn sounded twice and then never again.\n',
      meta: { pov: 'Kai', when: '1978-03-02T07:30', story_date: '2 Mar 1978, 07:30', story_sort: '1978-03-02T07:30', plotlines: ['harbour', 'kai-letters'], location: 'Shiomi Harbour' },
    });
    this.addNode(p, ch3.id, 'doc', TIMELINE_BREAK_SCENE, null, {
      id: 'tlshinju',
      status: 'draft',
      synopsis: 'Mara thinks she sees Kai on the platform.',
      body: 'Neon on wet tiles. A man in a ferry jacket turned at the gate.\n',
      meta: { pov: 'Mara', when: '1998-07-14T22:00', story_date: '14 Jul 1998, 22:00', story_sort: '1998-07-14T22:00', plotlines: ['main', 'kai-letters'], participants: ['Kai'], location: 'Shinjuku Station' },
    });
    this.addNode(p, ch3.id, 'doc', 'Salt on the Sill', null, { id: 'tlsaltsl', status: 'todo', synopsis: 'Sumi\u2019s window, years later.', body: '', meta: { plotlines: ['harbour'] } });
    Object.assign(p.nodes.get('maraksrg')!.meta, { born: '1955-03-14' });
    Object.assign(p.nodes.get('kaiasano')!.meta, { born: '1954-06-02', died: '1998-07-10' });
    Object.assign(p.nodes.get('sumiksrg')!.meta, { born: '1908-01-20', died: '1987-11-02' });
    this.addEntry(p, {
      id: 'lorelant',
      kind: 'lore',
      title: TIMELINE_LORE,
      aliases: [],
      summary: 'The first Obon lanterns are floated from the shrine steps.',
      meta: { date: '~1931-08' },
      body: '## The fact\n\nNobody remembers who lit the first one.\n',
    });
    this.timelineState(p).events = [
      { id: 'tlpier01', title: 'Shiomi ferry pier built', when: '1920', circa: true, plotlines: ['harbour'], notes: 'Stone from the old breakwater.' },
      { id: 'tlstorm1', title: 'The harbour storm', when: '1985-08', plotlines: ['harbour'], participants: ['Mara', 'Kai'], location: 'Shiomi Harbour' },
      { id: 'tlfuner1', title: 'Sumi\u2019s funeral', when: '1987-11-06', plotlines: ['main'], participants: ['Mara'], location: 'Shiomi' },
    ];
  }

  private seedPlan(p: MockProject): void {
    p.nodes.get('tokiofry')!.codex!.summary = null;
    p.nodes.get('kaiasano')!.meta.role = '';
    p.rustStyle = true;
  }

  private seedLore(p: MockProject): void {
    this.addEntry(p, {
      id: 'lorefest',
      kind: 'lore',
      title: 'Lantern festival',
      aliases: [LORE_FEST_ALIAS],
      summary: 'Every Obon the harbour floats paper lanterns from the shrine steps, one for each name.',
      meta: { category: 'Custom', applies_to: 'Shiomi Harbour' },
      body: '## The fact\n\nOn the last night of Obon, every family sets one paper lantern on the water.\n',
    });
    this.addEntry(p, {
      id: 'loreferr',
      kind: 'lore',
      title: 'The ferry stopped in 1978',
      aliases: [LORE_FERRY_ALIAS],
      summary: 'The last crossing was in 1978; nobody agrees on the date.',
      meta: { category: 'History', applies_to: '' },
      body: '## The fact\n\nThe timetable still hangs in the waiting room.\n',
      link: false,
    });
    this.ensureTemplates(p);
  }

  private seedPerfLore(p: MockProject): void {
    for (let i = 0; i < PERF_LORE_COUNT; i++) {
      this.addEntry(p, {
        id: `plr${String(i).padStart(3, '0')}xyz`.replace(/[0189]/g, (d) => 'abcd'['0189'.indexOf(d)]),
        kind: 'lore',
        title: perfLoreTitle(i),
        aliases: [],
        summary: `Perf lore ${i + 1}.`,
        link: i % 2 === 0,
      });
    }
    this.ensureTemplates(p);
  }

  private folderIds(p: MockProject): string[] {
    return [...p.nodes.values()].filter((n) => n.kind === 'folder' && !n.codex && !n.research && !this.inTrash(p, n)).map((n) => n.id);
  }

  private seedPlotSeries(p: MockProject): void {
    const part = [...p.nodes.values()].find((n) => n.title === SERIES_PART)!;
    const lines = ['main', 'kai-letters', 'harbour'];
    const scenes: MockNode[] = [];
    part.children.forEach((cid, c0) => {
      const ch = p.nodes.get(cid)!;
      ch.synopsis = `Chapter ${c0 + 1} of the long series: the ferry, the lanterns and one more letter.`;
      ch.children.forEach((sid, i0) => {
        const n = p.nodes.get(sid)!;
        const i = i0 + 1;
        const plotlines = [lines[i % 3]];
        if (i % 10 === 0 && !plotlines.includes('harbour')) plotlines.push('harbour');
        n.meta.plotlines = plotlines;
        if (i % 2 === 0) n.meta.story_sort = `S${String(c0 + 1).padStart(3, '0')}-${String(i).padStart(3, '0')}`;
        scenes.push(n);
      });
    });
    const beats = this.builtinBeats()?.templates.find((t) => t.id === 'save-the-cat')?.beats ?? [];
    beats.forEach((b, k) => {
      scenes[Math.floor((k * (scenes.length - 1)) / Math.max(1, beats.length - 1))].meta.beat = b.id;
    });
    p.info.plotlines = PLOT_SERIES_LINES.map((x) => ({ ...x }));
    const base = this.baseProjectYaml(p);
    let yaml = setTextEntry(base, 'logline', PLOT_LOGLINE);
    const last = part.children[part.children.length - 1];
    const columns = ['phserie1', 'phserie2', 'phserie3'].map((id, k) => ({ id, title: `Chapter ${SERIES_CHAPTERS + k + 1}`, parent: part.id, after: k ? `phserie${k}` : last }));
    yaml = plotSetText(yaml, { structure: { template: 'save-the-cat', beats: [] }, columns }, this.folderIds(p), () => this.nextId(), this.builtinBeats());
    p.yamlRaw = yaml;
    p.yamlSig = base;
    this.readPlotInto(p, yaml);
  }

  private seedBoard(p: MockProject): void {
    const statuses = ['todo', 'draft', 'revised', 'done'];
    const povs = ['Mara', 'Kai', 'Sumi', 'Tokio'];
    this.addSeed(p, p.rootId, {
      title: BOARD_PART,
      children: Array.from({ length: BOARD_CHAPTERS }, (_, c) => ({
        title: `Board Chapter ${c + 1}`,
        label: 'chapter',
        children: Array.from({ length: BOARD_SCENES }, (_, i) => ({
          title: `Card ${c + 1}.${i + 1}`,
          status: statuses[(c + i) % 4],
          synopsis: `Scene ${i + 1} of chapter ${c + 1}: the ferry, the lanterns and one more letter that nobody sends.`,
          meta: { pov: povs[(c * 3 + i) % 4] },
          body: `Card ${c + 1}.${i + 1}. The tide turns and the lanterns drift.\n`,
        })),
      })),
    });
  }

  seedFixture(fx: Fixture, root: string): MockProject {
    const p = this.newProject(root, 'Fixture');
    this.applyProjectYaml(p, fx.kalem_yaml);
    const root0 = p.nodes.get(p.rootId)!;
    p.nodes.delete(p.rootId);
    p.rootId = root0.id = fx.manuscript.id;
    root0.title = fx.manuscript.title;
    p.nodes.set(p.rootId, root0);
    const add = (parent: string, n: FixtureNode) => {
      const kind: NodeKind = n.folder ? 'folder' : 'doc';
      const made = this.addNode(p, parent, kind, n.title, null, {
        id: n.id,
        label: n.label ?? null,
        status: n.status ?? null,
        synopsis: n.synopsis ?? null,
        keywords: [...(n.keywords ?? [])],
        meta: clone((n.meta ?? {}) as Record<string, JsonValue>),
        type: n.type ?? null,
        default_type: n.default_type ?? null,
        body: n.body ?? '',
      });
      n.children?.forEach((c) => add(made.id, c));
      return made;
    };
    fx.tree.forEach((n) => add(p.rootId, n));
    for (const n of fx.trash) {
      const made = add(p.rootId, n);
      this.trashIn(p, made.id);
      made.trashed_from = n.trashed_from ?? made.trashed_from;
    }
    this.setCollectionsText(p, fx.collections_yaml);
    for (const f of fx.codex ?? []) this.addEntryFile(p, f.path, f.text);
    return p;
  }

  seedSearchFixture(fx: SearchFixture, root: string): MockProject {
    const p = this.newProject(root, 'Search fixture');
    const r = p.nodes.get(p.rootId)!;
    p.nodes.delete(p.rootId);
    p.rootId = r.id = fx.manuscript.id;
    r.title = fx.manuscript.title;
    p.nodes.set(p.rootId, r);
    for (const f of fx.folders) this.addNode(p, p.rootId, 'folder', f.title, null, { id: f.id });
    for (const d of fx.docs) this.addNode(p, d.folder, 'doc', d.title, null, { id: d.id, synopsis: d.synopsis, body: d.body });
    for (const d of fx.trash) {
      const n = this.addNode(p, p.rootId, 'doc', d.title, null, { id: d.id, synopsis: d.synopsis, body: d.body });
      this.trashIn(p, n.id);
    }
    this.setCollectionsText(p, fx.collections_yaml);
    this.recents.unshift({ path: root, title: p.info.title, opened_at: SAMPLE_OPENED_AT, deletable: false });
    return p;
  }

  private applyProjectYaml(p: MockProject, yaml: string, keepRaw = false): void {
    const y = parseYaml(withoutEntries(yaml, ['logline', 'synopsis']));
    if (!isObj(y)) throw err('invalid', 'kalem.yaml is not a mapping');
    const t = isObj(y.targets) ? y.targets : {};
    p.info.title = text(y.title) ?? p.info.title;
    p.info.id = text(y.id) ?? p.info.id;
    p.info.lang = text(y.lang) ?? 'en';
    p.info.targets = {
      project: typeof t.project === 'number' ? t.project : null,
      session: typeof t.session === 'number' ? t.session : null,
      unit: t.unit === 'chars' ? 'chars' : 'words',
    };
    p.info.labels = readTags(y.labels, 'label');
    p.info.statuses = readTags(y.statuses, 'status');
    p.info.plotlines = readPlotlines(y.plotlines);
    p.info.codex_kinds = readCodexKinds(y.codex_kinds);
    p.fieldsFile = 'fields' in y ? readFields(y.fields) : null;
    this.readPlotInto(p, yaml);
    const parts = compileParts(yaml);
    if (keepRaw || parts.meta.length || parts.block.length || /^(logline|synopsis|plot):/m.test(yaml)) {
      p.yamlRaw = yaml;
      p.yamlSig = this.baseProjectYaml(p);
    } else {
      p.yamlRaw = undefined;
      p.yamlSig = undefined;
    }
  }

  private setCollectionsText(p: MockProject, yaml: string): void {
    try {
      p.collections = readCollections(parseYaml(yaml));
      p.collectionsBroken = null;
    } catch {
      p.collections = [];
      p.collectionsBroken = yaml;
    }
  }

  loadFiles(root: string, files: Record<string, string>): MockProject {
    const p = this.newProject(root, 'Untitled');
    p.rustStyle = true;
    if (files['kalem.yaml'] !== undefined) this.applyProjectYaml(p, files['kalem.yaml'], true);
    const docFront = (text: string) => {
      const { front, body } = splitFront(text);
      let y: Record<string, unknown> = {};
      try {
        const v = front === null ? {} : parseYaml(front);
        if (isObj(v)) y = v;
      } catch {
      }
      const eol = text.includes('\r\n') ? '\r\n' : '\n';
      return { y, body, lines: front === null ? [] : front.split(/\r?\n/), eol };
    };
    const stem = (path: string) => path.slice(path.lastIndexOf('/') + 1).replace(/\.md$/, '');
    const docFields = (y: Record<string, unknown>): Partial<MockNode> => {
      const t = (v: unknown) => text(v);
      const known = ['id', 'title', 'label', 'status', 'synopsis', 'keywords', 'target', 'meta', 'trashed_from', 'type', 'default_type', 'order'];
      const extra = Object.entries(y).filter(([k]) => !known.includes(k)) as [string, JsonValue][];
      return {
        label: t(y.label),
        status: t(y.status),
        synopsis: t(y.synopsis),
        keywords: Array.isArray(y.keywords) ? y.keywords.map(t).filter((k): k is string => k !== null) : [],
        target: typeof y.target === 'number' ? y.target : null,
        meta: isObj(y.meta) ? (clone(y.meta) as Record<string, JsonValue>) : {},
        trashed_from: t(y.trashed_from),
        type: t(y.type),
        default_type: t(y.default_type),
        rust: true,
        ...(extra.length ? { extra } : {}),
      };
    };
    const freshId = (y: Record<string, unknown>) => {
      const fileId = text(y.id);
      return fileId && /^[A-Za-z0-9_-]{1,64}$/.test(fileId) && !p.nodes.has(fileId) ? fileId : this.uniqueId(p);
    };
    const keep = (n: MockNode, lines: string[], eol: string) => {
      n.raw = { lines, eol, base: baseOf(this.pairsOf(n)) };
    };
    const paths = Object.keys(files).sort();
    const build = (dir: string, folder: MockNode) => {
      const prefix = `${dir}/`;
      const below = paths.filter((x) => x.startsWith(prefix) && x !== `${prefix}_folder.yaml`);
      const subdirs = [...new Set(below.map((x) => x.slice(prefix.length)).filter((r) => r.includes('/')).map((r) => r.split('/')[0]))];
      const docs = below.filter((x) => !x.slice(prefix.length).includes('/') && x.endsWith('.md'));
      const made: MockNode[] = [];
      for (const sub of subdirs) {
        const yamlText = files[`${prefix}${sub}/_folder.yaml`];
        let y: Record<string, unknown> = {};
        try {
          const v = yamlText === undefined ? {} : parseYaml(yamlText);
          if (isObj(v)) y = v;
        } catch {
        }
        const n: MockNode = { ...this.blank(freshId(y), 'folder', text(y.title) ?? sub, sub, folder.id), ...docFields(y) };
        n.trashed_from = null;
        p.nodes.set(n.id, n);
        made.push(n);
        build(`${prefix}${sub}`, n);
        n.children = this.ordered(n.children, y.order, p);
        if (yamlText !== undefined) keep(n, yamlText.replace(/\r?\n$/, '').split(/\r?\n/), yamlText.includes('\r\n') ? '\r\n' : '\n');
      }
      for (const path of docs) {
        const { y, body, lines, eol } = docFront(files[path]);
        const n: MockNode = { ...this.blank(freshId(y), 'doc', text(y.title) ?? stem(path), path.slice(prefix.length), folder.id), ...docFields(y), body };
        n.trashed_from = null;
        p.nodes.set(n.id, n);
        made.push(n);
        if (lines.length) keep(n, lines, eol);
      }
      folder.children = made.map((n) => n.id);
    };
    const rootNode = p.nodes.get(p.rootId)!;
    const rootYaml = files['manuscript/_folder.yaml'];
    let ry: Record<string, unknown> = {};
    try {
      const v = rootYaml === undefined ? {} : parseYaml(rootYaml);
      if (isObj(v)) ry = v;
    } catch {
    }
    if (text(ry.id)) {
      p.nodes.delete(p.rootId);
      p.rootId = rootNode.id = text(ry.id)!;
      p.nodes.set(p.rootId, rootNode);
    }
    rootNode.title = text(ry.title) ?? 'Manuscript';
    rootNode.rust = true;
    build('manuscript', rootNode);
    rootNode.children = this.ordered(rootNode.children, ry.order, p);
    if (rootYaml !== undefined) keep(rootNode, rootYaml.replace(/\r?\n$/, '').split(/\r?\n/), rootYaml.includes('\r\n') ? '\r\n' : '\n');
    for (const path of paths.filter((x) => /^trash\/[^/]+\.md$/.test(x))) {
      const { y, body, lines, eol } = docFront(files[path]);
      const kind = kindOfTrashedFrom(text(y.trashed_from));
      const name = path.slice('trash/'.length);
      const n: MockNode = { ...this.blank(freshId(y), 'doc', text(y.title) ?? stem(path), name, null), ...docFields(y), body };
      if (kind) {
        Object.assign(n, { label: null, status: null, synopsis: null, keywords: [], target: null, type: null, extra: undefined });
        n.codex = readEntry(y, kind);
      }
      p.nodes.set(n.id, n);
      p.trash.push(n.id);
      if (lines.length) keep(n, lines, eol);
    }
    for (const path of paths) if (kindOfPath(path)) this.addEntryFile(p, path, files[path]);
    const templates = paths.filter((x) => /^templates\/[^/]+\.md$/.test(x));
    if (paths.some((x) => x.startsWith('templates/'))) p.templates = Object.fromEntries(templates.map((x) => [x.slice('templates/'.length), files[x]]));
    if (files['collections.yaml'] !== undefined) this.setCollectionsText(p, files['collections.yaml']);
    if (files['.kalem/names-shortlist.yaml'] !== undefined) p.shortlist = files['.kalem/names-shortlist.yaml'];
    this.recents.unshift({ path: root, title: p.info.title, opened_at: SAMPLE_OPENED_AT, deletable: false });
    return p;
  }

  private addEntryFile(p: MockProject, path: string, fileText: string): MockNode | null {
    const kind = kindOfPath(path);
    if (!kind) return null;
    const { front, body } = splitFront(fileText);
    let y: Record<string, unknown> = {};
    try {
      const v = front === null ? {} : parseYaml(front);
      if (isObj(v)) y = v;
    } catch {
    }
    const fileId = text(y.id);
    const id = fileId && /^[A-Za-z0-9_-]{1,64}$/.test(fileId) && !p.nodes.has(fileId) ? fileId : this.uniqueId(p);
    const n: MockNode = {
      ...this.blank(id, 'doc', text(y.title)?.trim() || path.slice(path.lastIndexOf('/') + 1).replace(/\.md$/, ''), path.slice(`${kindDir(kind)}/`.length), null),
      meta: isObj(y.meta) ? (clone(y.meta) as Record<string, JsonValue>) : {},
      body,
      rust: true,
      codex: readEntry(y, kind),
    };
    p.nodes.set(n.id, n);
    if (front !== null) n.raw = { lines: front.split(/\r?\n/), eol: fileText.includes('\r\n') ? '\r\n' : '\n', base: baseOf(this.pairsOf(n)) };
    return n;
  }

  private ordered(children: string[], order: unknown, p: MockProject): string[] {
    const listed = Array.isArray(order) ? order.map((x) => text(x)).filter((x): x is string => !!x && children.includes(x)) : [];
    const rest = children.filter((c) => !listed.includes(c)).sort((a, b) => (p.nodes.get(a)!.name < p.nodes.get(b)!.name ? -1 : 1));
    return [...listed, ...rest];
  }

  findId(title: string): string | undefined {
    const p = this.current();
    for (const n of p.nodes.values()) if (n.title === title) return n.id;
    return undefined;
  }

  get rootId(): string {
    return this.current().rootId;
  }

  private current(): MockProject {
    return this.open ?? this.projects.get(SAMPLE_ROOT) ?? this.need();
  }
}

function readCodexKinds(v: unknown): CodexKindDef[] {
  if (!Array.isArray(v)) return [];
  const out: CodexKindDef[] = [];
  for (const item of v) {
    const o: Record<string, unknown> = isObj(item) ? item : { id: item };
    const id = (text(o.id) ?? '').trim();
    if (!isCustomId(id) || out.some((k) => k.id === id)) continue;
    const name = cleanName(text(o.name) ?? '');
    const color = INKS.includes(o.color as Ink) ? (o.color as Ink) : 'nezumi';
    out.push({ id, name: name || id, color, listed: true });
  }
  return out;
}
