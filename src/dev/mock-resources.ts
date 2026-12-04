import beats from '../../src-tauri/resources/beats.v1.json';
import family from '../../src-tauri/resources/family.v1.json';
import names from '../../src-tauri/resources/names.v1.json';
import type { CodexKind } from '../lib/ipc/types/CodexKind';
import type { MockResources } from './mock-backend';
import type { BuiltinTemplates } from './mock-codex';
import type { NamesData } from './mock-names';
import type { FamilyRulesData } from './mock-family';
import type { BuiltinBeats } from './mock-plot';

const files = import.meta.glob('../../src-tauri/resources/templates/*/*.md', { query: '?raw', import: 'default', eager: true }) as Record<string, string>;

const templates: BuiltinTemplates = {};
for (const [path, text] of Object.entries(files)) {
  const m = /templates\/([^/]+)\/([^/]+)\.md$/.exec(path);
  if (m) (templates[m[1]] ??= {})[m[2] as CodexKind] = text;
}

export const MOCK_RESOURCES: MockResources = { templates, names: names as unknown as NamesData, beats: beats as unknown as BuiltinBeats, family: family as unknown as FamilyRulesData };
