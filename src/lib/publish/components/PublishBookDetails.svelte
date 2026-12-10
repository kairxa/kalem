<script lang="ts">
  import { untrack } from 'svelte';
  import Select from '../../components/ui/Select.svelte';
  import type { PublishBookMeta } from '../../ipc/types/PublishBookMeta';
  import type { PublishSupportLink } from '../../ipc/types/PublishSupportLink';
  import { tp } from '../i18n';
  import { publishStore } from '../store.svelte';

  let { meta, onclose }: { meta: PublishBookMeta; onclose: () => void } = $props();

  let title = $state(untrack(() => meta.title));
  let subtitle = $state(untrack(() => meta.subtitle ?? ''));
  let author = $state(untrack(() => meta.author));
  let lang = $state(untrack(() => meta.lang));
  let status = $state(untrack(() => meta.status));
  let blurb = $state(untrack(() => meta.blurb));
  let tagsText = $state(untrack(() => meta.tags.join(', ')));
  let coverPath = $state(untrack(() => meta.cover_path ?? ''));
  let links = $state<PublishSupportLink[]>(untrack(() => meta.support_links.map((l) => ({ ...l }))));

  function addLink() {
    if (links.length >= 10) return;
    links = [...links, { label: '', url: '' }];
  }

  function removeLink(idx: number) {
    links = links.filter((_, i) => i !== idx);
  }

  async function save() {
    const tags = tagsText
      .split(',')
      .map((s) => s.trim())
      .filter(Boolean);
    const cleanLinks = links
      .map((l) => ({ label: l.label.trim(), url: l.url.trim() }))
      .filter((l) => l.label.length > 0 && l.url.length > 0);
    const ok = await publishStore.updateMetadata({
      title: title.trim() || undefined,
      subtitle: subtitle.trim() || null,
      author: author.trim() || undefined,
      lang: lang.trim() || undefined,
      blurb,
      status,
      tags,
      support_links: cleanLinks,
      cover_path: coverPath.trim() || null,
    });
    if (ok) onclose();
  }
</script>

<div class="details" data-testid="publish-book-details">
  <div class="head">
    <h3>{tp('publish.meta.heading')}</h3>
    <button type="button" class="btn-ghost" onclick={onclose}>{tp('publish.back')}</button>
  </div>

  <label class="field">
    <span>{tp('publish.wizard.titleLabel')}</span>
    <input type="text" bind:value={title} maxlength={160} />
  </label>

  <label class="field">
    <span>{tp('publish.meta.subtitle')}</span>
    <input type="text" bind:value={subtitle} maxlength={240} />
  </label>

  <label class="field">
    <span>{tp('publish.wizard.authorLabel')}</span>
    <input type="text" bind:value={author} maxlength={120} />
  </label>

  <div class="two-col">
    <label class="field">
      <span>{tp('publish.wizard.langLabel')}</span>
      <input type="text" bind:value={lang} maxlength={20} />
    </label>
    <div class="field">
      <span>{tp('publish.meta.status')}</span>
      <Select
        testid="publish-meta-status"
        value={status}
        options={[
          { value: 'ongoing', label: tp('publish.meta.statusOngoing') },
          { value: 'complete', label: tp('publish.meta.statusComplete') },
          { value: 'hiatus', label: tp('publish.meta.statusHiatus') },
        ]}
        onchange={(v) => (status = v)}
      />
    </div>
  </div>

  <label class="field">
    <span>{tp('publish.wizard.blurbLabel')}</span>
    <textarea rows={3} bind:value={blurb} maxlength={4000}></textarea>
  </label>

  <label class="field">
    <span>{tp('publish.meta.tags')}</span>
    <input type="text" bind:value={tagsText} />
  </label>

  <label class="field">
    <span>{tp('publish.meta.coverPath')}</span>
    <input type="text" bind:value={coverPath} />
  </label>

  <div class="links-sec">
    <div class="links-head">
      <span>{tp('publish.meta.supportLinks')}</span>
      <button type="button" class="btn-ghost" onclick={addLink}>{tp('publish.meta.addLink')}</button>
    </div>
    {#each links as link, idx (idx)}
      <div class="link-row">
        <input type="text" placeholder={tp('publish.meta.linkLabel')} bind:value={link.label} />
        <input type="url" placeholder={tp('publish.meta.linkUrl')} bind:value={link.url} />
        <button type="button" class="btn-ghost" aria-label={tp('publish.meta.removeLink')} onclick={() => removeLink(idx)}>×</button>
      </div>
    {/each}
  </div>

  <div class="foot">
    <button type="button" class="btn-secondary" onclick={onclose}>{tp('publish.cancel')}</button>
    <button type="button" class="btn-primary" disabled={publishStore.busy} onclick={() => void save()}>
      {tp('publish.save')}
    </button>
  </div>
</div>

<style>
  .details {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .head,
  .links-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  h3 {
    margin: 0;
    font-family: var(--serif);
    font-size: 15px;
    font-weight: 500;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 12px;
    color: var(--ink-2);
  }
  .field input,
  .field textarea,
  .link-row input {
    padding: 5px 8px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--bg);
    color: var(--ink);
    font: inherit;
    font-size: 12.5px;
  }
  .two-col {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }
  .links-sec {
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: 12px;
    color: var(--ink-2);
  }
  .link-row {
    display: grid;
    grid-template-columns: 1fr 1.4fr auto;
    gap: 4px;
  }
  .foot {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    padding-top: 4px;
  }
  .btn-primary,
  .btn-secondary,
  .btn-ghost {
    padding: 5px 12px;
    min-height: 28px;
    border-radius: var(--radius-btn);
    font: inherit;
    font-size: 12px;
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
    padding: 3px 7px;
  }
</style>
