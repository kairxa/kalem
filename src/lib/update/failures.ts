import type { UpdateFailure } from '../ipc/types/UpdateFailure';

export const UPDATE_FAILURES = ['offline', 'server', 'bad_manifest', 'bad_signature', 'wrong_flavour', 'download', 'install', 'io'] as const satisfies readonly UpdateFailure[];

type Missing = Exclude<UpdateFailure, (typeof UPDATE_FAILURES)[number]>;
/** @public */
export const UPDATE_FAILURES_COMPLETE: Missing extends never ? true : Missing = true;
