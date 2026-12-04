import { call, on } from '../ipc';
import type { AiConsent } from '../ipc/types/AiConsent';
import type { AiMcpInfo } from '../ipc/types/AiMcpInfo';
import type { AiMemoryBuilt } from '../ipc/types/AiMemoryBuilt';
import type { AiMemoryEstimate } from '../ipc/types/AiMemoryEstimate';
import type { AiMemoryProgress } from '../ipc/types/AiMemoryProgress';
import type { AiMemoryScope } from '../ipc/types/AiMemoryScope';
import type { AiMemoryStatus } from '../ipc/types/AiMemoryStatus';
import type { AiModelList } from '../ipc/types/AiModelList';
import type { AiModelRef } from '../ipc/types/AiModelRef';
import type { AiThink } from '../ipc/types/AiThink';
import type { AiOpenrouterHosts } from '../ipc/types/AiOpenrouterHosts';
import type { AiOpenrouterRoute } from '../ipc/types/AiOpenrouterRoute';
import type { AiOverview } from '../ipc/types/AiOverview';
import type { AiProviderId } from '../ipc/types/AiProviderId';
import type { AiProviderStatus } from '../ipc/types/AiProviderStatus';
import type { AiSettingsPatch } from '../ipc/types/AiSettingsPatch';
import type { AiSignedOut } from '../ipc/types/AiSignedOut';
import type { AiSigninResult } from '../ipc/types/AiSigninResult';
import type { AiTestResult } from '../ipc/types/AiTestResult';
import type { SceneMemory } from '../ipc/types/SceneMemory';
import { AI_MEMORY_PROGRESS, AI_TASK_PROGRESS } from '../ipc/types/ai-events';
import type { AiSend } from '../ipc/types/AiSend';
import type { Version } from '../ipc';
import type {
  AiCodexCandidate,
  AiPlaceItem,
  AiRange,
  AiPlaced,
  AiResolved,
  AiTask,
  AiTaskAnswer,
  AiTaskEstimate,
  AiTaskProgress,
  AiUnmarked,
} from './taskTypes';

export { AI_COMMANDS } from '../ipc/types/ai-commands';
export type {
  AiConsent,
  AiMcpInfo,
  AiMemoryBuilt,
  AiMemoryEstimate,
  AiMemoryProgress,
  AiMemoryScope,
  AiMemoryStatus,
  AiModelList,
  AiModelRef,
  AiOpenrouterHosts,
  AiOpenrouterRoute,
  AiOverview,
  AiProviderId,
  AiProviderStatus,
  AiSettingsPatch,
  AiSignedOut,
  AiSigninResult,
  AiTestResult,
  AiThink,
  SceneMemory,
};
export type { AiFailure } from '../ipc/types/AiFailure';
export type { AiSend };
export type * from './taskTypes';
export type { AiCustomModel } from '../ipc/types/AiCustomModel';
export type { AiEndpointFormat } from '../ipc/types/AiEndpointFormat';
export type { AiEndpointInput } from '../ipc/types/AiEndpointInput';
export const aiIpc = {
  aiOverview: () => call<AiOverview>('ai_overview'),
  aiSettingsSet: (patch: AiSettingsPatch) => call<AiOverview>('ai_settings_set', { patch }),
  aiKeySet: (provider: AiProviderId, key: string) => call<AiProviderStatus>('ai_key_set', { provider, key }),
  aiKeyClear: (provider: AiProviderId) => call<AiProviderStatus>('ai_key_clear', { provider }),
  aiSignin: (provider: AiProviderId, job: number) => call<AiSigninResult>('ai_signin', { provider, job }),
  aiSigninCancel: (job: number) => call<null>('ai_signin_cancel', { job }),
  aiSignout: (provider: AiProviderId) => call<AiSignedOut>('ai_signout', { provider }),
  aiModels: (provider: AiProviderId, refresh: boolean) => call<AiModelList>('ai_models', { provider, refresh }),
  aiOpenrouterHosts: (model: string) => call<AiOpenrouterHosts>('ai_openrouter_hosts', { model }),
  aiTest: (model: AiModelRef) => call<AiTestResult>('ai_test', { model }),
  aiConsent: (provider: AiProviderId) => call<AiConsent>('ai_consent', { provider }),
  aiConsentGrant: (provider: AiProviderId, sends: AiSend[]) => call<AiConsent>('ai_consent_grant', { provider, sends }),
  aiConsentRevoke: (provider: AiProviderId) => call<AiConsent>('ai_consent_revoke', { provider }),
  aiMemoryStatus: () => call<AiMemoryStatus>('ai_memory_status'),
  aiMemoryEstimate: (model: AiModelRef, scope: AiMemoryScope) => call<AiMemoryEstimate>('ai_memory_estimate', { model, scope }),
  aiMemoryBuild: (model: AiModelRef, scope: AiMemoryScope, job: number) => call<AiMemoryBuilt>('ai_memory_build', { model, scope, job }),
  aiMemoryCancel: (job: number) => call<null>('ai_memory_cancel', { job }),
  aiMemoryRead: (id: string) => call<SceneMemory | null>('ai_memory_read', { id }),
  aiMemoryClear: () => call<AiMemoryStatus>('ai_memory_clear'),
  aiMcpInfo: () => call<AiMcpInfo>('ai_mcp_info'),
  aiTaskEstimate: (model: AiModelRef, task: AiTask, think?: AiThink) => call<AiTaskEstimate>('ai_task_estimate', think ? { model, task, think } : { model, task }),
  aiTaskRun: (model: AiModelRef, task: AiTask, job: number, think?: AiThink) => call<AiTaskAnswer>('ai_task_run', think ? { model, task, think, job } : { model, task, job }),
  aiTaskCancel: (job: number) => call<null>('ai_task_cancel', { job }),
  aiPlace: (doc: string, baseHash: string, items: AiPlaceItem[], title: string, range: AiRange | null = null) => call<AiPlaced>('ai_place', { doc, baseHash, items, title, range }),
  aiResolve: (doc: string, baseHash: string, body: string, accepted: boolean, title: string) => call<AiResolved>('ai_resolve', { doc, baseHash, body, accepted, title }),
  aiCommit: (title: string) => call<Version | null>('ai_commit', { title }),
  aiUnmark: (ids: string[], title: string) => call<AiUnmarked>('ai_unmark', { ids, title }),
  aiCodexCandidates: () => call<AiCodexCandidate[]>('ai_codex_candidates'),
  aiCodexDismiss: (names: string[]) => call<null>('ai_codex_dismiss', { names }),
} as const;

export const onAiMemoryProgress = (cb: (progress: AiMemoryProgress) => void) => on(AI_MEMORY_PROGRESS, cb);
export const onAiTaskProgress = (cb: (progress: AiTaskProgress) => void) => on(AI_TASK_PROGRESS, cb);
