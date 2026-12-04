import { describe, expect, it } from 'vitest';
import { MockBackend } from './mock-backend';
import { MOCK_RESOURCES } from './mock-resources';
import type { BoardData, BoardInfo, CodexEntry } from '../lib/ipc';

describe('MockBackend: extended family links & JSON Canvas boards', () => {
  it('links extended kinship relations with single authority and unlinks legacy mirrors cleanly', async () => {
    const mock = new MockBackend(undefined, undefined, { resources: MOCK_RESOURCES });
    await mock.handle('project_open', { path: '/home/writer/kalem-projects/Kapal Lentera' });
    const a = (await mock.handle('codex_create', { kind: 'character', title: 'Sumi', aliases: [], template: '' })) as { id: string };
    const b = (await mock.handle('codex_create', { kind: 'character', title: 'Riku', aliases: [], template: '' })) as { id: string };
    const c = (await mock.handle('codex_create', { kind: 'character', title: 'Hana', aliases: [], template: '' })) as { id: string };

    const afterCousin = (await mock.handle('codex_family_link', {
      fromId: a.id,
      relation: 'cousin',
      ofId: b.id,
    })) as CodexEntry[];
    expect(afterCousin.find((e) => e.id === a.id)?.family).toContainEqual({ relation: 'cousin', of: b.id });
    expect(afterCousin.find((e) => e.id === b.id)?.family).toEqual([]);

    const dedup = (await mock.handle('codex_family_link', {
      fromId: b.id,
      relation: 'cousin',
      ofId: a.id,
    })) as CodexEntry[];
    expect(dedup.find((e) => e.id === b.id)?.family).toEqual([]);

    await mock.handle('codex_family_link', { fromId: c.id, relation: 'aunt', ofId: a.id });
    const afterUnlink = (await mock.handle('codex_family_unlink', {
      aId: a.id,
      bId: c.id,
      relation: 'nibling',
    })) as CodexEntry[];
    expect(afterUnlink.find((e) => e.id === c.id)?.family).toEqual([]);
  });

  it('creates, lists, saves with revision guard, renames, and deletes JSON Canvas boards', async () => {
    const mock = new MockBackend();
    await mock.handle('project_open', { path: '/home/writer/kalem-projects/Kapal Lentera' });
    expect(await mock.handle('board_list', {})).toEqual([]);

    const created = (await mock.handle('board_create', {
      name: 'Main Web',
      nodes: [
        {
          id: 'n1',
          type: 'file',
          x: 100,
          y: 120,
          width: 220,
          height: 88,
          file: 'codex/characters/Mara Kisaragi.md',
          kalemId: 'mara0001',
        },
      ],
      edges: [
        {
          id: 'e1',
          fromNode: 'n1',
          toNode: 'n2',
          label: 'owes a favor',
          kalemKind: 'tension',
        },
      ],
    })) as BoardData;

    expect(created.info.id).toBe('Main Web');
    expect(created.info.path).toBe('codex/boards/Main Web.canvas');
    expect(mock.disk()['codex/boards/Main Web.canvas']).toContain('"kalemId":"mara0001"');

    await expect(
      mock.handle('board_save', {
        id: 'Main Web',
        nodes: created.nodes,
        edges: created.edges,
        expectedRev: 'wrong-rev',
      }),
    ).rejects.toMatchObject({ kind: 'conflict' });

    const saved = (await mock.handle('board_save', {
      id: 'Main Web',
      nodes: [{ ...created.nodes[0], x: 260 }],
      edges: created.edges,
      expectedRev: created.info.rev,
    })) as BoardData;
    expect(saved.nodes[0].x).toBe(260);
    expect(saved.info.rev).not.toBe(created.info.rev);

    const renamed = (await mock.handle('board_rename', { id: 'Main Web', name: 'Harbor Web' })) as BoardInfo;
    expect(renamed.id).toBe('Harbor Web');
    expect((await mock.handle('board_list', {})) as BoardInfo[]).toHaveLength(1);

    await mock.handle('board_delete', { id: 'Harbor Web' });
    expect(await mock.handle('board_list', {})).toEqual([]);
  });
});
