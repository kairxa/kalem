import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { clearMocks } from '@tauri-apps/api/mocks';
import { emit } from '@tauri-apps/api/event';
import { TestBackend } from '../test/mock-adapter';
import { assets } from './assets.svelte';
import { connectBackend } from './backend';
import { project } from './project.svelte';

let fake: TestBackend;
beforeEach(() => {
  fake = new TestBackend().install();
  assets.reset();
});
afterEach(() => {
  clearMocks();
});

describe('assets store', () => {
  it('loads the list on project open (sorted), clears it on close', async () => {
    fake.addAsset('_assets/b-000000000002.png', 64, 48);
    fake.addAsset('_assets/a-000000000001.jpg', 1600, 900);
    await project.open('/home/me/lantern');
    await new Promise((r) => setTimeout(r, 0));
    expect(assets.list.map((a) => a.path)).toEqual(['_assets/a-000000000001.jpg', '_assets/b-000000000002.png']);
    expect(assets.has('_assets/b-000000000002.png')).toBe(true);
    expect(assets.get('_assets/a-000000000001.jpg')).toMatchObject({ width: 1600, height: 900 });
    const v = assets.version;
    await project.close();
    expect(assets.list).toEqual([]);
    expect(assets.has('_assets/b-000000000002.png')).toBe(false);
    expect(assets.version).toBeGreaterThan(v);
  });

  it('ASSETS_CHANGED replaces the list; upsert adds one (and nothing changes for the same file)', async () => {
    const off = await connectBackend();
    try {
      await emit('kalem://assets-changed', [{ path: '_assets/x-000000000001.png', bytes: 10, width: 4, height: 3, format: 'png', refs: 1 }]);
      expect(assets.list.map((a) => a.path)).toEqual(['_assets/x-000000000001.png']);
      const v = assets.version;
      assets.upsert({ path: '_assets/x-000000000001.png', bytes: 10, width: 4, height: 3, format: 'png', refs: 2 });
      expect(assets.version).toBe(v);
      assets.upsert({ path: '_assets/a-000000000002.png', bytes: 10, width: 4, height: 3, format: 'png', refs: 1 });
      expect(assets.list.map((a) => a.path)).toEqual(['_assets/a-000000000002.png', '_assets/x-000000000001.png']);
      expect(assets.version).toBe(v + 1);
    } finally {
      off();
    }
  });

  it('a failed assets_list is quiet (the images show as missing)', async () => {
    fake.m5bFail.set('assets_list', { kind: 'io', message: 'nope' });
    await assets.load();
    expect(assets.list).toEqual([]);
  });

  it('a list read for a project that closed meanwhile is dropped', async () => {
    fake.addAsset('_assets/a-000000000001.png');
    const loading = assets.load();
    assets.reset();
    await loading;
    expect(assets.list).toEqual([]);
  });
});
