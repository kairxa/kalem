import type { Component } from 'svelte';

export interface SyncHooks {
  readonly settingsLabel: string | null;
  settingsSection(): Promise<Component> | null;
  start(): Promise<void>;
}
