<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import { open as openDialog } from '../../ipc/dialog';
  import { t } from '../../i18n';
  import {
    ipc,
    type DocxApplyMode,
    type DocxChangeItem,
    type DocxReviewApplyResult,
    type DocxReviewPlan,
    type DocxReviewScene,
  } from '../../ipc';
  import { binder } from '../../stores/binder.svelte';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { history } from '../../stores/history.svelte';
  import { project } from '../../stores/project.svelte';
  import { search } from '../../stores/search.svelte';
  import { ui } from '../../stores/ui.svelte';
  import Icon from '../ui/Icon.svelte';
  import Select from '../ui/Select.svelte';
  import { sheetTabbables, trapSheetTab } from '../ui/sheet';
  import {
    computeSafeInclusions,
    formatReviewError,
    toggleChangeWithPeer,
    translateReviewCode,
  } from './docxReviewHelpers';

  let { open, onclose }: { open: boolean; onclose: () => void } = $props();

  const uid = $props.id();
  let sheet = $state<HTMLElement | null>(null);
  let plan = $state.raw<DocxReviewPlan | null>(null);
  let result = $state.raw<DocxReviewApplyResult | null>(null);
  let loading = $state(false);
  let applying = $state(false);
  let error = $state<string | null>(null);
  let sceneModes = $state<Record<string, DocxApplyMode>>({});
  let included = $state<Record<string, Set<string>>>({});
  let importAsNew = $state<Record<string, boolean>>({});
  let acceptedRenames = $state<Set<string>>(new Set());
  let inspectGen = 0;

  function displaySceneTitle(scene: DocxReviewScene): string {
    return scene.key === 'outside-any-scene' ? t('docxReview.outsideAnyScene') : scene.title;
  }

  function discardCurrent() {
    const tok = plan?.review_token;
    if (tok && !result) void ipc.docxReviewDiscard(tok).catch(() => {});
  }

  function resetAll() {
    inspectGen += 1;
    discardCurrent();
    plan = null;
    result = null;
    loading = false;
    applying = false;
    error = null;
    sceneModes = {};
    included = {};
    importAsNew = {};
    acceptedRenames = new Set();
  }

  $effect(() => {
    void project.session;
    if (!open) {
      untrack(() => resetAll());
      return;
    }
    untrack(() => (sheetTabbables(sheet)[0] ?? sheet)?.focus());
    return () => {
      untrack(() => resetAll());
    };
  });

  $effect(() => {
    void plan;
    void result;
    void loading;
    void error;
    if (!open || !sheet) return;
    if (!sheet.contains(document.activeElement)) {
      untrack(() => (sheetTabbables(sheet)[0] ?? sheet)?.focus());
    }
  });

  onDestroy(() => {
    inspectGen += 1;
    discardCurrent();
  });

  function initSelections(next: DocxReviewPlan) {
    const modes: Record<string, DocxApplyMode> = {};
    const inc: Record<string, Set<string>> = {};
    const asNew: Record<string, boolean> = {};
    for (const s of next.scenes) {
      modes[s.key] = s.default_mode;
      inc[s.key] = new Set(s.changes.filter((c) => c.default_included).map((c) => c.id));
      asNew[s.key] = false;
    }
    sceneModes = modes;
    included = inc;
    importAsNew = asNew;
    acceptedRenames = new Set(next.chapter_renames.filter((r) => r.default_included).map((r) => r.id));
  }

  function isStaleInspect(myGen: number, originSession: number): boolean {
    return myGen !== inspectGen || project.session !== originSession || !open;
  }

  async function pickAndInspect() {
    if (loading || applying) return;
    const myGen = ++inspectGen;
    const originSession = project.session;
    const flushed = await editorSession.flushAll();
    if (isStaleInspect(myGen, originSession)) return;
    if (!flushed) {
      ui.toast(t('docxReview.saveFirst'), 'warn');
      return;
    }
    let picked: string | string[] | null;
    try {
      picked = await openDialog({
        directory: false,
        multiple: false,
        title: t('docxReview.pickTitle'),
        filters: [{ name: 'Word (.docx)', extensions: ['docx'] }],
      });
    } catch (e) {
      if (myGen === inspectGen && open) ui.report(e);
      return;
    }
    if (isStaleInspect(myGen, originSession) || typeof picked !== 'string') return;
    discardCurrent();
    plan = null;
    sceneModes = {};
    included = {};
    importAsNew = {};
    acceptedRenames = new Set();
    loading = true;
    error = null;
    result = null;
    try {
      const next = await ipc.docxReviewInspect(picked);
      if (isStaleInspect(myGen, originSession)) {
        void ipc.docxReviewDiscard(next.review_token).catch(() => {});
        return;
      }
      plan = next;
      initSelections(next);
    } catch (e) {
      if (!isStaleInspect(myGen, originSession)) error = formatReviewError(e);
    } finally {
      if (myGen === inspectGen) loading = false;
    }
  }

  function setSceneMode(scene: DocxReviewScene, mode: DocxApplyMode) {
    sceneModes = { ...sceneModes, [scene.key]: mode };
    const cur = new Set(included[scene.key] ?? []);
    for (const ch of scene.changes) {
      if (mode === 'import_as_critic_markup' && ch.structural) cur.delete(ch.id);
      if (mode === 'apply_direct' && ch.lossy) cur.delete(ch.id);
    }
    included = { ...included, [scene.key]: cur };
  }

  function toggleChange(scene: DocxReviewScene, ch: DocxChangeItem) {
    const next = toggleChangeWithPeer(plan, sceneModes, included, scene, ch);
    if (next) included = next;
  }

  function includeAllSafe() {
    if (!plan || plan.project_mismatch) return;
    included = computeSafeInclusions(plan, sceneModes);
  }

  function excludeAll() {
    if (!plan) return;
    const next: Record<string, Set<string>> = {};
    for (const s of plan.scenes) next[s.key] = new Set();
    included = next;
    importAsNew = {};
    acceptedRenames = new Set();
  }

  const totalSelected = $derived.by(() => {
    if (!plan) return 0;
    let n = acceptedRenames.size;
    for (const s of plan.scenes) {
      n += included[s.key]?.size ?? 0;
      if (importAsNew[s.key]) n += 1;
    }
    return n;
  });

  const canApply = $derived.by(() => {
    if (!plan || applying || loading || !plan.history_enabled || totalSelected === 0) return false;
    if (!plan.project_mismatch) return true;
    if (acceptedRenames.size > 0) return false;
    let hasNewImport = false;
    for (const s of plan.scenes) {
      if ((included[s.key]?.size ?? 0) > 0) return false;
      if (!s.scene_id && importAsNew[s.key]) hasNewImport = true;
    }
    return hasNewImport;
  });

  async function applyNow() {
    if (!canApply || !plan) return;
    const curPlan = plan;
    const originSession = project.session;
    applying = true;
    error = null;
    try {
      const flushed = await editorSession.flushAll();
      if (project.session !== originSession || plan !== curPlan) return;
      if (!flushed) {
        ui.toast(t('docxReview.saveFirst'), 'warn');
        return;
      }
      const decisions = curPlan.scenes.map((s) => ({
        key: s.key,
        mode: sceneModes[s.key] ?? s.default_mode,
        included_changes: [...(included[s.key] ?? [])],
        import_as_new: !!importAsNew[s.key],
      }));
      const res = await editorSession.rewriting(async () => {
        const applied = await ipc.docxReviewApply({
          review_token: curPlan.review_token,
          expected_instance: curPlan.project_instance,
          decisions,
          accepted_chapter_renames: [...acceptedRenames],
        });
        binder.setTree(applied.tree);
        await editorSession.applyChanges(applied.changed);
        return applied;
      });
      history.onCommitted();
      if (res.version) search.onCommitted(res.version);
      result = res;
      ui.toast(
        t('docxReview.appliedToast', {
          scenes: res.applied_scenes,
          changes: res.applied_changes + res.applied_comments,
        }),
        res.failed_scenes.length || res.partial_moves.length || res.commit_warning ? 'warn' : 'info',
      );
    } catch (e) {
      error = formatReviewError(e);
    } finally {
      applying = false;
    }
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Escape' && !applying) {
      e.preventDefault();
      e.stopPropagation();
      onclose();
      return;
    }
    if (e.key === 'Tab') trapSheetTab(e, sheet, sheetTabbables(sheet));
  }
</script>

{#if open}
  <div class="scrim" role="presentation" onclick={() => !applying && onclose()}></div>
  <div
    class="sheet"
    role="dialog"
    aria-modal="true"
    aria-labelledby="{uid}-title"
    tabindex="-1"
    data-chrome="sheet"
    data-testid="docx-review-sheet"
    bind:this={sheet}
    {onkeydown}
  >
    <header class="head">
      <div>
        <h2 id="{uid}-title">{t('docxReview.title')}</h2>
        {#if plan}
          <p class="sub">{plan.source_name}</p>
        {/if}
      </div>
      <button
        type="button"
        class="x"
        aria-label={t('docxReview.close')}
        data-testid="docx-review-close"
        disabled={applying}
        onclick={onclose}
      >
        <Icon name="close" size={14} />
      </button>
    </header>

    <div class="body">
      {#if error}
        <p class="err" role="alert" data-testid="docx-review-error">{error}</p>
      {/if}

      {#if result}
        {@const anyLanded = result.applied_scenes > 0 || result.renamed_chapters > 0 || result.created_scenes.length > 0}
        <section class="summary" data-testid="docx-review-result">
          <h3>{anyLanded ? t('docxReview.doneTitle') : t('docxReview.doneNoneTitle')}</h3>
          <p>{t('docxReview.doneCounts', { scenes: result.applied_scenes, changes: result.applied_changes, comments: result.applied_comments })}</p>
          {#if result.renamed_chapters > 0}
            <p>{t('docxReview.doneRenamed', { count: result.renamed_chapters })}</p>
          {/if}
          {#if result.created_scenes.length > 0}
            <p>{t('docxReview.doneCreated', { count: result.created_scenes.length })}</p>
          {/if}
          {#if result.skipped_stale.length > 0}
            <p class="warn">{t('docxReview.skippedStale', { names: result.skipped_stale.join(', ') })}</p>
          {/if}
          {#if result.skipped_cyclic_moves.length > 0}
            <p class="warn">{t('docxReview.skippedCyclic', { count: result.skipped_cyclic_moves.length })}</p>
          {/if}
          {#if result.not_attempted.length > 0}
            <p class="warn">{t('docxReview.notAttempted', { names: result.not_attempted.join(', ') })}</p>
          {/if}
          {#if result.partial_moves.length > 0}
            <p class="warn">{t('docxReview.partialMovesNames', { names: result.partial_moves.join(', ') })}</p>
          {/if}
          {#if result.failed_scenes.length > 0}
            <p class="err">{t('docxReview.failedScenes', { names: result.failed_scenes.join(', ') })}</p>
          {/if}
          {#if result.durability_warnings.length > 0}
            <p class="warn">{t('docxReview.durabilityWarn', { names: result.durability_warnings.join(', ') })}</p>
          {/if}
          {#if result.commit_warning}
            <p class="warn">{translateReviewCode('err', result.commit_warning)}</p>
          {/if}
        </section>
      {:else if !plan}
        <div class="empty">
          <p>{t('docxReview.intro')}</p>
          <button
            type="button"
            class="btn-action"
            data-testid="docx-review-pick"
            disabled={loading}
            onclick={() => void pickAndInspect()}
          >
            {loading ? t('docxReview.reading') : t('docxReview.chooseFile')}
          </button>
        </div>
      {:else}
        {#if !plan.history_enabled}
          <p class="banner warn" role="alert" data-testid="docx-review-history-off">{t('docxReview.historyOffBanner')}</p>
        {/if}
        {#if plan.project_mismatch}
          <p class="banner err" role="alert" data-testid="docx-review-mismatch">{t('docxReview.projectMismatch')}</p>
        {:else if !plan.manifest_found}
          <p class="banner warn" data-testid="docx-review-no-manifest">{t('docxReview.noManifest')}</p>
        {/if}

        {#if plan.resolved_comments_skipped > 0}
          <p class="note">{t('docxReview.resolvedSkipped', { count: plan.resolved_comments_skipped })}</p>
        {/if}
        {#each plan.warnings as w, i (i)}
          <p class="note">{translateReviewCode('warn', w)}</p>
        {/each}
        {#each plan.order_advisories as adv, i (i)}
          <p class="note warn">{translateReviewCode('adv', adv)}</p>
        {/each}

        <div class="toolbar">
          <button type="button" class="quiet-button" data-testid="docx-review-include-all" disabled={plan.project_mismatch} onclick={includeAllSafe}>
            {t('docxReview.includeAll')}
          </button>
          <button type="button" class="quiet-button" data-testid="docx-review-exclude-all" onclick={excludeAll}>
            {t('docxReview.excludeAll')}
          </button>
          <button type="button" class="quiet-button" onclick={() => void pickAndInspect()}>
            {t('docxReview.chooseAnother')}
          </button>
        </div>

        {#if plan.chapter_renames.length > 0}
          <section class="group" data-testid="docx-review-chapters">
            <h3 class="label-caps">{t('docxReview.chaptersGroup')}</h3>
            {#each plan.chapter_renames as ch (ch.id)}
              <label class="card-row">
                <input
                  type="checkbox"
                  disabled={plan.project_mismatch}
                  checked={acceptedRenames.has(ch.id)}
                  onchange={() => {
                    const next = new Set(acceptedRenames);
                    if (next.has(ch.id)) next.delete(ch.id);
                    else next.add(ch.id);
                    acceptedRenames = next;
                  }}
                />
                <span>
                  <del>− {ch.current_title}</del> → <ins>+ {ch.new_title}</ins>
                </span>
              </label>
            {/each}
          </section>
        {/if}

        {#each plan.scenes as scene (scene.key)}
          <section class="scene" data-testid="docx-review-scene" data-match={scene.match_kind}>
            <header class="scene-head">
              <div>
                <h4>{displaySceneTitle(scene)}</h4>
                <span class="badge">{t(`docxReview.match.${scene.match_kind}` as never)}</span>
              </div>
              {#if scene.scene_id}
                <div class="mode-sel">
                  <Select
                    testid={`docx-review-mode-${scene.key}`}
                    label={t('docxReview.modeLabel')}
                    value={sceneModes[scene.key] ?? scene.default_mode}
                    options={[
                      { value: 'apply_direct', label: t('docxReview.modeDirect'), disabled: !scene.can_apply_direct },
                      { value: 'import_as_critic_markup', label: t('docxReview.modeSuggestions') },
                    ]}
                    onchange={(v) => setSceneMode(scene, v as DocxApplyMode)}
                  />
                </div>
              {:else}
                <label class="opt-row">
                  <input
                    type="checkbox"
                    checked={!!importAsNew[scene.key]}
                    onchange={(e) => (importAsNew = { ...importAsNew, [scene.key]: e.currentTarget.checked })}
                  />
                  <span>{t('docxReview.importAsNew')}</span>
                </label>
              {/if}
            </header>

            {#if !scene.scene_id && scene.preview_body}
              <pre class="preview-body" data-testid="docx-review-unmatched-preview">{scene.preview_body}</pre>
            {:else if scene.changes.length === 0 && scene.scene_id}
              <p class="note">
                {scene.match_kind === 'anchor_lost' ? t('docxReview.anchorLostEmpty') : t('docxReview.noSceneChanges')}
              </p>
            {:else}
              {#each scene.changes as ch (ch.id)}
                {@const mode = sceneModes[scene.key] ?? scene.default_mode}
                {@const disabled =
                  plan.project_mismatch ||
                  ch.advisory_only ||
                  (mode === 'import_as_critic_markup' && ch.structural) ||
                  (mode === 'apply_direct' && ch.lossy)}
                <div class="change" data-testid="docx-review-change" data-kind={ch.kind}>
                  <label class="card-row">
                    <input
                      type="checkbox"
                      {disabled}
                      checked={included[scene.key]?.has(ch.id) ?? false}
                      onchange={() => toggleChange(scene, ch)}
                    />
                    <span class="inc-lbl">{t('docxReview.include')}</span>
                    <span class="kind-pill">{t(`docxReview.kind.${ch.kind}` as never)}</span>
                    {#if ch.move_peer_scene_title}
                      <span class="meta">{t('docxReview.movePeer', { title: ch.move_peer_scene_title })}</span>
                    {/if}
                    {#if ch.author}<span class="meta">{ch.author}</span>{/if}
                  </label>
                  {#if ch.kind === 'conflict'}
                    <div class="conflict-box">
                      {#if ch.base}<p><strong>{t('docxReview.asSent')}:</strong> {ch.base}</p>{/if}
                      {#if ch.live}<p><strong>{t('docxReview.yours')}:</strong> {ch.live}</p>{/if}
                      {#if ch.after !== undefined}<p><strong>{t('docxReview.editors')}:</strong> {ch.after}</p>{/if}
                    </div>
                  {:else if ch.kind === 'comment'}
                    <div class="comment-box">
                      {#if ch.before}<p class="comment-anchor">“{ch.before}”</p>{/if}
                      {#if ch.after}<p class="comment-note">{ch.after}</p>{/if}
                    </div>
                  {:else}
                    <div class="diff-line">
                      {#if ch.context_before}<span class="ctx">{ch.context_before}</span>{/if}
                      {#if ch.before}<del class="del">− {ch.before}</del>{/if}
                      {#if ch.after}<ins class="ins">+ {ch.after}</ins>{/if}
                      {#if ch.context_after}<span class="ctx">{ch.context_after}</span>{/if}
                    </div>
                  {/if}
                  {#if (ch.replies?.length ?? 0) > 0}
                    <ul class="replies">
                      {#each ch.replies ?? [] as rep, ri (ri)}
                        <li>{#if rep.author}<strong>{rep.author}:</strong> {/if}{rep.text}</li>
                      {/each}
                    </ul>
                  {/if}
                  {#if ch.reason}
                    <p class="reason">{translateReviewCode('reason', ch.reason)}</p>
                  {/if}
                </div>
              {/each}
            {/if}
          </section>
        {/each}
      {/if}
    </div>

    <footer class="foot">
      {#if result}
        <button type="button" class="btn-action" data-testid="docx-review-done" onclick={onclose}>
          {t('docxReview.done')}
        </button>
      {:else}
        <button type="button" class="quiet-button" disabled={applying} onclick={onclose}>
          {t('docxReview.cancel')}
        </button>
        {#if plan}
          <button
            type="button"
            class="btn-action"
            data-testid="docx-review-apply"
            disabled={!canApply}
            onclick={() => void applyNow()}
          >
            {applying ? t('docxReview.applying') : t('docxReview.applyCount', { count: totalSelected })}
          </button>
        {/if}
      {/if}
    </footer>
  </div>
{/if}

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 64;
    background: color-mix(in srgb, var(--bg) 52%, transparent);
  }
  .preview-body {
    margin: 8px 0 0;
    padding: 10px 12px;
    max-height: 180px;
    overflow: auto;
    white-space: pre-wrap;
    word-break: break-word;
    font-size: 12px;
    line-height: 1.5;
    border: 1px solid var(--line-soft);
    border-radius: var(--radius-sm);
    background: var(--bg-raise);
    color: var(--ink-2);
  }
  .sheet {
    position: fixed;
    inset: 24px auto 24px 50%;
    transform: translateX(-50%);
    z-index: 65;
    width: min(820px, calc(100vw - 40px));
    display: flex;
    flex-direction: column;
    border-radius: var(--radius-sheet);
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--ink);
    box-shadow: 0 24px 64px -24px var(--shadow);
  }
  .head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    padding: 16px 20px 12px;
    border-bottom: 1px solid var(--line-soft);
  }
  .head h2 {
    margin: 0;
    font-family: var(--serif);
    font-size: 21px;
    font-weight: 400;
    letter-spacing: -0.005em;
  }
  .sub {
    margin: 3px 0 0;
    font-size: 12px;
    color: var(--ink-3);
  }
  .x {
    width: 32px;
    height: 32px;
    display: grid;
    place-items: center;
    border-radius: var(--radius-sm);
    color: var(--ink-3);
  }
  .x:hover {
    color: var(--ink);
    background: var(--bg-hover);
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 16px 20px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .empty {
    padding: 28px 16px;
    text-align: center;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 14px;
    color: var(--ink-2);
  }
  .toolbar {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .toolbar .quiet-button {
    padding: 5px 11px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: transparent;
    color: var(--ink-2);
    font-size: 13px;
    cursor: pointer;
  }
  .toolbar .quiet-button:hover:not(:disabled) {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .banner {
    margin: 0;
    padding: 10px 12px;
    border-radius: var(--radius-btn);
    border: 1px solid var(--line);
    font-size: 13px;
  }
  .err {
    color: var(--shu);
  }
  .warn {
    color: var(--kaki);
  }
  .note {
    margin: 0;
    font-size: 12px;
    color: var(--ink-3);
  }
  .scene,
  .group {
    border: 1px solid var(--line-soft);
    border-radius: var(--radius-btn);
    padding: 12px 14px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    background: var(--bg-raise);
  }
  .scene-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  .scene-head > div:first-child {
    flex: 1 1 auto;
    min-width: 0;
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }
  .mode-sel {
    flex: none;
    width: 196px;
  }
  .scene-head h4 {
    margin: 0;
    font-size: 14px;
    font-weight: 500;
  }
  .badge,
  .kind-pill {
    display: inline-block;
    font-size: 12px;
    padding: 1px 7px;
    border-radius: var(--radius-sm);
    background: var(--bg);
    border: 1px solid var(--line-soft);
    color: var(--ink-2);
  }
  .change {
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    background: var(--bg);
    border: 1px solid var(--line-soft);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .card-row,
  .opt-row {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
    cursor: pointer;
  }
  .card-row input,
  .opt-row input {
    accent-color: var(--akari);
  }
  .inc-lbl {
    font-weight: 500;
  }
  .meta {
    font-size: 12px;
    color: var(--ink-3);
  }
  .diff-line {
    font-size: 13px;
    line-height: 1.55;
    word-break: break-word;
  }
  .comment-box {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 13px;
    line-height: 1.55;
  }
  .comment-anchor {
    margin: 0;
    padding-left: 10px;
    border-left: 2px solid var(--line);
    color: var(--ink-3);
    font-style: italic;
  }
  .comment-note {
    margin: 0;
    color: var(--ink);
  }
  .ctx {
    color: var(--ink-3);
  }
  .del {
    text-decoration: line-through;
    color: var(--shu);
    margin-inline: 2px;
  }
  .ins {
    text-decoration: underline;
    color: var(--koke);
    margin-inline: 2px;
  }
  .conflict-box {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 13px;
    padding: 8px 10px;
    border-left: 2px solid var(--kaki);
    background: var(--bg);
  }
  .conflict-box p {
    margin: 0;
  }
  .replies {
    margin: 0;
    padding-left: 18px;
    font-size: 12px;
    color: var(--ink-2);
  }
  .reason {
    margin: 0;
    font-size: 12px;
    color: var(--ink-3);
  }
  .summary {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .summary h3 {
    margin: 0;
    font-size: 15px;
  }
  .summary p {
    margin: 0;
    font-size: 13px;
  }
  .foot {
    display: flex;
    justify-content: flex-end;
    gap: 10px;
    padding: 12px 20px;
    border-top: 1px solid var(--line-soft);
  }
</style>
