<script lang="ts">
  import { t, type MessageKey } from '../../../i18n';
  import type { CodexEntry, FamilyRelation } from '../../../ipc';
  import { RELATIONS } from '../../../names/family';
  import Select from '../../ui/Select.svelte';
  import { focusDialog, sheetKeys, viewModal } from '../../ui/sheet';

  interface Props {
    open: boolean;
    characters: readonly CodexEntry[];
    byId: ReadonlyMap<string, CodexEntry>;
    linkFromId: string;
    linkRelation: FamilyRelation;
    linkOfId: string;
    saving: boolean;
    onClose: () => void;
    onSubmit: (e: Event) => void;
  }

  const uid = $props.id();

  let {
    open,
    characters,
    byId,
    linkFromId = $bindable(),
    linkRelation = $bindable(),
    linkOfId = $bindable(),
    saving,
    onClose,
    onSubmit,
  }: Props = $props();
</script>

{#if open}
  <div
    class="modal-scrim"
    role="presentation"
    onclick={(e) => {
      if (e.target === e.currentTarget) onClose();
    }}
  >
    <div
      class="link-modal"
      role="dialog"
      aria-modal="true"
      aria-labelledby="{uid}-link-title"
      tabindex="-1"
      data-chrome="sheet"
      data-testid="ft-link-modal"
      {@attach viewModal}
      {@attach focusDialog}
      onkeydown={(e) => sheetKeys(e, e.currentTarget, onClose)}
    >
      <form class="link-form" onsubmit={onSubmit}>
        <h2 id="{uid}-link-title">
          {t('familyTree.linkHeading', { name: byId.get(linkFromId)?.title ?? '' })}
        </h2>

        <div class="form-row">
          <label for="{uid}-from">{t('codex.kind.character')}</label>
          <Select
            id="{uid}-from"
            testid="ft-link-from"
            value={linkFromId}
            options={characters.map((c) => ({ value: c.id, label: c.title }))}
            onchange={(v) => {
              linkFromId = v;
              if (linkOfId === v) linkOfId = characters.find((c) => c.id !== v)?.id ?? '';
            }}
          />
        </div>

        <div class="form-row">
          <label for="{uid}-rel">
            {t('familyTree.linkRolePrompt', { name: byId.get(linkFromId)?.title ?? '' })}
          </label>
          <Select
            id="{uid}-rel"
            testid="ft-link-relation"
            value={linkRelation}
            options={RELATIONS.map((rel) => ({ value: rel, label: t(`family.rel.${rel}` as MessageKey) }))}
            onchange={(v) => (linkRelation = v as FamilyRelation)}
          />
        </div>

        <div class="form-row">
          <label for="{uid}-of">{t('familyTree.linkOfPrompt')}</label>
          <Select
            id="{uid}-of"
            testid="ft-link-of"
            value={linkOfId}
            options={characters.filter((c) => c.id !== linkFromId).map((c) => ({ value: c.id, label: c.title }))}
            onchange={(v) => (linkOfId = v)}
          />
        </div>

        <div class="modal-actions">
          <button type="button" class="quiet-btn" onclick={onClose}>
            {t('familyTree.linkCancel')}
          </button>
          <button
            type="submit"
            class="primary-btn"
            data-testid="ft-link-submit"
            disabled={saving || !linkFromId || !linkOfId || linkFromId === linkOfId}
          >
            {t('familyTree.linkSave')}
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
  .link-modal {
    width: min(380px, 100%);
    padding: 20px;
    border-radius: 10px;
    border: 1px solid var(--line);
    background: var(--bg-drawer);
  }
  .link-form {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .link-modal h2 {
    margin: 0;
    font-family: var(--serif);
    font-size: 18px;
    font-weight: 500;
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
    margin-top: 4px;
  }
</style>
