const sentinels = ['app/noai.spec.ts', 'ai/flavour.spec.ts'];
const syncApp = [
  'alpha2', 'flows', 'conflicts', 'settings', 'help', 'titlebar', 'updates', 'history', 'focus', 'visual',
];
const syncAi = ['sync-banner', 'a11y', 'visual', 'settings-ai'];
const helpApp = [
  'help', 'polish', 'visual', 'settings', 'alpha2', 'ui-batch', 'sync-capability', 'sync-attention', 'noai',
];
const helpAi = ['a11y', 'visual', 'settings-ai'];
const namesApp = ['names', 'family', 'codex', 'codex-cast', 'codex-boards', 'plan', 'themes', 'format', 'glass', 'visual', 'polish', 'ui-batch'];
const plotApp = [
  'beats', 'plot', 'plot-first', 'plan', 'plan-walk', 'context', 'inspector', 'spine', 'outliner',
  'visual', 'polish', 'ui-batch',
];
const themeApp = ['themes', 'glass', 'visual', 'polish', 'settings'];
const titlebarApp = [
  'visual', 'titlebar', 'themes', 'glass', 'fonts', 'platform', 'polish', 'settings', 'alpha2',
  'focus', 'updates', 'flows', 'writing', 'views', 'sync-pill', 'sync-capability', 'sync-notices', 'noai',
];

const MOBILE_PATH = /^src\/lib\/mobile\/(?!hooks\.svelte\.ts$).+$/;
const SYNC_PATH = /^(?:src\/lib\/sync\/.+|src\/dev\/(?:mock-sync\.ts|sync-(?:state-)?fixtures\.json)|src\/lib\/ipc\/(?:sync\.ts|sync-samples\.ts|sync-args\.json|types\/(?:Sync[A-Z]\w*|sync-commands)\.ts))$/;
const SYNC_HELP_PATH = /^(?:src\/lib\/help\/(?:entries-sync\.json|sync\.ts)|src-tauri\/resources\/guide\/(?:en|id)\/13-sync\.md)$/;
const HELP_PATH = /^(?:src\/lib\/help\/.+|src\/lib\/components\/settings\/HelpPage\.svelte|src-tauri\/resources\/guide\/.+)$/;
const AI_PATH = /^(?:src\/lib\/ai\/.+|src\/dev\/mock-ai\.ts|src\/lib\/ipc\/types\/(?:Ai[A-Z]\w*|ai-commands)\.ts|src-tauri\/resources\/ai\/.+)$/;
const NAMES_PATH = /^(?:src-tauri\/resources\/(?:names|family)\.v1\.json|src\/lib\/names\/.+|src\/dev\/mock-(?:names|family)\.ts|src\/lib\/components\/family\/.+|src\/lib\/ipc\/types\/(?:Names|Family)[A-Z]\w*\.ts)$/;
const PLOT_PATH = /^(?:src-tauri\/resources\/beats\.v1\.json|src\/lib\/plot\/.+|src\/dev\/mock-plot\.ts|src\/lib\/ipc\/types\/Plot[A-Z]\w*\.ts)$/;
const THEME_FIXTURE_PATH = /^e2e\/fixtures\/themes\/.+$/;
const NON_RUNTIME_PATH = /^(?:src\/.+\.(?:test\.ts|md)|e2e\/(?:[^/]+\.md|(?:review|perf|real|qa)\/.+))$/;

export function affectedSpecs(paths: string[] | null, inventory: readonly string[]) {
  const all = new Set(inventory);
  const full = (reason: string) => ({ full: true, reason, specs: [...all].sort() });
  if (!paths || paths.length === 0) return full('No verified base or no changed paths could be resolved');

  const meta = inventory.filter((file) => file.startsWith('meta/'));
  const picked = new Set([...sentinels, ...meta]);
  if (!meta.length || !picked.has('meta/baselines.spec.ts')) return full('Missing baseline inventory');

  const addApp = (names: readonly string[]) => names.forEach((name) => picked.add(`app/${name}.spec.ts`));
  const addAi = (names: readonly string[]) => names.forEach((name) => picked.add(`ai/${name}.spec.ts`));
  const addSync = () => {
    inventory.filter((file) => /^(app|ai)\/sync-.*\.spec\.ts$/.test(file)).forEach((file) => picked.add(file));
    addApp(syncApp);
    addAi(syncAi);
  };

  for (const path of paths) {
    const owner = path.match(/^e2e\/((?:app|ai|meta|phone|tablet)\/[\w.-]+\.spec\.ts)$/)
      ?? path.match(/^e2e\/__screenshots__\/(?:(?:phone|tablet|tablet-landscape)\/)?((?:app|ai|meta|phone|tablet)\/[\w.-]+\.spec\.ts)\/[^/]+\.png$/);
    if (owner) {
      picked.add(owner[1]);
    } else if (NON_RUNTIME_PATH.test(path)) {
    } else if (MOBILE_PATH.test(path)) {
      inventory.filter((file) => file.startsWith('phone/') || file.startsWith('tablet/')).forEach((file) => picked.add(file));
      if (all.has('app/apple-layouts.spec.ts')) picked.add('app/apple-layouts.spec.ts');
    } else if (SYNC_PATH.test(path)) {
      addSync();
    } else if (SYNC_HELP_PATH.test(path)) {
      addSync();
      addApp(helpApp);
      addAi(helpAi);
      if (all.has('phone/help.spec.ts')) picked.add('phone/help.spec.ts');
    } else if (HELP_PATH.test(path)) {
      addApp(helpApp);
      addAi(helpAi);
      if (all.has('phone/help.spec.ts')) picked.add('phone/help.spec.ts');
    } else if (AI_PATH.test(path)) {
      inventory.filter((file) => file.startsWith('ai/')).forEach((file) => picked.add(file));
    } else if (path === 'src/lib/components/titlebar/Titlebar.svelte') {
      inventory.filter((file) => file.startsWith('ai/')).forEach((file) => picked.add(file));
      addApp(titlebarApp);
      if (all.has('tablet/tablet.spec.ts')) picked.add('tablet/tablet.spec.ts');
    } else if (NAMES_PATH.test(path)) {
      addApp(namesApp);
      addAi(['a11y', 'visual']);
    } else if (PLOT_PATH.test(path)) {
      addApp(plotApp);
      addAi(['a11y', 'visual']);
    } else if (THEME_FIXTURE_PATH.test(path)) {
      addApp(themeApp);
      addAi(['a11y', 'visual']);
    } else {
      return full(`Unmapped or shared path: ${path}`);
    }
  }
  const missing = [...picked].filter((file) => !all.has(file));
  if (missing.length) return full(`Mapped specs missing from inventory: ${missing.join(', ')}`);
  if (picked.size === all.size) return full('The selected specs cover the whole inventory');
  return { full: false, reason: 'Mapped paths and sentinels', specs: [...picked].sort() };
}
