<script lang="ts">
  import { onDestroy } from 'svelte';
  import { t } from '../../i18n';
  import { open } from '../../ipc/dialog';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { project } from '../../stores/project.svelte';
  import { ui } from '../../stores/ui.svelte';
  import type { PageBlock, StoryboardDoc } from '../../storyboard/index';
  import {
    buildAddBlockSpec,
    buildDeleteBlockSpec,
    buildMergeSpreadSpec,
    buildReorderBlockSpec,
    buildSplitSpreadSpec,
    buildUpdateBlockSpec,
    extractBlockBodyText,
  } from '../../storyboard/mutations';
  import { storyboardStore } from '../../storyboard/store.svelte';

  let {
    docId,
    docPath,
    body,
    parsed,
    block,
    folioLabel,
    onselect,
  }: {
    docId: string;
    docPath: string;
    body: string;
    parsed: StoryboardDoc;
    block: PageBlock | null;
    folioLabel: string;
    onselect: (idx: number | null) => void;
  } = $props();

  let labelDraft = $state('');
  let bodyDraft = $state('');
  let labelFocused = $state(false);
  let bodyFocused = $state(false);
  let lastBlockIdx = -1;
  let labelTimer: ReturnType<typeof setTimeout> | null = null;
  let bodyTimer: ReturnType<typeof setTimeout> | null = null;
  let dragging = $state(false);
  const nl = $derived(parsed.newline === 'cr_lf' ? '\r\n' : '\n');

  onDestroy(() => {
    if (labelTimer) clearTimeout(labelTimer);
    if (bodyTimer) clearTimeout(bodyTimer);
  });

  $effect(() => {
    const idx = block?.index ?? -1;
    const switched = idx !== lastBlockIdx;
    lastBlockIdx = idx;
    if (switched || !labelFocused) labelDraft = block?.label ?? '';
    if (switched || !bodyFocused) bodyDraft = block ? extractBlockBodyText(body, block, nl) : '';
  });

  const roughSrc = $derived(
    block?.rough ? storyboardStore.roughSrc(docPath, block.rough.path) : null,
  );
  const roughMissing = $derived(
    Boolean(block?.rough && !storyboardStore.hasRough(docPath, block.rough.path)),
  );
  const canMerge = $derived(
    Boolean(
      block &&
        block.kind === 'page' &&
        parsed.blocks[block.index + 1]?.kind === 'page',
    ),
  );

  function runEdit(fn: (state: import('@codemirror/state').EditorState) => import('@codemirror/state').TransactionSpec | null) {
    if (storyboardStore.attaching) return Promise.resolve(false);
    if (parsed.has_conflict_markers) {
      ui.toast(t('storyboard.conflictNotice'), 'warn');
      return Promise.resolve(false);
    }
    const expected = project.session;
    return editorSession.edit(docId, fn, () => project.session === expected);
  }

  function scheduleLabelSave() {
    if (labelTimer) clearTimeout(labelTimer);
    labelTimer = setTimeout(() => {
      labelTimer = null;
      saveLabel();
    }, 250);
  }

  function scheduleBodySave() {
    if (bodyTimer) clearTimeout(bodyTimer);
    bodyTimer = setTimeout(() => {
      bodyTimer = null;
      saveBody();
    }, 250);
  }

  function saveLabel() {
    if (!block) return;
    if ((labelDraft.trim() || null) === (block.label ?? null)) return;
    void runEdit((state) => buildUpdateBlockSpec(state, block.index, { label: labelDraft }));
  }

  function toggleReveal() {
    if (!block) return;
    void runEdit((state) =>
      buildUpdateBlockSpec(state, block.index, { hasReveal: !block.has_reveal }),
    );
  }

  function saveBody() {
    if (!block) return;
    const prev = extractBlockBodyText(body, block, nl);
    if (bodyDraft.trimEnd() === prev.trimEnd()) return;
    void runEdit((state) => buildUpdateBlockSpec(state, block.index, { bodyText: bodyDraft }));
  }

  function addPanel() {
    if (!block) return;
    const next = bodyDraft.trim().length ? `${bodyDraft.trimEnd()}${nl}${nl}### Panel${nl}` : `### Panel${nl}`;
    bodyDraft = next;
    void runEdit((state) => buildUpdateBlockSpec(state, block.index, { bodyText: next }));
  }

  async function pickRough() {
    if (!block) return;
    const picked = await open({
      multiple: false,
      filters: [{ name: 'Images', extensions: ['png', 'jpg', 'jpeg', 'webp', 'gif', 'bmp', 'tif', 'tiff'] }],
    });
    if (typeof picked === 'string' && picked) {
      await storyboardStore.attachRoughFromPath(docId, block.index, picked);
    }
  }

  function onDrop(e: DragEvent) {
    e.preventDefault();
    dragging = false;
    if (!block || block.kind === 'blank') return;
    const files = e.dataTransfer?.files;
    if (files?.length) void storyboardStore.attachRoughFiles(docId, block.index, files);
  }

  async function moveBlock(delta: -1 | 1) {
    if (!block) return;
    const target = block.index + delta;
    if (target < 0 || target >= parsed.blocks.length) return;
    if (await runEdit((state) => buildReorderBlockSpec(state, block.index, target))) {
      onselect(target);
    }
  }

  async function insertBlankBefore() {
    if (!block) return;
    if (await runEdit((state) => buildAddBlockSpec(state, 'blank', block.index, true))) {
      onselect(block.index + 1);
    }
  }

  async function mergeSpread() {
    if (!block) return;
    if (await runEdit((state) => buildMergeSpreadSpec(state, block.index))) {
      onselect(block.index);
    }
  }

  async function splitSpread() {
    if (!block) return;
    if (await runEdit((state) => buildSplitSpreadSpec(state, block.index))) {
      onselect(block.index);
    }
  }

  async function deletePage() {
    if (!block) return;
    const idx = block.index;
    if (await runEdit((state) => buildDeleteBlockSpec(state, idx))) {
      onselect(Math.max(0, Math.min(idx, parsed.blocks.length - 2)));
    }
  }
</script>

<aside class="sb-insp" aria-label={t('storyboard.selected')} data-testid="storyboard-inspector">
  {#if !block}
    <p class="empty-msg">{t('storyboard.selectPrompt')}</p>
  {:else}
    <div class="insp-head">
      <div>
        <div class="insp-kicker">{t('storyboard.selected')}</div>
        <h2 class="insp-title">{folioLabel}</h2>
      </div>
      <div class="move-btns">
        <button
          type="button"
          class="icon-btn"
          aria-label={t('storyboard.moveUp')}
          disabled={block.index === 0}
          data-testid="inspector-move-up"
          onclick={() => void moveBlock(-1)}
        >↑</button>
        <button
          type="button"
          class="icon-btn"
          aria-label={t('storyboard.moveDown')}
          disabled={block.index >= parsed.blocks.length - 1}
          data-testid="inspector-move-down"
          onclick={() => void moveBlock(1)}
        >↓</button>
      </div>
    </div>

    <div class="field">
      <label for="sb-page-label">{t('storyboard.pageLabel')}</label>
      <input
        id="sb-page-label"
        type="text"
        data-testid="inspector-page-label"
        placeholder={t('storyboard.pageLabelPlaceholder')}
        bind:value={labelDraft}
        onfocus={() => (labelFocused = true)}
        oninput={scheduleLabelSave}
        onblur={() => {
          labelFocused = false;
          if (labelTimer) { clearTimeout(labelTimer); labelTimer = null; }
          saveLabel();
        }}
        onkeydown={(e) => e.key === 'Enter' && saveLabel()}
      />
    </div>

    {#if block.kind !== 'blank'}
      <label class="check-row">
        <input
          type="checkbox"
          checked={block.has_reveal}
          data-testid="inspector-reveal-toggle"
          onchange={toggleReveal}
        />
        <span>{t('storyboard.revealToggle')}</span>
      </label>

      <div
        class="rough-zone"
        class:is-drag={dragging}
        data-storyboard-drop
        data-testid="inspector-rough-drop"
        role="region"
        aria-label={t('storyboard.attachRough')}
        ondragover={(e) => { e.preventDefault(); dragging = true; }}
        ondragleave={() => (dragging = false)}
        ondrop={onDrop}
      >
        {#if roughSrc}
          <img class="rough-preview" src={roughSrc} alt={folioLabel} />
        {:else if roughMissing}
          <div class="missing-box" data-testid="inspector-rough-missing">
            <strong>{t('storyboard.missingRough')}</strong>
            <span>{t('storyboard.missingRoughHint')}</span>
          </div>
        {:else}
          <div class="drop-hint">{t('storyboard.dropRoughHint')}</div>
        {/if}

        <div class="rough-btns">
          <button type="button" class="btn" data-testid="inspector-attach-rough" onclick={() => void pickRough()}>
            {block.rough ? t('storyboard.replaceRough') : t('storyboard.attachRough')}
          </button>
          {#if block.rough}
            <button
              type="button"
              class="btn"
              data-testid="inspector-remove-rough"
              onclick={() => void storyboardStore.removeRough(docId, block.index)}
            >{t('storyboard.removeRough')}</button>
          {/if}
        </div>
      </div>

      <div class="field">
        <div class="panels-head">
          <label for="sb-panels-body">{t('storyboard.panels')}</label>
          <button type="button" class="mini-btn" data-testid="inspector-add-panel" onclick={addPanel}>
            {t('storyboard.addPanel')}
          </button>
        </div>
        <textarea
          id="sb-panels-body"
          rows="8"
          data-testid="inspector-panels-body"
          placeholder={t('storyboard.panelPlaceholder')}
          bind:value={bodyDraft}
          onfocus={() => (bodyFocused = true)}
          oninput={scheduleBodySave}
          onblur={() => {
            bodyFocused = false;
            if (bodyTimer) { clearTimeout(bodyTimer); bodyTimer = null; }
            saveBody();
          }}
        ></textarea>
      </div>
    {/if}

    <div class="struct-actions">
      <button type="button" class="btn" data-testid="inspector-blank-before" onclick={() => void insertBlankBefore()}>
        {t('storyboard.blankBefore')}
      </button>
      {#if canMerge}
        <button type="button" class="btn" data-testid="inspector-merge-spread" onclick={() => void mergeSpread()}>
          {t('storyboard.mergeSpread')}
        </button>
      {/if}
      {#if block.kind === 'spread'}
        <button type="button" class="btn" data-testid="inspector-split-spread" onclick={() => void splitSpread()}>
          {t('storyboard.splitSpread')}
        </button>
      {/if}
      <button type="button" class="btn danger" data-testid="inspector-delete-page" onclick={() => void deletePage()}>
        {t('storyboard.deletePage')}
      </button>
    </div>
  {/if}
</aside>

<style>
  .sb-insp {
    width: 300px;
    flex-shrink: 0;
    border-left: 1px solid var(--line);
    background: var(--bg-raise);
    color: var(--ink);
    padding: 14px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 12px;
    font-family: var(--sans);
    font-size: 0.82rem;
  }
  .empty-msg {
    color: var(--ink-3);
    margin: 0;
  }
  .insp-head {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 8px;
  }
  .insp-kicker {
    font-size: 0.7rem;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--ink-3);
  }
  .insp-title {
    margin: 2px 0 0;
    font-size: 1rem;
  }
  .move-btns {
    display: flex;
    gap: 4px;
  }
  .icon-btn {
    border: 1px solid var(--line);
    border-radius: 5px;
    background: var(--bg);
    color: var(--ink);
    padding: 3px 8px;
    cursor: pointer;
  }
  .icon-btn:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .field label {
    color: var(--ink-2);
    font-size: 0.75rem;
  }
  .field input,
  .field textarea {
    border: 1px solid var(--line);
    border-radius: 5px;
    background: var(--bg);
    color: var(--ink);
    padding: 6px 8px;
    font: inherit;
  }
  .field textarea {
    font-family: ui-monospace, monospace;
    font-size: 0.78rem;
    line-height: 1.45;
    resize: vertical;
  }
  .check-row {
    display: flex;
    align-items: center;
    gap: 8px;
    cursor: pointer;
  }
  .rough-zone {
    border: 1px dashed var(--line);
    border-radius: 6px;
    padding: 8px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    background: var(--bg);
  }
  .rough-zone.is-drag {
    border-color: var(--akari);
  }
  .rough-preview {
    width: 100%;
    max-height: 220px;
    object-fit: contain;
    border-radius: 4px;
    background: var(--bg-drawer);
  }
  .missing-box {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 8px;
    border: 1px solid var(--shu);
    border-radius: 4px;
    color: var(--shu);
    font-size: 0.76rem;
  }
  .drop-hint {
    color: var(--ink-3);
    text-align: center;
    padding: 16px 8px;
    font-size: 0.76rem;
  }
  .rough-btns {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }
  .panels-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }
  .mini-btn,
  .btn {
    border: 1px solid var(--line);
    border-radius: 5px;
    background: var(--bg);
    color: var(--ink);
    padding: 5px 9px;
    cursor: pointer;
    font: inherit;
    font-size: 0.78rem;
  }
  .btn:hover,
  .mini-btn:hover {
    border-color: var(--akari);
  }
  .btn.danger {
    color: var(--shu);
  }
  .struct-actions {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding-top: 8px;
    border-top: 1px solid var(--line);
  }
</style>
