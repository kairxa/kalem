import type { ProjectInfo } from '../../ipc';
import { project } from '../../stores/project.svelte';

export function openProject(id = 'p1', title = 'Lanterns'): void {
  project.info = { id, title, root: `/home/me/${title}` } as ProjectInfo;
}

export function closeProject(): void {
  project.info = null;
}
