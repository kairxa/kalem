import { t } from '../../i18n';
import type { BinderNode } from '../../ipc';
import { mobile } from '../../mobile/hooks.svelte';
import { binder } from '../../stores/binder.svelte';
import { chapterFlow } from '../../stores/chapterFlow.svelte';
import { editorialModals } from '../../stores/editorialModals.svelte';
import { keepBeside } from '../../stores/keepBeside.svelte';
import { publishHooks } from '../../publish/hooks';
import { sceneOps } from '../../stores/sceneOps.svelte';
import { settings } from '../../stores/settings.svelte';
import { ui } from '../../stores/ui.svelte';
import type { MenuItem } from './RowMenu.svelte';

interface BinderRowLike {
  node: BinderNode;
  depth: number;
}

export interface BuildBinderMenuArgs {
  row: BinderRowLike;
  comicBook: boolean;
  leftByFolder: Set<string>;
  tagGroup: (id: string, kind: 'status' | 'label', current: string | null) => MenuItem;
  collectionGroup: (id: string) => MenuItem;
  fileMatchesTitle: (node: BinderNode) => boolean;
  onopen?: (id: string) => void;
  onTrash: (row: BinderRowLike) => void;
}

function craftRowItems(node: BinderNode, id: string): MenuItem[] {
  if (node.kind === 'folder') {
    return [
      {
        id: 'read-chapter',
        label: t('chapterFlow.action'),
        testid: 'binder-read-chapter',
        run: () => {
          if (mobile.isCompact) mobile.closeContents();
          ui.view = 'write';
          void chapterFlow.openFor(id);
        },
      },
    ];
  }
  if (node.doc_type && node.doc_type !== 'prose') return [];
  const siblings = binder.find(id)?.parent?.children ?? [];
  const idx = siblings.findIndex((c) => c.id === id);
  const next = idx >= 0 ? siblings[idx + 1] : undefined;
  if (!next || next.kind !== 'doc' || (next.doc_type && next.doc_type !== 'prose')) return [];
  return [
    {
      id: 'merge-next',
      label: t('sceneOps.mergeWithNext'),
      testid: 'binder-merge-next',
      run: () => {
        if (mobile.isCompact) mobile.closeContents();
        void sceneOps.openMergeWithNext(id);
      },
    },
  ];
}

function createOrTemplateItems(node: BinderNode, id: string, comicBook: boolean, onopen?: (id: string) => void): MenuItem[] {
  if (node.kind !== 'folder') {
    return [{ id: 'save-template', label: t('binder.saveTemplate'), run: () => void binder.saveTemplate(id) }];
  }
  return [
    { id: 'new-scene', label: comicBook ? t('binder.newComicChapter') : t('binder.newScene'), run: () => void binder.create('doc', { parent: id, onopen }) },
    {
      id: comicBook ? 'new-prose-scene' : 'new-comic-chapter',
      testid: comicBook ? 'menu-new-prose-scene' : 'menu-new-comic-chapter',
      label: comicBook ? t('binder.newProseScene') : t('binder.newComicChapter'),
      run: () => void binder.create('doc', { docType: comicBook ? 'prose' : 'comic', parent: id, onopen }),
    },
    { id: 'new-from-template', testid: 'menu-new-from-template', label: t('template.newScene'), run: () => (ui.templatePicker = { for: 'scene', parent: id }) },
  ];
}

export function buildBinderMenuItems(args: BuildBinderMenuArgs): MenuItem[] {
  const { row, comicBook, leftByFolder, tagGroup, collectionGroup, fileMatchesTitle, onopen, onTrash } = args;
  const id = row.node.id;
  const items: MenuItem[] = [];
  if (row.node.kind === 'doc') items.push(tagGroup(id, 'status', row.node.status));
  items.push(tagGroup(id, 'label', row.node.label));
  if (row.node.kind === 'doc') items.push(collectionGroup(id));
  const included = row.node.compile !== false;
  const byFolder = leftByFolder.has(id);
  items.push({
    id: 'compile',
    label: t('binder.compileInclude'),
    checked: included && !byFolder,
    disabled: byFolder,
    note: byFolder ? t('binder.compileByFolder') : undefined,
    run: () => void binder.setCompile(id, !included),
  });
  if (row.node.kind === 'doc' && !mobile.isCompact) {
    items.push({
      id: 'keep-beside',
      label: t('keepBeside.action'),
      testid: 'binder-keep-beside',
      run: () => keepBeside.pinScene(id, { fromRoom: true }),
    });
  }
  items.push(...craftRowItems(row.node, id));
  const supportsWebCopy = row.node.kind === 'folder' || (row.node.doc_type !== 'comic' && row.node.doc_type !== 'vn');
  if (supportsWebCopy) {
    items.push({
      id: 'web-copy',
      label: t('webCopy.menu'),
      testid: 'binder-web-copy',
      run: () => {
        if (mobile.isCompact) mobile.closeContents();
        editorialModals.openWebCopy(row.node.kind === 'folder' ? { kind: 'folder', id } : { kind: 'scene', id });
      },
    });
  }
  items.push({ id: 'rename', label: t('binder.rename'), run: () => binder.startRename(id) });
  items.push(...createOrTemplateItems(row.node, id, comicBook, onopen));
  if ((row.node.kind === 'folder' || !settings.fileNamesFollowTitles) && !fileMatchesTitle(row.node)) {
    items.push({ id: 'rename-file', label: t('binder.renameFile'), run: () => void binder.renameFile(id) });
  }
  items.push(...publishHooks.binderMenuItems(row.node));
  items.push({
    id: 'trash',
    label: t('binder.moveToTrash'),
    run: () => onTrash(row),
    danger: true,
    separator: true,
  });
  return items;
}
