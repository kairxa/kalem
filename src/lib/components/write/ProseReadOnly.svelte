<script lang="ts">
  import { convertFileSrc } from '@tauri-apps/api/core';
  import { t } from '../../i18n';
  import { assets } from '../../stores/assets.svelte';
  import { parseReadonlyMarkdown, type ReadonlyBlock, type ReadonlyInline } from '../../writing/readonlyMarkdown';

  let {
    text,
    docPath = null,
    comic = false,
    fullSize = false,
    activeBlockIndex = null,
  }: {
    text: string;
    docPath?: string | null;
    comic?: boolean;
    fullSize?: boolean;
    activeBlockIndex?: number | null;
  } = $props();

  const parsed = $derived(parseReadonlyMarkdown(text, { docPath, comic }));

  function assetUrl(path: string | null): string | null {
    if (!path || !assets.has(path)) return null;
    const base = convertFileSrc(path, 'kalem-asset');
    const v = assets.version;
    return v ? `${base}${base.includes('?') ? '&' : '?'}v=${v}` : base;
  }
</script>

{#snippet renderInlines(nodes: ReadonlyInline[])}
  {#each nodes as node}
    {#if node.kind === 'text'}
      {node.text}
    {:else if node.kind === 'em'}
      <em>{@render renderInlines(node.children)}</em>
    {:else if node.kind === 'strong'}
      <strong>{@render renderInlines(node.children)}</strong>
    {:else if node.kind === 'strike'}
      <del>{@render renderInlines(node.children)}</del>
    {:else if node.kind === 'code'}
      <code class="ro-code">{node.text}</code>
    {:else if node.kind === 'link'}
      <span class="ro-link">{@render renderInlines(node.children)}</span>
    {:else if node.kind === 'footnoteRef'}
      <sup class="ro-fnref">{node.label}</sup>
    {:else if node.kind === 'ruby'}
      <ruby class="ro-ruby">{node.base}<rp>(</rp><rt class="ro-rt">{node.reading}</rt><rp>)</rp></ruby>
    {:else if node.kind === 'image'}
      {@const url = assetUrl(node.assetPath)}
      {#if url}
        <img class="ro-img" src={url} alt={node.alt} loading="lazy" />
      {:else if node.alt}
        <span class="ro-alt">[{node.alt}]</span>
      {/if}
    {:else if node.kind === 'break'}
      <br />
    {/if}
  {/each}
{/snippet}

{#snippet renderBlocks(blocks: ReadonlyBlock[], topLevel = false)}
  {#each blocks as block, i}
    {@const active = topLevel && activeBlockIndex === i}
    {#if block.kind === 'heading'}
      {#if block.level === 1}
        <h2 class="ro-h1" class:ro-active={active}>{@render renderInlines(block.children)}</h2>
      {:else if block.level === 2}
        <h3 class="ro-h2" class:ro-active={active}>{@render renderInlines(block.children)}</h3>
      {:else if block.level === 3}
        <h4 class="ro-h3" class:ro-active={active}>{@render renderInlines(block.children)}</h4>
      {:else}
        <h5 class="ro-h4" class:ro-active={active}>{@render renderInlines(block.children)}</h5>
      {/if}
    {:else if block.kind === 'paragraph'}
      <p class="ro-p" class:ro-active={active}>{@render renderInlines(block.children)}</p>
    {:else if block.kind === 'blockquote'}
      <blockquote class="ro-quote" class:ro-active={active}>{@render renderBlocks(block.children)}</blockquote>
    {:else if block.kind === 'list'}
      {#if block.ordered}
        <ol class="ro-list" class:ro-active={active}>
          {#each block.items as item}
            <li>{@render renderBlocks(item)}</li>
          {/each}
        </ol>
      {:else}
        <ul class="ro-list" class:ro-active={active}>
          {#each block.items as item}
            <li>{@render renderBlocks(item)}</li>
          {/each}
        </ul>
      {/if}
    {:else if block.kind === 'code'}
      <pre class="ro-pre" class:ro-active={active}><code>{block.text}</code></pre>
    {:else if block.kind === 'rule'}
      <hr class="ro-rule" />
    {:else if block.kind === 'comicLine'}
      <p class="ro-comic ro-comic-{block.role}" class:ro-active={active}>
        {#if block.speaker}<span class="ro-speaker">{block.speaker}:</span>{' '}{/if}{block.text}
      </p>
    {/if}
  {/each}
{/snippet}

<div class="ro-prose" class:ro-full={fullSize} data-testid="readonly-prose">
  {#if parsed.blocks.length === 0 && parsed.footnotes.length === 0}
    <p class="ro-empty">{t('keepBeside.emptyDoc')}</p>
  {:else}
    {@render renderBlocks(parsed.blocks, true)}
    {#if parsed.footnotes.length > 0}
      <section class="ro-footnotes" aria-label={t('keepBeside.footnotes')}>
        {#each parsed.footnotes as fn}
          <p class="ro-fn">
            <span class="ro-fn-label">{fn.label}</span>
            <span>{@render renderInlines(fn.children)}</span>
          </p>
        {/each}
      </section>
    {/if}
    {#if parsed.truncated}
      <p class="ro-note">{t('keepBeside.plainNote')}</p>
    {/if}
  {/if}
</div>

<style>
  .ro-prose {
    font-family: var(--prose-font);
    font-size: calc(var(--prose-size, 17px) * 0.92);
    line-height: 1.7;
    color: var(--ink);
    word-wrap: break-word;
    user-select: text;
  }
  .ro-prose.ro-full {
    font-size: var(--prose-size, 17px);
  }
  .ro-active {
    background: color-mix(in oklch, var(--akari) 16%, transparent);
    border-radius: 4px;
    transition: background 140ms ease;
  }
  .ro-p {
    margin: 0 0 0.85em;
  }
  .ro-h1,
  .ro-h2,
  .ro-h3,
  .ro-h4 {
    font-family: var(--sans);
    color: var(--ink);
    margin: 1.2em 0 0.45em;
    line-height: 1.3;
  }
  .ro-h1 { font-size: 1.15em; font-weight: 600; }
  .ro-h2 { font-size: 1.05em; font-weight: 600; }
  .ro-h3, .ro-h4 { font-size: 0.95em; font-weight: 600; color: var(--ink-2); }
  .ro-quote {
    margin: 0.6em 0 0.9em;
    padding: 0 0 0 14px;
    border-left: 2px solid var(--line);
    color: var(--ink-2);
  }
  .ro-list {
    margin: 0 0 0.9em;
    padding-left: 1.4em;
  }
  .ro-list li :global(.ro-p) {
    margin-bottom: 0.35em;
  }
  .ro-code {
    font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
    font-size: 0.88em;
    padding: 1px 4px;
    border-radius: 3px;
    background: var(--bg-raise);
  }
  .ro-pre {
    margin: 0.7em 0 1em;
    padding: 10px 12px;
    border-radius: 6px;
    background: var(--bg-raise);
    font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
    font-size: 0.84em;
    overflow-x: auto;
    white-space: pre-wrap;
  }
  .ro-link {
    text-decoration: underline;
    text-decoration-color: var(--ink-dim);
    text-underline-offset: 3px;
  }
  .ro-fnref {
    font-family: var(--sans);
    font-size: 0.72em;
    color: var(--ink-2);
    margin-left: 1px;
  }
  .ro-ruby {
    ruby-position: over;
    ruby-align: center;
  }
  .ro-rt {
    font-size: 0.55em;
    line-height: 1;
    color: var(--ink-2);
  }
  .ro-img {
    display: block;
    max-width: 100%;
    height: auto;
    border-radius: 6px;
    margin: 0.6em 0;
  }
  .ro-alt {
    font-family: var(--sans);
    font-size: 0.85em;
    color: var(--ink-dim);
  }
  .ro-rule {
    border: 0;
    border-top: 1px solid var(--line);
    margin: 1.3em auto;
    width: 48px;
  }
  .ro-comic {
    margin: 0 0 0.55em;
    font-family: var(--sans);
    font-size: 0.92em;
  }
  .ro-comic-page {
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    margin-top: 1em;
  }
  .ro-comic-panel {
    font-weight: 600;
    color: var(--ink-2);
    margin-top: 0.75em;
  }
  .ro-speaker {
    font-weight: 600;
    color: var(--ink-2);
  }
  .ro-comic-sfx {
    font-style: italic;
    color: var(--ink-2);
  }
  .ro-comic-caption {
    padding-left: 10px;
    border-left: 2px solid var(--line);
    color: var(--ink-2);
  }
  .ro-footnotes {
    margin-top: 1.4em;
    padding-top: 0.9em;
    border-top: 1px solid var(--line);
    font-size: 0.88em;
    color: var(--ink-2);
  }
  .ro-fn {
    display: flex;
    gap: 8px;
    margin: 0 0 0.45em;
  }
  .ro-fn-label {
    font-family: var(--sans);
    font-size: 0.8em;
    color: var(--ink-dim);
    flex: none;
  }
  .ro-empty,
  .ro-note {
    font-family: var(--sans);
    font-size: 13px;
    color: var(--ink-dim);
    font-style: italic;
    margin: 0.4em 0;
  }
</style>
