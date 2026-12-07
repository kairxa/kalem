<script lang="ts">
  import { EDGE_KINDS, edgeKindLabel } from '../../../codex/pinboard-geometry';
  import { t } from '../../../i18n';
  import type { BoardEdgeKind } from '../../../ipc';
  import Select from '../../ui/Select.svelte';
  import { focusDialog, sheetKeys, viewModal } from '../../ui/sheet';

  interface Props {
    boardModal: 'create' | 'rename' | null;
    boardNameInput: string;
    edgeModal: { fromId: string; toId: string } | null;
    edgeKindInput: BoardEdgeKind;
    edgeLabelInput: string;
    textModal: { kind: 'text' | 'group'; nodeId: string | null } | null;
    textValueInput: string;
    onCloseBoard: () => void;
    onSubmitBoard: (e: Event) => void;
    onCloseEdge: () => void;
    onSubmitEdge: (e: Event) => void;
    onCloseText: () => void;
    onSubmitText: (e: Event) => void;
  }

  const uid = $props.id();

  let {
    boardModal,
    boardNameInput = $bindable(),
    edgeModal,
    edgeKindInput = $bindable(),
    edgeLabelInput = $bindable(),
    textModal,
    textValueInput = $bindable(),
    onCloseBoard,
    onSubmitBoard,
    onCloseEdge,
    onSubmitEdge,
    onCloseText,
    onSubmitText,
  }: Props = $props();
</script>

{#if boardModal}
  <div
    class="modal-scrim"
    role="presentation"
    onclick={(e) => {
      if (e.target === e.currentTarget) onCloseBoard();
    }}
  >
    <div
      class="pb-modal"
      role="dialog"
      aria-modal="true"
      aria-labelledby="{uid}-bm-title"
      tabindex="-1"
      data-chrome="sheet"
      data-testid="pb-board-modal"
      {@attach viewModal}
      {@attach focusDialog}
      onkeydown={(e) => sheetKeys(e, e.currentTarget, onCloseBoard)}
    >
      <form class="pb-form" onsubmit={onSubmitBoard}>
        <h2 id="{uid}-bm-title">
          {boardModal === 'create' ? t('pinboard.newBoard') : t('pinboard.renameBoard')}
        </h2>
        <input
          type="text"
          bind:value={boardNameInput}
          data-testid="pb-board-name-input"
          placeholder={t('pinboard.boardNamePlaceholder')}
          aria-label={t('pinboard.boardNamePlaceholder')}
          required
        />
        <div class="modal-actions">
          <button type="button" class="quiet-btn" onclick={onCloseBoard}>
            {t('pinboard.cancel')}
          </button>
          <button type="submit" class="primary-btn" data-testid="pb-board-modal-submit">
            {boardModal === 'create' ? t('pinboard.create') : t('pinboard.save')}
          </button>
        </div>
      </form>
    </div>
  </div>
{/if}

{#if edgeModal}
  <div
    class="modal-scrim"
    role="presentation"
    onclick={(e) => {
      if (e.target === e.currentTarget) onCloseEdge();
    }}
  >
    <div
      class="pb-modal"
      role="dialog"
      aria-modal="true"
      aria-labelledby="{uid}-em-title"
      tabindex="-1"
      data-chrome="sheet"
      data-testid="pb-edge-modal"
      {@attach viewModal}
      {@attach focusDialog}
      onkeydown={(e) => sheetKeys(e, e.currentTarget, onCloseEdge)}
    >
      <form class="pb-form" onsubmit={onSubmitEdge}>
        <h2 id="{uid}-em-title">{t('pinboard.connect')}</h2>
        <div class="form-row">
          <label for="{uid}-ek">{t('pinboard.edgeKind')}</label>
          <Select
            id="{uid}-ek"
            testid="pb-edge-kind"
            value={edgeKindInput}
            options={EDGE_KINDS.map((k) => ({ value: k, label: edgeKindLabel(k) }))}
            onchange={(v) => (edgeKindInput = v as BoardEdgeKind)}
          />
        </div>
        <div class="form-row">
          <label for="{uid}-el">{t('pinboard.edgeLabel')}</label>
          <input
            id="{uid}-el"
            type="text"
            bind:value={edgeLabelInput}
            data-testid="pb-edge-label"
            placeholder={t('pinboard.edgeLabelPlaceholder')}
          />
        </div>
        <div class="modal-actions">
          <button type="button" class="quiet-btn" onclick={onCloseEdge}>
            {t('pinboard.cancel')}
          </button>
          <button type="submit" class="primary-btn" data-testid="pb-edge-submit">
            {t('pinboard.save')}
          </button>
        </div>
      </form>
    </div>
  </div>
{/if}

{#if textModal}
  <div
    class="modal-scrim"
    role="presentation"
    onclick={(e) => {
      if (e.target === e.currentTarget) onCloseText();
    }}
  >
    <div
      class="pb-modal"
      role="dialog"
      aria-modal="true"
      aria-labelledby="{uid}-tm-title"
      tabindex="-1"
      data-chrome="sheet"
      data-testid="pb-text-modal"
      {@attach viewModal}
      {@attach focusDialog}
      onkeydown={(e) => sheetKeys(e, e.currentTarget, onCloseText)}
    >
      <form class="pb-form" onsubmit={onSubmitText}>
        <h2 id="{uid}-tm-title">
          {textModal.kind === 'group' ? t('pinboard.addGroup') : t('pinboard.addNote')}
        </h2>
        {#if textModal.kind === 'group'}
          <input
            type="text"
            bind:value={textValueInput}
            data-testid="pb-text-input"
            placeholder={t('pinboard.groupPlaceholder')}
            aria-label={t('pinboard.groupPlaceholder')}
            required
          />
        {:else}
          <textarea
            rows="4"
            bind:value={textValueInput}
            data-testid="pb-text-input"
            placeholder={t('pinboard.notePlaceholder')}
            aria-label={t('pinboard.notePlaceholder')}
            required
          ></textarea>
        {/if}
        <div class="modal-actions">
          <button type="button" class="quiet-btn" onclick={onCloseText}>
            {t('pinboard.cancel')}
          </button>
          <button type="submit" class="primary-btn" data-testid="pb-text-submit">
            {t('pinboard.save')}
          </button>
        </div>
      </form>
    </div>
  </div>
{/if}

<style>
  .modal-scrim {
    position: fixed;
    inset: 0;
    background: color-mix(in oklch, var(--shadow) 54%, transparent);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 16px;
    z-index: 40;
  }
  .pb-modal {
    width: min(380px, 100%);
    padding: 20px;
    border-radius: 10px;
    border: 1px solid var(--line);
    background: var(--bg-drawer);
  }
  .pb-form {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .pb-modal h2 {
    margin: 0;
    font-family: var(--serif);
    font-size: 18px;
    font-weight: 500;
  }
  .pb-modal input,
  .pb-modal textarea {
    padding: 8px 10px;
    border-radius: 6px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--ink);
    font-size: 13px;
    font-family: var(--sans);
  }
  .form-row {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .form-row label {
    font-size: 12px;
    color: var(--ink-2);
  }
  .modal-actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
