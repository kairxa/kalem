import type { AiFailure } from '../ipc/types/AiFailure';

export const AI_FAILURES = [
  'no_credentials',
  'auth_failed',
  'signin_expired',
  'plan_usage_disabled',
  'not_eligible',
  'usage_limit',
  'rate_limited',
  'unavailable',
  'network',
  'timeout',
  'bad_response',
  'out_of_room',
  'no_route',
  'model_not_found',
  'context_too_long',
  'unsupported',
  'consent_required',
  'cancelled',
  'denied',
  'not_available_yet',
  'endpoint_not_found',
] as const satisfies readonly AiFailure[];

type Missing = Exclude<AiFailure, (typeof AI_FAILURES)[number]>;
/** @public */
export const AI_FAILURES_COMPLETE: Missing extends never ? true : Missing = true;
