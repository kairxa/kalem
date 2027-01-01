<script lang="ts">
  import { tick } from 'svelte';
  import { open } from '../lib/ipc/dialog';
  import { ipc, type RecentProject } from '../lib/ipc';
  import type { ProjectTemplate } from '../lib/ipc/types/ProjectTemplate';
  import { getLocale, t } from '../lib/i18n';
  import { formatDate } from '../lib/i18n/dates';
  import { folderName, joinPath } from '../lib/paths';
  import { os } from '../lib/platform';
  import { project } from '../lib/stores/project.svelte';
  import { series } from '../lib/stores/series.svelte';
  import { formatNumber } from '../lib/stores/stats.svelte';
  import { ui } from '../lib/stores/ui.svelte';
  import Icon from '../lib/components/ui/Icon.svelte';
  import AlphaNote from '../lib/update/AlphaNote.svelte';
  import { update } from '../lib/update/update.svelte';

  const android = import.meta.env.TAURI_ENV_PLATFORM === 'android';
  let title = $state('');
  let template = $state<ProjectTemplate>('novel');
  let novelBtn = $state<HTMLButtonElement | null>(null);
  let comicBtn = $state<HTMLButtonElement | null>(null);
  let recentBusyPath = $state<string | null>(null);

  function focusAfterRecentChange(prevIndex: number): void {
    void tick().then(() => {
      const items = document.querySelectorAll<HTMLElement>('[data-testid="recent-item"]');
      const next = items[Math.min(prevIndex, items.length - 1)];
      if (next) next.focus();
      else document.querySelector<HTMLElement>('[data-testid="welcome-title"]')?.focus();
    });
  }

  async function removeRecentRow(item: RecentProject, index: number): Promise<void> {
    if (project.busy || recentBusyPath) return;
    recentBusyPath = item.path;
    try {
      if (await project.removeRecent(item.path)) {
        focusAfterRecentChange(index);
      }
    } finally {
      recentBusyPath = null;
    }
  }

  async function requestDeleteBook(item: RecentProject, index: number): Promise<void> {
    if (project.busy || recentBusyPath) return;
    recentBusyPath = item.path;
    try {
      const preflight = await ipc.projectDeletePreflight(item.path);
      ui.confirm = {
        title: t('welcome.deleteBookTitle', { title: preflight.title }),
        items: [{ id: item.path, kind: 'folder', title: preflight.title, icon: 'book', tint: 'var(--akari)' }],
        more: 0,
        note: t('welcome.deleteBookNote'),
        ok: t('welcome.deleteBookConfirm'),
        tone: 'danger',
        run: () => project.deleteLocalProject(item.path, preflight.token),
        afterRun: () => focusAfterRecentChange(index),
      };
    } catch (e) {
      ui.report(e);
    } finally {
      recentBusyPath = null;
    }
  }

  function onTemplateKeydown(e: KeyboardEvent) {
    if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight' && e.key !== 'ArrowUp' && e.key !== 'ArrowDown') return;
    e.preventDefault();
    template = template === 'novel' ? 'comic' : 'novel';
    (template === 'novel' ? novelBtn : comicBtn)?.focus();
  }

  async function pickFolder(dialogTitle: string): Promise<string | null> {
    try {
      const picked = await open({ directory: true, multiple: false, title: dialogTitle });
      return typeof picked === 'string' ? picked : null;
    } catch (e) {
      ui.report(e);
      return null;
    }
  }

  const titlePlaceholder = $derived(
    template === 'comic' ? t('welcome.titlePlaceholderComic') : t('welcome.titlePlaceholder'),
  );

  async function create(e: SubmitEvent) {
    e.preventDefault();
    const name = title.trim() || titlePlaceholder;
    const folder = folderName(name);
    let path = folder;
    if (!android) {
      const parent = await pickFolder(t('welcome.pickParent'));
      if (!parent) return;
      path = joinPath(parent, folder);
    }
    if (await project.create(path, name, template)) {
      title = '';
      void update.markNoteSeen();
    }
  }

  async function openProject() {
    const path = await pickFolder(t('welcome.pickProject'));
    if (path && (await project.open(path))) void update.markNoteSeen();
  }

  async function openGuide() {
    if (await project.openGuide(getLocale())) void update.markNoteSeen();
  }

  async function restoreBackup() {
    if ((await project.importBackup()) === 'restored') void update.markNoteSeen();
  }

  const when = (iso: string) => {
    const d = new Date(iso);
    return Number.isNaN(d.getTime()) ? '' : formatDate(d);
  };
</script>

<section class="welcome glow glow-under" data-testid="welcome">
  <div class="vessel">
    <h1>Kalem<b>.</b></h1>
    <p class="tag">{t('welcome.tagline')}</p>
    <AlphaNote />

    {#if project.recent.length}
      {@render recentBlock()}
      {@render openingBlock()}
      <div class="after-recent">
        {@render startBlock()}
      </div>
    {:else}
      {@render startBlock()}
      {@render openingBlock()}
      {@render recentBlock()}
    {/if}
    {#if series.list.length > 0}
      {#await import('../lib/components/series/WelcomeSeries.svelte') then m}
        <m.default />
      {:catch}{/await}
    {/if}
  </div>
</section>

{#snippet startBlock()}
  <form class="create" onsubmit={create}>
    <div class="tpl-row" role="radiogroup" aria-label={t('welcome.templateLabel')}>
      <button
        bind:this={novelBtn}
        type="button"
        role="radio"
        aria-checked={template === 'novel'}
        aria-labelledby="tpl-novel-name"
        aria-describedby="tpl-novel-sub"
        tabindex={template === 'novel' ? 0 : -1}
        class="tpl-btn"
        class:active={template === 'novel'}
        data-testid="welcome-template-novel"
        onclick={() => (template = 'novel')}
        onkeydown={onTemplateKeydown}
      >
        <span id="tpl-novel-name" class="tpl-name">{t('welcome.templateNovel')}</span>
        <span id="tpl-novel-sub" class="tpl-sub">{t('welcome.templateNovelSub')}</span>
      </button>
      <button
        bind:this={comicBtn}
        type="button"
        role="radio"
        aria-checked={template === 'comic'}
        aria-labelledby="tpl-comic-name"
        aria-describedby="tpl-comic-sub"
        tabindex={template === 'comic' ? 0 : -1}
        class="tpl-btn"
        class:active={template === 'comic'}
        data-testid="welcome-template-comic"
        onclick={() => (template = 'comic')}
        onkeydown={onTemplateKeydown}
      >
        <span id="tpl-comic-name" class="tpl-name">{t('welcome.templateComic')}</span>
        <span id="tpl-comic-sub" class="tpl-sub">{t('welcome.templateComicSub')}</span>
      </button>
    </div>
    <label for="new-title" class="label-caps">{t('welcome.titleLabel')}</label>
    <div class="line">
      <input
        id="new-title"
        data-testid="welcome-title"
        placeholder={titlePlaceholder}
        bind:value={title}
        autocomplete="off"
        spellcheck="false"
      />
      <button type="submit" class="primary" data-testid="welcome-create" disabled={project.busy}>{t('welcome.create')}</button>
    </div>
  </form>

  {#if !android}
    <div class="existing">
      <span id="welcome-existing-label" class="label-caps">{t('welcome.existingLabel')}</span>
      <div class="secondaries" role="group" aria-labelledby="welcome-existing-label">
        <button class="secondary" data-testid="welcome-open" onclick={openProject} disabled={project.busy}>{t('welcome.open')}</button>
        <button class="secondary" data-testid="welcome-import" onclick={() => (ui.importOpen = true)} disabled={project.busy}>{t('import.open')}</button>
        <button class="secondary" data-testid="welcome-backup-restore" onclick={restoreBackup} disabled={project.busy}>{t('backup.restore')}</button>
      </div>
    </div>
  {:else}
    <div class="existing">
      <span id="welcome-existing-label" class="label-caps">{t('welcome.existingLabel')}</span>
      <div class="secondaries" role="group" aria-labelledby="welcome-existing-label">
        <button class="secondary" data-testid="welcome-backup-restore" onclick={restoreBackup} disabled={project.busy}>{t('backup.restore')}</button>
      </div>
    </div>
  {/if}

  <button class="guide" class:prominent={project.recent.length === 0} data-testid="welcome-guide" onclick={openGuide} disabled={project.busy}>{t('welcome.guide')}</button>
{/snippet}

{#snippet openingBlock()}
  {#if project.openProgress || project.openPhase !== 'idle'}
    {@const p = project.openProgress}
    <div class="opening" data-testid="welcome-opening">
      <p class="count" aria-hidden="true">
        {p ? t('welcome.opening', { done: formatNumber(p.done), total: formatNumber(p.total) }) : t('welcome.openingStart')}
      </p>
      {#if p}
        <div class="bar" role="progressbar" aria-label={t('welcome.openingLabel')} aria-valuemin={0} aria-valuemax={p.total} aria-valuenow={p.done}>
          <span style:width="{(100 * p.done) / Math.max(p.total, 1)}%"></span>
        </div>
      {:else}
        <div class="bar moving" aria-hidden="true"><span></span></div>
      {/if}
    </div>
  {/if}
  <div class="opening-hint" role="status" data-testid="welcome-opening-slow">
    {#if project.openPhase === 'slow'}
      <p>{t('welcome.openingSlow')}</p>
      <p>{t('welcome.openingTip')}</p>
    {/if}
  </div>

{/snippet}

{#snippet recentBlock()}
  <div class="recent" class:first={project.recent.length > 0} data-testid="welcome-recent">
    <h2 class="label-caps">{t('welcome.recent')}</h2>
    {#if project.recent.length}
      <ul data-testid="recent-list">
        {#each project.recent as item, idx (item.path)}
          {@const canDeleteLocal = os === 'android' && item.deletable}
          <li class="recent-row" data-testid="recent-row">
            <button
              type="button"
              class="recent-open"
              data-testid="recent-item"
              title={item.path}
              disabled={project.busy || recentBusyPath === item.path}
              onclick={async () => (await project.open(item.path)) && void update.markNoteSeen()}
            >
              <span class="rt">{item.title}</span>
              <span class="rd">{when(item.opened_at)}</span>
              <span class="rchev" aria-hidden="true">›</span>
              <span class="rp">{item.path}</span>
            </button>
            {#if canDeleteLocal}
              <button
                type="button"
                class="recent-act danger"
                data-testid="recent-delete"
                title={t('welcome.deleteBook', { title: item.title })}
                aria-label={t('welcome.deleteBook', { title: item.title })}
                disabled={project.busy || recentBusyPath !== null}
                onclick={() => void requestDeleteBook(item, idx)}
              >
                <Icon name="trash" size={14} />
              </button>
            {:else if os !== 'android'}
              <button
                type="button"
                class="recent-act"
                data-testid="recent-remove"
                title={t('welcome.removeRecent', { title: item.title })}
                aria-label={t('welcome.removeRecent', { title: item.title })}
                disabled={project.busy || recentBusyPath !== null}
                onclick={() => void removeRecentRow(item, idx)}
              >
                <Icon name="close" size={13} />
              </button>
            {/if}
          </li>
        {/each}
      </ul>
    {:else}
      <p class="none">{t('welcome.noRecent')}</p>
    {/if}
  </div>
{/snippet}

<style>
  .welcome {
    position: absolute;
    inset: 0;
    overflow-y: auto;
    display: grid;
    place-items: center;
    padding: 48px 24px;
    background: var(--bg);
    --glow-at: ellipse 520px 420px at 50% 40%;
    --glow-tint: var(--glow-welcome);
  }
  .vessel {
    width: min(460px, 100%);
    max-width: 100%;
    min-width: 0;
  }
  h1 {
    margin: 0;
    font-family: var(--serif);
    font-style: italic;
    font-weight: 400;
    font-size: 44px;
    letter-spacing: 0.01em;
    color: var(--ink-2);
  }
  h1 b {
    font-weight: 400;
    color: var(--akari);
  }
  .tag {
    margin: 6px 0 40px;
    font-family: var(--serif);
    font-size: 17px;
    color: var(--ink-3);
  }
  .create {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .line {
    display: flex;
    gap: 8px;
  }
  input {
    flex: 1;
    min-width: 0;
    height: 36px;
    padding: 0 12px;
    background: var(--bg-drawer);
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    font-family: var(--serif);
    font-size: 16px;
    outline: none;
  }
  input:focus-visible {
    border-color: color-mix(in oklch, var(--akari) 60%, var(--line));
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  input::placeholder {
    color: var(--ink-3);
  }
  .primary,
  .secondary {
    height: 36px;
    padding: 0 16px;
    border-radius: var(--radius-btn);
    font-size: 14px;
    white-space: nowrap;
  }
  .primary {
    background: color-mix(in oklch, var(--akari) 16%, transparent);
    border: 1px solid color-mix(in oklch, var(--akari) 50%, transparent);
    color: var(--ink);
  }
  .primary:hover {
    background: color-mix(in oklch, var(--akari) 24%, transparent);
  }
  .tpl-row {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
    margin-bottom: 10px;
  }
  .tpl-btn {
    min-width: 0;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg-drawer);
    color: var(--ink-2);
    padding: 9px 12px;
    text-align: left;
    font: inherit;
    cursor: pointer;
    transition: border-color 0.14s ease, background-color 0.14s ease, color 0.14s ease;
  }
  .tpl-btn:hover {
    background: var(--bg-raise);
    border-color: color-mix(in oklch, var(--ink-3) 50%, var(--line));
  }
  .tpl-btn:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  .tpl-btn.active {
    border-color: color-mix(in oklch, var(--akari) 60%, transparent);
    background: color-mix(in oklch, var(--akari) 10%, var(--bg-drawer));
    color: var(--ink);
  }
  .tpl-name {
    font-size: 14px;
    font-weight: 500;
    line-height: 1.25;
  }
  .tpl-sub {
    font-size: 12px;
    line-height: 1.3;
    color: var(--ink-3);
  }
  .tpl-btn.active .tpl-sub {
    color: var(--ink-2);
  }
  .existing {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin-top: 20px;
  }
  .secondaries {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .secondary {
    border: 1px solid var(--line);
    color: var(--ink-2);
  }
  .secondary:hover {
    background: var(--bg-raise);
    color: var(--ink);
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .guide {
    margin-top: 18px;
    font-size: 13px;
    color: var(--ink-3);
    text-decoration: underline;
    text-decoration-color: var(--line);
    text-underline-offset: 4px;
  }
  .guide:hover:not(:disabled) {
    color: var(--ink);
    text-decoration-color: currentColor;
  }
  .guide.prominent {
    margin-top: 20px;
    padding: 8px 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg-drawer);
    color: var(--ink-2);
    text-decoration: none;
  }
  .guide.prominent:hover:not(:disabled) {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .opening .count {
    margin: 14px 0 6px;
    font-size: 13px;
    color: var(--ink-2);
    font-variant-numeric: tabular-nums;
  }
  .opening .bar {
    height: 2px;
    background: var(--line-soft);
    overflow: hidden;
  }
  .opening .bar span {
    display: block;
    height: 100%;
    background: var(--akari);
    transition: width 0.2s ease-out;
  }
  .opening .bar.moving span {
    width: 30%;
    animation: opening-slide 1.4s ease-in-out infinite;
  }
  @keyframes opening-slide {
    from {
      transform: translateX(-100%);
    }
    to {
      transform: translateX(340%);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .opening .bar.moving span {
      animation: none;
      width: 100%;
      opacity: 0.4;
    }
  }
  .opening-hint p {
    margin: 8px 0 0;
    font-size: 12px;
    line-height: 1.5;
    color: var(--ink-3);
  }
  .recent {
    margin-top: 44px;
    border-top: 1px solid var(--line-soft);
    padding-top: 18px;
  }
  .recent.first {
    margin-top: 28px;
    border-top: 0;
    padding-top: 0;
  }
  .after-recent {
    margin-top: 32px;
    border-top: 1px solid var(--line-soft);
    padding-top: 18px;
  }
  .recent h2 {
    margin: 0 0 8px;
    font-weight: 400;
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .recent-row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: stretch;
    background: var(--bg-drawer);
    border: 1px solid var(--line-soft);
    border-radius: var(--radius-card);
    overflow: hidden;
    transition: border-color 0.15s;
  }
  .recent-row:hover {
    border-color: var(--line);
  }
  .recent-open {
    width: 100%;
    min-width: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto auto;
    align-items: center;
    gap: 2px 10px;
    text-align: left;
    padding: 10px 12px;
    margin: 0;
    background: transparent;
    border: 0;
    transition: background-color 0.15s;
  }
  .recent-open:hover:not(:disabled) {
    background: var(--bg-raise);
  }
  .recent-act {
    min-width: 38px;
    min-height: 44px;
    padding: 0 10px;
    display: grid;
    place-items: center;
    color: var(--ink-3);
    border-left: 1px solid var(--line-soft);
    background: transparent;
    transition: background-color 0.15s, color 0.15s;
  }
  .recent-act:hover:not(:disabled) {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .recent-act.danger:hover:not(:disabled) {
    color: var(--shu);
  }
  .rt {
    font-family: var(--serif);
    font-size: 16px;
    color: var(--ink);
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .rd {
    font-size: 12px;
    color: var(--ink-3);
    align-self: center;
  }
  .rchev {
    font-size: 15px;
    line-height: 1;
    color: var(--ink-3);
    transition:
      color 0.15s,
      transform 0.15s var(--ease);
  }
  .recent-open:hover:not(:disabled) .rchev {
    color: var(--ink-2);
    transform: translateX(2px);
  }
  .rp {
    grid-column: 1 / -1;
    font-size: 12px;
    color: var(--ink-3);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .none {
    margin: 0;
    font-size: 13px;
    color: var(--ink-3);
  }
  @media (max-width: 520px) {
    .welcome {
      padding: 32px 16px;
    }
    .recent-open {
      padding: 10px 10px;
    }
    .recent-act {
      min-width: 44px;
    }
  }
  @media (max-width: 390px) {
    .tpl-row {
      grid-template-columns: 1fr;
    }
    .line {
      flex-wrap: wrap;
    }
  }
</style>
