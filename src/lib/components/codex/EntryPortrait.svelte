<script lang="ts">
  import { isTauri } from '@tauri-apps/api/core';
  import { tick } from 'svelte';
  import {
    DEFAULT_PORTRAIT_FOCUS,
    importPortraitFile,
    pickPortraitDialog,
    portraitSrc,
    removePortrait,
    setPortraitFocus,
  } from '../../codex/portrait';
  import { isImageFile } from '../../editor/insertImage';
  import { t } from '../../i18n';
  import type { CodexEntry } from '../../ipc';
  import { mobile } from '../../mobile/hooks.svelte';
  import { assets } from '../../stores/assets.svelte';
  import { ui } from '../../stores/ui.svelte';
  import Icon from '../ui/Icon.svelte';
  import CodexPortrait from './CodexPortrait.svelte';

  let { entry }: { entry: CodexEntry } = $props();

  const uid = $props.id();
  const focusHintId = `${uid}-focus-hint`;
  let fileInput = $state<HTMLInputElement>();
  let frameEl = $state<HTMLElement>();
  let focusPad = $state<HTMLElement>();
  let adjustBtn = $state<HTMLButtonElement>();
  let dragging = $state(false);
  let adjusting = $state(false);
  let draftFocus = $state<[number, number] | null>(null);
  let busy = $state(false);
  let imgSize = $state<[number, number] | null>(null);

  const src = $derived(portraitSrc(entry.portrait, assets.version));
  const assetMeta = $derived(entry.portrait ? assets.get(entry.portrait) : undefined);
  const missing = $derived(!!entry.portrait && !src);
  const currentFocus = $derived<[number, number]>(
    draftFocus ?? entry.portrait_focus ?? [DEFAULT_PORTRAIT_FOCUS[0], DEFAULT_PORTRAIT_FOCUS[1]],
  );

  $effect(() => {
    void src;
    imgSize = null;
  });

  function naturalImageSize(): [number, number] {
    if (imgSize) return imgSize;
    const img = frameEl?.querySelector('img');
    const nw = (img && img.naturalWidth > 0 ? img.naturalWidth : assetMeta?.width) ?? 0;
    const nh = (img && img.naturalHeight > 0 ? img.naturalHeight : assetMeta?.height) ?? 0;
    return [nw, nh];
  }

  function containBox(): { left: number; top: number; width: number; height: number } {
    const fw = frameEl?.clientWidth ?? 0;
    const fh = frameEl?.clientHeight ?? 0;
    if (!fw || !fh) return { left: 0, top: 0, width: 1, height: 1 };
    const [nw, nh] = naturalImageSize();
    if (!nw || !nh) return { left: 0, top: 0, width: fw, height: fh };
    const scale = Math.min(fw / nw, fh / nh);
    const width = nw * scale;
    const height = nh * scale;
    return { left: (fw - width) / 2, top: (fh - height) / 2, width, height };
  }

  const pinPos = $derived.by(() => {
    void adjusting;
    void imgSize;
    const fw = frameEl?.clientWidth ?? 0;
    const fh = frameEl?.clientHeight ?? 0;
    if (!fw || !fh) return { left: `${Math.round(currentFocus[0] * 100)}%`, top: `${Math.round(currentFocus[1] * 100)}%` };
    const box = containBox();
    const px = box.left + currentFocus[0] * box.width;
    const py = box.top + currentFocus[1] * box.height;
    return { left: `${Math.round((px / fw) * 1000) / 10}%`, top: `${Math.round((py / fh) * 1000) / 10}%` };
  });

  async function pick() {
    if (busy) return;
    if (mobile.active || !isTauri()) {
      fileInput?.click();
      return;
    }
    busy = true;
    try {
      await pickPortraitDialog(entry.id);
    } finally {
      busy = false;
    }
  }

  async function onFileChange(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = '';
    if (!file || busy) return;
    busy = true;
    try {
      await importPortraitFile(entry.id, file);
    } finally {
      busy = false;
    }
  }

  function onDragOver(e: DragEvent) {
    if (!e.dataTransfer || ![...e.dataTransfer.types].includes('Files')) return;
    e.preventDefault();
    e.dataTransfer.dropEffect = 'copy';
    dragging = true;
  }

  function onDragLeave() {
    dragging = false;
  }

  async function onDrop(e: DragEvent) {
    dragging = false;
    if (!e.dataTransfer || ![...e.dataTransfer.types].includes('Files')) return;
    e.preventDefault();
    e.stopPropagation();
    if (busy) return;
    const files = [...(e.dataTransfer.files ?? [])];
    const image = files.find(isImageFile);
    if (!image) {
      ui.toast(t('image.unsupported', { reason: t('image.reason.format') }), 'error', { key: 'image-invalid' });
      return;
    }
    busy = true;
    try {
      await importPortraitFile(entry.id, image);
    } finally {
      busy = false;
    }
  }

  function startAdjust() {
    draftFocus = [...(entry.portrait_focus ?? DEFAULT_PORTRAIT_FOCUS)];
    adjusting = true;
    void tick().then(() => focusPad?.focus());
  }

  function cancelAdjust() {
    adjusting = false;
    draftFocus = null;
    void tick().then(() => adjustBtn?.focus());
  }

  function updateFocusFromPointer(e: PointerEvent) {
    const el = e.currentTarget as HTMLElement;
    const rect = el.getBoundingClientRect();
    if (!rect.width || !rect.height) return;
    const box = containBox();
    const x = Math.min(1, Math.max(0, (e.clientX - rect.left - box.left) / box.width));
    const y = Math.min(1, Math.max(0, (e.clientY - rect.top - box.top) / box.height));
    draftFocus = [Math.round(x * 100) / 100, Math.round(y * 100) / 100];
  }

  async function finishAdjust() {
    adjusting = false;
    const f = draftFocus;
    draftFocus = null;
    if (f) await setPortraitFocus(entry.id, f[0], f[1]);
    await tick();
    adjustBtn?.focus();
  }

  function onFocusKey(e: KeyboardEvent) {
    const step = e.shiftKey ? 0.1 : 0.05;
    const [cx, cy] = currentFocus;
    if (e.key === 'ArrowLeft') draftFocus = [Math.max(0, Math.round((cx - step) * 100) / 100), cy];
    else if (e.key === 'ArrowRight') draftFocus = [Math.min(1, Math.round((cx + step) * 100) / 100), cy];
    else if (e.key === 'ArrowUp') draftFocus = [cx, Math.max(0, Math.round((cy - step) * 100) / 100)];
    else if (e.key === 'ArrowDown') draftFocus = [cx, Math.min(1, Math.round((cy + step) * 100) / 100)];
    else if (e.key === 'Enter') {
      e.preventDefault();
      e.stopPropagation();
      void finishAdjust();
      return;
    } else if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      cancelAdjust();
      return;
    } else {
      return;
    }
    e.preventDefault();
  }

  async function clear() {
    if (busy) return;
    adjusting = false;
    draftFocus = null;
    busy = true;
    try {
      await removePortrait(entry.id);
    } finally {
      busy = false;
    }
  }
</script>

<div
  class="wrap"
  class:dragging
  role="region"
  aria-label={t('codex.portrait')}
  data-testid="entry-portrait"
  data-codex-drop
  ondragover={onDragOver}
  ondragleave={onDragLeave}
  ondrop={(e) => void onDrop(e)}
>
  <input
    bind:this={fileInput}
    class="file-in"
    type="file"
    accept="image/*"
    tabindex="-1"
    aria-label={t('codex.portraitAdd')}
    data-testid="entry-portrait-input"
    onchange={(e) => void onFileChange(e)}
  />

  <div class="frame" class:adjusting bind:this={frameEl}>
    <CodexPortrait {entry} size="folio" focus={draftFocus} contain={adjusting} onimgload={(w, h) => (imgSize = [w, h])} />
    {#if adjusting && src}
      <div
        bind:this={focusPad}
        class="focus-layer"
        role="slider"
        tabindex="0"
        aria-label={t('codex.portraitFocus')}
        aria-describedby={focusHintId}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={Math.round(currentFocus[1] * 100)}
        aria-valuetext="{Math.round(currentFocus[0] * 100)}% × {Math.round(currentFocus[1] * 100)}%"
        data-testid="entry-portrait-focus-pad"
        onpointerdown={(e) => {
          (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
          updateFocusFromPointer(e);
        }}
        onpointermove={(e) => {
          if (e.buttons & 1) updateFocusFromPointer(e);
        }}
        onkeydown={onFocusKey}
      >
        <span
          class="pin"
          style:left={pinPos.left}
          style:top={pinPos.top}
        ></span>
      </div>
    {/if}
  </div>

  {#if missing}
    <p class="warn" data-testid="entry-portrait-missing">{t('codex.portraitMissing')}</p>
  {/if}

  {#if adjusting}
    <div class="hint-row">
      <span id={focusHintId} class="hint"
        >{t('codex.portraitFocusHint')}<span class="hint-keys">{t('codex.portraitFocusKeys')}</span></span
      >
      <div class="hint-acts">
        <button class="btn" data-testid="entry-portrait-focus-cancel" onclick={cancelAdjust}>
          {t('confirm.cancel')}
        </button>
        <button class="btn primary" data-testid="entry-portrait-focus-done" onclick={() => void finishAdjust()}>
          {t('codex.portraitFocusDone')}
        </button>
      </div>
    </div>
  {:else}
    <div class="bar">
      <button class="btn" data-testid="entry-portrait-pick" disabled={busy} onclick={() => void pick()}>
        <Icon name="image" size={12} />{src || missing ? t('codex.portraitChange') : t('codex.portraitAdd')}
      </button>
      {#if src}
        <button bind:this={adjustBtn} class="btn" data-testid="entry-portrait-adjust" disabled={busy} onclick={startAdjust}>
          {t('codex.portraitFocus')}
        </button>
      {/if}
      {#if src || missing}
        <button class="btn" data-testid="entry-portrait-remove" disabled={busy} onclick={() => void clear()}>
          {t('codex.portraitRemove')}
        </button>
      {/if}
    </div>
  {/if}
</div>

<style>
  .wrap {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .file-in {
    position: absolute;
    width: 1px;
    height: 1px;
    opacity: 0;
    pointer-events: none;
  }
  .frame {
    position: relative;
    width: 100%;
    border-radius: 4px;
  }
  .wrap.dragging .frame {
    box-shadow: 0 0 0 2px var(--akari);
  }
  .focus-layer {
    position: absolute;
    inset: 0;
    cursor: crosshair;
    background: color-mix(in oklch, var(--bg) 18%, transparent);
    border: 1px solid var(--akari);
    border-radius: 3px;
    touch-action: none;
  }
  .focus-layer:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  .pin {
    position: absolute;
    width: 16px;
    height: 16px;
    transform: translate(-50%, -50%);
    border-radius: 50%;
    border: 2px solid var(--akari);
    background: color-mix(in oklch, var(--bg) 55%, transparent);
    box-shadow:
      0 0 0 2px color-mix(in oklch, var(--bg) 75%, transparent),
      0 2px 6px var(--shadow);
    pointer-events: none;
  }
  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 8px;
  }
  .hint-row {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .hint-acts {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
  }
  .btn {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 2px 6px;
    margin-left: -6px;
    border-radius: 4px;
    font-size: 12px;
    color: var(--ink-3);
  }
  .btn + .btn,
  .hint-acts .btn {
    margin-left: 0;
  }
  .btn:hover:not(:disabled) {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .btn.primary {
    padding: 3px 10px;
    border: 1px solid color-mix(in oklch, var(--akari) 55%, transparent);
    border-radius: 999px;
    color: var(--akari);
  }
  .btn:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
  }
  .hint {
    font-size: 12px;
    line-height: 1.4;
    color: var(--ink-3);
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .warn {
    margin: 0;
    font-size: 12px;
    color: var(--shu);
  }
</style>
