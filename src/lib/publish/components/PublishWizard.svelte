<script lang="ts">
  import { untrack } from 'svelte';
  import Select from '../../components/ui/Select.svelte';
  import { tp } from '../i18n';
  import { normalizeLangTag, slugifyTitle, validateNewSiteSlug } from '../slug';
  import { publishStore } from '../store.svelte';

  const meta = $derived(publishStore.status?.book_meta ?? null);
  const chapters = $derived(publishStore.plan?.chapters ?? []);

  let step = $state<1 | 2 | 3>(1);
  let title = $state('');
  let author = $state('');
  let slug = $state('');
  let lang = $state('en');
  let kind = $state<'serial' | 'book'>('serial');
  let blurb = $state('');
  let selected = $state<Record<string, boolean>>({});
  let metaInitialized = $state(false);
  let chaptersInitialized = $state(false);
  let slugTouched = $state(false);

  $effect(() => {
    if (metaInitialized || !meta) return;
    untrack(() => {
      title = meta.title || '';
      author = meta.author || '';
      slug = slugifyTitle(meta.title || 'my-book');
      lang = meta.lang || 'en';
      kind = meta.kind === 'book' ? 'book' : 'serial';
      blurb = meta.blurb || '';
      metaInitialized = true;
    });
  });

  $effect(() => {
    if (chaptersInitialized || chapters.length === 0) return;
    untrack(() => {
      const picks: Record<string, boolean> = {};
      for (const ch of chapters) {
        if (ch.preselected || ch.status?.toLowerCase() === 'done' || ch.status?.toLowerCase() === 'revised') {
          picks[ch.node_id] = true;
        }
      }
      if (Object.keys(picks).length === 0) {
        picks[chapters[0].node_id] = true;
      }
      selected = picks;
      chaptersInitialized = true;
    });
  });

  $effect(() => {
    if (publishStore.slugTakenBanner) {
      step = 1;
    }
  });

  const slugValid = $derived(validateNewSiteSlug(slug) === null);
  const langNorm = $derived(normalizeLangTag(lang));
  const step1Valid = $derived(
    slugValid && title.trim().length > 0 && author.trim().length > 0 && langNorm !== null,
  );
  const pickedIds = $derived(chapters.filter((c) => selected[c.node_id]).map((c) => c.node_id));
  const pickedWords = $derived(
    chapters.filter((c) => selected[c.node_id]).reduce((acc, c) => acc + c.word_count, 0),
  );

  function selectReady() {
    const next: Record<string, boolean> = {};
    for (const ch of chapters) {
      const st = ch.status?.toLowerCase() ?? '';
      if (st === 'done' || st === 'revised' || ch.preselected) next[ch.node_id] = true;
    }
    selected = next;
  }

  function clearSelection() {
    selected = {};
  }

  function toggleChapter(id: string) {
    selected = { ...selected, [id]: !selected[id] };
  }

  async function launch() {
    if (!step1Valid || !langNorm || pickedIds.length === 0) return;
    await publishStore.createSite({
      slug: slug.trim().toLowerCase(),
      title: title.trim(),
      author: author.trim(),
      lang: langNorm,
      kind,
      subtitle: meta?.subtitle ?? null,
      blurb: blurb.trim() || null,
      status: meta?.status ?? 'ongoing',
      tags: meta?.tags ?? [],
      support_links: meta?.support_links ?? [],
      cover_path: meta?.cover_path ?? null,
      chapter_ids: pickedIds,
    });
  }
</script>

<div class="wizard" data-testid="publish-wizard" data-step={step}>
  <div class="step-meta">
    <span class="step-pill">{tp('publish.wizard.stepOf', { step })}</span>
    <h3>
      {step === 1
        ? tp('publish.wizard.step1Title')
        : step === 2
          ? tp('publish.wizard.step2Title')
          : tp('publish.wizard.step3Title')}
    </h3>
  </div>

  {#if publishStore.slugTakenBanner && step === 1}
    <p class="warn-box" data-testid="publish-slug-taken">{tp('publish.wizard.slugTaken')}</p>
  {/if}

  {#if step === 1}
    <div class="fields">
      <label class="field">
        <span>{tp('publish.wizard.slugLabel')}</span>
        <div class="slug-row">
          <input
            type="text"
            data-testid="publish-wizard-slug"
            bind:value={slug}
            oninput={() => {
              slugTouched = true;
              publishStore.slugTakenBanner = false;
            }}
          />
          <span class="suffix">{tp('publish.wizard.slugSuffix')}</span>
        </div>
        {#if slugTouched && !slugValid}
          <span class="field-err" data-testid="publish-slug-invalid">{tp('publish.wizard.slugInvalid')}</span>
        {:else}
          <span class="field-hint">{tp('publish.wizard.slugHint')}</span>
        {/if}
      </label>

      <label class="field">
        <span>{tp('publish.wizard.titleLabel')}</span>
        <input type="text" data-testid="publish-wizard-title" bind:value={title} maxlength={160} />
      </label>

      <label class="field">
        <span>{tp('publish.wizard.authorLabel')}</span>
        <input type="text" data-testid="publish-wizard-author" bind:value={author} maxlength={120} />
        {#if author.trim().length === 0}
          <span class="field-err">{tp('publish.wizard.authorRequired')}</span>
        {/if}
      </label>

      <div class="two-col">
        <label class="field">
          <span>{tp('publish.wizard.langLabel')}</span>
          <input type="text" data-testid="publish-wizard-lang" bind:value={lang} maxlength={20} />
          {#if langNorm === null}
            <span class="field-err">{tp('publish.wizard.langInvalid')}</span>
          {/if}
        </label>

        <div class="field">
          <span>{tp('publish.wizard.kindLabel')}</span>
          <Select
            testid="publish-wizard-kind"
            value={kind}
            options={[
              { value: 'serial', label: tp('publish.wizard.kindSerial') },
              { value: 'book', label: tp('publish.wizard.kindBook') },
            ]}
            onchange={(v) => (kind = v as 'serial' | 'book')}
          />
        </div>
      </div>

      <label class="field">
        <span>{tp('publish.wizard.blurbLabel')}</span>
        <textarea rows={3} data-testid="publish-wizard-blurb" bind:value={blurb} maxlength={4000}></textarea>
      </label>
    </div>

    <div class="nav-row">
      <button
        type="button"
        class="btn-primary"
        data-testid="publish-wizard-next-1"
        disabled={!step1Valid}
        onclick={() => (step = 2)}
      >
        {tp('publish.continue')}
      </button>
    </div>
  {:else if step === 2}
    <div class="pick-tools">
      <button type="button" class="btn-ghost" onclick={selectReady}>{tp('publish.wizard.selectDone')}</button>
      <button type="button" class="btn-ghost" onclick={clearSelection}>{tp('publish.wizard.selectNone')}</button>
    </div>

    {#if chapters.length === 0}
      <p class="empty">{tp('publish.wizard.noChapters')}</p>
    {:else}
      {#if publishStore.plan?.warnings.length}
      <div class="warn-box" data-testid="publish-plan-warnings">
        {#each publishStore.plan.warnings as w, idx (idx)}
          <p>{w}</p>
        {/each}
      </div>
    {/if}

    <div class="chap-list" data-testid="publish-wizard-chapters">
        {#each chapters as ch (ch.node_id)}
          <label class="chap-row">
            <input
              type="checkbox"
              checked={!!selected[ch.node_id]}
              onchange={() => toggleChapter(ch.node_id)}
            />
            <span class="chap-title">{ch.title}</span>
            <span class="chap-words">{tp('publish.drop.words', { count: ch.word_count })}</span>
          </label>
        {/each}
      </div>
    {/if}

    <p class="summary">{tp('publish.wizard.selectedSummary', { count: pickedIds.length, words: pickedWords })}</p>

    <div class="nav-row">
      <button type="button" class="btn-secondary" onclick={() => (step = 1)}>{tp('publish.back')}</button>
      <button
        type="button"
        class="btn-primary"
        data-testid="publish-wizard-next-2"
        disabled={pickedIds.length === 0}
        onclick={() => (step = 3)}
      >
        {tp('publish.continue')}
      </button>
    </div>
  {:else}
    <div class="review-card" data-testid="publish-wizard-review">
      <p class="review-title">{title.trim()}</p>
      <p class="review-meta">{author.trim()} · {langNorm}</p>
      <p class="review-confirm">
        {tp('publish.wizard.publicConfirm', { slug: slug.trim().toLowerCase() })}
      </p>
      <p class="summary">{tp('publish.wizard.selectedSummary', { count: pickedIds.length, words: pickedWords })}</p>
    </div>

    <div class="nav-row">
      <button type="button" class="btn-secondary" disabled={publishStore.busy} onclick={() => (step = 2)}>
        {tp('publish.back')}
      </button>
      <button
        type="button"
        class="btn-primary"
        data-testid="publish-wizard-launch"
        disabled={publishStore.busy || pickedIds.length === 0}
        onclick={() => void launch()}
      >
        {publishStore.busy ? tp('publish.wizard.launching') : tp('publish.wizard.launch')}
      </button>
    </div>
  {/if}
</div>

<style>
  .wizard {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .step-meta {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .step-pill {
    align-self: flex-start;
    padding: 1px 8px;
    border: 1px solid var(--line);
    border-radius: var(--radius-pill);
    font-size: 11px;
    color: var(--ink-3);
  }
  h3 {
    margin: 0;
    font-family: var(--serif);
    font-size: 15.5px;
    font-weight: 500;
    color: var(--ink);
  }
  .warn-box {
    margin: 0;
    padding: 8px 10px;
    border: 1px solid color-mix(in srgb, var(--shu) 55%, transparent);
    border-radius: var(--radius-card);
    background: color-mix(in srgb, var(--shu) 8%, transparent);
    color: var(--shu);
    font-size: 12px;
  }
  .fields {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 12px;
    color: var(--ink-2);
  }
  .field input,
  .field textarea {
    padding: 6px 8px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--bg);
    color: var(--ink);
    font: inherit;
    font-size: 12.5px;
  }
  .slug-row {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .slug-row input {
    flex: 1;
    min-width: 0;
  }
  .suffix {
    font-family: ui-monospace, monospace;
    font-size: 11.5px;
    color: var(--ink-3);
    white-space: nowrap;
  }
  .two-col {
    display: grid;
    grid-template-columns: 1fr 1.3fr;
    gap: 8px;
  }
  .field-hint {
    font-size: 11px;
    color: var(--ink-3);
  }
  .field-err {
    font-size: 11px;
    color: var(--shu);
  }
  .pick-tools {
    display: flex;
    gap: 6px;
  }
  .chap-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
    max-height: 280px;
    overflow-y: auto;
    border: 1px solid var(--line);
    border-radius: var(--radius-card);
    padding: 6px;
  }
  .chap-row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 5px 6px;
    border-radius: var(--radius-sm);
    font-size: 12.5px;
    color: var(--ink);
    cursor: pointer;
  }
  .chap-row:hover {
    background: var(--bg-hover);
  }
  .chap-title {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .chap-words {
    font-size: 11px;
    color: var(--ink-3);
    white-space: nowrap;
  }
  .review-card {
    padding: 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius-card);
    background: var(--bg-raise);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .review-title {
    margin: 0;
    font-family: var(--serif);
    font-size: 15px;
    font-weight: 500;
    color: var(--ink);
  }
  .review-meta,
  .review-confirm,
  .summary,
  .empty {
    margin: 0;
    font-size: 12px;
    color: var(--ink-2);
  }
  .nav-row {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    padding-top: 4px;
  }
  .btn-primary,
  .btn-secondary,
  .btn-ghost {
    padding: 5px 12px;
    min-height: 30px;
    border-radius: var(--radius-btn);
    font: inherit;
    font-size: 12.5px;
    cursor: pointer;
  }
  .btn-primary {
    border: 1px solid color-mix(in srgb, var(--akari) 55%, transparent);
    background: color-mix(in srgb, var(--akari) 12%, transparent);
    color: var(--ink);
    font-weight: 500;
  }
  .btn-secondary {
    border: 1px solid var(--line);
    background: transparent;
    color: var(--ink-2);
  }
  .btn-ghost {
    border: 1px solid transparent;
    background: transparent;
    color: var(--ink-3);
    padding: 3px 8px;
    min-height: 26px;
    font-size: 12px;
  }
  .btn-ghost:hover {
    background: var(--bg-hover);
    color: var(--ink);
  }
  button:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }
</style>
