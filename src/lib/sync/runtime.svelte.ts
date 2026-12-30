import { type Component, untrack } from 'svelte';

import { t } from '../i18n';
import { isoOfDate } from '../i18n/dates';
import { sync } from '../ipc/sync';
import type { SyncHint } from '../ipc/types/SyncHint';
import { registerReportSyncStates } from '../report/syncStates';
import { editorSession } from '../stores/editorSession.svelte';
import { project } from '../stores/project.svelte';
import { registerSyncPendingProbe } from '../stores/sketchFlush';
import { ui } from '../stores/ui.svelte';
import { later } from '../timers';
import SyncBanner from './components/SyncBanner.svelte';
import SyncPill from './components/SyncPill.svelte';
import { askJobs } from './askJobs.svelte';
import { bookJobs } from './bookJobs.svelte';
import { toastNotices } from './derive';
import { focusKitGate } from './focus';
import { startHints, type HintCalls, type WatchScene } from './hints';
import { ts } from './i18n';
import { kitGateFocus } from './kitGateFocus';
import { startOpenNotices } from './openNotices.svelte';
import { serviceNotices } from './notices.svelte';
import { SyncStateHistory } from './reportStates';
import { syncStatus } from './status.svelte';
import { openBookBinding } from './storage';

type RuntimeShell = {
  pill: Component | null;
  banner: Component<{ inert: boolean; hidden: boolean }> | null;
  onlineHistoryBound: boolean;
};

let started = false;
let activeShell: RuntimeShell | null = null;
let stopBoundWatch: (() => void) | null = null;
let stopHints: (() => void) | null = null;
let stopToastWatch: (() => void) | null = null;
let stopSceneWatch: (() => void) | null = null;
let stopNotices: (() => void) | null = null;
let stopOpenNotices: (() => void) | null = null;
let stopAsks: (() => void) | null = null;
let stopQuestionWatch: (() => void) | null = null;
let stopKitWatch: (() => void) | null = null;
let stopReportStates: (() => void) | null = null;
let stopReportStatesUnreg: (() => void) | null = null;
let stopSketchSyncProbe: (() => void) | null = null;
const reportStateHistory = new SyncStateHistory();

const KIT_TOAST_KEY = 'sync-kit-reoffer';
const QUESTION_TOAST_KEY = 'sync-question';
const NOTICE_LIVE_RETRY_MS = 3_600_000;

const calls: HintCalls = {
  hint: (hint: SyncHint) => void sync.syncHint(hint).catch((e: unknown) => console.warn('[kalem] sync_hint', e)),
  focus: () => void sync.syncFocus().catch((e: unknown) => console.warn('[kalem] sync_focus', e)),
};

const watchScene: WatchScene = (cb) => {
  let last: string | null | undefined;
  stopSceneWatch?.();
  stopSceneWatch = $effect.root(() => {
    $effect(() => {
      const id = editorSession.activeId;
      if (last === undefined) {
        last = id;
        return;
      }
      if (id !== last) {
        last = id;
        untrack(() => cb(id));
      }
    });
  });
  return () => stopSceneWatch?.();
};

function watchOnlineHistoryBound(shell: RuntimeShell): () => void {
  return $effect.root(() => {
    $effect(() => {
      const snap = syncStatus.snapshot;
      const instance = project.openContext?.instance ?? null;
      shell.onlineHistoryBound = Boolean(
        snap?.account && snap.book && openBookBinding(snap.book, instance) !== null,
      );
    });
  });
}

export function start(shell: RuntimeShell): void {
  if (started) return;
  started = true;
  activeShell = shell;
  shell.pill = SyncPill;
  shell.banner = SyncBanner;
  stopBoundWatch = watchOnlineHistoryBound(shell);
  stopNotices = $effect.root(() => {
    const signedIn = $derived(!!syncStatus.snapshot?.account);
    $effect(() => {
      void syncStatus.accountEpoch;
      if (!signedIn) {
        serviceNotices.reset();
        return;
      }
      let cancelDay: (() => void) | undefined;
      let cancelLiveRetry: (() => void) | undefined;
      function updateDay() {
        cancelDay?.();
        const now = new Date();
        serviceNotices.today = isoOfDate(now);
        const next = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1);
        cancelDay = later('sync.noticeDay', next.getTime() - now.getTime(), updateDay);
      }
      function refreshNotices() {
        updateDay();
        void serviceNotices.load();
      }
      untrack(refreshNotices);
      let lastLiveRev: string | null = untrack(() => syncStatus.snapshot?.notices_rev ?? null);
      $effect(() => {
        const liveRev = syncStatus.snapshot?.notices_rev ?? null;
        const loadedRev = serviceNotices.rev;
        const loading = serviceNotices.loading;
        if (!liveRev || liveRev === loadedRev) {
          cancelLiveRetry?.();
          cancelLiveRetry = undefined;
          return;
        }
        if (loading) return;
        if (liveRev !== lastLiveRev) {
          cancelLiveRetry?.();
          cancelLiveRetry = undefined;
          lastLiveRev = liveRev;
          untrack(refreshNotices);
          return;
        }
        if (!cancelLiveRetry) {
          cancelLiveRetry = later('sync.noticeLiveRetry', NOTICE_LIVE_RETRY_MS, () => {
            cancelLiveRetry = undefined;
            if (syncStatus.snapshot?.notices_rev === liveRev && serviceNotices.rev !== liveRev) {
              refreshNotices();
            }
          });
        }
      });
      window.addEventListener('focus', refreshNotices);
      document.addEventListener('visibilitychange', updateDay);
      return () => {
        window.removeEventListener('focus', refreshNotices);
        document.removeEventListener('visibilitychange', updateDay);
        cancelDay?.();
        cancelLiveRetry?.();
        serviceNotices.reset();
      };
    });
  });
  stopAsks = askJobs.start();
  stopOpenNotices = startOpenNotices();
  reportStateHistory.clear();
  stopReportStatesUnreg = registerReportSyncStates(() => reportStateHistory.read());
  stopReportStates = $effect.root(() => {
    $effect(() => {
      reportStateHistory.record(syncStatus.snapshot);
    });
  });
  void syncStatus.start();
  stopSketchSyncProbe = registerSyncPendingProbe(() => {
    const snap = syncStatus.snapshot;
    if (!snap || snap.run.kind !== 'running') return false;
    if (snap.fetch.kind === 'fetching') return true;
    return Boolean(snap.book && (snap.book.stage !== 'idle' || snap.book.local_pending));
  });
  stopHints = startHints(calls, watchScene);
  const toasted = new Set<string>();
  stopToastWatch = $effect.root(() => {
    $effect(() => {
      const standing = toastNotices(syncStatus.snapshot?.book ?? null);
      const keys = new Set(standing.map((n) => n.key));
      for (const key of [...toasted]) if (!keys.has(key)) toasted.delete(key);
      for (const n of standing) {
        if (toasted.has(n.key)) continue;
        toasted.add(n.key);
        untrack(() =>
          ui.toast(ts(n.line, n.vars), 'info', {
            key: n.key,
            ms: 0,
            action: { label: t('help.showMe'), run: () => ui.openSettings?.('sync') },
          }),
        );
      }
    });
  });
  stopQuestionWatch = $effect.root(() => {
    const join = $derived(syncStatus.snapshot?.stop === 'client_too_old' ? null : bookJobs.join);
    const question = $derived(askJobs.key ?? (join ? `${askJobs.context}:join:${join.question}` : null));
    $effect(() => {
      const key = question;
      untrack(() => {
        ui.dismissKey(QUESTION_TOAST_KEY);
        if (!key) return;
        ui.toast(ts('sync.pill.ask'), 'info', {
          key: QUESTION_TOAST_KEY,
          ms: 0,
          action: {
            label: t('help.showMe'),
            run: () => {
              askJobs.aside = null;
              ui.openSettings?.('sync');
            },
          },
        });
      });
    });
  });
  let wasOpen = false;
  let kitToasted = false;
  stopKitWatch = $effect.root(() => {
    $effect(() => {
      const pending = syncStatus.snapshot?.account?.kit_pending ?? false;
      const open = ui.settingsOpen;
      const page = ui.settingsPage;
      if (!pending) {
        kitToasted = false;
        untrack(() => ui.dismissKey(KIT_TOAST_KEY));
      } else if (open && page === 'sync') {
        untrack(() => ui.dismissKey(KIT_TOAST_KEY));
      } else if (!open && (!kitToasted || wasOpen)) {
        kitToasted = true;
        untrack(() =>
          ui.toast(ts('sync.kit.unsaved'), 'info', {
            key: KIT_TOAST_KEY,
            ms: 0,
            action: {
              label: ts('sync.kit.showAction'),
              run: () => showKit(),
            },
          }),
        );
      }
      wasOpen = open;
    });
  });
}

function showKit(): void {
  if (ui.settingsOpen && document.getElementById('sync-kit-gate')) {
    focusKitGate();
    return;
  }
  kitGateFocus.want();
  ui.openSettings?.('sync');
  if (!ui.settingsOpen) kitGateFocus.reset();
}

export function stop(): void {
  stopBoundWatch?.();
  stopBoundWatch = null;
  if (activeShell) activeShell.onlineHistoryBound = false;
  activeShell = null;
  stopOpenNotices?.();
  stopOpenNotices = null;
  stopAsks?.();
  stopAsks = null;
  stopHints?.();
  stopToastWatch?.();
  stopQuestionWatch?.();
  stopQuestionWatch = null;
  ui.dismissKey(QUESTION_TOAST_KEY);
  stopSceneWatch?.();
  stopKitWatch?.();
  stopReportStates?.();
  stopReportStates = null;
  stopReportStatesUnreg?.();
  stopReportStatesUnreg = null;
  stopSketchSyncProbe?.();
  stopSketchSyncProbe = null;
  reportStateHistory.clear();
  stopNotices?.();
  stopNotices = null;
  serviceNotices.reset();
  stopHints = stopToastWatch = stopSceneWatch = stopKitWatch = null;
  syncStatus.stop();
  started = false;
}
