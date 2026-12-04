import { open as pluginOpen, save as pluginSave, type OpenDialogOptions, type SaveDialogOptions } from '@tauri-apps/plugin-dialog';

import { ipc } from './index';

async function showPointer(): Promise<void> {
  try {
    await ipc.pointerShow();
  } catch (e) {
    console.warn('[kalem] pointer_show failed; opening the dialog anyway', e);
  }
}

export async function open<T extends OpenDialogOptions>(options?: T): ReturnType<typeof pluginOpen<T>> {
  await showPointer();
  return pluginOpen(options);
}

export async function save(options?: SaveDialogOptions): Promise<string | null> {
  await showPointer();
  return pluginSave(options);
}
