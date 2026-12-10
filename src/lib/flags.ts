export interface FlagDef {
  default: boolean;
  purpose: string;
  removeBy: string;
}

export const FLAGS_STORAGE_KEY = 'kalem.flags';

const FLAGS = {
  example: {
    default: false,
    purpose: 'Proves the registry works; no behaviour reads it.',
    removeBy: 'kept as the registry contract fixture for flag unit tests.',
  },
  storyboardCanvas: {
    default: false,
    purpose: 'Gates the Storyboard Name Pad sketch canvas launch controls until C4.',
    removeBy: 'v0.2.x release',
  },
} as const satisfies Record<string, FlagDef>;

export type FlagName = keyof typeof FLAGS;
export const FLAG_NAMES = Object.keys(FLAGS) as FlagName[];

export function flagDef(name: FlagName): FlagDef {
  return FLAGS[name];
}

export interface FlagOverride {
  prod: boolean;
  env?: string | undefined;
  stored?: unknown;
}

export function resolveFlag(def: FlagDef, o: FlagOverride): boolean {
  if (o.prod) return def.default;
  if (o.env !== undefined) return o.env === '1' || o.env.toLowerCase() === 'true';
  if (o.stored === true) return true;
  return def.default;
}

function readStored(name: FlagName): unknown {
  try {
    if (typeof localStorage === 'undefined') return undefined;
    const all = JSON.parse(localStorage.getItem(FLAGS_STORAGE_KEY) ?? 'null');
    return all !== null && typeof all === 'object' ? (all as Record<string, unknown>)[name] : undefined;
  } catch {
    return undefined;
  }
}

export function isEnabled(name: FlagName): boolean {
  const def = FLAGS[name];
  if (import.meta.env.PROD) return def.default;
  return resolveFlag(def, { prod: false, env: import.meta.env[`VITE_KALEM_FLAG_${name.toUpperCase()}`], stored: readStored(name) });
}
