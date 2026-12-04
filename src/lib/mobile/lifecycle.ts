import { ipc } from '../ipc';
import { flushDrafts } from '../stores/backend';
import { editorSession } from '../stores/editorSession.svelte';
import { project } from '../stores/project.svelte';
import { settings } from '../stores/settings.svelte';

export function installHideFlush(): () => void {
  let flushedSinceVisible = false;
  let pending = false;
  let inFlight: Promise<void> | null = null;

  const runHideFlush = (): void => {
    if (flushedSinceVisible) return;
    if (inFlight) {
      pending = true;
      return;
    }
    flushedSinceVisible = true;
    inFlight = (async () => {
      try {
        await flushDrafts();
        await editorSession.flushAll({ force: true });
        await settings.flush();
        if (project.info) {
          await ipc.projectFlush();
        }
      } catch (e) {
        console.warn('[kalem] hide flush failed', e);
      } finally {
        inFlight = null;
        if (pending) {
          pending = false;
          flushedSinceVisible = false;
          runHideFlush();
        }
      }
    })();
  };

  const onVisibilityChange = (): void => {
    if (document.visibilityState === 'hidden') {
      runHideFlush();
    } else {
      flushedSinceVisible = false;
    }
  };

  const onPageHide = (): void => {
    runHideFlush();
  };

  const onPageShow = (): void => {
    flushedSinceVisible = false;
  };

  document.addEventListener('visibilitychange', onVisibilityChange);
  window.addEventListener('pagehide', onPageHide);
  window.addEventListener('pageshow', onPageShow);

  return () => {
    document.removeEventListener('visibilitychange', onVisibilityChange);
    window.removeEventListener('pagehide', onPageHide);
    window.removeEventListener('pageshow', onPageShow);
  };
}
