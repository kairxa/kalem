import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

import type { BinderTree } from './types/BinderTree';
import type { Collection } from './types/Collection';
import type { CollectionSaved } from './types/CollectionSaved';
import type { CreatedNode } from './types/CreatedNode';
import type { DocMeta } from './types/DocMeta';
import type { DocRead } from './types/DocRead';
import type { ErrorKind } from './types/ErrorKind';
import type { ExternalChange } from './types/ExternalChange';
import type { FieldDef } from './types/FieldDef';
import type { IpcError } from './types/IpcError';
import type { MetaPatch } from './types/MetaPatch';
import type { NodeKind } from './types/NodeKind';
import type { PlotConfig } from './types/PlotConfig';
import type { PlotlineDef } from './types/PlotlineDef';
import type { ProjectInfo } from './types/ProjectInfo';
import type { Ink } from './types/Ink';
import type { ConflictArrival } from './types/ConflictArrival';
import type { ConflictCompare } from './types/ConflictCompare';
import type { ConflictList } from './types/ConflictList';
import type { ConflictOutcome } from './types/ConflictOutcome';
import type { ProjectSnapshot } from './types/ProjectSnapshot';
import type { DeletePreflight } from './types/DeletePreflight';
import type { RecentProject } from './types/RecentProject';
import type { StartupProject } from './types/StartupProject';
import type { OpenProgress } from './types/OpenProgress';
import type { CodexKindDef } from './types/CodexKindDef';
import type { CodexKindMade } from './types/CodexKindMade';
import type { CodexKindMove } from './types/CodexKindMove';
import type { CodexKindPatch } from './types/CodexKindPatch';
import type { SessionMode } from './types/SessionMode';
import type { SessionStatus } from './types/SessionStatus';
import type { SmartQuery } from './types/SmartQuery';
import type { Targets } from './types/Targets';
import type { WriteResult } from './types/WriteResult';
import type { CheckpointReason } from './types/CheckpointReason';
import type { Committed } from './types/Committed';
import type { ConflictDetail } from './types/ConflictDetail';
import type { ConflictInfo } from './types/ConflictInfo';
import type { ConflictResolved } from './types/ConflictResolved';
import type { Diff } from './types/Diff';
import type { DiffGranularity } from './types/DiffGranularity';
import type { HistoryStatus } from './types/HistoryStatus';
import type { HistoryTrouble } from './types/HistoryTrouble';
import type { HitRef } from './types/HitRef';
import type { ReplaceResult } from './types/ReplaceResult';
import type { Resolution } from './types/Resolution';
import type { RestoreResult } from './types/RestoreResult';
import type { SearchQuery } from './types/SearchQuery';
import type { SearchResults } from './types/SearchResults';
import type { StatsSeries } from './types/StatsSeries';
import type { SystemFont } from './types/SystemFont';
import type { Version } from './types/Version';
import type { VersionDoc } from './types/VersionDoc';
import type { Alias } from './types/Alias';
import type { AppCapabilities } from './types/AppCapabilities';
import type { BackupExportResult } from './types/BackupExportResult';
import type { BackupImportResult } from './types/BackupImportResult';
import type { CodexCreated } from './types/CodexCreated';
import type { CodexEntry } from './types/CodexEntry';
import type { CodexKind } from './types/CodexKind';
import type { CodexPatch } from './types/CodexPatch';
import type { CodexPattern } from './types/CodexPattern';
import type { GeneratedName } from './types/GeneratedName';
import type { BookPatch } from './types/BookPatch';
import type { FamilyCreated } from './types/FamilyCreated';
import type { FamilyPlan } from './types/FamilyPlan';
import type { FamilyRelation } from './types/FamilyRelation';
import type { FamilyRequest } from './types/FamilyRequest';
import type { FamilySuggestion } from './types/FamilySuggestion';
import type { BoardData } from './types/BoardData';
import type { BoardEdge } from './types/BoardEdge';
import type { BoardInfo } from './types/BoardInfo';
import type { BoardNode } from './types/BoardNode';
import type { Mention } from './types/Mention';
import type { MentionsUpdated } from './types/MentionsUpdated';
import type { NameFilter } from './types/NameFilter';
import type { NamesInfo } from './types/NamesInfo';
import type { TemplateInfo } from './types/TemplateInfo';
import type { CompileConfig } from './types/CompileConfig';
import type { CompilePreset } from './types/CompilePreset';
import type { CompileProgress } from './types/CompileProgress';
import type { CompileResult } from './types/CompileResult';
import type { PdfPreviewResult } from './types/PdfPreviewResult';
import type { DocxReviewApplyRequest } from './types/DocxReviewApplyRequest';
import type { DocxReviewApplyResult } from './types/DocxReviewApplyResult';
import type { DocxReviewPlan } from './types/DocxReviewPlan';
import type { WebCopyRequest } from './types/WebCopyRequest';
import type { WebCopyResult } from './types/WebCopyResult';
import type { AssetAdded } from './types/AssetAdded';
import type { AssetInfo } from './types/AssetInfo';
import type { ImportKind } from './types/ImportKind';
import type { ImportProgress } from './types/ImportProgress';
import type { ImportResult } from './types/ImportResult';
import type { ThemeFile } from './types/ThemeFile';
import type { ThemesListing } from './types/ThemesListing';
import type { VibrancyEffect } from './types/VibrancyEffect';
import type { VibrancyResult } from './types/VibrancyResult';
import type { ReportDetails } from './types/ReportDetails';
import type { ReportDraft } from './types/ReportDraft';
import type { ReportResult } from './types/ReportResult';
import type { PackId } from './types/PackId';
import type { PacksStatus } from './types/PacksStatus';
import type { ThesaurusResult } from './types/ThesaurusResult';
import type { UpdateRestart } from './types/UpdateRestart';
import type { UpdateSettingsPatch } from './types/UpdateSettingsPatch';
import type { UpdateStatus } from './types/UpdateStatus';
import type { TrashDeleted } from './types/TrashDeleted';
import type { RevisionEnded } from './types/RevisionEnded';
import type { RevisionMarks } from './types/RevisionMarks';
import type { RevisionStatus } from './types/RevisionStatus';
import type { ResearchAdded } from './types/ResearchAdded';
import type { ResearchCreated } from './types/ResearchCreated';
import type { ResearchListing } from './types/ResearchListing';
import type { ResearchRemoved } from './types/ResearchRemoved';
import type { WebClipResult } from './types/WebClipResult';
import type { CalendarConfig } from './types/CalendarConfig';
import type { CustomCalendar } from './types/CustomCalendar';
import type { DateInput } from './types/DateInput';
import type { ParsedWhen } from './types/ParsedWhen';
import type { TimelineCodexPatch } from './types/TimelineCodexPatch';
import type { TimelineEvent } from './types/TimelineEvent';
import type { TimelineScenePatch } from './types/TimelineScenePatch';
import type { TimelineSnapshot } from './types/TimelineSnapshot';
import type { TimelineEventPatch } from './types/TimelineEventPatch';
import type { PrevChapterEnd } from './types/PrevChapterEnd';
import type { ProjectTemplate } from './types/ProjectTemplate';
import type { PruneRoughsResult } from './types/PruneRoughsResult';
import type { RefreshApplyResult } from './types/RefreshApplyResult';
import type { RefreshDecision } from './types/RefreshDecision';
import type { RefreshScanPlan } from './types/RefreshScanPlan';
import type { RoughAttachInput } from './types/RoughAttachInput';
import type { RoughAttached } from './types/RoughAttached';
import type { ComicPdfOptions } from './types/ComicPdfOptions';
import type { ComicPdfResult } from './types/ComicPdfResult';
import type { SheetMode } from './types/SheetMode';
import type { StoryboardDefaults } from './types/StoryboardDefaults';
import type { UnusedRoughInfo } from './types/UnusedRoughInfo';
import type { CombineMode } from './types/CombineMode';
import type { DrawingExportOptions } from './types/DrawingExportOptions';
import type { DrawingExportResult } from './types/DrawingExportResult';
import type { DrawingShareResult } from './types/DrawingShareResult';
import type { SketchAspect } from './types/SketchAspect';
import type { SketchConflictCopy } from './types/SketchConflictCopy';
import type { SketchCreated } from './types/SketchCreated';
import type { SketchDoc } from './types/SketchDoc';
import type { SketchKind } from './types/SketchKind';
import type { SketchReadOutcome } from './types/SketchReadOutcome';
import type { SketchReadResult } from './types/SketchReadResult';
import type { SketchRecoveryCopy } from './types/SketchRecoveryCopy';
import type { SketchSaveResult } from './types/SketchSaveResult';
import type { SketchSavedEvent } from './types/SketchSavedEvent';
import type { SpreadSeed } from './types/SpreadSeed';
import type { CommandName } from './types/commands';
import type { AiCommandName } from './types/ai-commands';
import type { StyleReadResult } from './types/StyleReadResult';
import type { CuttingCreateRequest } from './types/CuttingCreateRequest';
import type { CuttingDetail } from './types/CuttingDetail';
import type { CuttingItem } from './types/CuttingItem';
import type { SeriesCodexDetail } from './types/SeriesCodexDetail';
import type { SeriesCodexSnapshot } from './types/SeriesCodexSnapshot';
import type { SeriesCreateBookRequest } from './types/SeriesCreateBookRequest';
import type { SeriesCreateBookResult } from './types/SeriesCreateBookResult';
import type { SeriesMutationResult } from './types/SeriesMutationResult';
import type { SeriesOverview } from './types/SeriesOverview';
import type { SeriesPullRequest } from './types/SeriesPullRequest';
import type { SeriesPullResult } from './types/SeriesPullResult';
import type { SeriesRelocateResult } from './types/SeriesRelocateResult';
import type { SeriesReorderEntry } from './types/SeriesReorderEntry';
import type { SeriesSummary } from './types/SeriesSummary';
import type { SeriesTimelineSnapshot } from './types/SeriesTimelineSnapshot';
import type { CuttingsListing } from './types/CuttingsListing';
import type { MergeCompileChoice } from './types/MergeCompileChoice';
import type { MergeSeparator } from './types/MergeSeparator';
import type { SceneSplitResult } from './types/SceneSplitResult';
import type { SceneUndoResult } from './types/SceneUndoResult';
import type { ScenesMergePreview } from './types/ScenesMergePreview';
import type { ScenesMergeResult } from './types/ScenesMergeResult';
import type { SyncCommandName } from './types/sync-commands';
import type { PublishCommandName } from './types/publish-commands';
import { redactArgs, redactError, redactResult, shouldRedactError } from './redact';
import {
  ASSETS_CHANGED,
  CODEX_CHANGED,
  COLLECTIONS_CHANGED,
  COMMITTED,
  COMPILE_PROGRESS,
  EXTERNAL_CHANGE,
  IMPORT_PROGRESS,
  PACKS_CHANGED,
  MENTIONS_UPDATED,
  OPEN_PROGRESS,
  PROJECT_RELOADED,
  RESEARCH_CHANGED,
  REVISIONS_CHANGED,
  SKETCH_SAVED,
  SYNC_CONFLICT,
  CONFLICT_ARRIVAL,
  TIMELINE_CHANGED,
  STYLE_CHANGED,
  CUTTINGS_CHANGED,
} from './types/events';

export type { BinderNode } from './types/BinderNode';
export type { UpdateFailure } from './types/UpdateFailure';
export type { UpdateRestart } from './types/UpdateRestart';
export type { StartupProject } from './types/StartupProject';
export type { OpenProgress } from './types/OpenProgress';
export type { CodexKindDef, CodexKindMade, CodexKindMove, CodexKindPatch };
export type { ReportDetails } from './types/ReportDetails';
export type { ReportDraft } from './types/ReportDraft';
export type { ReportFailure } from './types/ReportFailure';
export type { ReportOs } from './types/ReportOs';
export type { ReportResult } from './types/ReportResult';
export type { ReportScreenshot } from './types/ReportScreenshot';
export type { UpdateSettingsPatch } from './types/UpdateSettingsPatch';
export type { StyleReadResult };
export type { UpdateStatus } from './types/UpdateStatus';
export type { CountUnit } from './types/CountUnit';
export type { Counts } from './types/Counts';
export type { Ink } from './types/Ink';
export type { TagDef } from './types/TagDef';
export type { CollectionKind } from './types/CollectionKind';
export type { FieldType } from './types/FieldType';
export type { PlotlineDef } from './types/PlotlineDef';
export type { BeatDef } from './types/BeatDef';
export type { PlotColumn } from './types/PlotColumn';
export type { PlotConfig } from './types/PlotConfig';
export type { PlotStructure } from './types/PlotStructure';
export type { TextScope } from './types/TextScope';
export type { JsonValue } from './types/serde_json/JsonValue';
export type { ConflictSource } from './types/ConflictSource';
export type { CountsDelta } from './types/CountsDelta';
export type { DayStat } from './types/DayStat';
export type { DiffOp } from './types/DiffOp';
export type { DocChange } from './types/DocChange';
export type { SearchHit } from './types/SearchHit';
export type { SearchScope } from './types/SearchScope';
export type { SystemFont } from './types/SystemFont';
export type { VersionKind } from './types/VersionKind';
export type { AliasCase } from './types/AliasCase';
export type { Commonness } from './types/Commonness';
export type { CultureInfo } from './types/CultureInfo';
export type { GenderFilter } from './types/GenderFilter';
export type { NameGender } from './types/NameGender';
export type { NameOrder } from './types/NameOrder';
export type { NamePart } from './types/NamePart';
export type { NamePartKind } from './types/NamePartKind';
export type { NameSource } from './types/NameSource';
export type { CompileFormat } from './types/CompileFormat';
export type { CompileParagraphs } from './types/CompileParagraphs';
export type { CompileComments } from './types/CompileComments';
export type { CompileSuggestions } from './types/CompileSuggestions';
export type { CompileScope } from './types/CompileScope';
export type { CompileWarning } from './types/CompileWarning';
export type { PageSize } from './types/PageSize';
export type { InteriorPreset } from './types/InteriorPreset';
export type { ChapterAlign } from './types/ChapterAlign';
export type { ChapterStart } from './types/ChapterStart';
export type { HeaderStyle } from './types/HeaderStyle';
export type { PageNumberPos } from './types/PageNumberPos';
export type { SceneBreakStyle } from './types/SceneBreakStyle';
export type { PdfInterior } from './types/PdfInterior';
export type { PdfPreviewResult };
export type { WebCopyScope } from './types/WebCopyScope';
export type { WebBreakStyle } from './types/WebBreakStyle';
export type { WebCopyRequest, WebCopyResult };
export type { DocxApplyMode } from './types/DocxApplyMode';
export type { DocxChangeItem } from './types/DocxChangeItem';
export type { DocxReviewScene } from './types/DocxReviewScene';
export type { DocxReviewPlan, DocxReviewApplyRequest, DocxReviewApplyResult };
export type { CompileConfig, CompilePreset, CompileProgress, CompileResult };
export type { ImportIssue } from './types/ImportIssue';
export type { ImportIssueKind } from './types/ImportIssueKind';
export type { ImportReport } from './types/ImportReport';
export type { AssetAdded, AssetInfo, ImportKind, ImportProgress, ImportResult, TrashDeleted };
export type { ThemeFile, ThemesListing, VibrancyEffect, VibrancyResult };
export type { EntryName } from './types/EntryName';
export type { FamilyLink } from './types/FamilyLink';
export type { FamilyMember } from './types/FamilyMember';
export type { FamilyNote } from './types/FamilyNote';
export type { FamilyRelation } from './types/FamilyRelation';
export type { FamilyRole } from './types/FamilyRole';
export type { FamilyRules } from './types/FamilyRules';
export type { FamilySide } from './types/FamilySide';
export type { LineRule } from './types/LineRule';
export type { BookPatch, FamilyCreated, FamilyPlan, FamilyRequest, FamilySuggestion };
export type { SeriesBookOverview } from './types/SeriesBookOverview';
export type { SeriesBookSummary } from './types/SeriesBookSummary';
export type { SeriesCodexBookEntry } from './types/SeriesCodexBookEntry';
export type { SeriesCodexGroup } from './types/SeriesCodexGroup';
export type { SeriesPullFields } from './types/SeriesPullFields';
export type { SeriesTimelineItem } from './types/SeriesTimelineItem';
export type {
  SeriesCodexDetail,
  SeriesCodexSnapshot,
  SeriesCreateBookRequest,
  SeriesCreateBookResult,
  SeriesMutationResult,
  SeriesOverview,
  SeriesPullRequest,
  SeriesPullResult,
  SeriesRelocateResult,
  SeriesReorderEntry,
  SeriesSummary,
  SeriesTimelineSnapshot,
};
export type { BoardEdgeKind } from './types/BoardEdgeKind';
export type { BoardData, BoardEdge, BoardInfo, BoardNode };
export type { BackupExportResult, BackupImportResult, DeletePreflight };
export type { ResearchItem } from './types/ResearchItem';
export type { ResearchKind } from './types/ResearchKind';
export type { ResearchRefusal } from './types/ResearchRefusal';
export type { ClipFailure } from './types/ClipFailure';
export type { PackFailure } from './types/PackFailure';
export type { PackInfo } from './types/PackInfo';
export type { PackId, PacksStatus, ThesaurusResult };
export type { PrevChapterEnd, ProjectTemplate, StoryboardDefaults };
export type {
  CombineMode,
  DrawingExportOptions,
  DrawingExportResult,
  DrawingShareResult,
  SketchAspect,
  SketchConflictCopy,
  SketchCreated,
  SketchDoc,
  SketchKind,
  SketchReadOutcome,
  SketchReadResult,
  SketchRecoveryCopy,
  SketchSaveResult,
  SketchSavedEvent,
  SpreadSeed,
};
export type { RevisionEnded, RevisionMarks, RevisionStatus, ResearchAdded, ResearchCreated, ResearchListing, ResearchRemoved, WebClipResult };
export type {
  Alias,
  CodexCreated,
  CodexEntry,
  CodexKind,
  CodexPatch,
  CodexPattern,
  GeneratedName,
  Mention,
  MentionsUpdated,
  NameFilter,
  NamesInfo,
  TemplateInfo,
};
export type {
  CheckpointReason,
  Committed,
  ConflictDetail,
  ConflictInfo,
  ConflictArrival, ConflictCompare, ConflictList, ConflictOutcome,
  ConflictResolved,
  Diff,
  DiffGranularity,
  HistoryStatus,
  HistoryTrouble,
  HitRef,
  ReplaceResult,
  Resolution,
  RestoreResult,
  SearchQuery,
  SearchResults,
  StatsSeries,
  Version,
  VersionDoc,
};
export type {
  AppCapabilities,
  ProjectInfo,
  SessionMode,
  SessionStatus,
  Targets,
  BinderTree,
  Collection,
  CollectionSaved,
  CreatedNode,
  DocMeta,
  DocRead,
  ErrorKind,
  ExternalChange,
  FieldDef,
  MetaPatch,
  NodeKind,
  ProjectSnapshot,
  RecentProject,
  SmartQuery,
  WriteResult,
};
export type {
  CuttingCreateRequest,
  CuttingDetail,
  CuttingItem,
  CuttingsListing,
  MergeCompileChoice,
  MergeSeparator,
  SceneSplitResult,
  SceneUndoResult,
  ScenesMergePreview,
  ScenesMergeResult,
};
export * as events from './types/events';
export { COMMANDS } from './types/commands';

export class KalemError extends Error {
  readonly kind: ErrorKind;
  readonly cmd: string;

  constructor(cmd: string, kind: ErrorKind, message: string) {
    super(`${cmd}: ${message}`);
    this.name = 'KalemError';
    this.cmd = cmd;
    this.kind = kind;
  }
}

function toKalemError(cmd: string, e: unknown): KalemError {
  if (e && typeof e === 'object' && 'kind' in e && 'message' in e) {
    const { kind, message } = e as IpcError;
    return new KalemError(cmd, kind, message);
  }
  return new KalemError(cmd, 'internal', e instanceof Error ? e.message : String(e));
}

export interface IpcLogEntry {
  type: 'invoke' | 'event';
  cmd: string;
  args?: unknown;
  result?: unknown;
  error?: unknown;
  ms: number;
}

declare global {
  interface Window {
    __kalemIpcLog?: IpcLogEntry[];
  }
}

export const IPC_LOG_CAP = 500;

function logIpc(entry: IpcLogEntry): void {
  if (!import.meta.env.DEV && import.meta.env.MODE !== 'mock') return;
  entry.args = redactArgs(entry.cmd, entry.args as Record<string, unknown> | undefined);
  entry.result = redactResult(entry.cmd, entry.result);
  if (shouldRedactError(entry.cmd) && entry.error !== undefined) entry.error = redactError(entry.error);
  const log = (window.__kalemIpcLog ??= []);
  log.push(entry);
  if (log.length > IPC_LOG_CAP) log.splice(0, log.length - IPC_LOG_CAP);
  console.debug('[ipc]', entry.cmd, entry);
}

const RECENT_ERRORS_MAX = 20;
const recentErrors: string[] = [];

export function recentErrorKinds(): string[] {
  return [...recentErrors];
}

function noteError(cmd: string, kind: string): void {
  const k = `${cmd}:${kind}`;
  if (!/^[a-z_]+:[a-z_]+$/.test(k) || recentErrors.at(-1) === k) return;
  recentErrors.push(k);
  if (recentErrors.length > RECENT_ERRORS_MAX) recentErrors.splice(0, recentErrors.length - RECENT_ERRORS_MAX);
}

export async function call<T>(cmd: CommandName | AiCommandName | SyncCommandName | PublishCommandName, args?: Record<string, unknown>): Promise<T> {
  const t0 = performance.now();
  try {
    const result = await invoke<T>(cmd, args);
    logIpc({ type: 'invoke', cmd, args, result, ms: performance.now() - t0 });
    return result;
  } catch (e) {
    logIpc({ type: 'invoke', cmd, args, error: e, ms: performance.now() - t0 });
    const err = toKalemError(cmd, e);
    noteError(cmd, err.kind);
    throw err;
  }
}

export const ipc = {
  projectCreate: (path: string, title: string, template?: ProjectTemplate | null, lang?: string | null) =>
    call<ProjectSnapshot>('project_create', {
      path,
      title,
      ...(template ? { template } : {}),
      ...(lang ? { lang } : {}),
    }),
  projectOpen: (path: string) => call<ProjectSnapshot>('project_open', { path }),
  projectClose: () => call<void>('project_close'),
  projectFlush: () => call<void>('project_flush'),
  projectExportBackup: (expectedInstance: string, dialogTitle?: string, filterLabel?: string) =>
    call<BackupExportResult>('project_export_backup', {
      expectedInstance,
      ...(dialogTitle ? { dialogTitle } : {}),
      ...(filterLabel ? { filterLabel } : {}),
    }),
  projectImportBackup: (zipTitle?: string, folderTitle?: string, filterLabel?: string) =>
    call<BackupImportResult>('project_import_backup', {
      ...(zipTitle ? { zipTitle } : {}),
      ...(folderTitle ? { folderTitle } : {}),
      ...(filterLabel ? { filterLabel } : {}),
    }),
  recentProjects: () => call<RecentProject[]>('recent_projects'),
  recentRemove: (path: string) => call<RecentProject[]>('recent_remove', { path }),
  projectDeletePreflight: (path: string) => call<DeletePreflight>('project_delete_preflight', { path }),
  projectDeleteLocal: (path: string, token: string) => call<RecentProject[]>('project_delete_local', { path, token }),
  appCapabilities: () => call<AppCapabilities>('app_capabilities'),
  projectStartup: () => call<StartupProject | null>('project_startup'),
  projectStartupDone: (opened: boolean) => call<void>('project_startup_done', { opened }),
  guideOpen: (lang: string) => call<ProjectSnapshot>('guide_open', { lang }),

  binderTree: () => call<BinderTree>('binder_tree'),
  nodeCreate: (parent: string, kind: NodeKind, title: string, index?: number | null, template?: string | null, meta?: MetaPatch | null) =>
    call<CreatedNode>('node_create', { parent, kind, title, index: index ?? null, template: template ?? null, ...(meta ? { meta } : {}) }),
  nodeMove: (id: string, parent: string, index: number) => call<BinderTree>('node_move', { id, parent, index }),
  nodeRename: (id: string, title: string) => call<BinderTree>('node_rename', { id, title }),
  nodeRenameFile: (id: string) => call<BinderTree>('node_rename_file', { id }),
  nodeTrash: (id: string) => call<BinderTree>('node_trash', { id }),
  nodeRestore: (id: string) => call<BinderTree>('node_restore', { id }),

  docRead: (id: string) => call<DocRead>('doc_read', { id }),
  docWrite: (id: string, body: string, baseHash: string) => call<WriteResult>('doc_write', { id, body, baseHash }),
  docSetMeta: (id: string, patch: MetaPatch) => call<DocMeta>('doc_set_meta', { id, patch }),
  recoverySave: (id: string, title: string, body: string) => call<string>('recovery_save', { id, title, body }),

  targetsSet: (targets: Targets) => call<ProjectInfo>('targets_set', { targets }),
  sessionStatus: (mode: SessionMode) => call<SessionStatus>('session_status', { mode }),

  collectionsList: () => call<Collection[]>('collections_list'),
  collectionSave: (collection: Collection) => call<CollectionSaved>('collection_save', { collection }),
  collectionDelete: (id: string) => call<Collection[]>('collection_delete', { id }),
  collectionEval: (id: string) => call<string[]>('collection_eval', { id }),
  collectionPreview: (query: SmartQuery) => call<string[]>('collection_preview', { query }),
  fieldsSet: (fields: FieldDef[]) => call<ProjectInfo>('fields_set', { fields }),

  historyStatus: () => call<HistoryStatus>('history_status'),
  historyList: (id: string | null) => call<Version[]>('history_list', { id }),
  historyChanges: (version: string, to: string | null = null) => call<VersionDoc[]>('history_changes', { version, to }),
  historyCheckpoint: (reason: CheckpointReason) => call<Version | null>('history_checkpoint', { reason }),
  historySnapshot: (title: string | null) => call<Version>('history_snapshot', { title }),
  historyCompare: (id: string, from: string, to: string | null, granularity: DiffGranularity) =>
    call<Diff>('history_compare', { id, from, to, granularity }),
  historyRestore: (id: string | null, version: string) => call<RestoreResult>('history_restore', { id, version }),
  statsSeries: (days: number) => call<StatsSeries>('stats_series', { days }),

  regexCheck: (pattern: string) => call<string | null>('regex_check', { pattern }),
  search: (query: SearchQuery) => call<SearchResults>('search', { query }),
  replacePreview: (query: SearchQuery, replacement: string) => call<SearchResults>('replace_preview', { query, replacement }),
  replaceApply: (query: SearchQuery, replacement: string, hits: HitRef[] | null) =>
    call<ReplaceResult>('replace_apply', { query, replacement, hits }),

  conflictsList: () => call<ConflictInfo[]>('conflicts_list'),
  conflictRead: (id: string, granularity: DiffGranularity, instance?: string) => call<ConflictDetail>('conflict_read', { id, granularity, ...(instance ? { instance } : {}) }),
  conflictResolve: (id: string, resolution: Resolution, instance?: string) => call<ConflictResolved>('conflict_resolve', { id, resolution, ...(instance ? { instance } : {}) }),
  conflictsOpen: (instance: string) => call<ConflictList>('conflicts_open', { instance }),
  conflictAcknowledge: (instance: string, id: string) => call<ConflictList>('conflict_acknowledge', { instance, id }),
  conflictCompare: (instance: string, id: string, granularity: DiffGranularity) => call<ConflictCompare>('conflict_compare', { instance, id, granularity }),
  conflictChoose: (instance: string, id: string, revision: string, resolution: Resolution, preparedOnly?: true) =>
    call<ConflictOutcome>('conflict_choose', { instance, id, revision, resolution, ...(preparedOnly ? { preparedOnly } : {}) }),
  conflictDiscard: (instance: string, id: string, revision: string, resolution: Resolution) =>
    call<ConflictCompare>('conflict_discard', { instance, id, revision, resolution }),

  fontsList: () => call<SystemFont[]>('fonts_list'),

  codexList: () => call<CodexEntry[]>('codex_list'),
  codexCreate: (kind: CodexKind, customKind: string | null, title: string, aliases: Alias[], template: string | null) =>
    call<CodexCreated>('codex_create', { kind, customKind, title, aliases, template }),
  codexKindCreate: (name: string, color: Ink) => call<CodexKindMade>('codex_kind_create', { name, color }),
  codexKindSet: (id: string, patch: CodexKindPatch) => call<ProjectInfo>('codex_kind_set', { id, patch }),
  codexKindDelete: (id: string, moveTo: CodexKindMove | null) => call<ProjectInfo>('codex_kind_delete', { id, moveTo }),
  codexSet: (id: string, patch: CodexPatch) => call<CodexEntry>('codex_set', { id, patch }),
  codexFromName: (name: GeneratedName) => call<CodexCreated>('codex_from_name', { name }),
  codexPatterns: () => call<CodexPattern[]>('codex_patterns'),
  mentions: (entryId: string) => call<Mention[]>('mentions', { entryId }),
  templatesList: () => call<TemplateInfo[]>('templates_list'),
  templateSave: (from: string, title: string) => call<TemplateInfo[]>('template_save', { from, title }),

  namesInfo: () => call<NamesInfo>('names_info'),
  namesGenerate: (filter: NameFilter) => call<GeneratedName[]>('names_generate', { filter }),
  namesShortlist: () => call<GeneratedName[]>('names_shortlist'),
  namesShortlistSet: (names: GeneratedName[]) => call<GeneratedName[]>('names_shortlist_set', { names }),
  namesShortlistToggle: (name: GeneratedName, on: boolean) => call<GeneratedName[]>('names_shortlist_toggle', { name, on }),

  compileConfig: () => call<CompileConfig>('compile_config'),
  compileConfigSet: (config: CompileConfig) => call<CompileConfig>('compile_config_set', { config }),
  compile: (preset: CompilePreset, path: string) => call<CompileResult>('compile', { preset, path }),
  compileReveal: (path: string) => call<null>('compile_reveal', { path }),
  compilePdfPreview: (preset: CompilePreset, maxPages?: number | null) =>
    call<PdfPreviewResult>('compile_pdf_preview', {
      preset,
      ...(maxPages != null ? { maxPages } : {}),
    }),
  docxReviewInspect: (path: string) => call<DocxReviewPlan>('docx_review_inspect', { path }),
  docxReviewApply: (req: DocxReviewApplyRequest) =>
    call<DocxReviewApplyResult>('docx_review_apply', { req }),
  docxReviewDiscard: (reviewToken: string) =>
    call<null>('docx_review_discard', { reviewToken }),
  webCopyRender: (req: WebCopyRequest) => call<WebCopyResult>('web_copy_render', { req }),

  assetsList: () => call<AssetInfo[]>('assets_list'),
  assetAdd: (name: string, data: string) => call<AssetAdded>('asset_add', { name, data }),
  assetImport: (path: string) => call<AssetAdded>('asset_import', { path }),
  trashDelete: (id: string) => call<TrashDeleted>('trash_delete', { id }),
  trashEmpty: () => call<TrashDeleted>('trash_empty'),
  importProject: (kind: ImportKind, source: string, dest: string, lang: string) =>
    call<ImportResult>('import_project', { kind, source, dest, lang }),

  themesList: () => call<ThemesListing>('themes_list'),
  themeImport: (path: string, replace = false) => call<ThemeFile>('theme_import', { path, replace }),
  themeRemove: (file: string) => call<ThemesListing>('theme_remove', { file }),
  windowVibrancySet: (effect: VibrancyEffect, dark: boolean) => call<VibrancyResult>('window_vibrancy_set', { effect, dark }),

  revisionStatus: () => call<RevisionStatus>('revision_status'),
  revisionStart: () => call<RevisionStatus>('revision_start'),
  revisionEnd: () => call<RevisionEnded>('revision_end'),
  revisionMarks: (id: string, body: string) => call<RevisionMarks>('revision_marks', { id, body }),
  revisionCompare: (id: string, round: number, granularity: DiffGranularity) =>
    call<Diff>('revision_compare', { id, round, granularity }),

  researchList: () => call<ResearchListing>('research_list'),
  researchImport: (paths: string[]) => call<ResearchAdded>('research_import', { paths }),
  researchAdd: (name: string, data: string, instance?: string) =>
    call<ResearchAdded>('research_add', instance === undefined ? { name, data } : { name, data, instance }),
  researchNoteCreate: (title: string) => call<ResearchCreated>('research_note_create', { title }),
  researchOpen: (path: string) => call<null>('research_open', { path }),
  researchReveal: (path: string) => call<null>('research_reveal', { path }),
  researchRemove: (path: string) => call<ResearchRemoved>('research_remove', { path }),
  webClip: (url: string, images: boolean, job: number) => call<WebClipResult>('web_clip', { url, images, job }),
  webClipCancel: (job: number) => call<null>('web_clip_cancel', { job }),
  webClipText: (url: string, title: string, text: string) => call<WebClipResult>('web_clip_text', { url, title, text }),

  pointerShow: () => call<null>('pointer_show'),

  plotlinesSet: (plotlines: PlotlineDef[]) => call<ProjectInfo>('plotlines_set', { plotlines }),
  plotSet: (plot: PlotConfig) => call<ProjectInfo>('plot_set', { plot }),

  bookSet: (patch: BookPatch) => call<ProjectInfo>('book_set', { patch }),

  timelineSnapshot: (lang: string) => call<TimelineSnapshot>('timeline_snapshot', { lang }),
  styleRead: () => call<StyleReadResult>('style_read'),
  styleWrite: (expectedInstance: string, expectedRev: string | null, words: string[]) =>
    call<StyleReadResult>('style_write', { expectedInstance, expectedRev, words }),
  timelineParse: (text: string) => call<ParsedWhen>('timeline_parse', { text }),
  timelineCompose: (input: DateInput) => call<ParsedWhen>('timeline_compose', { input }),
  timelineFormat: (calendar: CalendarConfig, whens: string[]) => call<string[]>('timeline_format', { calendar, whens }),
  timelinePresets: () => call<CustomCalendar[]>('timeline_presets'),
  timelineCalendarSet: (calendar: CalendarConfig, secondary: CalendarConfig | null) =>
    call<TimelineSnapshot>('timeline_calendar_set', { calendar, secondary }),
  timelineEventCreate: (event: TimelineEvent) => call<TimelineSnapshot>('timeline_event_create', { event }),
  timelineEventUpdate: (id: string, patch: TimelineEventPatch) => call<TimelineSnapshot>('timeline_event_update', { id, patch }),
  timelineEventRestore: (id: string) => call<TimelineSnapshot>('timeline_event_restore', { id }),
  timelineEventDelete: (id: string) => call<TimelineSnapshot>('timeline_event_delete', { id }),
  timelineSceneSet: (id: string, patch: TimelineScenePatch) => call<TimelineSnapshot>('timeline_scene_set', { id, patch }),
  timelineCodexSet: (id: string, patch: TimelineCodexPatch) => call<TimelineSnapshot>('timeline_codex_set', { id, patch }),
  familySuggest: (request: FamilyRequest) => call<FamilySuggestion>('family_suggest', { request }),
  familyCreate: (plan: FamilyPlan) => call<FamilyCreated>('family_create', { plan }),
  codexFamilyLink: (fromId: string, relation: FamilyRelation, ofId: string) =>
    call<CodexEntry[]>('codex_family_link', { fromId, relation, ofId }),
  codexFamilyUnlink: (aId: string, bId: string, relation?: FamilyRelation | null) =>
    call<CodexEntry[]>('codex_family_unlink', { aId, bId, relation: relation ?? null }),
  boardList: () => call<BoardInfo[]>('board_list'),
  boardRead: (id: string) => call<BoardData>('board_read', { id }),
  boardCreate: (name: string, nodes?: BoardNode[], edges?: BoardEdge[]) =>
    call<BoardData>('board_create', { name, nodes: nodes ?? null, edges: edges ?? null }),
  boardSave: (id: string, nodes: BoardNode[], edges: BoardEdge[], expectedRev?: string | null) =>
    call<BoardData>('board_save', { id, nodes, edges, expectedRev: expectedRev ?? null }),
  boardRename: (id: string, name: string) => call<BoardInfo>('board_rename', { id, name }),
  boardDelete: (id: string) => call<null>('board_delete', { id }),

  updateStatus: () => call<UpdateStatus>('update_status'),
  updateSettingsSet: (patch: UpdateSettingsPatch) => call<UpdateStatus>('update_settings_set', { patch }),
  updateCheck: (manual: boolean) => call<UpdateStatus>('update_check', { manual }),
  updateInstall: () => call<UpdateStatus>('update_install'),
  updateTakeRestart: () => call<UpdateRestart | null>('update_take_restart'),

  reportDetails: () => call<ReportDetails>('report_details'),
  reportSend: (report: ReportDraft) => call<ReportResult>('report_send', { report }),

  packsStatus: () => call<PacksStatus>('packs_status'),
  packDownload: (id: PackId) => call<PacksStatus>('pack_download', { id }),
  packCancel: (id: PackId) => call<PacksStatus>('pack_cancel', { id }),
  packImport: (id: PackId, path: string, signaturePath?: string | null) =>
    call<PacksStatus>('pack_import', { id, path, signaturePath: signaturePath ?? null }),
  packRemove: (id: PackId) => call<PacksStatus>('pack_remove', { id }),
  packWasmBytes: (id: PackId) => call<string>('pack_wasm_bytes', { id }),
  packGrammarJson: (id: PackId) => call<string>('pack_grammar_json', { id }),
  packDictAdd: (word: string) => call<PacksStatus>('pack_dict_add', { word }),
  packDictRemove: (word: string) => call<PacksStatus>('pack_dict_remove', { word }),
  packRuleIgnore: (rule: string) => call<PacksStatus>('pack_rule_ignore', { rule }),
  packRuleRestore: (rule: string) => call<PacksStatus>('pack_rule_restore', { rule }),
  thesaurusLookup: (word: string, lang?: 'en' | 'id' | null) =>
    call<ThesaurusResult>('thesaurus_lookup', lang ? { word, lang } : { word }),

  projectStoryboardSet: (defaults: StoryboardDefaults) =>
    call<StoryboardDefaults>('project_storyboard_set', { defaults }),
  storyboardPrevChapterEnd: (docId: string) =>
    call<PrevChapterEnd | null>('storyboard_prev_chapter_end', { docId }),
  storyboardRoughsList: () => call<AssetInfo[]>('storyboard_roughs_list'),
  storyboardAttachRough: (docId: string, input: RoughAttachInput) =>
    call<RoughAttached>('storyboard_attach_rough', { docId, input }),
  storyboardLinkedFolderGet: (docId: string) =>
    call<string | null>('storyboard_linked_folder_get', { docId }),
  storyboardPickLinkedFolder: (docId: string) =>
    call<string | null>('storyboard_pick_linked_folder', { docId }),
  storyboardClearLinkedFolder: (docId: string) =>
    call<null>('storyboard_clear_linked_folder', { docId }),
  storyboardScanLinkedFolder: (docId: string) =>
    call<RefreshScanPlan>('storyboard_scan_linked_folder', { docId }),
  storyboardScanCancel: (scanId: string) =>
    call<null>('storyboard_scan_cancel', { scanId }),
  storyboardApplyRefresh: (docId: string, scanId: string, decisions: RefreshDecision[]) =>
    call<RefreshApplyResult>('storyboard_apply_refresh', { docId, scanId, decisions }),
  storyboardCommitRefresh: (token: string) =>
    call<null>('storyboard_commit_refresh', { token }),
  storyboardUnusedRoughs: (exclude: string[]) =>
    call<UnusedRoughInfo[]>('storyboard_unused_roughs', { exclude }),
  storyboardPruneUnusedRoughs: (paths: string[], exclude: string[]) =>
    call<PruneRoughsResult>('storyboard_prune_unused_roughs', { paths, exclude }),
  storyboardSheetSave: (docId: string, mode: SheetMode, outPath: string, includeSfx = false) =>
    call<string>('storyboard_sheet_save', { docId, mode, includeSfx, outPath }),
  comicExportPdf: (docId: string, options: ComicPdfOptions, outPath: string) =>
    call<ComicPdfResult>('comic_export_pdf', { docId, options, outPath }),
  storyboardSketchRead: (relPath: string) =>
    call<SketchReadOutcome>('storyboard_sketch_read', { relPath }),
  storyboardSketchCreate: (
    kind: SketchKind,
    aspect: SketchAspect,
    underlay: string | null = null,
    seedFrom: SpreadSeed | null = null,
    cloneFrom: string | null = null,
  ) =>
    call<SketchCreated>('storyboard_sketch_create', { kind, aspect, underlay, seedFrom, cloneFrom }),
  storyboardSketchSave: (relPath: string, sketch: SketchDoc, expectedHash: string) =>
    call<SketchSaveResult>('storyboard_sketch_save', { relPath, sketch, expectedHash }),
  storyboardSketchKeepRecovery: (relPath: string, localSketch: SketchDoc) =>
    call<string>('storyboard_sketch_keep_recovery', { relPath, localSketch }),
  storyboardSketchCombine: (
    relPath: string,
    conflictId: string,
    revision: string | null,
    mode: CombineMode,
    localSketch: SketchDoc | null = null,
  ) =>
    call<SketchReadResult>('storyboard_sketch_combine', {
      relPath,
      conflictId,
      revision,
      mode,
      localSketch,
    }),
  storyboardSketchResolveLive: (
    relPath: string,
    localSketch: SketchDoc,
    diskHash: string,
    mode: CombineMode,
  ) =>
    call<SketchReadResult>('storyboard_sketch_resolve_live', {
      relPath,
      localSketch,
      diskHash,
      mode,
    }),
  storyboardSketchCombineRecovery: (
    relPath: string,
    recoveryName: string,
    localSketch: SketchDoc | null = null,
  ) =>
    call<SketchReadResult>('storyboard_sketch_combine_recovery', {
      relPath,
      recoveryName,
      localSketch,
    }),
  storyboardExportDrawingFolder: (
    docId: string,
    options: DrawingExportOptions,
    lang: string | null = null,
  ) =>
    call<DrawingExportResult | null>('storyboard_export_drawing_folder', { docId, options, lang }),
  storyboardExportDrawingPage: (
    docId: string,
    blockIndex: number,
    options: DrawingExportOptions,
    outPath: string,
  ) =>
    call<DrawingExportResult>('storyboard_export_drawing_page', {
      docId,
      blockIndex,
      options,
      outPath,
    }),
  storyboardShareDrawingPage: (
    docId: string,
    blockIndex: number,
    options: DrawingExportOptions,
  ) =>
    call<DrawingShareResult>('storyboard_share_drawing_page', { docId, blockIndex, options }),
  quoteCardSave: (outPath: string, pngBase64: string) =>
    call<string>('quote_card_save', { outPath, pngBase64 }),
  quoteCardShare: (fileName: string, pngBase64: string) =>
    call<string>('quote_card_share', { fileName, pngBase64 }),

  sceneSplit: (
    expectedInstance: string,
    id: string,
    splitUtf16: number,
    newTitle: string,
    expectedBodyHash: string,
    expectedFileHash: string | null = null,
  ) =>
    call<SceneSplitResult>('scene_split', {
      expectedInstance,
      id,
      splitUtf16,
      newTitle,
      expectedBodyHash,
      expectedFileHash,
    }),
  scenesMergePreview: (ids: string[]) => call<ScenesMergePreview>('scenes_merge_preview', { ids }),
  scenesMerge: (
    expectedInstance: string,
    ids: string[],
    separator: MergeSeparator,
    compileChoice: MergeCompileChoice | null,
    expectedBodyHashes: Record<string, string>,
    expectedFileHashes: Record<string, string>,
  ) =>
    call<ScenesMergeResult>('scenes_merge', {
      expectedInstance,
      ids,
      separator,
      compileChoice,
      expectedBodyHashes,
      expectedFileHashes,
    }),
  sceneUndoLast: (expectedInstance: string, undoToken: string) =>
    call<SceneUndoResult>('scene_undo_last', { expectedInstance, undoToken }),
  cuttingsList: () => call<CuttingsListing>('cuttings_list'),
  cuttingRead: (id: string) => call<CuttingDetail>('cutting_read', { id }),
  cuttingCreate: (expectedInstance: string, req: CuttingCreateRequest) =>
    call<CuttingItem>('cutting_create', { expectedInstance, req }),
  cuttingRename: (expectedInstance: string, id: string, title: string) =>
    call<CuttingItem>('cutting_rename', { expectedInstance, id, title }),
  cuttingDelete: (expectedInstance: string, id: string) =>
    call<CuttingDetail>('cutting_delete', { expectedInstance, id }),
  cuttingRestore: (expectedInstance: string, detail: CuttingDetail) =>
    call<CuttingItem>('cutting_restore', { expectedInstance, detail }),

  projectRegenerateId: (expectedInstance: string) =>
    call<ProjectInfo>('project_regenerate_id', { expectedInstance }),
  seriesList: () => call<SeriesSummary[]>('series_list'),
  seriesOverview: (seriesId: string) => call<SeriesOverview>('series_overview', { seriesId }),
  seriesCodex: (seriesId: string) => call<SeriesCodexSnapshot>('series_codex', { seriesId }),
  seriesCodexRead: (seriesId: string, projectId: string, entryId: string) =>
    call<SeriesCodexDetail>('series_codex_read', { seriesId, projectId, entryId }),
  seriesTimeline: (seriesId: string) => call<SeriesTimelineSnapshot>('series_timeline', { seriesId }),
  seriesCreate: (
    expectedInstance: string | null,
    title: string,
    includeOpenBook: boolean,
    bookNumber: string | null = null,
  ) =>
    call<SeriesMutationResult>('series_create', {
      expectedInstance,
      title,
      includeOpenBook,
      bookNumber,
    }),
  seriesRename: (expectedInstance: string | null, seriesId: string, title: string) =>
    call<SeriesMutationResult>('series_rename', { expectedInstance, seriesId, title }),
  seriesDelete: (seriesId: string) => call<null>('series_delete', { seriesId }),
  seriesLinkBook: (
    expectedInstance: string | null,
    seriesId: string,
    bookPath: string,
    bookNumber: string | null = null,
  ) =>
    call<SeriesMutationResult>('series_link_book', {
      expectedInstance,
      seriesId,
      bookPath,
      bookNumber,
    }),
  seriesUnlinkBook: (seriesId: string, projectId: string) =>
    call<SeriesSummary>('series_unlink_book', { seriesId, projectId }),
  seriesReorderBooks: (
    expectedInstance: string | null,
    seriesId: string,
    orderedBooks: SeriesReorderEntry[],
  ) =>
    call<SeriesMutationResult>('series_reorder_books', {
      expectedInstance,
      seriesId,
      orderedBooks,
    }),
  seriesRelocateBook: (
    seriesId: string,
    projectId: string,
    newPath: string,
    acceptNewId = false,
  ) =>
    call<SeriesRelocateResult>('series_relocate_book', {
      seriesId,
      projectId,
      newPath,
      acceptNewId,
    }),
  seriesSyncOpenBookMeta: (expectedInstance: string, seriesId: string) =>
    call<ProjectInfo>('series_sync_open_book_meta', { expectedInstance, seriesId }),
  seriesPullCodexEntry: (req: SeriesPullRequest) =>
    call<SeriesPullResult>('series_pull_codex_entry', { req }),
  seriesCreateBook: (req: SeriesCreateBookRequest) =>
    call<SeriesCreateBookResult>('series_create_book', { req }),
} as const;

export function on<T>(name: string, cb: (payload: T) => void): Promise<UnlistenFn> {
  return listen<T>(name, (event) => {
    logIpc({ type: 'event', cmd: name, result: event.payload, ms: 0 });
    cb(event.payload);
  });
}

export const onExternalChange = (cb: (change: ExternalChange) => void) => on(EXTERNAL_CHANGE, cb);
export const onProjectReloaded = (cb: (snapshot: ProjectSnapshot) => void) => on(PROJECT_RELOADED, cb);
export const onCollectionsChanged = (cb: (collections: Collection[]) => void) => on(COLLECTIONS_CHANGED, cb);
export const onCommitted = (cb: (committed: Committed) => void) => on(COMMITTED, cb);
export const onConflictArrival = (cb: (arrival: ConflictArrival) => void) => on(CONFLICT_ARRIVAL, cb);
export const onSyncConflict = (cb: (conflicts: ConflictInfo[]) => void) => on(SYNC_CONFLICT, cb);
export const onCodexChanged = (cb: (entries: CodexEntry[]) => void) => on(CODEX_CHANGED, cb);
export const onMentionsUpdated = (cb: (update: MentionsUpdated) => void) => on(MENTIONS_UPDATED, cb);
export const onCompileProgress = (cb: (progress: CompileProgress) => void) => on(COMPILE_PROGRESS, cb);
export const onAssetsChanged = (cb: (assets: AssetInfo[]) => void) => on(ASSETS_CHANGED, cb);
export const onImportProgress = (cb: (progress: ImportProgress) => void) => on(IMPORT_PROGRESS, cb);
export const onOpenProgress = (cb: (progress: OpenProgress) => void) => on(OPEN_PROGRESS, cb);
export const onRevisionsChanged = (cb: (status: RevisionStatus) => void) => on(REVISIONS_CHANGED, cb);
export const onResearchChanged = (cb: (listing: ResearchListing) => void) => on(RESEARCH_CHANGED, cb);
export const onPacksChanged = (cb: (status: PacksStatus) => void) => on(PACKS_CHANGED, cb);
export const onTimelineChanged = (cb: () => void) => on(TIMELINE_CHANGED, cb);
export const onStyleChanged = (cb: () => void) => on(STYLE_CHANGED, cb);
export const onCuttingsChanged = (cb: () => void) => on(CUTTINGS_CHANGED, cb);
export const onSketchSaved = (cb: (ev: SketchSavedEvent) => void) => on(SKETCH_SAVED, cb);
