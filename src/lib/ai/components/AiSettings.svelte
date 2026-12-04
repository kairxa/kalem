<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { KalemError } from '../../ipc';
  import { project } from '../../stores/project.svelte';
  import { ui } from '../../stores/ui.svelte';
  import Select from '../../components/ui/Select.svelte';
  import { errorText, failureText, formatInt, formatSeconds, modelValue, parseModelValue, providerName } from '../format';
  import { ta, type AiMessageKey } from '../i18n';
  import type { AiCustomModel, AiEndpointFormat, AiFailure, AiModelList, AiProviderId, AiProviderStatus } from '../ipc';
  import { MAX_NAME, apiBase, hostOf, isPlainHttpRemote, normalize, requestUrl } from '../endpoint';
  import { aiStore, providerState } from '../store.svelte';
  import logoBlack from '../assets/chatgpt-logo-black.svg?url';
  import logoWhite from '../assets/chatgpt-logo-white.svg?url';
  import MemorySheet from './MemorySheet.svelte';

  const uid = $props.id();
  let root = $state<HTMLElement | null>(null);

  onMount(() => {
    void aiStore.open();
    return () => aiStore.close();
  });

  const overview = $derived(aiStore.overview);
  const model = $derived(aiStore.model);
  const usableProviders = $derived(aiStore.usableProviders);

  async function focusIn(provider: AiProviderId, testid: string) {
    await tick();
    root?.querySelector<HTMLElement>(`[data-provider="${provider}"] [data-testid="${testid}"]`)?.focus();
  }

  function stateWord(p: AiProviderStatus): string {
    const state = providerState(p);
    if (state === 'unavailable') return ta('ai.state.unavailable');
    if (state === 'off') return ta('ai.state.off');
    if (state === 'plan-off') return ta('ai.state.planOff');
    if (p.id === 'chatgpt') return ta('ai.state.signedIn');
    if (p.id === 'ollama') return ta(p.cloud ? 'ai.state.network' : 'ai.state.local');
    if (p.id === 'custom') return p.cloud ? ta('ai.state.online', { host: hostOf(p.endpoint ?? '') }) : ta('ai.state.local');
    return ta('ai.state.keySaved');
  }

  let keyFor = $state<AiProviderId | null>(null);
  let keyError = $state<string | null>(null);
  let keySaving = $state(false);
  let keyInput = $state<HTMLInputElement | null>(null);

  async function openKey(provider: AiProviderId) {
    keyFor = provider;
    keyError = null;
    await tick();
    keyInput?.focus();
  }

  function cancelKey() {
    const provider = keyFor;
    keyFor = null;
    keyError = null;
    if (provider) void focusIn(provider, 'ai-key-add');
  }

  async function saveKey() {
    const provider = keyFor;
    const input = keyInput;
    if (!provider || !input || keySaving) return;
    if (!input.value.trim()) {
      keyError = ta('ai.key.invalid');
      return;
    }
    keySaving = true;
    try {
      await aiStore.setKey(provider, input.value);
      input.value = '';
      keyFor = null;
      keyError = null;
      void focusIn(provider, 'ai-key-remove');
    } catch (e) {
      keyError = e instanceof KalemError && e.kind === 'invalid' ? ta('ai.key.invalid') : ta('ai.key.failed', { reason: errorText(e) });
    } finally {
      keySaving = false;
    }
  }

  function keyKeys(e: KeyboardEvent) {
    if (e.key !== 'Escape' || e.isComposing) return;
    e.preventDefault();
    e.stopPropagation();
    cancelKey();
  }

  async function removeKey(provider: AiProviderId) {
    await aiStore.clearKey(provider);
    void focusIn(provider, provider === 'chatgpt' ? 'ai-chatgpt-continue' : 'ai-key-add');
  }

  async function signIn(provider: AiProviderId) {
    const running = aiStore.signIn(provider);
    if (aiStore.signin?.provider === provider) void focusIn(provider, 'ai-signin-cancel');
    const ok = await running;
    if (provider === 'chatgpt') void focusIn(provider, ok ? 'ai-signout' : aiStore.provider('chatgpt')?.connected ? 'ai-chatgpt-enable' : 'ai-chatgpt-continue');
    else void focusIn(provider, ok ? 'ai-key-remove' : 'ai-openrouter-signin');
  }

  async function signOut() {
    await aiStore.signOut('chatgpt');
    void focusIn('chatgpt', 'ai-chatgpt-continue');
  }

  let endpointError = $state(false);
  let endpointSent: string | null = null;

  async function commitEndpoint(input: HTMLInputElement, leaving = false) {
    const value = input.value.trim();
    const current = aiStore.provider('ollama')?.endpoint ?? '';
    if (value === current || value === '') {
      if (leaving) input.value = current;
      endpointError = false;
      return;
    }
    if (value === endpointSent) return;
    endpointSent = value;
    try {
      await aiStore.setEndpoint(value);
      endpointError = false;
    } catch (e) {
      if (e instanceof KalemError && e.kind === 'invalid') {
        if (leaving || document.activeElement !== input) {
          input.value = current;
          endpointError = false;
        } else endpointError = true;
      } else ui.report(e);
    } finally {
      endpointSent = null;
    }
  }

  const FORMATS: [AiEndpointFormat, AiMessageKey][] = [
    ['openai_chat', 'ai.endpoint.formatOpenai'],
    ['anthropic_messages', 'ai.endpoint.formatAnthropic'],
  ];
  let epOpen = $state(false);
  let epName = $state('');
  let epUrl = $state('');
  let epFormat = $state<AiEndpointFormat>('openai_chat');
  let epNameError = $state(false);
  let epUrlError = $state(false);
  let epFailed = $state<string | null>(null);
  let epSaving = $state(false);
  let epNameInput = $state<HTMLInputElement | null>(null);
  const epNormalized = $derived(normalize(epUrl));
  const epPreview = $derived(epNormalized ? requestUrl(epFormat, apiBase(epFormat, epNormalized)) : null);

  async function openEndpointForm(p: AiProviderStatus) {
    epName = p.name ?? '';
    epUrl = p.endpoint ?? '';
    epFormat = p.format ?? 'openai_chat';
    epNameError = epUrlError = false;
    epFailed = null;
    keyFor = null;
    epOpen = true;
    await tick();
    epNameInput?.focus();
  }

  function cancelEndpoint(p: AiProviderStatus) {
    epOpen = false;
    epFailed = null;
    void focusIn('custom', p.connected ? 'ai-endpoint-edit' : 'ai-endpoint-setup');
  }

  function endpointKeys(e: KeyboardEvent) {
    if (e.key !== 'Escape' || e.isComposing) return;
    e.preventDefault();
    e.stopPropagation();
    const p = aiStore.provider('custom');
    if (p) cancelEndpoint(p);
  }

  async function saveEndpoint(p: AiProviderStatus) {
    if (epSaving) return;
    const name = epName.trim();
    epNameError = !name || [...name].length > MAX_NAME || /[\p{Cc}\p{Cf}]/u.test(name);
    epUrlError = !epNormalized;
    if (epNameError || epUrlError) {
      await tick();
      root?.querySelector<HTMLElement>(`[data-testid="${epNameError ? 'ai-endpoint-name' : 'ai-endpoint-url'}"]`)?.focus();
      return;
    }
    epSaving = true;
    try {
      await aiStore.setCustomEndpoint({ name: epName.trim(), base_url: epUrl.trim(), format: epFormat });
      epOpen = false;
      epFailed = null;
      void focusIn('custom', p.connected ? 'ai-endpoint-edit' : 'ai-key-add');
    } catch (e) {
      epFailed = ta('ai.endpoint.failed', { reason: errorText(e) });
    } finally {
      epSaving = false;
    }
  }

  function confirmRemoveEndpoint() {
    ui.confirm = {
      title: ta('ai.endpoint.removeTitle', { name: providerName('custom') }),
      items: [],
      more: 0,
      note: ta('ai.endpoint.removeNote'),
      ok: ta('ai.endpoint.removeOk'),
      run: () => aiStore.removeCustomEndpoint(),
      afterRun: () => void focusIn('custom', aiStore.provider('custom')?.connected ? 'ai-endpoint-remove' : 'ai-endpoint-setup'),
    };
  }

  let advanced = $state(false);
  const orModel = $derived(model?.provider === 'openrouter' ? model.model : null);
  const route = $derived(overview?.openrouter ?? { private: true, pin: null });
  const pin = $derived(route.pin && route.pin.model === orModel ? route.pin : null);
  const hostList = $derived(orModel ? (aiStore.hostLists[orModel] ?? null) : null);
  $effect(() => {
    const m = advanced ? orModel : null;
    if (m) untrack(() => void aiStore.loadHosts(m));
  });
  const allHosts = $derived(hostList?.hosts ?? []);
  const shownHosts = $derived(route.private && hostList?.zdr_known ? allHosts.filter((h) => h.zdr) : allHosts);
  let pinDropped = $state<string | null>(null);
  let pinUnchecked = $state<string | null>(null);
  const hostOptions = $derived.by(() => {
    const hosts = shownHosts;
    const opts = [{ value: '', label: ta('ai.openrouter.hostAny') }, ...hosts.map((h) => ({ value: h.host, label: h.label }))];
    if (pin && !hosts.some((h) => h.host === pin.host)) opts.push({ value: pin.host, label: pin.label });
    return opts;
  });

  function toggleAdvanced() {
    advanced = !advanced;
  }

  function chooseHost(host: string) {
    if (!orModel) return;
    const label = hostOptions.find((o) => o.value === host)?.label ?? host;
    pinDropped = null;
    void aiStore.setOpenrouter({ ...route, pin: host ? { model: orModel, host, label } : null });
  }

  async function setPrivate(on: boolean) {
    pinDropped = null;
    pinUnchecked = null;
    const pinned = route.pin;
    if (on && pinned) {
      const list = await aiStore.loadHosts(pinned.model);
      const h = list?.zdr_known ? list.hosts.find((x) => x.host === pinned.host) : undefined;
      if (h && !h.zdr) {
        pinDropped = pinned.label;
        await aiStore.setOpenrouter({ private: true, pin: null });
        return;
      }
      if (!h) pinUnchecked = pinned.label;
    }
    await aiStore.setOpenrouter({ ...route, private: on });
  }

  const modelOptions = $derived(aiStore.modelOptions(model));

  const context = $derived(aiStore.contextOf(model));
  const failedLists = $derived(usableProviders.map((p) => aiStore.models[p]).filter((l): l is AiModelList & { failure: AiFailure } => !!l?.failure));

  function chooseModel(value: string) {
    const ref = parseModelValue(value);
    if (ref) void aiStore.chooseModel(ref);
  }

  const customListEmpty = $derived.by(() => {
    const l = aiStore.models.custom;
    return !l || !!l.failure || !l.models.some((m) => m.source === 'provider');
  });
  let customFor = $state<AiProviderId | null>(null);
  const customDefault = $derived<AiProviderId | null>(
    usableProviders.includes('custom') && customListEmpty ? 'custom' : model && usableProviders.includes(model.provider) ? model.provider : (usableProviders[0] ?? model?.provider ?? null),
  );
  const customProvider = $derived<AiProviderId | null>(customFor && usableProviders.includes(customFor) ? customFor : customDefault);
  const customProviderOptions = $derived(usableProviders.map((p) => ({ value: p, label: providerName(p) })));
  let customInput = $state<HTMLInputElement | null>(null);
  let customBlank = $state(true);
  let customError = $state<string | null>(null);
  let customContext = $state('');
  let contextError = $state(false);

  async function addCustom() {
    const id = customInput?.value.trim() ?? '';
    if (!customProvider || !id) return;
    const raw = customContext.trim().replace(/[.,\s_]/g, '');
    const context = raw ? Number(raw) : null;
    if (context !== null && !(Number.isInteger(context) && context >= 1024 && context <= 10_000_000)) {
      contextError = true;
      return;
    }
    try {
      await aiStore.addCustom({ provider: customProvider, id, context });
      if (customInput) customInput.value = '';
      customBlank = true;
      customContext = '';
      contextError = false;
      customError = null;
    } catch (e) {
      customError = ta('ai.model.customFailed', { reason: errorText(e) });
    }
  }

  const assumedContext = $derived.by(() => {
    if (!model || model.provider !== 'custom' || context) return null;
    return aiStore.provider('custom')?.cloud === false ? 8192 : 32000;
  });

  async function removeCustom(c: AiCustomModel) {
    await aiStore.removeCustom(c);
    await tick();
    customInput?.focus();
  }

  const test = $derived(aiStore.test);

  const memory = $derived(aiStore.memory);
  const freshHint = $derived(model ? ta('ai.memory.keepFreshHint', { provider: providerName(model.provider) }) : ta('ai.memory.keepFreshNoModel'));
  const freshNeedsConsent = $derived(!!overview?.keep_fresh && !!model && !!project.info && aiStore.consent !== null && aiStore.consentNeeded(model.provider));
  const sheetBuild = $derived(aiStore.build && !aiStore.build.quiet ? aiStore.build : null);
  const buildStep = $derived(
    sheetBuild && sheetBuild.total ? ta('ai.sheet.step', { n: formatInt(Math.min(sheetBuild.done + 1, sheetBuild.total)), total: formatInt(sheetBuild.total) }) : ta('ai.sheet.starting'),
  );
  let buildButton = $state<HTMLButtonElement | null>(null);
  let showButton = $state<HTMLButtonElement | null>(null);
  let memoryTitle = $state<HTMLElement | null>(null);
  let consentsTitle = $state<HTMLElement | null>(null);

  async function sheetClosed() {
    aiStore.sheetOpen = false;
    await tick();
    (showButton ?? (buildButton && !buildButton.disabled ? buildButton : memoryTitle))?.focus();
  }

  function forget() {
    ui.confirm = {
      title: ta('ai.memory.clearTitle'),
      items: [],
      more: 0,
      note: ta('ai.memory.clearNote'),
      ok: ta('ai.memory.clearOk'),
      run: () => aiStore.clearMemory(),
    };
  }

  const granted = $derived(aiStore.consent?.granted ?? []);

  async function revoke(provider: AiProviderId) {
    await aiStore.revokeConsent(provider);
    await tick();
    (root?.querySelector<HTMLElement>('[data-testid="ai-consent-revoke"]') ?? consentsTitle)?.focus();
  }

  type Client = 'claude-desktop' | 'claude-code' | 'codex';
  const clients: [Client, AiMessageKey, AiMessageKey][] = [
    ['claude-desktop', 'ai.mcp.claudeDesktop', 'ai.mcp.whereDesktop'],
    ['claude-code', 'ai.mcp.claudeCode', 'ai.mcp.whereCode'],
    ['codex', 'ai.mcp.codex', 'ai.mcp.whereCodex'],
  ];
  let client = $state<Client>('claude-desktop');
  const mcp = $derived(aiStore.mcp);
  const snippet = $derived(mcp ? (client === 'claude-desktop' ? mcp.claude_desktop : client === 'claude-code' ? mcp.claude_code : mcp.codex) : '');
  const clientInfo = $derived(clients.find((c) => c[0] === client)!);

  async function copySnippet() {
    try {
      await navigator.clipboard.writeText(snippet);
      ui.toast(ta('ai.mcp.copied'), 'info', { key: 'ai-mcp-copied', ms: 3000 });
    } catch (e) {
      ui.report(e);
    }
  }
</script>

{#snippet keyForm(p: AiProviderStatus)}
  <form
    class="keyform"
    data-testid="ai-key-form"
    onsubmit={(e) => {
      e.preventDefault();
      void saveKey();
    }}
  >
    <label class="small" for="{uid}-key">{ta('ai.key.label', { provider: providerName(p.id) })}</label>
    <input
      id="{uid}-key"
      class="text"
      type="password"
      autocomplete="off"
      spellcheck="false"
      autocapitalize="off"
      data-testid="ai-key-input"
      aria-invalid={!!keyError}
      aria-describedby={keyError ? `${uid}-key-error` : p.id === 'custom' ? `${uid}-key-hint` : undefined}
      bind:this={keyInput}
      onkeydown={keyKeys}
    />
    {#if keyError}
      <p class="error" id="{uid}-key-error" role="alert" data-testid="ai-key-error">{keyError}</p>
    {:else if p.id === 'custom'}
      <p class="hint tight" id="{uid}-key-hint">{ta('ai.endpoint.keyHint')}</p>
    {/if}
    <div class="actions">
      <button type="submit" class="act" data-testid="ai-key-save" disabled={keySaving}>{ta('ai.key.save')}</button>
      <button type="button" class="link" data-testid="ai-key-cancel" onclick={cancelKey}>{ta('ai.key.cancel')}</button>
    </div>
  </form>
{/snippet}

<section class="group" aria-labelledby="{uid}-title" data-testid="ai-settings" bind:this={root}>
  <h3 class="label-caps" id="{uid}-title" data-testid="ai-settings-title">{ta('ai.settings.title')}</h3>
  <p class="hint" data-testid="ai-settings-hint">{ta('ai.settings.hint')}</p>

  {#if overview}
    <h4 class="sub" id="{uid}-providers">{ta('ai.providers.title')}</h4>
    <ul class="providers" data-testid="ai-providers" aria-labelledby="{uid}-providers">
      {#each overview.providers as p (p.id)}
        {@const state = providerState(p)}
        {@const waiting = aiStore.signin?.provider === p.id}
        {@const failed = aiStore.signinFailure?.provider === p.id ? aiStore.signinFailure : null}
        <li class="provider" data-testid="ai-provider" data-provider={p.id} data-state={state}>
          <div class="line">
            <span class="name" data-testid="ai-provider-name" id="{uid}-p-{p.id}">{providerName(p.id)}</span>
            <span class="state" class:on={state === 'connected'} data-testid="ai-provider-state">{stateWord(p)}</span>
          </div>

          {#if p.id === 'ollama'}
            <div class="field">
              <label class="small" for="{uid}-ollama">{ta('ai.ollama.endpoint')}</label>
              <input
                id="{uid}-ollama"
                class="text"
                type="text"
                spellcheck="false"
                autocomplete="off"
                data-testid="ai-ollama-endpoint"
                value={p.endpoint ?? ''}
                aria-invalid={endpointError}
                aria-describedby={endpointError ? `${uid}-ollama-error` : undefined}
                onkeydown={(e) => {
                  if (e.key === 'Enter' && !e.isComposing && e.keyCode !== 229) {
                    e.preventDefault();
                    void commitEndpoint(e.currentTarget);
                  }
                }}
                oninput={() => (endpointError = false)}
                onblur={(e) => void commitEndpoint(e.currentTarget, true)}
              />
              {#if endpointError}
                <p class="error" id="{uid}-ollama-error" data-testid="ai-ollama-error">{ta('ai.ollama.invalid')}</p>
              {/if}
            </div>
          {:else if p.id === 'custom'}
            {#if epOpen}
              <form
                class="epform"
                data-testid="ai-endpoint-form"
                onsubmit={(e) => {
                  e.preventDefault();
                  void saveEndpoint(p);
                }}
              >
                <label class="small" for="{uid}-ep-name">{ta('ai.endpoint.name')}</label>
                <input
                  id="{uid}-ep-name"
                  class="text"
                  type="text"
                  maxlength={MAX_NAME}
                  autocomplete="off"
                  data-testid="ai-endpoint-name"
                  placeholder={ta('ai.endpoint.namePlaceholder')}
                  aria-invalid={epNameError}
                  aria-describedby={epNameError ? `${uid}-ep-name-error` : undefined}
                  bind:value={epName}
                  bind:this={epNameInput}
                  onkeydown={endpointKeys}
                  oninput={() => (epNameError = false)}
                />
                {#if epNameError}<p class="error" id="{uid}-ep-name-error" role="alert" data-testid="ai-endpoint-name-error">{ta(epName.trim() ? 'ai.endpoint.nameInvalid' : 'ai.endpoint.nameMissing')}</p>{/if}
                <label class="small" for="{uid}-ep-url">{ta('ai.endpoint.url')}</label>
                <input
                  id="{uid}-ep-url"
                  class="text"
                  type="text"
                  spellcheck="false"
                  autocomplete="off"
                  autocapitalize="off"
                  data-testid="ai-endpoint-url"
                  placeholder={ta('ai.endpoint.urlPlaceholder')}
                  aria-invalid={epUrlError}
                  aria-describedby={epUrlError ? `${uid}-ep-url-error` : epPreview ? `${uid}-ep-preview` : undefined}
                  bind:value={epUrl}
                  onkeydown={endpointKeys}
                  oninput={() => (epUrlError = false)}
                />
                {#if epUrlError}<p class="error" id="{uid}-ep-url-error" role="alert" data-testid="ai-endpoint-url-error">{ta('ai.endpoint.invalid')}</p>{/if}
                <fieldset class="formats" data-testid="ai-endpoint-format">
                  <legend class="small">{ta('ai.endpoint.format')}</legend>
                  {#each FORMATS as [f, label] (f)}
                    <label class="choice">
                      <input type="radio" name="{uid}-ep-format" value={f} data-format={f} checked={epFormat === f} onchange={() => (epFormat = f)} onkeydown={endpointKeys} />
                      {ta(label)}
                    </label>
                  {/each}
                </fieldset>
                {#if epPreview && !epUrlError}
                  <p class="hint tight wrap" id="{uid}-ep-preview" data-testid="ai-endpoint-preview">{ta('ai.endpoint.sendsTo', { url: epPreview })}</p>
                {/if}
                {#if epNormalized && isPlainHttpRemote(epNormalized)}
                  <p class="note" data-testid="ai-endpoint-http-note">{ta('ai.endpoint.insecure')}</p>
                {/if}
                {#if p.connected && epNormalized && (epNormalized !== p.endpoint || epFormat !== p.format)}
                  <p class="note" data-testid="ai-endpoint-change-note">{ta('ai.endpoint.addressChange')}</p>
                {/if}
                {#if epFailed}<p class="error" role="alert" data-testid="ai-endpoint-error">{epFailed}</p>{/if}
                <div class="actions">
                  <button type="submit" class="act" data-testid="ai-endpoint-save" disabled={epSaving}>{ta('ai.key.save')}</button>
                  <button type="button" class="link" data-testid="ai-endpoint-cancel" onclick={() => cancelEndpoint(p)}>{ta('ai.key.cancel')}</button>
                </div>
              </form>
            {:else if keyFor === 'custom'}
              {@render keyForm(p)}
            {:else if !p.connected}
              <div class="actions">
                <button type="button" class="link" data-testid="ai-endpoint-setup" aria-describedby="{uid}-p-{p.id}" onclick={() => void openEndpointForm(p)}>{ta('ai.endpoint.setup')}</button>
              </div>
            {:else}
              <p class="address" data-testid="ai-endpoint-address">{p.request_url ?? p.endpoint}</p>
              {#if p.endpoint && isPlainHttpRemote(p.endpoint)}
                <p class="note" data-testid="ai-endpoint-http-note">{ta('ai.endpoint.insecure')}</p>
              {/if}
              <div class="actions">
                {#if p.available}
                  <button type="button" class="link" data-testid="ai-endpoint-edit" aria-describedby="{uid}-p-{p.id}" onclick={() => void openEndpointForm(p)}>{ta('ai.endpoint.edit')}</button>
                  {#if p.key_saved}
                    <button type="button" class="link" data-testid="ai-key-remove" aria-describedby="{uid}-p-{p.id}" onclick={() => void removeKey(p.id)}>{ta('ai.key.remove')}</button>
                  {:else}
                    <button type="button" class="link" data-testid="ai-key-add" aria-describedby="{uid}-p-{p.id}" onclick={() => void openKey(p.id)}>{ta('ai.key.add')}</button>
                  {/if}
                {/if}
                <button type="button" class="link" data-testid="ai-endpoint-remove" aria-describedby="{uid}-p-{p.id}" onclick={() => confirmRemoveEndpoint()}>{ta('ai.endpoint.remove')}</button>
              </div>
              {#if p.available}
                <p class="hint" data-testid={p.cloud ? 'ai-endpoint-privacy' : 'ai-endpoint-local-hint'}>{ta(p.cloud ? 'ai.endpoint.privacy' : 'ai.endpoint.localHint')}</p>
              {/if}
            {/if}
          {:else if waiting}
            <div class="waiting">
              <p class="note" role="status" data-testid="ai-signin-waiting"><span class="pulse" aria-hidden="true"></span>{ta('ai.signin.waiting')}</p>
              <button type="button" class="link" data-testid="ai-signin-cancel" onclick={() => void aiStore.cancelSignin()}>{ta('ai.signin.cancel')}</button>
            </div>
          {:else if p.id === 'chatgpt'}
            {#if state === 'off'}
              <button type="button" class="siwc" data-testid="ai-chatgpt-continue" onclick={() => void signIn('chatgpt')}>
                <span class="logo" data-testid="ai-chatgpt-logo" aria-hidden="true">
                  <img class="on-dark" src={logoWhite} alt="" width="18" height="18" />
                  <img class="on-light" src={logoBlack} alt="" width="18" height="18" />
                </span>
                <span>{ta('ai.chatgpt.continue')}</span>
              </button>
            {:else if state !== 'unavailable'}
              {#if p.account}<p class="account" data-testid="ai-chatgpt-account">{p.account}</p>{/if}
              {#if state === 'plan-off'}
                <p class="note">{ta('ai.chatgpt.planOff')}</p>
              {/if}
              <div class="actions">
                {#if state === 'plan-off'}
                  <button type="button" class="link" data-testid="ai-chatgpt-enable" onclick={() => void signIn('chatgpt')}>{ta('ai.chatgpt.enable')}</button>
                {/if}
                <button type="button" class="link" data-testid="ai-signout" onclick={() => void signOut()}>{ta('ai.signout')}</button>
              </div>
              {#if aiStore.disclosure}
                <p class="note" role="status" data-testid="ai-chatgpt-disclosure">{ta('ai.chatgpt.disclosure')}</p>
              {/if}
            {/if}
            {#if state === 'off' && aiStore.signoutNote}
              <p class="note" data-testid="ai-signout-note">{ta('ai.signout.note')}</p>
            {/if}
          {:else if keyFor === p.id}
            {@render keyForm(p)}
          {:else if state === 'connected'}
            <div class="actions">
              <button type="button" class="link" data-testid="ai-key-remove" aria-describedby="{uid}-p-{p.id}" onclick={() => void removeKey(p.id)}>{ta('ai.key.remove')}</button>
            </div>
            {#if p.id === 'openrouter'}
              <label class="choice check route">
                <input
                  type="checkbox"
                  data-testid="ai-openrouter-private"
                  checked={route.private}
                  aria-describedby="{uid}-or-private"
                  onchange={(e) => void setPrivate(e.currentTarget.checked)}
                />
                {ta('ai.openrouter.private')}
              </label>
              <p class="hint indent" id="{uid}-or-private">{ta('ai.openrouter.privateHint')}</p>
              {#if pinDropped}
                <p class="note indent" role="status" data-testid="ai-openrouter-pin-dropped">{ta('ai.openrouter.pinDropped', { host: pinDropped })}</p>
              {:else if pinUnchecked}
                <p class="note indent" role="status" data-testid="ai-openrouter-pin-unchecked">{ta('ai.openrouter.pinUnchecked', { host: pinUnchecked })}</p>
              {/if}
              <button
                type="button"
                class="link disclose"
                data-testid="ai-openrouter-advanced"
                aria-expanded={advanced}
                aria-controls="{uid}-or-advanced"
                onclick={toggleAdvanced}
              >
                <svg class="chev" class:open={advanced} width="8" height="8" viewBox="0 0 8 8" aria-hidden="true"><path d="M2.5 1.5 5.5 4l-3 2.5" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" /></svg>
                {ta('ai.openrouter.advanced')}{#if pin}<span class="dim" data-testid="ai-openrouter-pinned">{ta('ai.openrouter.pinned', { host: pin.label })}</span>{/if}
              </button>
              {#if advanced}
                <div class="field advanced" id="{uid}-or-advanced" data-testid="ai-openrouter-advanced-body">
                  {#if !orModel}
                    <p class="hint">{ta('ai.openrouter.chooseModel')}</p>
                  {:else}
                    <span class="small" id="{uid}-or-host">{ta('ai.openrouter.host')}</span>
                    <Select testid="ai-openrouter-host" labelledby="{uid}-or-host" describedby="{uid}-or-host-hint" value={pin?.host ?? ''} options={hostOptions} onchange={chooseHost} />
                    <p class="hint tight" id="{uid}-or-host-hint">{ta(pin ? 'ai.openrouter.hostPinnedHint' : 'ai.openrouter.hostHint')}</p>
                    {#if hostList && !hostList.failure && route.private}
                      {#if !hostList.zdr_known}
                        <p class="note" data-testid="ai-openrouter-zdr-unknown">{ta('ai.openrouter.zdrUnknown')}</p>
                      {:else if shownHosts.length < allHosts.length}
                        <p class="note" data-testid="ai-openrouter-hosts-filtered">{ta('ai.openrouter.hostsFiltered', { shown: formatInt(shownHosts.length), total: formatInt(allHosts.length) })}</p>
                      {/if}
                    {/if}
                    {#if hostList?.failure}
                      <p class="note" data-testid="ai-openrouter-hosts-note">{ta('ai.openrouter.hostsFailed', { reason: failureText(hostList.failure) })}</p>
                    {:else if !hostList}
                      <p class="dim hint tight" data-testid="ai-openrouter-hosts-loading">{ta('ai.openrouter.hostsLoading')}</p>
                    {/if}
                  {/if}
                </div>
              {/if}
            {/if}
          {:else if state === 'off'}
            <div class="actions">
              <button type="button" class="link" data-testid="ai-key-add" aria-describedby="{uid}-p-{p.id}" onclick={() => void openKey(p.id)}>{ta('ai.key.add')}</button>
              {#if p.id === 'openrouter'}
                <button type="button" class="link" data-testid="ai-openrouter-signin" onclick={() => void signIn('openrouter')}>{ta('ai.openrouter.signin')}</button>
              {/if}
            </div>
          {/if}

          {#if failed}
            <p class="error" role="alert" data-testid="ai-signin-error" data-failure={failed.failure}>{failureText(failed.failure)}</p>
          {/if}
        </li>
      {/each}
    </ul>

    <div class="block" data-testid="ai-model">
      <h4 class="sub" id="{uid}-model">{ta('ai.model.title')}</h4>
      {#if !usableProviders.length}
        <p class="hint">{ta('ai.model.noProvider')}</p>
      {/if}
      <span class="small" id="{uid}-model-label">{ta('ai.model.label')}</span>
      <div class="pick" onpointerdowncapture={() => void aiStore.loadModels()} onfocusin={() => void aiStore.loadModels()}>
        <Select
          testid="ai-model-select"
          labelledby="{uid}-model-label"
          value={model ? modelValue(model) : ''}
          options={modelOptions}
          disabled={!usableProviders.length && !model}
          onchange={chooseModel}
        />
        <button
          type="button"
          class="link"
          data-testid="ai-model-refresh"
          disabled={!usableProviders.length}
          aria-disabled={aiStore.loadingModels.length > 0}
          onclick={() => void aiStore.loadModels(true)}>{ta('ai.model.refresh')}</button
        >
      </div>
      {#if context}
        <p class="hint tight" data-testid="ai-model-context">{ta('ai.model.context', { tokens: formatInt(context) })}</p>
      {:else if assumedContext}
        <p class="hint tight" data-testid="ai-model-context-assumed">{ta('ai.model.contextAssumed', { provider: providerName('custom'), tokens: formatInt(assumedContext) })}</p>
      {/if}
      {#each failedLists as list (list.provider)}
        <p class="note" data-testid="ai-model-note" data-provider={list.provider}>
          {list.provider === 'custom'
            ? ta('ai.model.noteCustom', { provider: providerName('custom'), reason: failureText(list.failure) })
            : ta('ai.model.note', { provider: providerName(list.provider), reason: failureText(list.failure) })}
        </p>
      {/each}
      {#if usableProviders.includes('custom') && aiStore.models.custom && !aiStore.models.custom.failure && customListEmpty}
        <p class="note" data-testid="ai-model-note" data-provider="custom">{ta('ai.model.emptyCustom', { provider: providerName('custom') })}</p>
      {/if}

      {#if customProvider}
        <div class="field">
          {#if customProviderOptions.length > 1}
            <span class="small" id="{uid}-custom-for">{ta('ai.model.customFor')}</span>
            <Select testid="ai-custom-provider" labelledby="{uid}-custom-for" value={customProvider} options={customProviderOptions} onchange={(v) => (customFor = v as AiProviderId)} />
          {/if}
          <label class="small" for="{uid}-custom">{ta('ai.model.custom', { provider: providerName(customProvider) })}</label>
          <div class="inline">
            <input
              id="{uid}-custom"
              class="text"
              type="text"
              spellcheck="false"
              autocomplete="off"
              data-testid="ai-model-custom"
              bind:this={customInput}
              oninput={(e) => (customBlank = !e.currentTarget.value.trim())}
              onkeydown={(e) => {
                if (e.key === 'Enter' && !e.isComposing && e.keyCode !== 229) {
                  e.preventDefault();
                  void addCustom();
                }
              }}
            />
            <button type="button" class="act" data-testid="ai-model-custom-add" disabled={customBlank} onclick={() => void addCustom()}>{ta('ai.model.customAdd')}</button>
          </div>
          <label class="small" for="{uid}-custom-context">{ta('ai.model.customContext')}</label>
          <input
            id="{uid}-custom-context"
            class="text narrow"
            type="text"
            inputmode="numeric"
            autocomplete="off"
            data-testid="ai-model-custom-context"
            aria-invalid={contextError}
            aria-describedby={contextError ? `${uid}-custom-context-error` : undefined}
            bind:value={customContext}
            oninput={() => (contextError = false)}
            onkeydown={(e) => {
              if (e.key === 'Enter' && !e.isComposing && e.keyCode !== 229) {
                e.preventDefault();
                void addCustom();
              }
            }}
          />
          {#if contextError}<p class="error" id="{uid}-custom-context-error" role="alert" data-testid="ai-model-custom-context-error">{ta('ai.model.contextInvalid')}</p>{/if}
          {#if customError}<p class="error" role="alert" data-testid="ai-model-custom-error">{customError}</p>{/if}
        </div>
      {/if}
      {#if overview.custom.length}
        <ul class="customs">
          {#each overview.custom as c (`${c.provider}:${c.id}`)}
            <li data-testid="ai-model-custom-row" data-id={c.id} data-provider={c.provider}>
              <span class="cid">{c.id}</span>
              <span class="dim">{providerName(c.provider)}</span>
              <button type="button" class="link" data-testid="ai-model-custom-remove" aria-label={ta('ai.model.customRemove', { id: c.id })} onclick={() => void removeCustom(c)}
              >
                <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true"><path d="M2 2l6 6M8 2l-6 6" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" /></svg>
              </button>
            </li>
          {/each}
        </ul>
      {/if}

      <div class="actions test">
        <button type="button" class="act" data-testid="ai-test" disabled={!model} aria-disabled={test === 'running'} onclick={() => void aiStore.runTest()}>
          {ta(test === 'running' ? 'ai.test.running' : 'ai.test')}
        </button>
        <span class="result" aria-live="polite">
          {#if test && test !== 'running'}
            {#if test.kind === 'ok'}
              <span class="ok" data-testid="ai-test-result" data-state="ok">{ta('ai.test.ok', { seconds: formatSeconds(test.ms) })}</span>
            {:else}
              <span class="bad" data-testid="ai-test-result" data-state="failed" data-failure={test.failure}>
                {failureText(test.failure)}{#if test.detail}<span class="dim">{` (${test.detail})`}</span>{/if}
              </span>
            {/if}
          {/if}
        </span>
      </div>
    </div>

    <div class="block" data-testid="ai-memory">
      <h4 class="sub" tabindex="-1" bind:this={memoryTitle}>{ta('ai.memory.title')}</h4>
      <p class="hint">{ta('ai.memory.hint')}</p>
      {#if !project.info}
        <p class="note" data-testid="ai-memory-noproject">{ta('ai.memory.noProject')}</p>
      {:else}
        {#if memory}
          <p
            class="status"
            data-testid="ai-memory-status"
            data-scenes={memory.scenes}
            data-built={memory.built}
            data-stale={memory.stale}
            data-missing={memory.missing}
            aria-live="polite"
          >
            {ta('ai.memory.status', { built: formatInt(memory.built), scenes: formatInt(memory.scenes) })}{#if memory.changed}<span class="dim" data-testid="ai-memory-touched">{` · ${ta('ai.memory.touched', { n: formatInt(memory.changed) })}`}</span>{/if}{#if memory.stale}<span class="dim">{` · ${ta('ai.memory.changed', { n: formatInt(memory.stale) })}`}</span>{/if}
          </p>
        {/if}
        {#if sheetBuild}
          <div class="running" data-testid="ai-memory-running">
            <p class="note" role="status">{ta('ai.memory.running', { step: buildStep })}</p>
            <div class="actions">
              <button type="button" class="link" data-testid="ai-memory-show" bind:this={showButton} onclick={() => (aiStore.sheetOpen = true)}>{ta('ai.memory.showBuild')}</button>
              <button type="button" class="link" data-testid="ai-memory-running-stop" onclick={() => void aiStore.cancelBuild()}>{ta('ai.sheet.stop')}</button>
            </div>
          </div>
        {:else if aiStore.build}
          <p class="note" role="status" data-testid="ai-memory-refreshing">{ta('ai.memory.refreshing')}</p>
        {/if}
        <div class="actions">
          <button
            type="button"
            class="act"
            data-testid="ai-memory-build"
            disabled={!model || !!aiStore.build}
            bind:this={buildButton}
            onclick={() => (aiStore.sheetOpen = true)}>{ta('ai.memory.build')}</button
          >
          <button type="button" class="link" data-testid="ai-memory-clear" disabled={!!aiStore.build} onclick={forget}>{ta('ai.memory.clear')}</button>
        </div>
      {/if}
      <label class="choice check">
        <input
          type="checkbox"
          data-testid="ai-memory-keep-fresh"
          checked={overview.keep_fresh}
          aria-describedby={freshNeedsConsent ? `${uid}-fresh ${uid}-fresh-consent` : `${uid}-fresh`}
          onchange={(e) => void aiStore.setKeepFresh(e.currentTarget.checked)}
        />
        {ta('ai.memory.keepFresh')}
      </label>
      <p class="hint indent" id="{uid}-fresh">{freshHint}</p>
      {#if freshNeedsConsent && model}
        <p class="note indent" id="{uid}-fresh-consent" data-testid="ai-memory-keep-fresh-consent">{ta('ai.memory.keepFreshConsent', { provider: providerName(model.provider) })}</p>
      {/if}
    </div>

    <div class="block" data-testid="ai-consents">
      <h4 class="sub" id="{uid}-consents" tabindex="-1" bind:this={consentsTitle}>{ta('ai.consents.title')}</h4>
      {#if !project.info}
        <p class="hint">{ta('ai.consents.noProject')}</p>
      {:else if granted.length}
        <ul class="consents" aria-labelledby="{uid}-consents">
          {#each granted as provider (provider)}
            <li data-testid="ai-consent-row" data-provider={provider}>
              <span>{ta('ai.consents.row', { provider: providerName(provider) })}</span>
              <button
                type="button"
                class="link"
                data-testid="ai-consent-revoke"
                aria-label={ta('ai.consents.revokeLabel', { provider: providerName(provider) })}
                onclick={() => void revoke(provider)}>{ta('ai.consents.revoke')}</button
              >
            </li>
          {/each}
        </ul>
      {:else}
        <p class="hint">{ta('ai.consents.none')}</p>
      {/if}
    </div>

    <div class="block" data-testid="ai-mcp">
      <h4 class="sub">{ta('ai.mcp.title')}</h4>
      <p class="hint">{ta('ai.mcp.hint')}</p>
      <fieldset>
        <legend>{ta('ai.mcp.client')}</legend>
        {#each clients as [value, label] (value)}
          <label class="choice">
            <input type="radio" name="{uid}-mcp" data-testid="ai-mcp-client" {value} checked={client === value} onchange={() => (client = value)} />
            {ta(label)}
          </label>
        {/each}
      </fieldset>
      {#if mcp}
        <p class="small" id="{uid}-where">{ta(clientInfo[2])}</p>
        <!-- svelte-ignore a11y_no_noninteractive_tabindex (a scrolling region the keys must reach: axe scrollable-region-focusable) -->
        <pre class="snippet" tabindex="0" data-testid="ai-mcp-snippet" aria-label={ta('ai.mcp.snippet', { app: ta(clientInfo[1]) })} aria-describedby="{uid}-where">{snippet}</pre>
        <div class="actions">
          <button type="button" class="act" data-testid="ai-mcp-copy" onclick={() => void copySnippet()}>{ta('ai.mcp.copy')}</button>
        </div>
        {#if !mcp.exists}
          <p class="note" data-testid="ai-mcp-missing">{ta('ai.mcp.missing')}</p>
        {/if}
      {/if}
    </div>
  {/if}
</section>

{#if aiStore.sheetOpen}
  <MemorySheet onclose={() => void sheetClosed()} />
{/if}

<style>
  .group {
    border-top: 1px solid var(--line-soft);
    padding: 18px 0 6px;
  }
  .group h3 {
    margin: 0 0 6px;
    font-weight: 400;
  }
  .sub {
    margin: 20px 0 8px;
    font-family: var(--serif);
    font-weight: 400;
    font-size: 16px;
    letter-spacing: -0.003em;
    color: var(--ink);
  }
  .block {
    margin-top: 6px;
  }
  .hint {
    margin: 0 0 12px;
    font-size: 12px;
    line-height: 1.45;
    color: var(--ink-3);
  }
  .hint.tight {
    margin: 6px 0 4px;
  }
  .hint.indent,
  .note.indent {
    margin-left: 23px;
  }
  .sub:focus-visible {
    outline: none;
    text-decoration: underline;
    text-decoration-color: var(--akari);
    text-underline-offset: 5px;
  }
  .running .note {
    margin-bottom: 0;
  }
  .running .actions {
    margin: 2px 0 6px;
  }
  .note {
    margin: 4px 0 8px;
    font-size: 12px;
    line-height: 1.45;
    color: var(--ink-2);
  }
  .small,
  legend {
    display: block;
    padding: 0;
    margin: 0 0 5px;
    font-size: 12px;
    color: var(--ink-2);
  }
  .error {
    margin: 6px 0 0;
    font-size: 12px;
    line-height: 1.4;
    color: var(--shu);
  }
  .dim {
    color: var(--ink-3);
  }

  .providers {
    list-style: none;
    margin: 0;
    padding: 0;
    border-top: 1px solid var(--line-soft);
  }
  .provider {
    padding: 9px 0 10px;
    border-bottom: 1px solid var(--line-soft);
  }
  .line {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
  }
  .name {
    color: var(--ink);
  }
  .state {
    flex: none;
    font-size: 12px;
    color: var(--ink-3);
  }
  .state.on {
    color: var(--ink-2);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 14px;
    margin-top: 6px;
  }
  .account {
    margin: 4px 0 0;
    font-size: 13px;
    color: var(--ink-2);
    overflow-wrap: anywhere;
  }
  .waiting {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
    margin-top: 6px;
  }
  .waiting .note {
    margin: 0;
  }
  .pulse {
    display: inline-block;
    width: 6px;
    height: 6px;
    margin-right: 8px;
    border-radius: 50%;
    background: var(--akari);
    vertical-align: 1px;
    animation: breathe 1.6s var(--ease) infinite alternate;
  }
  .keyform {
    margin-top: 8px;
  }
  .epform {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin-top: 8px;
  }
  .epform .small:not(:first-child) {
    margin-top: 6px;
  }
  .formats {
    margin: 6px 0 2px;
    font-size: 13px;
  }
  .address {
    margin: 4px 0 0;
    font-family: 'IBM Plex Mono', ui-monospace, monospace;
    font-size: 12px;
    color: var(--ink-2);
    overflow-wrap: anywhere;
  }
  .wrap {
    overflow-wrap: anywhere;
  }
  .text.narrow {
    width: 12em;
  }
  .field {
    margin-top: 8px;
  }
  .disclose {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .chev {
    transition: transform 120ms ease;
  }
  .chev.open {
    transform: rotate(90deg);
  }
  .advanced {
    margin-left: 14px;
  }
  .text {
    width: 100%;
    padding: 5px 8px;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: 4px;
    color: var(--ink);
    font-size: 13px;
  }
  .text:focus-visible {
    outline: none;
    border-color: color-mix(in oklch, var(--akari) 60%, transparent);
    box-shadow: 0 0 0 calc(var(--focus-ring-width, 1px) - 1px) var(--focus-ring, transparent);
  }
  .text[aria-invalid='true'] {
    border-color: var(--shu);
  }
  .inline {
    display: flex;
    gap: 8px;
  }
  .inline .text {
    flex: 1;
    min-width: 0;
  }

  .act {
    padding: 4px 12px;
    border: 1px solid color-mix(in oklch, var(--akari) 45%, transparent);
    border-radius: 6px;
    font-size: 13px;
    color: var(--akari);
  }
  .act:hover:not(:disabled, [aria-disabled='true']) {
    background: var(--bg-raise);
  }
  .act:disabled,
  .act[aria-disabled='true'] {
    color: var(--ink-3);
    border-color: var(--line);
    cursor: default;
  }
  .link {
    padding: 3px 0;
    font-size: 13px;
    color: var(--ink-2);
    text-decoration: underline;
    text-decoration-color: var(--line);
    text-underline-offset: 4px;
  }
  .link:hover:not(:disabled, [aria-disabled='true']) {
    color: var(--ink);
    text-decoration-color: var(--ink-3);
  }
  .link:disabled,
  .link[aria-disabled='true'] {
    color: var(--ink-3);
    cursor: default;
  }

  .siwc {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    margin-top: 8px;
    padding: 7px 16px 7px 12px;
    border-radius: 999px;
    border: 1px solid var(--line);
    background: black;
    color: white;
    font-size: 14px;
    font-weight: 500;
  }
  .siwc:hover {
    background: color-mix(in oklch, black 84%, white);
  }
  .logo {
    display: grid;
    width: 18px;
    height: 18px;
  }
  .logo img {
    grid-area: 1 / 1;
    width: 18px;
    height: 18px;
  }
  .logo .on-light {
    display: none;
  }
  :global(:root[data-theme='light']) .siwc {
    background: white;
    color: black;
    border-color: color-mix(in oklch, black 22%, transparent);
  }
  :global(:root[data-theme='light']) .siwc:hover {
    background: color-mix(in oklch, white 94%, black);
  }
  :global(:root[data-theme='light']) .logo .on-dark {
    display: none;
  }
  :global(:root[data-theme='light']) .logo .on-light {
    display: block;
  }

  .pick {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .pick > :global(.select) {
    flex: 1;
  }
  .customs,
  .consents {
    list-style: none;
    margin: 4px 0 0;
    padding: 0;
  }
  .customs li,
  .consents li {
    display: flex;
    align-items: baseline;
    gap: 10px;
    padding: 3px 0;
    font-size: 13px;
    color: var(--ink-2);
  }
  .cid {
    color: var(--ink);
    overflow-wrap: anywhere;
  }
  .customs .link,
  .consents .link {
    margin-left: auto;
  }
  .test {
    margin-top: 14px;
  }
  .result {
    font-size: 12px;
  }
  .ok {
    color: var(--koke);
  }
  .bad {
    color: var(--shu);
  }
  .status {
    margin: 0 0 4px;
    font-size: 13px;
    color: var(--ink);
    font-variant-numeric: tabular-nums;
  }
  .choice {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 3px 0;
    color: var(--ink);
    cursor: pointer;
  }
  .choice.check {
    margin-top: 12px;
  }
  .choice input {
    margin: 0;
    width: 14px;
    height: 14px;
    accent-color: var(--akari);
    cursor: inherit;
  }
  fieldset {
    border: 0;
    margin: 0 0 10px;
    padding: 0;
    min-width: 0;
  }
  .snippet {
    margin: 0;
    padding: 8px 10px;
    max-height: 280px;
    overflow: auto;
    background: var(--bg);
    border: 1px solid var(--line-soft);
    border-radius: 4px;
    font-family: 'IBM Plex Mono', ui-monospace, monospace;
    font-size: 12px;
    line-height: 1.5;
    color: var(--ink-2);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    scrollbar-width: thin;
  }
  @media (prefers-reduced-motion: reduce) {
    .pulse {
      animation: none;
    }
  }
</style>
