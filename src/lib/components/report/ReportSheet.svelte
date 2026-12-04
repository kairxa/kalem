<script lang="ts">
  import { untrack } from 'svelte';
  import { getLocale, intlTag, t, type MessageKey } from '../../i18n';
  import type { ReportOs } from '../../ipc';
  import { isMobileOs, shortcutsFor } from '../../platform';
  import { emailOk, report } from '../../report/report.svelte';
  import { imageOf, prepareShot } from '../../report/screenshot';
  import { ui } from '../../stores/ui.svelte';
  import Icon from '../ui/Icon.svelte';

  const uid = $props.id();
  const OS: Record<ReportOs, string> = { windows: 'Windows', macos: 'macOS', linux: 'Linux', android: 'Android' };
  let sheet = $state<HTMLElement | null>(null);
  let fileInput = $state<HTMLInputElement | null>(null);
  let shotError = $state(false);
  let shotPreparing = $state(false);
  let shotSeq = 0;
  let emailTouched = $state(false);
  let copied = $state(false);
  const emailBad = $derived(emailTouched && !emailOk(report.email));
  const phase = $derived(report.phase);
  const sending = $derived(phase.kind === 'sending');
  const sendBusy = $derived(sending || shotPreparing);

  $effect(() => {
    if (!ui.reportOpen || !sheet) return;
    const opener = untrack(() => ui.reportOpener);
    const returnFocus = untrack(() => ui.reportReturn);
    untrack(() => {
      shotSeq += 1;
      shotPreparing = false;
      shotError = false;
      emailTouched = false;
      copied = false;
      report.setSheetOpen(true);
      void report.opened();
      requestAnimationFrame(() => sheet?.querySelector<HTMLElement>('textarea')?.focus());
    });
    return () => {
      shotSeq += 1;
      shotPreparing = false;
      report.setSheetOpen(false);
      requestAnimationFrame(() => {
        if (ui.reportOpen) return;
        ui.reportReturn = null;
        ui.reportContext = null;
        if (returnFocus) returnFocus();
        else if (opener?.isConnected) opener.focus();
        else ui.focusView?.();
      });
    };
  });

  $effect(() => {
    if (!sheet || !ui.reportOpen) return;
    if (phase.kind === 'sent') {
      requestAnimationFrame(() => sheet?.querySelector<HTMLElement>('[data-testid="report-sent"] button')?.focus());
    } else if (phase.kind === 'failed') {
      requestAnimationFrame(() => {
        if (!sheet) return;
        sheet.querySelector<HTMLElement>('[data-testid="report-footer"]')?.scrollIntoView({ block: 'nearest' });
        const active = document.activeElement instanceof HTMLElement ? document.activeElement : null;
        const sh = sheet.getBoundingClientRect();
        const headBottom = sheet.querySelector<HTMLElement>('.head')?.getBoundingClientRect().bottom ?? sh.top;
        const activeVisible =
          !!active &&
          sheet.contains(active) &&
          (!!active.closest('.head') ||
            (active.getBoundingClientRect().top >= headBottom - 2 && active.getBoundingClientRect().bottom <= sh.bottom + 2));
        if (!activeVisible) sheet.querySelector<HTMLElement>('[data-testid="report-copy"]')?.focus();
      });
    }
  });

  function formatCrashPreview(raw: string): string {
    return raw
      .split('\n')
      .map((line) =>
        line.replace(/^ts=(\d+)\b/, (_, secs: string) => {
          const d = new Date(Number(secs) * 1000);
          return Number.isNaN(d.getTime())
            ? `ts=${secs}`
            : new Intl.DateTimeFormat(intlTag(), { dateStyle: 'medium', timeStyle: 'short' }).format(d);
        }),
      )
      .join('\n');
  }

  function revealDetails(e: Event & { currentTarget: HTMLDetailsElement }) {
    const el = e.currentTarget;
    if (!el.open || !sheet) return;
    const scroller = sheet.getBoundingClientRect();
    const box = el.getBoundingClientRect();
    if (scroller.bottom - box.top < 120) el.scrollIntoView({ block: 'nearest' });
  }

  function close() {
    ui.reportOpen = false;
  }

  async function takeShot(blob: Blob) {
    if (sending) return;
    const seq = ++shotSeq;
    shotPreparing = true;
    shotError = false;
    try {
      const shot = await prepareShot(blob);
      if (seq !== shotSeq || sending || report.phase.kind === 'sent' || !ui.reportOpen) return;
      if (shot) report.shot = shot;
      else shotError = true;
    } finally {
      if (seq === shotSeq) shotPreparing = false;
    }
  }

  function disclosureVisible(): boolean {
    if (!sheet) return true;
    const sh = sheet.getBoundingClientRect();
    const headBottom = sheet.querySelector<HTMLElement>('.head')?.getBoundingClientRect().bottom ?? sh.top;
    const privacy = sheet.querySelector<HTMLElement>('[data-testid="report-privacy"]')?.getBoundingClientRect();
    const optOut = sheet.querySelector<HTMLElement>('[data-testid="report-no-ai"]')?.getBoundingClientRect();
    if (!privacy || !optOut) return true;
    if (privacy.top >= headBottom - 2 && optOut.bottom <= sh.bottom + 2) return true;
    const foot = sheet.querySelector<HTMLElement>('[data-testid="report-footer"]')?.getBoundingClientRect();
    const atBottom = sheet.scrollTop + sheet.clientHeight >= sheet.scrollHeight - 4;
    return !!foot && foot.height > sh.bottom - headBottom && atBottom && optOut.bottom <= sh.bottom + 2;
  }

  function trySend() {
    if (sendBusy || !report.canSend) return;
    if (!disclosureVisible()) {
      sheet?.querySelector<HTMLElement>('[data-testid="report-footer"]')?.scrollIntoView({ block: 'end' });
      sheet?.querySelector<HTMLElement>('[data-testid="report-send"]')?.focus();
      return;
    }
    void report.send();
  }

  function onFile(e: Event & { currentTarget: HTMLInputElement }) {
    if (sending) {
      e.currentTarget.value = '';
      return;
    }
    const f = e.currentTarget.files?.[0];
    e.currentTarget.value = '';
    if (f) void takeShot(f);
  }

  function onpaste(e: ClipboardEvent) {
    if (sending) return;
    const f = imageOf(e);
    if (!f) return;
    e.preventDefault();
    void takeShot(f);
  }

  async function copy() {
    const text = report.text({
      version: t('report.detail.version'),
      edition: t('report.detail.edition'),
      system: t('report.detail.system'),
      language: t('report.detail.language'),
      window: t('report.detail.window'),
      errors: t('report.detail.errors'),
      syncStates: t('report.detail.syncStates'),
      crashLog: t('report.crashLog'),
      install: t('report.detail.install'),
      email: t('report.email'),
    });
    try {
      await navigator.clipboard.writeText(text);
      copied = true;
    } catch (e) {
      ui.report(e);
    }
  }

  function tabbables(): HTMLElement[] {
    if (!sheet) return [];
    const all = sheet.querySelectorAll<HTMLElement>(
      'button:not(:disabled), input:not([type="file"]):not(:disabled), textarea:not(:disabled), summary, [tabindex]:not([tabindex="-1"])',
    );
    return [...all].filter((el) => {
      const closed = el.closest('details:not([open])');
      if (closed && el.closest('summary')?.parentElement !== closed) return false;
      return true;
    });
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      close();
    } else if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      trySend();
    } else if (e.key === 'Tab') {
      const list = tabbables();
      if (!list.length) return;
      const first = list[0];
      const last = list[list.length - 1];
      const active = document.activeElement;
      if (e.shiftKey && (active === first || !sheet?.contains(active))) {
        e.preventDefault();
        last.focus();
      } else if (!e.shiftKey && (active === last || !sheet?.contains(active))) {
        e.preventDefault();
        first.focus();
      }
    }
  }
</script>

{#if ui.reportOpen}
  <div class="scrim" data-testid="report-scrim" role="presentation" onclick={close}></div>
  <div
    class="sheet"
    role="dialog"
    data-chrome="sheet"
    aria-modal="true"
    aria-labelledby="{uid}-h"
    tabindex="-1"
    data-testid="report-sheet"
    data-phase={phase.kind}
    bind:this={sheet}
    {onkeydown}
    {onpaste}
  >
    <header class="head">
      <div class="head-in">
        <h2 id="{uid}-h">{t('report.title')}</h2>
        <button class="x" title={t('report.close')} aria-label={t('report.close')} data-testid="report-close" onclick={close}>
          <Icon name="close" size={14} />
        </button>
      </div>
    </header>

    <div class="report-body">
    {#if phase.kind === 'sent'}
      <div class="sent" role="status" data-testid="report-sent">
        <p class="lead">{t('report.sentTitle')}</p>
        <p class="body">{t('report.sentBody')}</p>
        <p class="ref" data-testid="report-ref">{t('report.sentRef', { id: phase.id })}</p>
        <div class="sheet-actions">
          <button class="btn-action" onclick={close}>{t('report.close')}</button>
        </div>
      </div>
    {:else}
      <p class="lede">{t('report.lede')}</p>
      {#if ui.reportContext}
        <p class="context" data-testid="report-context">{t('report.aboutError', { error: ui.reportContext })}</p>
      {/if}

      <div class="field">
        <label for="{uid}-s">{t('report.story')}</label>
        <textarea id="{uid}-s" rows="5" maxlength="10000" readonly={sending} aria-readonly={sending} bind:value={report.story} placeholder={t('report.storyPlaceholder')} data-testid="report-story"></textarea>
      </div>

      <div class="field" role="group" aria-labelledby="{uid}-shot">
        <span class="label" id="{uid}-shot">{t('report.shot')}</span>
        {#if report.shot}
          <img class="preview" src={report.shot.url} alt={t('report.shotAlt')} data-testid="report-shot-preview" />
          <div class="row">
            <button class="outline" aria-disabled={sending} data-testid="report-shot-remove" onclick={() => { if (!sending) { shotSeq += 1; shotPreparing = false; report.shot = null; } }}>{t('report.shotRemove')}</button>
          </div>
          <p class="hint">{t('report.shotCheck')}</p>
        {:else}
          <div class="row">
            <button class="outline" aria-disabled={sending} data-testid="report-shot-add" onclick={() => { if (!sending) fileInput?.click(); }}>{t('report.shotAdd')}</button>
            {#if !isMobileOs()}<span class="hint">{t('report.shotPaste', { key: shortcutsFor('Ctrl+V') })}</span>{/if}
          </div>
        {/if}
        <input type="file" accept="image/png,image/jpeg,image/webp" hidden tabindex="-1" data-testid="report-shot-input" bind:this={fileInput} onchange={onFile} />
        {#if shotError}<p class="error" role="alert" data-testid="report-shot-error">{t('report.shotUnreadable')}</p>{/if}
      </div>

      <div class="field">
        <label for="{uid}-e">{t('report.email')}</label>
        <input
          id="{uid}-e"
          type="email"
          autocomplete="email"
          spellcheck="false"
          readonly={sending}
          aria-readonly={sending}
          bind:value={report.email}
          onblur={() => (emailTouched = true)}
          aria-invalid={emailBad}
          aria-describedby={emailBad ? `${uid}-ee` : undefined}
          data-testid="report-email"
        />
        {#if emailBad}<p class="error" id="{uid}-ee">{t('report.emailBad')}</p>{/if}
      </div>

      {#if report.details?.crash_log}
        <div class="crash-opt" data-testid="report-crash-log">
          <label class="check crash-check">
            <input type="checkbox" aria-disabled={sending} onclick={(e) => { if (sending) e.preventDefault(); }} bind:checked={report.includeCrashLog} data-testid="report-crash-log-check" />
            {t('report.crashLog')}
          </label>
          <p class="hint crash-hint">{t('report.crashLogHint')}</p>
          <details class="details crash-preview" data-testid="report-crash-log-preview" ontoggle={revealDetails}>
            <summary>{t('report.crashLogPreview')}</summary>
            <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
            <pre tabindex="0">{formatCrashPreview(report.details.crash_log)}</pre>
          </details>
        </div>
      {/if}

      <details class="details" data-testid="report-details" ontoggle={revealDetails}>
        <summary>{t('report.details')}</summary>
        <dl>
          {#if report.details}
            <dt>{t('report.detail.version')}</dt>
            <dd>{report.details.version}</dd>
            <dt>{t('report.detail.edition')}</dt>
            <dd>{report.details.edition}</dd>
            <dt>{t('report.detail.system')}</dt>
            <dd>{OS[report.details.os]} {report.details.os_version} ({report.details.arch})</dd>
          {/if}
          <dt>{t('report.detail.language')}</dt>
          <dd>{getLocale()}</dd>
          <dt>{t('report.detail.window')}</dt>
          <dd>{report.window}</dd>
          <dt>{t('report.detail.errors')}</dt>
          <dd data-testid="report-errors">{report.errors.length ? report.errors.join(' ') : t('report.detail.errorsNone')}</dd>
          {#if report.syncStates.length}
            <dt>{t('report.detail.syncStates')}</dt>
            <dd data-testid="report-sync-states">{report.syncStates.join(' ')}</dd>
          {/if}
          {#if report.details}
            <dt>{t('report.detail.install')}</dt>
            <dd>{report.details.install_id.slice(0, 8)}…<span class="hint block">{t('report.detail.installHint')}</span></dd>
          {/if}
        </dl>
      </details>
    {/if}
    </div>
    {#if phase.kind !== 'sent'}
      <footer class="sheet-foot" data-testid="report-footer">
        <p class="privacy" data-testid="report-privacy">{t('report.privacy')}</p>
        <label class="check foot-check">
          <input type="checkbox" aria-disabled={sending} onclick={(e) => { if (sending) e.preventDefault(); }} bind:checked={report.noAi} data-testid="report-no-ai" />
          {t('report.noAi')}
        </label>
        {#if phase.kind === 'failed'}
          <p class="error foot-error" role="alert" data-testid="report-failed" data-failure={phase.failure}>{t(`report.failed.${phase.failure}` as MessageKey)}</p>
        {/if}
        <div class="sheet-actions">
          {#if phase.kind === 'failed'}
            <button class="btn-cancel" data-testid="report-copy" onclick={() => void copy()}>{copied ? t('report.copied') : t('report.copy')}</button>
          {:else}
            <button class="btn-cancel" onclick={close}>{t('report.cancel')}</button>
          {/if}
          <button
            class="btn-action"
            data-testid="report-send"
            disabled={!report.draftValid}
            aria-disabled={sendBusy}
            aria-busy={sendBusy}
            onclick={trySend}
          >
            {phase.kind === 'sending' ? t('report.sending') : t('report.send')}
          </button>
        </div>
      </footer>
    {/if}
  </div>
{/if}

<style>
  .scrim {
    position: fixed;
    inset: var(--titlebar-h) 0 0 0;
    background: color-mix(in srgb, var(--bg) 60%, transparent);
    z-index: 46;
    animation: fade 0.24s var(--ease);
  }
  .sheet {
    position: fixed;
    top: var(--titlebar-h);
    right: 0;
    bottom: 0;
    width: min(420px, 100vw);
    display: flex;
    flex-direction: column;
    overflow-x: clip;
    overflow-y: auto;
    scroll-padding-top: 78px;
    scrollbar-width: thin;
    background: var(--bg-drawer);
    border-left: 1px solid var(--line-soft);
    box-shadow: -12px 0 32px -24px var(--shadow);
    z-index: 47;
    animation: slide 0.32s var(--ease);
  }
  .head {
    position: sticky;
    top: 0;
    z-index: 2;
    flex: none;
    padding: 16px 22px 14px;
    background: var(--bg-drawer);
    border-bottom: 1px solid var(--line-soft);
  }
  :global(:root[data-glass='on']) .head {
    background: var(--glass-bg-raise, var(--bg-raise));
    -webkit-backdrop-filter: blur(var(--glass-blur, 28px));
    backdrop-filter: blur(var(--glass-blur, 28px));
  }
  .head-in {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
  }
  .report-body {
    position: relative;
    flex: 1 0 auto;
    padding: 0 22px 16px;
  }
  .head h2 {
    margin: 0;
    font-family: var(--serif);
    font-weight: 400;
    font-size: 21px;
    letter-spacing: -0.005em;
    color: var(--ink);
  }
  .x {
    width: 28px;
    height: 28px;
    border-radius: 6px;
    display: grid;
    place-items: center;
    color: var(--ink-3);
    align-self: center;
  }
  .x:hover {
    background: var(--bg-raise);
    color: var(--ink-2);
  }
  .lede {
    margin: 18px 0;
    font-family: var(--serif);
    font-size: 15px;
    line-height: 1.55;
    color: var(--ink-2);
  }
  .context {
    margin: -8px 0 14px;
    font-size: 12px;
    font-family: 'IBM Plex Mono', ui-monospace, monospace;
    color: var(--ink-3);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-bottom: 18px;
  }
  .field label,
  .label {
    font-size: 13px;
    color: var(--ink-2);
  }
  textarea,
  input[type='email'] {
    padding: 7px 9px;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: 4px;
    color: var(--ink);
    font: inherit;
    font-size: 14px;
    line-height: 1.5;
  }
  textarea {
    resize: vertical;
    min-height: 120px;
    font-family: var(--serif);
    font-size: 15px;
  }
  textarea::placeholder {
    color: var(--ink-3);
    font-style: italic;
  }
  textarea:focus,
  input[type='email']:focus {
    border-color: color-mix(in oklch, var(--akari) 60%, var(--line));
    outline: none;
  }
  input[aria-invalid='true'] {
    border-color: color-mix(in oklch, var(--shu) 60%, var(--line));
  }
  .row {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }
  .preview {
    display: block;
    align-self: flex-start;
    width: auto;
    max-width: 100%;
    max-height: 200px;
    border: 1px solid var(--line-soft);
    border-radius: 4px;
  }
  .hint {
    font-size: 12px;
    color: var(--ink-3);
    margin: 0;
  }
  .hint.block {
    display: block;
    margin-top: 2px;
  }
  .error {
    margin: 0;
    font-size: 13px;
    line-height: 1.45;
    color: var(--shu);
  }
  .privacy {
    margin: 4px 0 8px;
    font-size: 13px;
    line-height: 1.5;
    color: var(--ink-2);
  }
  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
    color: var(--ink-2);
    margin-bottom: 16px;
    cursor: pointer;
  }
  .check input {
    margin: 0;
    width: 14px;
    height: 14px;
    accent-color: var(--akari);
    cursor: inherit;
    flex: none;
  }
  .crash-opt {
    margin: -4px 0 18px;
  }
  .crash-check {
    margin-bottom: 4px;
  }
  .crash-hint {
    margin: 0 0 8px 22px;
    line-height: 1.45;
  }
  .crash-preview {
    margin: 0 0 0 22px;
  }
  .sheet-foot {
    flex: none;
    padding: 14px 22px 18px;
    border-top: 1px solid var(--line-soft);
    background: var(--bg-drawer);
  }
  .foot-check {
    margin-bottom: 12px;
  }
  .foot-error {
    margin: 0 0 10px;
  }
  .crash-preview pre {
    margin: 8px 0 0;
    padding: 9px 11px;
    max-height: 160px;
    overflow: auto;
    background: var(--bg);
    border: 1px solid var(--line-soft);
    border-radius: 4px;
    font-family: 'IBM Plex Mono', ui-monospace, monospace;
    font-size: 11.5px;
    line-height: 1.5;
    color: var(--ink-2);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .details {
    margin-bottom: 18px;
    font-size: 13px;
    color: var(--ink-2);
  }
  .details summary {
    cursor: pointer;
    color: var(--ink-2);
    width: fit-content;
    border-radius: 4px;
  }
  .details dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 4px 14px;
    margin: 10px 0 0;
    padding: 10px 12px;
    background: var(--bg);
    border: 1px solid var(--line-soft);
    border-radius: 4px;
  }
  .details dt {
    color: var(--ink-3);
  }
  .details dd {
    margin: 0;
    color: var(--ink-2);
    overflow-wrap: anywhere;
  }
  .sheet-actions {
    margin-top: 6px;
  }
  textarea[readonly],
  input[type='email'][readonly],
  .outline[aria-disabled='true'] {
    opacity: 0.72;
    cursor: default;
  }
  .outline {
    padding: 4px 10px;
    border: 1px solid var(--line);
    border-radius: 6px;
    font-size: 13px;
    color: var(--ink-2);
  }
  .outline:hover:not([aria-disabled='true']) {
    color: var(--ink);
    border-color: var(--ink-3);
  }
  .sent .lead {
    margin: 22px 0 8px;
    font-family: var(--serif);
    font-size: 18px;
    color: var(--ink);
  }
  .sent .body {
    margin: 0 0 12px;
    font-size: 14px;
    line-height: 1.55;
    color: var(--ink-2);
  }
  .sent .ref {
    margin: 0 0 18px;
    font-size: 13px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  @keyframes slide {
    from {
      transform: translateX(24px);
      opacity: 0;
    }
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .sheet,
    .scrim {
      animation: none;
    }
  }
</style>
