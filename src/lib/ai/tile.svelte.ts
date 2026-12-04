import type { AiTasks } from './tasks.svelte';

export const panelRef = $state<{ tasks: AiTasks | null }>({ tasks: null });
