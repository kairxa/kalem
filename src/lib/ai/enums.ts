import type { AiProviderId } from '../ipc/types/AiProviderId';
import type { AiSend } from '../ipc/types/AiSend';
import type { AiPlaceOutcome } from '../ipc/types/AiPlaceOutcome';
import type { AiTaskBlock } from '../ipc/types/AiTaskBlock';
import type { AiTaskKind } from '../ipc/types/AiTaskKind';

export const AI_PROVIDERS = ['anthropic', 'openai', 'gemini', 'openrouter', 'chatgpt', 'ollama', 'custom'] as const satisfies readonly AiProviderId[];
export const AI_SENDS = ['scene_titles', 'scene_text', 'synopses', 'codex_entries', 'lore_entries'] as const satisfies readonly AiSend[];

type MissingProvider = Exclude<AiProviderId, (typeof AI_PROVIDERS)[number]>;
type MissingSend = Exclude<AiSend, (typeof AI_SENDS)[number]>;
/** @public */
export const AI_ENUMS_COMPLETE: [MissingProvider, MissingSend] extends [never, never] ? true : [MissingProvider, MissingSend] = true;

export const AI_TASK_KINDS = ['synopsis', 'continuity', 'feedback', 'edit', 'ask', 'codex'] as const satisfies readonly AiTaskKind[];
export const AI_PLACE_OUTCOMES = ['placed', 'stale', 'ambiguous', 'inside_markup', 'overlap', 'unsafe_text'] as const satisfies readonly AiPlaceOutcome[];
export const AI_TASK_BLOCKS = ['too_long', 'edit_too_long', 'no_memory'] as const satisfies readonly AiTaskBlock[];

type MissingTask = Exclude<AiTaskKind, (typeof AI_TASK_KINDS)[number]> | Exclude<AiPlaceOutcome, (typeof AI_PLACE_OUTCOMES)[number]> | Exclude<AiTaskBlock, (typeof AI_TASK_BLOCKS)[number]>;
/** @public */
export const AI_TASK_ENUMS_COMPLETE: [MissingTask] extends [never] ? true : MissingTask = true;
