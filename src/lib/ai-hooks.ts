import type { Component } from 'svelte';

export interface AiHooks {
  readonly flavour: 'ai' | 'plain';
  settingsSection(): Promise<Component> | null;
  start(): void;
  editionLabel(): Promise<string> | null;
  readonly settingsLabel: string | null;
}
