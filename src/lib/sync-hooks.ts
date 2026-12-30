import type { Component } from 'svelte';

export interface SyncHooks {
  readonly settingsLabel: string | null;
  readonly onlineHistoryAvailable: boolean;
  settingsSection(): Promise<Component> | null;
  onlineHistorySection(): Promise<Component> | null;
  start(): Promise<void>;
}
