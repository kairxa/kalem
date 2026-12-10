import { ipc } from './index';
import type { AppCapabilities } from './types/AppCapabilities';

let cached: Promise<AppCapabilities> | null = null;

export function fetchAppCapabilities(): Promise<AppCapabilities> {
  return (cached ??= ipc.appCapabilities().catch((err) => {
    cached = null;
    throw err;
  }));
}

export function resetAppCapabilitiesCache(): void {
  cached = null;
}
