import { t } from '../../i18n';
import { isMobileOs, usesMacShortcuts } from '../../platform';
import { mobile } from '../../mobile/hooks.svelte';
import { binder } from '../../stores/binder.svelte';
import { chapterFlow } from '../../stores/chapterFlow.svelte';
import { craftLenses } from '../../stores/craftLenses.svelte';
import { cuttings } from '../../stores/cuttings.svelte';
import { editorialModals } from '../../stores/editorialModals.svelte';
import { editorSession } from '../../stores/editorSession.svelte';
import { project } from '../../stores/project.svelte';
import { confirmAndExportBackup } from '../../stores/projectBackup';
import { readAloud } from '../../stores/readAloud.svelte';
import { sceneFind } from '../../stores/sceneFind.svelte';
import { sceneOps } from '../../stores/sceneOps.svelte';
import { series } from '../../stores/series.svelte';
import { ui } from '../../stores/ui.svelte';
import type { MenuAction, MenuChoice, MenuItem } from '../binder/RowMenu.svelte';

function modKey(letter: string): { keys: string; ariaKeys: string } {
  const mac = usesMacShortcuts();
  return {
    keys: mac ? `⌘${letter}` : `Ctrl ${letter}`,
    ariaKeys: mac ? `Meta+${letter}` : `Control+${letter}`,
  };
}

export function resolveWebCopyScope(): { kind: 'scene' | 'folder'; id: string } | null {
  if (!binder.tree) return null;
  if (ui.view === 'write' && editorSession.activeId && !chapterFlow.open) {
    const hit = binder.find(editorSession.activeId);
    const liveProse =
      !!hit && !hit.inTrash && hit.node.kind === 'doc' && hit.node.doc_type !== 'comic' && hit.node.doc_type !== 'vn';
    if (liveProse) return { kind: 'scene', id: editorSession.activeId };
  }
  return { kind: 'folder', id: binder.tree.manuscript.id };
}

function appendSection(out: MenuItem[], id: string, heading: string, items: MenuItem[]): void {
  if (items.length === 0) return;
  out.push({ kind: 'heading', id: `head-${id}`, label: heading, separator: out.length > 0 });
  out.push(...items);
}

function sceneSectionItems(): MenuItem[] {
  const out: MenuItem[] = [];
  const inLiveEditor = ui.view === 'write' && !!editorSession.activeId && !ui.comicFullMode && !chapterFlow.open;
  if (inLiveEditor) {
    out.push({
      id: 'scene-find',
      label: t('sceneFind.label'),
      testid: 'project-scene-find',
      ...modKey('F'),
      run: () => sceneFind.openBar({ replace: false }),
    });
    if (craftLenses.activeDocIsProse) {
      out.push({
        id: 'reread-lenses',
        label: t('lenses.title'),
        testid: 'project-reread-lenses',
        run: () => {
          ui.veilPopoverOpen = false;
          ui.sprintPopoverOpen = false;
          ui.lensPopoverOpen = true;
        },
      });
    }
    const activeHit = binder.find(editorSession.activeId!);
    const isLiveProseScene = Boolean(
      activeHit &&
        !activeHit.inTrash &&
        activeHit.node.kind === 'doc' &&
        (!activeHit.node.doc_type || activeHit.node.doc_type === 'prose'),
    );
    if (isLiveProseScene) {
      out.push({
        id: 'split-scene',
        label: t('sceneOps.splitCommand'),
        testid: 'project-split-scene',
        run: () => sceneOps.openSplitModal(),
      });
      if (!isMobileOs()) {
        out.push({
          id: 'read-aloud',
          label: t('readAloud.action'),
          testid: 'project-read-aloud',
          run: () => void readAloud.startFromEditor(false),
        });
      }
    }
  }
  if (binder.tree) {
    out.push(
      {
        id: 'cuttings',
        label: t('cuttings.title'),
        testid: 'project-cuttings',
        run: () => {
          if (ui.view !== 'write') ui.view = 'write';
          cuttings.toggle();
        },
      },
      {
        id: 'chapter-flow',
        label: t('chapterFlow.action'),
        testid: 'project-chapter-flow',
        run: () => {
          if (ui.view !== 'write') ui.view = 'write';
          void chapterFlow.openForActiveScene();
        },
      },
    );
  }
  return out;
}

function editorialSectionItems(): MenuItem[] {
  const out: MenuItem[] = [];
  if (binder.tree) {
    out.push({
      id: 'web-copy',
      label: t('webCopy.menu'),
      testid: 'project-web-copy',
      run: () => {
        const scope = resolveWebCopyScope();
        if (scope) editorialModals.openWebCopy(scope);
      },
    });
  }
  if (!isMobileOs() && project.info && !project.busy) {
    out.push({
      id: 'docx-review',
      label: t('docxReview.menu'),
      testid: 'project-docx-review',
      run: () => editorialModals.openDocxReview(),
    });
  }
  return out;
}

function seriesSectionItems(): MenuItem[] {
  const out: MenuItem[] = [
    { id: 'series', label: t('series.menu'), testid: 'project-series', run: () => series.openModal() },
  ];
  const siblings = series.siblingBooks.filter((b) => b.status === 'available');
  if (siblings.length >= 3) {
    const choices: MenuChoice[] = siblings.map((b) => ({
      id: b.project_id,
      label: b.book_number ? `${b.book_number}. ${b.title}` : b.title,
      checked: false,
      action: true,
      run: () => void project.open(b.path),
    }));
    out.push({
      kind: 'group',
      id: 'series-books',
      label: t('series.switchBook'),
      value: String(siblings.length),
      choices,
    });
  } else {
    for (const b of siblings) {
      out.push({
        id: `series-book-${b.project_id}`,
        label: b.book_number ? `${b.book_number}. ${b.title}` : b.title,
        testid: `project-series-book-${b.project_id}`,
        run: () => void project.open(b.path),
      });
    }
  }
  return out;
}

export function buildProjectMenuItems(onswitcher?: () => void): MenuItem[] {
  const out: MenuItem[] = [];
  if (onswitcher && !mobile.isCompact) {
    const item: MenuAction = {
      id: 'switcher',
      label: t('switcher.menu'),
      testid: 'project-switcher',
      ...modKey('P'),
      run: () => onswitcher(),
    };
    out.push(item);
  }
  appendSection(out, 'scene', t('titlebar.sectionScene'), sceneSectionItems());
  appendSection(out, 'editorial', t('titlebar.sectionEditorial'), editorialSectionItems());
  appendSection(out, 'series', t('series.short'), seriesSectionItems());
  appendSection(out, 'book', t('titlebar.sectionBook'), [
    {
      id: 'backup-save',
      label: t('backup.save'),
      testid: 'project-backup-save',
      disabled: project.busy,
      run: () => confirmAndExportBackup(() => project.exportBackup()),
    },
    { id: 'close', label: t('project.close'), testid: 'project-close', run: () => void project.close() },
  ]);
  return out;
}
