import { describe, expect, it } from 'vitest';

import fixture from '../../src-tauri/tests/fixtures/contract/compile.json';
import contract from '../../src-tauri/tests/fixtures/contract/collections.json';
import type { CompileConfig } from '../lib/ipc/types/CompileConfig';
import type { CompilePreset } from '../lib/ipc/types/CompilePreset';
import type { CompileProgress } from '../lib/ipc/types/CompileProgress';
import type { CompileResult } from '../lib/ipc/types/CompileResult';
import { COMPILE_PROGRESS, PROJECT_RELOADED } from '../lib/ipc/types/events';
import { MockBackend, SAMPLE_ROOT } from './mock-backend';
import { defaultPreset, readCompileConfig, writeCompileConfig } from './mock-compile';
import { MOCK_RESOURCES } from './mock-resources';

const ROOT = '/tmp/compile-fixture';

function setup() {
  const events: [string, unknown][] = [];
  const b = new MockBackend((e, p) => events.push([e, p]), { seed: 'empty', tzOffsetMin: 420 }, { contract, resources: MOCK_RESOURCES });
  const call = <T>(cmd: string, args: Record<string, unknown> = {}) => b.handle(cmd, args) as Promise<T>;
  return { b, call, events };
}

async function fromFiles(files: Record<string, string>) {
  const s = setup();
  s.b.loadFiles(ROOT, files);
  await s.call('project_open', { path: ROOT });
  s.events.length = 0;
  return s;
}

async function sample() {
  const events: [string, unknown][] = [];
  const b = new MockBackend((e, p) => events.push([e, p]), { seed: 'sample', tzOffsetMin: 420 }, { contract, resources: MOCK_RESOURCES });
  const call = <T>(cmd: string, args: Record<string, unknown> = {}) => b.handle(cmd, args) as Promise<T>;
  await call('project_open', { path: SAMPLE_ROOT });
  events.length = 0;
  return { b, call, events };
}

const idOf = (text: string) => /^id: (\S+)/m.exec(text)![1];

describe('mock compile: compile.json › defaults', () => {
  it('defaultPreset gives the table for every format', () => {
    expect(['md', 'html', 'docx', 'epub', 'pdf'].map((f) => defaultPreset(f as CompilePreset['format']))).toEqual(fixture.defaults);
  });
});

describe('mock compile: compile.json › config', () => {
  it('has cases', () => expect(fixture.config.length).toBeGreaterThan(0));
  for (const c of fixture.config) {
    it(`reads: ${c.name}`, async () => {
      const { call } = await fromFiles({ 'kalem.yaml': c.yaml });
      expect(await call('compile_config')).toEqual(c.expect);
    });
  }

  it('a new project reads all defaults, last null, no author', async () => {
    const s = setup();
    await s.call('project_create', { path: '/tmp/np', title: 'Np' });
    expect(await s.call('compile_config')).toEqual({ author: null, last: null, presets: fixture.defaults });
  });
});

describe('mock compile: compile.json › set', () => {
  it('has cases', () => expect(fixture.set.length).toBeGreaterThan(0));
  for (const c of fixture.set) {
    it(`writes: ${c.name}`, async () => {
      const { b, call, events } = await fromFiles({ 'kalem.yaml': c.yaml });
      const back = await call<CompileConfig>('compile_config_set', { config: c.config });
      expect(b.disk()['kalem.yaml']).toBe(c.expect_yaml);
      expect(back).toEqual(c.config);
      expect(await call('compile_config')).toEqual(c.config);
      expect(events.filter(([e]) => e === PROJECT_RELOADED)).toEqual([]);
      await call('compile_config_set', { config: c.config });
      expect(b.disk()['kalem.yaml']).toBe(c.expect_yaml);
    });

    it(`NEG: a one-byte change in the expectation makes the comparison fail: ${c.name}`, async () => {
      const { b, call } = await fromFiles({ 'kalem.yaml': c.yaml });
      await call('compile_config_set', { config: c.config });
      const i = c.expect_yaml.indexOf('compile:');
      const mutated = c.expect_yaml.slice(0, i) + 'Compile:' + c.expect_yaml.slice(i + 8);
      expect(() => expect(b.disk()['kalem.yaml']).toBe(mutated)).toThrow();
    });
  }

  it('the pure functions agree with the table', () => {
    for (const c of fixture.set) {
      expect(writeCompileConfig(c.yaml, c.config as CompileConfig)).toBe(c.expect_yaml);
      expect(readCompileConfig(c.expect_yaml)).toEqual(c.config);
    }
  });

  it('errors: not one preset per format, a blank id, a blank font', async () => {
    const { call } = await fromFiles({ 'kalem.yaml': fixture.set[0].yaml });
    const good = fixture.set[0].config as CompileConfig;
    const bad = (f: (c: CompileConfig) => void) => {
      const c = structuredClone(good);
      f(c);
      return call('compile_config_set', { config: c });
    };
    await expect(bad((c) => c.presets.pop())).rejects.toMatchObject({ kind: 'invalid' });
    await expect(bad((c) => (c.presets[4].format = 'md'))).rejects.toMatchObject({ kind: 'invalid' });
    await expect(bad((c) => (c.presets[0].scope = { kind: 'folder', id: ' ' }))).rejects.toMatchObject({ kind: 'invalid' });
    await expect(bad((c) => (c.presets[1].scope = { kind: 'collection', id: '' }))).rejects.toMatchObject({ kind: 'invalid' });
    await expect(bad((c) => (c.presets[2].font = '  '))).rejects.toMatchObject({ kind: 'invalid' });
  });

  it('on the sample: the compile block lands at the end, a later regeneration of kalem.yaml keeps it', async () => {
    const { b, call } = await sample();
    const before = b.disk()['kalem.yaml'];
    const cfg = await call<CompileConfig>('compile_config');
    cfg.author = 'Ayu Lestari';
    cfg.last = 'pdf';
    await call('compile_config_set', { config: cfg });
    const after = b.disk()['kalem.yaml'];
    const lines = after.split('\n');
    expect(lines.filter((l) => !before.split('\n').includes(l))).toEqual([
      'author: Ayu Lestari',
      'compile:',
      '  last: pdf',
      ...cfg.presets.map((p) => lines.find((l) => l.startsWith(`  ${p.format}: `))!),
    ]);
    expect(lines[lines.indexOf('author: Ayu Lestari') - 1]).toMatch(/^title: /);
    b.externalProjectChange({ title: 'Renamed' });
    const regenerated = b.disk()['kalem.yaml'];
    expect(regenerated).toContain('title: "Renamed"');
    expect(regenerated).toContain('author: Ayu Lestari');
    expect(regenerated.endsWith(after.slice(after.indexOf('compile:')))).toBe(true);
    expect((await call<CompileConfig>('compile_config')).last).toBe('pdf');
  });
});

describe('mock compile: compile.json › include', () => {
  it('has cases', () => expect(fixture.include.length).toBeGreaterThan(0));
  for (const c of fixture.include) {
    it(`doc_set_meta: ${c.name}`, async () => {
      const { b, call } = await fromFiles({ 'kalem.yaml': 'format: 1\nid: incproj\ntitle: Inc\nlang: en\n', [c.path]: c.text });
      const id = idOf(c.text);
      const before = b.disk();
      const isFolder = c.path.endsWith('_folder.yaml');
      const hash = isFolder ? null : (await call<{ hash: string }>('doc_read', { id })).hash;
      await call('doc_set_meta', { id, patch: c.patch });
      const after = b.disk();
      if (c.expect === null) expect(after).toEqual(before);
      else expect(after[c.path]).toBe(c.expect);
      expect(Object.keys(after).filter((k) => after[k] !== before[k] && k !== c.path)).toEqual([]);
      if (hash) expect((await call<{ hash: string }>('doc_read', { id })).hash).toBe(hash);
    });
  }

  it('BinderNode.compile follows the flag, after set, unset and an external edit', async () => {
    const { b, call, events } = await sample();
    const tree = () => call<{ manuscript: { children: { children: { title: string; compile: boolean }[] }[] } }>('binder_tree');
    const id = b.findId('Cap Pos')!;
    const node = async () => JSON.stringify(await tree()).includes(`"title":"Cap Pos"`) && find(await tree(), id);
    const find = (t: unknown, wanted: string): { compile: boolean } => {
      const walk = (n: any): any => (n.id === wanted ? n : n.children?.map(walk).find(Boolean));
      return walk((t as any).manuscript);
    };
    expect(((await node()) as { compile: boolean }).compile).toBe(true);
    await call('doc_set_meta', { id, patch: { compile: false } });
    expect(((await node()) as { compile: boolean }).compile).toBe(false);
    const lines = b.disk()[Object.keys(b.disk()).find((k) => k.endsWith('Cap Pos.md'))!].split('\n');
    expect(lines[lines.indexOf('---', 1) - 1]).toBe('compile: false');
    await call('doc_set_meta', { id, patch: { compile: null } });
    expect(((await node()) as { compile: boolean }).compile).toBe(true);
    events.length = 0;
    b.externalMetaEdit(id, { compile: false });
    expect(events.map(([e]) => e)).toContain('kalem://external-change');
    expect(((await node()) as { compile: boolean }).compile).toBe(false);
  });

  it('a folder in the sample: the flag is the last line of _folder.yaml', async () => {
    const { b, call } = await sample();
    const id = b.findId('Chapter 1: The Last Ferry')!;
    await call('doc_set_meta', { id, patch: { compile: false } });
    const key = Object.keys(b.disk()).find((k) => k.includes('Chapter 1') && k.endsWith('_folder.yaml'))!;
    expect(b.disk()[key].trimEnd().split('\n').pop()).toBe('compile: false');
  });
});

interface TreeItem {
  id: string;
  title: string;
  folder?: boolean;
  compile?: boolean;
  type?: string;
  body?: string;
  trashed_from?: string;
  children?: TreeItem[];
}

function filesOfWalk(w: typeof fixture.walk): Record<string, string> {
  const files: Record<string, string> = { 'kalem.yaml': 'format: 1\nid: walkproj\ntitle: Walk\nlang: en\n' };
  const put = (items: TreeItem[], dir: string) => {
    for (const it of items) {
      if (it.folder) {
        const d = `${dir}/${it.title}`;
        const ids = (it.children ?? []).map((c) => c.id);
        files[`${d}/_folder.yaml`] = `id: ${it.id}\ntitle: ${it.title}\n${it.compile === false ? 'compile: false\n' : ''}order: [${ids.join(', ')}]\n`;
        put(it.children ?? [], d);
      } else {
        const front = [`id: ${it.id}`, `title: ${it.title}`, ...(it.type ? [`type: ${it.type}`] : []), ...(it.compile === false ? ['compile: false'] : [])];
        files[`${dir}/${it.title}.md`] = `---\n${front.join('\n')}\n---\n${it.body ?? ''}`;
      }
    }
  };
  put(w.tree as TreeItem[], 'manuscript');
  files['manuscript/_folder.yaml'] = `id: walkroot\ntitle: Manuscript\norder: [${w.tree.map((t) => t.id).join(', ')}]\n`;
  for (const t of w.trash as TreeItem[]) {
    files[`trash/${t.title}.md`] = `---\nid: ${t.id}\ntitle: ${t.title}\ntrashed_from: ${t.trashed_from}\n---\n${t.body ?? ''}`;
  }
  files['collections.yaml'] = w.collections.map((c) => `- { id: ${c.id}, name: ${c.name}, kind: ${c.kind}, items: [${c.items.join(', ')}] }\n`).join('');
  return files;
}

describe('mock compile: compile.json › walk', () => {
  it('has cases', () => expect(fixture.walk.cases.length).toBeGreaterThan(0));
  for (const c of fixture.walk.cases as { name: string; scope: CompilePreset['scope']; docs?: string[]; excluded?: number; error?: string }[]) {
    it(`walks: ${c.name}`, async () => {
      const { b, call } = await fromFiles(filesOfWalk(fixture.walk));
      const preset: CompilePreset = { ...defaultPreset('md'), scope: c.scope };
      const run = call<CompileResult>('compile', { preset, path: '/tmp/out/x.md' });
      if (c.error) {
        await expect(run).rejects.toMatchObject({ kind: c.error });
        return;
      }
      const result = await run;
      expect(b.compiled.at(-1)!.docIds).toEqual(c.docs);
      expect(result.docs).toBe(c.docs!.length);
      expect(result.excluded).toBe(c.excluded);
    });
  }
});

const progress = (events: [string, unknown][]) => events.filter(([e]) => e === COMPILE_PROGRESS).map(([, p]) => p as CompileProgress);

describe('mock compile: the command', () => {
  it('sends progress in order: reading 0..N, one writing, one done; the job counts up', async () => {
    const { b, call, events } = await sample();
    const preset = defaultPreset('pdf');
    const r1 = await call<CompileResult>('compile', { preset, path: '/home/writer/out/a.pdf' });
    const first = progress(events);
    const n = r1.docs;
    expect(n).toBeGreaterThan(2);
    expect(first.map((p) => p.stage)).toEqual([...Array(n + 1).fill('reading'), 'writing', 'done']);
    expect(first.slice(0, n + 1).map((p) => p.done)).toEqual(Array.from({ length: n + 1 }, (_, i) => i));
    expect(new Set(first.map((p) => p.job))).toEqual(new Set([1]));
    expect(first.every((p) => p.total === n)).toBe(true);
    events.length = 0;
    await call('compile', { preset, path: '/home/writer/out/b.pdf' });
    expect(new Set(progress(events).map((p) => p.job))).toEqual(new Set([2]));
    expect(b.compiled.map((c) => c.path)).toEqual(['/home/writer/out/a.pdf', '/home/writer/out/b.pdf']);
  });

  it('holds between reading and writing until released', async () => {
    const { b, call, events } = await sample();
    b.holdCompile(true);
    const run = call<CompileResult>('compile', { preset: defaultPreset('md'), path: '/home/writer/out/a.md' });
    let done = false;
    void run.then(() => (done = true));
    await new Promise((r) => setTimeout(r, 120));
    const stages = progress(events).map((p) => p.stage);
    expect(stages.at(-1)).toBe('reading');
    expect(stages).not.toContain('writing');
    expect(done).toBe(false);
    b.holdCompile(false);
    await run;
    expect(progress(events).map((p) => p.stage).slice(-2)).toEqual(['writing', 'done']);
  });

  it('holds at "reading n" and after the writing event when asked (each point once)', async () => {
    const { b, call, events } = await sample();
    b.holdCompile(true, 2);
    b.holdCompile(true, 'writing');
    const run = call<CompileResult>('compile', { preset: defaultPreset('md'), path: '/home/writer/out/a.md' });
    await new Promise((r) => setTimeout(r, 60));
    expect(progress(events).at(-1)).toMatchObject({ stage: 'reading', done: 2 });
    b.holdCompile(false);
    await new Promise((r) => setTimeout(r, 120));
    expect(progress(events).at(-1)).toMatchObject({ stage: 'writing' });
    b.holdCompile(false);
    await run;
    expect(progress(events).at(-1)).toMatchObject({ stage: 'done' });
    events.length = 0;
    await call('compile', { preset: defaultPreset('md'), path: '/home/writer/out/b.md' });
    expect(progress(events).at(-1)).toMatchObject({ stage: 'done' });
  });

  it('the path must be absolute and outside manuscript/, trash/, codex/, templates/; nothing is written', async () => {
    const { b, call } = await sample();
    const before = b.disk();
    const preset = defaultPreset('md');
    await expect(call('compile', { preset, path: 'out.md' })).rejects.toMatchObject({ kind: 'invalid' });
    for (const d of ['manuscript', 'trash', 'codex', 'templates']) {
      await expect(call('compile', { preset, path: `${SAMPLE_ROOT}/${d}/x.md` })).rejects.toMatchObject({ kind: 'invalid' });
      await expect(call('compile', { preset, path: `${SAMPLE_ROOT.toUpperCase()}\\${d}\\deep\\x.md` })).rejects.toMatchObject({ kind: 'invalid' });
      await expect(call('compile', { preset, path: `${SAMPLE_ROOT}/nowhere/../${d}/x.md` })).rejects.toMatchObject({ kind: 'invalid' });
      await expect(call('compile', { preset, path: `${SAMPLE_ROOT}/./${d}/./x.md` })).rejects.toMatchObject({ kind: 'invalid' });
    }
    expect((await call<CompileResult>('compile', { preset, path: `${SAMPLE_ROOT}/out.pdf` })).path).toBe(`${SAMPLE_ROOT}/out.pdf`);
    expect((await call<CompileResult>('compile', { preset, path: 'C:\\Users\\kai\\out.md' })).format).toBe('md');
    expect(b.disk()).toEqual(before);
  });

  it('counts: compile leaves legacy VN docs out; md bytes are UTF-8 of the text; others are deterministic; warnings', async () => {
    const { b, call } = await sample();
    b.externalMetaEdit(b.findId('Kai Returns')!, { type: 'vn' });
    const r = await call<CompileResult>('compile', { preset: { ...defaultPreset('md'), front_matter: false }, path: '/o/a.md' });
    const ids = b.compiled[0].docIds;
    const bodies = ids.map((id) => (b.disk() && b.open!.nodes.get(id)!.body));
    expect(r.excluded).toBe(1);
    expect(r.bytes).toBe(new TextEncoder().encode(bodies.join('\n')).length);
    expect(r.pages).toBeNull();
    const pdf = await call<CompileResult>('compile', { preset: defaultPreset('pdf'), path: '/o/a.pdf' });
    expect(pdf.pages).toBeGreaterThanOrEqual(2);
    expect(pdf.bytes).toBeGreaterThan(1024);
    expect(pdf.warnings).toEqual([]);
    const garamond = await call<CompileResult>('compile', { preset: { ...defaultPreset('pdf'), font: 'EB Garamond' }, path: '/o/b.pdf' });
    expect(garamond.warnings).toEqual([{ kind: 'font_missing', font: 'EB Garamond' }]);
    const mdGaramond = await call<CompileResult>('compile', { preset: { ...defaultPreset('md'), font: 'EB Garamond' }, path: '/o/c.md' });
    expect(mdGaramond.warnings).toEqual([]);
    const charter = await call<CompileResult>('compile', { preset: { ...defaultPreset('epub'), font: 'Bitstream Charter' }, path: '/o/d.epub' });
    expect(charter.warnings).toEqual([]);
  });

  it('a project with nothing to compile is invalid; images skipped are counted', async () => {
    const s = await fromFiles({
      'kalem.yaml': 'format: 1\nid: nothing\ntitle: N\nlang: en\n',
      'manuscript/A.md': '---\nid: aaaa0001\ntitle: A\ncompile: false\n---\nText.\n',
      'manuscript/B.md': '---\nid: bbbb0001\ntitle: B\n---\nText ![a](x.png) and ![b](y.png).\n',
    });
    const pdf = await s.call<CompileResult>('compile', { preset: defaultPreset('pdf'), path: '/o/a.pdf' });
    expect(pdf.warnings).toEqual([{ kind: 'images_skipped', count: 2 }]);
    await s.call('doc_set_meta', { id: 'bbbb0001', patch: { compile: false } });
    await expect(s.call('compile', { preset: defaultPreset('md'), path: '/o/a.md' })).rejects.toMatchObject({ kind: 'invalid', message: 'nothing to compile' });
  });

  it('compile_reveal: a path compile produced is revealed; any other is not_found; no project needed', async () => {
    const { b, call } = await sample();
    await call('compile', { preset: defaultPreset('md'), path: '/o/a.md' });
    expect(await call('compile_reveal', { path: '/o/a.md' })).toBeNull();
    await expect(call('compile_reveal', { path: '/o/none.md' })).rejects.toMatchObject({ kind: 'not_found' });
    expect(b.revealed).toEqual(['/o/a.md']);
    const idle = setup();
    await expect(idle.call('compile_reveal', { path: '/o/a.md' })).rejects.toMatchObject({ kind: 'not_found' });
  });
});

describe('mock compile: M6a comments and suggestions keys (own cases beside compile.json)', () => {
  const YAML = fixture.set[0].yaml;
  const first = fixture.set[0].config as CompileConfig;
  const docxLine = (yaml: string) => yaml.split('\n').find((l) => l.startsWith('  docx: '))!;

  it('are written after page_numbers only when not the default: one changed line', async () => {
    const written = writeCompileConfig(YAML, first);
    const cfg = structuredClone(first);
    const docx = cfg.presets.find((p) => p.format === 'docx')!;
    docx.comments = 'keep';
    docx.suggestions = 'marked';
    const next = writeCompileConfig(written, cfg);
    const a = written.split('\n');
    const b = next.split('\n');
    expect(b.filter((l) => !a.includes(l))).toHaveLength(1);
    expect(docxLine(next)).toMatch(/page_numbers: (true|false), comments: keep, suggestions: marked \}$/);
    expect(readCompileConfig(next)).toEqual(cfg);
    docx.comments = 'drop';
    docx.suggestions = 'accept';
    expect(writeCompileConfig(next, cfg)).toBe(written);
    expect(docxLine(written)).not.toContain('comments');
  });

  it('reject and an unknown value: reject is kept, an unknown one reads as the default', () => {
    const cfg = structuredClone(first);
    cfg.presets[1].suggestions = 'reject';
    const out = writeCompileConfig(writeCompileConfig(YAML, first), cfg);
    expect(out).toContain('suggestions: reject');
    const odd = out.replace('suggestions: reject', 'suggestions: sometimes, comments: loud');
    const read = readCompileConfig(odd);
    expect(read.presets[1].suggestions).toBe('accept');
    expect(read.presets[1].comments).toBe('drop');
  });

  it('an unchanged config writes nothing and unknown keys after the new ones stay', async () => {
    const { b, call } = await fromFiles({ 'kalem.yaml': writeCompileConfig(YAML, first) });
    const before = b.disk()['kalem.yaml'];
    await call('compile_config_set', { config: first });
    expect(b.disk()['kalem.yaml']).toBe(before);
    const cfg = structuredClone(first);
    cfg.presets[2].comments = 'keep';
    const withExtra = before.replace(/(  docx: \{.*) \}/, '$1, tweak: 3 }');
    const out = writeCompileConfig(withExtra, cfg);
    expect(docxLine(out)).toMatch(/comments: keep, tweak: 3 \}$/);
  });

  it('round-trips EPUB cover, description, series, and series_number and protects cover in assetRefs', async () => {
    const { b, call } = await fromFiles({ 'kalem.yaml': writeCompileConfig(YAML, first) });
    const added = await call<{ asset: { path: string; refs: number } }>('asset_add', {
      name: 'cover.png',
      data: 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+a8b8AAAAASUVORK5CYII=',
    });
    const cfg = structuredClone(first);
    cfg.cover = added.asset.path;
    cfg.description = 'A quiet ferry story.';
    cfg.series = 'Harbour Cycle';
    cfg.series_number = '1.5';
    const back = await call<CompileConfig>('compile_config_set', { config: cfg });
    expect(back).toEqual(cfg);
    expect(readCompileConfig(b.disk()['kalem.yaml'])).toEqual(cfg);
    const list = await call<{ path: string; refs: number }[]>('assets_list');
    expect(list.find((a) => a.path === added.asset.path)?.refs).toBe(1);

    const bad = structuredClone(cfg);
    bad.series_number = 'Book 1';
    await expect(call('compile_config_set', { config: bad })).rejects.toMatchObject({ kind: 'invalid' });

    const badCover = structuredClone(cfg);
    badCover.cover = '../outside.png';
    await expect(call('compile_config_set', { config: badCover })).rejects.toMatchObject({ kind: 'invalid' });

    const preExisting = `${writeCompileConfig(YAML, first)}cover: art/cover.pdf\ndescription: "Line one.\\n\\nLine two."\n`;
    const { call: call2 } = await fromFiles({ 'kalem.yaml': preExisting });
    const loaded = await call2<CompileConfig>('compile_config');
    expect(loaded.cover).toBe('art/cover.pdf');
    expect(loaded.description).toBe('Line one.\n\nLine two.');
    loaded.last = 'pdf';
    const saved = await call2<CompileConfig>('compile_config_set', { config: loaded });
    expect(saved.cover).toBe('art/cover.pdf');
    expect(saved.description).toBe('Line one.\n\nLine two.');
  });
});
