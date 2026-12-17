<script lang="ts">
  import { t } from '../i18n';

  let {
    kind,
    isLand,
    isTablet,
    spineInert = false,
    oncancel,
  }: {
    kind: 'comment' | 'footnote';
    isLand: boolean;
    isTablet: boolean;
    spineInert?: boolean;
    oncancel: () => void;
  } = $props();
</script>

<div
  class="m-reanchor"
  class:phone-land={isLand}
  class:tablet={isTablet}
  class:fn={kind === 'footnote'}
  role="status"
  data-testid="mobile-reanchor-bar"
  inert={spineInert}
>
  <span class="m-reanchor-txt">
    {kind === 'footnote' ? t('mobile.reanchorFootnote') : t('mobile.reanchorComment')}
  </span>
  <button
    type="button"
    class="m-reanchor-cancel"
    data-testid="mobile-reanchor-cancel"
    onclick={oncancel}
  >
    {t('confirm.cancel')}
  </button>
</div>

<style>
  .m-reanchor {
    position: fixed;
    left: calc(12px + var(--safe-left, 0px));
    right: calc(12px + var(--safe-right, 0px));
    bottom: calc(var(--mobile-spine-h, 56px) + var(--safe-bottom-eff, 0px) + var(--kb, 0px) + 8px);
    z-index: 28;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 0 6px 0 14px;
    min-height: 44px;
    border-radius: var(--radius-lg);
    border: 1px solid color-mix(in oklch, var(--shu) 50%, var(--line));
    background: var(--bg-drawer);
    box-shadow: 0 10px 28px -14px var(--shadow);
  }
  .m-reanchor.fn {
    border-color: color-mix(in oklch, var(--akari) 50%, var(--line));
  }
  .m-reanchor.phone-land {
    left: calc(84px + var(--safe-left, 0px));
    right: auto;
    bottom: calc(var(--kb, 0px) + var(--safe-bottom-eff, 0px) + 12px);
    max-width: min(360px, calc(100vw - 260px - var(--safe-left, 0px) - var(--safe-right, 0px)));
  }
  .m-reanchor.tablet {
    left: 50%;
    right: auto;
    transform: translateX(-50%);
    width: min(420px, calc(100vw - 32px - var(--safe-left, 0px) - var(--safe-right, 0px)));
    bottom: calc(var(--mobile-spine-h, 64px) + var(--safe-bottom-eff, 0px) + var(--kb, 0px) + 12px);
  }
  .m-reanchor-txt {
    font-size: 13px;
    color: var(--ink);
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .m-reanchor-cancel {
    flex: none;
    min-height: 44px;
    min-width: 44px;
    padding: 0 10px;
    border-radius: var(--radius-lg);
    font-size: 13px;
    color: var(--ink-2);
  }
</style>
