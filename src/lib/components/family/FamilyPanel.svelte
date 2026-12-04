<script lang="ts">
  import { onMount, tick } from 'svelte';
  import rulesData from '../../../../src-tauri/resources/family.v1.json';
  import { t, type MessageKey } from '../../i18n';
  import {
    ipc,
    type FamilyMember,
    type FamilyNote,
    type FamilyRequest,
    type FamilyRole,
    type FamilyRules,
    type FamilySide,
    type GenderFilter,
    type GeneratedName,
    type NameGender,
    type NamePart,
    type NamePartKind,
  } from '../../ipc';
  import { givenCulture, nameCulture, noControls, personFromEntry, ruleControls, type RulesBlock } from '../../names/family';
  import { codex, foldName, KIND_ICON } from '../../stores/codex.svelte';
  import { names } from '../../stores/names.svelte';
  import { ui, type FamilyPanelRequest } from '../../stores/ui.svelte';
  import { openEntry } from '../codex/open';
  import { cultureLabel, cultureName, nativeOf } from '../names/names';
  import Icon from '../ui/Icon.svelte';
  import Select from '../ui/Select.svelte';
  import type { SelectOption } from '../ui/select';

  let { request, onclose }: { request: FamilyPanelRequest; onclose: () => void } = $props();

  const uid = $props.id();
  const blocks = rulesData.cultures as Record<string, RulesBlock | undefined>;
  const COUNT = 5;
  const MAX: Record<FamilyRole, number> = { father: 1, mother: 1, spouse: 1, sibling: 6, child: 6, grandparent: 2 };
  const ROLES: { role: FamilyRole; side: FamilySide | null }[] = [
    { role: 'father', side: null },
    { role: 'mother', side: null },
    { role: 'sibling', side: null },
    { role: 'spouse', side: null },
    { role: 'child', side: null },
    { role: 'grandparent', side: 'paternal' },
    { role: 'grandparent', side: 'maternal' },
  ];
  const ROLE: Record<FamilyRole, MessageKey> = {
    father: 'family.role.father',
    mother: 'family.role.mother',
    sibling: 'family.role.sibling',
    spouse: 'family.role.spouse',
    child: 'family.role.child',
    grandparent: 'family.role.grandparent',
  };
  const PART: Record<string, MessageKey> = { given: 'names.part.given', family: 'names.part.family', single: 'names.part.single', patronym: 'names.part.patronym' };
  const GENDERS: [GenderFilter, MessageKey][] = [
    ['any', 'names.gender.any'],
    ['m', 'names.gender.m'],
    ['f', 'names.gender.f'],
  ];

  interface Slot {
    key: number;
    role: FamilyRole;
    side: FamilySide | null;
    culture: string;
    gender: GenderFilter;
    state: 'choosing' | 'chosen';
    member: GeneratedName | null;
    candidates: GeneratedName[];
    derived: NamePartKind[];
    notes: FamilyNote[];
    active: number;
    locks: { given: NamePart | null; family: NamePart | null };
    loading: boolean;
    token: number;
  }

  // svelte-ignore state_referenced_locally (one request per panel)
  const entryId = request.entry;
  let personGender = $state<NameGender>('u');
  let genderTouched = false;
  let genderReady: Promise<void> = Promise.resolve();
  // svelte-ignore state_referenced_locally
  let personCulture = $state(request.entry ? (codex.find(request.entry)?.name?.culture ?? 'en') : '');
  // svelte-ignore state_referenced_locally
  let person = $state.raw<GeneratedName>(request.person);
  let rules = $state<FamilyRules>({ keep_surname: false, generation: 'off', reading: false, birth_order: false, nasab: 'off', line: 'none', child_culture: null });
  let slots = $state<Slot[]>([]);
  let creating = $state(false);
  let sheet = $state<HTMLElement>();
  let bodyEl = $state<HTMLElement | null>(null);
  let hasMoreBelow = $state(false);
  let nextKey = 1;

  function syncScroll() {
    if (!bodyEl) {
      hasMoreBelow = false;
      return;
    }
    hasMoreBelow = bodyEl.scrollHeight - bodyEl.scrollTop - bodyEl.clientHeight > 4;
  }

  $effect(() => {
    if (!bodyEl) {
      hasMoreBelow = false;
      return;
    }
    void slots.length;
    void chosen.length;
    const el = bodyEl;
    const frame = requestAnimationFrame(syncScroll);
    const ro = typeof ResizeObserver === 'function' ? new ResizeObserver(syncScroll) : null;
    ro?.observe(el);
    if (el.firstElementChild) ro?.observe(el.firstElementChild);
    return () => {
      cancelAnimationFrame(frame);
      ro?.disconnect();
    };
  });

  const roleLabel = (role: FamilyRole, side: FamilySide | null) =>
    side ? t('family.roleSide', { role: t(ROLE[role]), side: t(side === 'paternal' ? 'family.side.paternal' : 'family.side.maternal') }) : t(ROLE[role]);
  const count = (role: FamilyRole, side: FamilySide | null) => slots.filter((s) => s.role === role && s.side === side).length;
  const full = (role: FamilyRole, side: FamilySide | null) => count(role, side) >= MAX[role];
  const noteKey = (role: FamilyRole, note: FamilyNote): MessageKey =>
    role === 'child' && ((note === 'no_father' && person.gender === 'f') || (note === 'no_mother' && person.gender !== 'f')) ? 'family.note.spouse_first' : (`family.note.${note}` as MessageKey);
  const indexOf = (slot: Slot) => slots.filter((s) => s.role === slot.role && s.side === slot.side).indexOf(slot);

  const cultures = $derived(names.info?.cultures ?? []);
  const cultureOptions = $derived<SelectOption[]>(cultures.map((c) => ({ value: c.code, label: cultureName(c.code, c.name) })));
  const personCul = $derived(nameCulture(person));
  const spouseSlot = $derived(slots.find((s) => s.role === 'spouse'));
  const spouseCul = $derived(spouseSlot ? (spouseSlot.state === 'chosen' && spouseSlot.member ? nameCulture(spouseSlot.member) : spouseSlot.culture) : null);
  const controls = $derived(ruleControls(blocks, spouseCul ? [personCul, spouseCul] : [personCul]));
  const mixed = $derived(!!spouseCul && spouseCul !== personCul);
  const fatherCul = $derived(person.gender === 'f' && spouseCul ? spouseCul : personCul);
  const native = $derived(nativeOf(person) ?? (entryId ? (codex.find(entryId)?.name?.native ?? null) : null));
  const chosen = $derived(slots.filter((s) => s.state === 'chosen' && s.member));
  const existing = $derived(entryId ? null : (codex.entries.find((e) => e.kind === 'character' && foldName(e.title) === foldName(person.display)) ?? null));
  let useExisting = $state(true);
  const targetEntry = $derived(entryId ?? (existing && useExisting ? existing.id : null));
  const PERSON_GENDERS = $derived<SelectOption[]>([
    { value: 'u', label: t('family.gender.u') },
    { value: 'm', label: t('names.gender.m') },
    { value: 'f', label: t('names.gender.f') },
  ]);

  const opts = (pairs: [string, MessageKey][]): SelectOption[] => pairs.map(([value, key]) => ({ value, label: t(key) }));
  const GENERATION = opts([
    ['off', 'family.generation.off'],
    ['first', 'family.generation.first'],
    ['second', 'family.generation.second'],
  ]);
  const NASAB = opts([
    ['off', 'family.nasab.off'],
    ['plain', 'family.nasab.plain'],
    ['bin', 'family.nasab.bin'],
    ['ibn', 'family.nasab.ibn'],
  ]);
  const lineOptions = $derived(opts([['none', 'family.line.none'], ...controls.lines.map((l): [string, MessageKey] => [l, l === 'clan' ? 'family.line.clan' : 'family.line.patronym'])]));
  const childOptions = $derived<SelectOption[]>(spouseCul ? [...new Set([fatherCul, personCul, spouseCul])].map((c) => ({ value: c, label: cultureName(c) })) : []);

  function membersBut(key: number): FamilyMember[] {
    return slots.filter((s) => s.key !== key && s.state === 'chosen' && s.member).map((s) => ({ role: s.role, side: s.side, name: $state.snapshot(s.member)! }));
  }

  function requestFor(slot: Slot): FamilyRequest {
    const locks = $state.snapshot(slot.locks);
    return {
      person: $state.snapshot(person),
      members: membersBut(slot.key),
      role: slot.role,
      side: slot.side,
      culture: slot.culture,
      gender: slot.role === 'father' ? 'm' : slot.role === 'mother' ? 'f' : slot.gender,
      rules: $state.snapshot(rules),
      count: COUNT,
      seed: null,
      fixed: locks.given || locks.family ? locks : null,
    };
  }

  async function ask(slot: Slot) {
    const token = ++slot.token;
    slot.loading = true;
    try {
      await genderReady;
      if (token !== slot.token) return;
      const res = await ipc.familySuggest(requestFor(slot));
      if (token !== slot.token) return;
      slot.candidates = res.names;
      slot.derived = res.derived;
      slot.notes = res.notes;
      slot.active = 0;
    } catch (e) {
      if (token === slot.token) ui.report(e);
    } finally {
      if (token === slot.token) slot.loading = false;
    }
  }

  function reaskOpen() {
    for (const s of slots) if (s.state === 'choosing') void ask(s);
  }

  function setRule<K extends keyof FamilyRules>(key: K, value: FamilyRules[K]) {
    if (rules[key] === value) return;
    rules[key] = value;
    reaskOpen();
  }

  async function addSlot(role: FamilyRole, side: FamilySide | null) {
    if (full(role, side)) return;
    slots.push({
      key: nextKey++,
      role,
      side,
      culture: givenCulture(person),
      gender: 'any',
      state: 'choosing',
      member: null,
      candidates: [],
      derived: [],
      notes: [],
      active: 0,
      locks: { given: null, family: null },
      loading: true,
      token: 0,
    });
    const slot = slots[slots.length - 1];
    void ask(slot);
    await tick();
    focusIn(slot.key, '[data-testid="family-candidates"]');
  }

  function focusIn(key: number, selector: string) {
    sheet?.querySelector<HTMLElement>(`[data-slot="${key}"] ${selector}`)?.focus();
  }

  function focusAdd(role: FamilyRole, side: FamilySide | null) {
    const sel = `[data-testid="family-add"][data-role="${role}"]${side ? `[data-side="${side}"]` : ''}`;
    (sheet?.querySelector<HTMLElement>(sel) ?? sheet?.querySelector<HTMLElement>('[data-testid="family-add"]'))?.focus();
  }

  async function choose(slot: Slot, i: number) {
    const name = slot.candidates[i];
    if (!name) return;
    slot.member = name;
    slot.state = 'chosen';
    slot.token++;
    await tick();
    focusIn(slot.key, '[data-testid="family-member-change"]');
  }

  async function cancel(slot: Slot) {
    slot.token++;
    if (slot.member) {
      slot.state = 'chosen';
      await tick();
      focusIn(slot.key, '[data-testid="family-member-change"]');
      return;
    }
    remove(slot);
  }

  async function remove(slot: Slot) {
    const { role, side } = slot;
    slots.splice(slots.indexOf(slot), 1);
    await tick();
    focusAdd(role, side);
  }

  async function change(slot: Slot) {
    slot.state = 'choosing';
    slot.candidates = [];
    void ask(slot);
    await tick();
    focusIn(slot.key, '[data-testid="family-candidates"]');
  }

  const sources = $derived(new Set([person, ...chosen.map((s) => s.member!)].flatMap((n) => n.parts.filter((p) => p.kind === 'family').map((p) => p.text))));

  function isDerived(slot: Slot, i: number, p: NamePart): boolean {
    if (!slot.derived.includes(p.kind)) return false;
    if (p.kind !== 'family') return true;
    return sources.has(p.text) && slot.candidates.every((c) => c.parts[i]?.kind === 'family' && c.parts[i]?.text === p.text);
  }

  const lockKind = (p: NamePart): 'given' | 'family' | null => (p.kind === 'given' || p.kind === 'single' ? 'given' : p.kind === 'family' ? 'family' : null);
  const isLocked = (slot: Slot, p: NamePart) => {
    const k = lockKind(p);
    const l = k ? slot.locks[k] : null;
    return !!l && l.text === p.text && l.kind === p.kind;
  };

  function toggleLock(slot: Slot, p: NamePart) {
    const k = lockKind(p);
    if (!k) return;
    slot.locks[k] = isLocked(slot, p) ? null : { ...$state.snapshot(p) };
  }

  function lockByKey(slot: Slot, kind: 'given' | 'family') {
    const c = slot.candidates[slot.active];
    if (!c) return;
    const i = c.parts.findIndex((p, j) => lockKind(p) === kind && !isDerived(slot, j, p));
    if (i >= 0) toggleLock(slot, c.parts[i]);
  }

  function onListKey(e: KeyboardEvent, slot: Slot) {
    if (e.isComposing || e.keyCode === 229 || e.ctrlKey || e.metaKey || e.altKey) return;
    const n = slot.candidates.length;
    const key = e.key.length === 1 ? e.key.toLowerCase() : e.key;
    if (key === 'ArrowDown' && n) slot.active = Math.min(n - 1, slot.active + 1);
    else if (key === 'ArrowUp' && n) slot.active = Math.max(0, slot.active - 1);
    else if (key === 'Home' && n) slot.active = 0;
    else if (key === 'End' && n) slot.active = n - 1;
    else if (key === 'Enter' && n) void choose(slot, slot.active);
    else if (key === 's' && n) void names.toggleStar($state.snapshot(slot.candidates[slot.active]));
    else if (key === 'l') lockByKey(slot, 'given');
    else if (key === 'f') lockByKey(slot, 'family');
    else if (key === 'r') void ask(slot);
    else return;
    e.preventDefault();
    if (key.startsWith('Arrow') || key === 'Home' || key === 'End') {
      document.getElementById(`${uid}-c${slot.key}-${slot.active}`)?.scrollIntoView?.({ block: 'nearest' });
    }
  }

  function fromEntry(code: string, list = cultures): GeneratedName | null {
    const entry = entryId ? codex.find(entryId) : null;
    return entry ? { ...personFromEntry(entry, code, list), gender: personGender } : null;
  }

  function setPersonCulture(code: string) {
    personCulture = code;
    const next = fromEntry(code);
    if (!next) return;
    person = next;
    if (!genderTouched) lookUpGender();
    reaskOpen();
  }

  function setPersonGender(g: string) {
    genderTouched = true;
    if (g === personGender) return;
    personGender = g as NameGender;
    person = { ...person, gender: personGender };
    reaskOpen();
  }

  function lookUpGender() {
    const givenOf = (n: GeneratedName) => n.parts.find((p) => p.kind === 'given' || p.kind === 'single');
    const given = givenOf(person);
    if (!entryId || !given) return;
    const same = () => {
      const now = givenOf(person);
      return now?.text === given.text && now.culture === given.culture;
    };
    genderReady = ipc
      .namesGenerate({ cultures: [given.culture], gender: 'any', commonness: 'any', count: 1, mix: false, seed: 0, fixed: { given: { ...given }, family: null } })
      .then((res) => {
        const head = res[0]?.parts.find((p) => p.kind === 'given' || p.kind === 'single');
        const g: NameGender = head?.text === given.text ? (res[0].gender ?? 'u') : 'u';
        if (genderTouched || !same() || g === personGender) return;
        personGender = g;
        person = { ...person, gender: g };
      })
      .catch(() => {});
  }

  async function createAll() {
    if (creating || !chosen.length) return;
    creating = true;
    const target = targetEntry;
    const members = chosen.map((s) => ({ role: s.role, side: s.side, name: $state.snapshot(s.member)! }));
    try {
      const res = await ipc.familyCreate({ person: { name: $state.snapshot(person), entry: target }, members });
      codex.adopt(res.entries);
      const made = target ? members.length : members.length + 1;
      const personId = res.ids[0];
      ui.toast(made === 1 ? t('family.created1') : t('family.created', { n: made }), 'info', {
        key: 'family-created',
        action: { label: t('family.open'), run: () => void openEntry(personId) },
      });
      onclose();
    } catch (e) {
      ui.report(e);
      void codex.refresh();
    } finally {
      creating = false;
    }
  }

  function requestClose() {
    if (!chosen.length) return onclose();
    const n = chosen.length;
    ui.confirm = {
      title: t('family.discardTitle'),
      items: [],
      more: 0,
      note: n === 1 ? t('family.discardNote1') : t('family.discardNote', { n }),
      ok: t('family.discard'),
      run: onclose,
      afterRun: () => {},
    };
  }

  function tabbables(): HTMLElement[] {
    return sheet ? [...sheet.querySelectorAll<HTMLElement>('button:not(:disabled), input:not(:disabled), [tabindex="0"]')].filter((el) => el.offsetParent !== null || el === document.activeElement) : [];
  }

  function onWindowKey(e: KeyboardEvent) {
    if (e.key !== 'Escape' || e.defaultPrevented || e.isComposing || e.keyCode === 229) return;
    if (ui.confirm || sheet?.contains(document.activeElement)) return;
    e.preventDefault();
    requestClose();
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Escape') {
      if (e.defaultPrevented) return;
      e.preventDefault();
      e.stopPropagation();
      const inSlot = (document.activeElement as HTMLElement | null)?.closest<HTMLElement>('[data-slot]');
      const slot = inSlot ? slots.find((s) => String(s.key) === inSlot.dataset.slot) : undefined;
      if (slot && slot.state === 'choosing') void cancel(slot);
      else requestClose();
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

  onMount(() => {
    sheet?.querySelector<HTMLElement>('[data-testid="family-add"]')?.focus();
    void names.ensureShortlist();
    if (entryId) lookUpGender();
    void names.ensureInfo().then((info) => {
      const next = info && !slots.length ? fromEntry(personCulture, info.cultures) : null;
      if (next) person = next;
    });
  });
</script>

<svelte:window onkeydown={onWindowKey} />

<div class="scrim" role="presentation" onclick={requestClose}></div>
<div class="sheet" role="dialog" aria-modal="true" aria-labelledby="{uid}-title" tabindex="-1" data-chrome="sheet" data-testid="family-panel" bind:this={sheet} {onkeydown}>
  <header class="head">
    <h2 id="{uid}-title">{t('family.title')}</h2>
    <button class="x" aria-label={t('family.close')} title={t('family.close')} onclick={onclose}><Icon name="close" size={14} /></button>
  </header>

  <div class="body-wrap">
    <div class="body" bind:this={bodyEl} onscroll={syncScroll}>
      <div class="body-inner">
        <section class="person" data-testid="family-person" data-display={person.display} data-culture={person.culture} aria-label={person.display}>
    <div class="pname">
      {#each person.parts as p, i (i)}
        <span class="ppart" data-testid="family-person-part" data-part={p.kind} data-text={p.text} data-native={p.native ?? ''}>{p.text}</span>
      {/each}
    </div>
    <div class="pmeta">
      {#if native}<span class="native" lang={personCul}>{native}</span>{/if}
      {#if entryId}
        <span class="lab" id="{uid}-pc">{t('family.personCulture')}</span>
        <Select testid="family-person-culture" labelledby="{uid}-pc" width="auto" class="quiet-select" value={personCulture} options={cultureOptions} onchange={setPersonCulture} />
        <span class="lab" id="{uid}-pg" title={t('family.genderHint')}>{t('family.personGender')}</span>
        <Select testid="family-person-gender" labelledby="{uid}-pg" width="auto" class="quiet-select" value={personGender} options={PERSON_GENDERS} onchange={setPersonGender} />
      {:else}
        <span class="cult">{cultureLabel(person)}</span>
      {/if}
    </div>
    {#if existing}
      <div class="existing" data-testid="family-person-existing" data-entry-id={existing.id}>
        <span class="etile"><Icon name={KIND_ICON.character} size={12} /></span>
        <span>{t('family.existing', { title: existing.title })}</span>
        <label class="check"><input type="checkbox" data-testid="family-person-use-existing" checked={useExisting} onchange={(e) => (useExisting = e.currentTarget.checked)} />{t('family.useExisting')}</label>
      </div>
    {/if}
  </section>

  <section class="rules" data-testid="family-rules" aria-labelledby="{uid}-rules">
    <span class="lab" id="{uid}-rules">{t('family.rules')}</span>
    {#if noControls(controls) && !mixed}
      <span class="quiet">{t('family.rulesNone', { culture: cultureName(personCul) })}</span>
    {/if}
    {#if controls.keepSurname}
      <label class="check"><input type="checkbox" data-testid="family-rule-keep-surname" checked={rules.keep_surname} onchange={(e) => setRule('keep_surname', e.currentTarget.checked)} />{t('family.rule.keepSurname')}</label>
    {/if}
    {#if controls.reading}
      <label class="check"><input type="checkbox" data-testid="family-rule-reading" checked={rules.reading} onchange={(e) => setRule('reading', e.currentTarget.checked)} />{t('family.rule.reading')}</label>
    {/if}
    {#if controls.birthOrder}
      <label class="check"><input type="checkbox" data-testid="family-rule-birth-order" checked={rules.birth_order} onchange={(e) => setRule('birth_order', e.currentTarget.checked)} />{t('family.rule.birthOrder')}</label>
    {/if}
    {#if controls.generation}
      <span class="rule"><span class="rl" id="{uid}-gen">{t('family.rule.generation')}</span>
        <Select testid="family-rule-generation" labelledby="{uid}-gen" width="auto" class="quiet-select" value={rules.generation} options={GENERATION} onchange={(v) => setRule('generation', v as FamilyRules['generation'])} /></span>
    {/if}
    {#if controls.nasab}
      <span class="rule"><span class="rl" id="{uid}-nasab">{t('family.rule.nasab')}</span>
        <Select testid="family-rule-nasab" labelledby="{uid}-nasab" width="auto" class="quiet-select" value={rules.nasab} options={NASAB} onchange={(v) => setRule('nasab', v as FamilyRules['nasab'])} /></span>
    {/if}
    {#if controls.lines.length}
      <span class="rule"><span class="rl" id="{uid}-line">{t('family.rule.line')}</span>
        <Select testid="family-rule-line" labelledby="{uid}-line" width="auto" class="quiet-select" value={rules.line} options={lineOptions} onchange={(v) => setRule('line', v as FamilyRules['line'])} /></span>
    {/if}
    {#if mixed}
      <span class="rule"><span class="rl" id="{uid}-cc">{t('family.rule.childCulture')}</span>
        <Select testid="family-rule-child-culture" labelledby="{uid}-cc" width="auto" class="quiet-select" value={rules.child_culture ?? fatherCul} options={childOptions} onchange={(v) => setRule('child_culture', v)} /></span>
    {/if}
  </section>

  <div class="adds" role="group" aria-label={t('family.add')}>
    {#each ROLES as r (r.role + (r.side ?? ''))}
      {@const isFull = full(r.role, r.side)}
      <button
        class="add"
        data-testid="family-add"
        data-role={r.role}
        data-side={r.side ?? undefined}
        aria-disabled={isFull ? 'true' : undefined}
        title={isFull ? t('family.full', { role: roleLabel(r.role, r.side) }) : undefined}
        onclick={() => void addSlot(r.role, r.side)}><Icon name="plus" size={11} />{roleLabel(r.role, r.side)}</button
      >
    {/each}
  </div>

  <div class="slots">
    {#each slots as slot (slot.key)}
      <section
        class="slot"
        class:chosen={slot.state === 'chosen'}
        data-testid="family-slot"
        data-slot={slot.key}
        data-role={slot.role}
        data-side={slot.side ?? undefined}
        data-index={indexOf(slot)}
        data-state={slot.state}
        aria-labelledby="{uid}-s{slot.key}"
      >
        <header class="shead">
          <span class="role" id="{uid}-s{slot.key}">{roleLabel(slot.role, slot.side)}</span>
          {#if slot.state === 'choosing'}
            <Select
              testid="family-slot-culture"
              label={t('family.personCulture')}
              width="auto"
              class="quiet-select"
              value={slot.culture}
              options={cultureOptions.length ? cultureOptions : [{ value: slot.culture, label: cultureName(slot.culture) }]}
              onchange={(v) => {
                slot.culture = v;
                void ask(slot);
              }}
            />
            {#if slot.role !== 'father' && slot.role !== 'mother'}
              <div class="genders" role="radiogroup" aria-label={t('family.gender')} data-testid="family-slot-gender">
                {#each GENDERS as [value, key] (value)}
                  <label class="opt">
                    <input
                      type="radio"
                      name="{uid}-g{slot.key}"
                      {value}
                      checked={slot.gender === value}
                      onchange={() => {
                        slot.gender = value;
                        void ask(slot);
                      }}
                    /><span>{t(key)}</span>
                  </label>
                {/each}
              </div>
            {/if}
          {/if}
        </header>

        {#if slot.state === 'chosen' && slot.member}
          {@const m = slot.member}
          <div class="member" data-testid="family-member" data-role={slot.role} data-display={m.display}>
            <span class="mname">{m.display}</span>
            {#if nativeOf(m)}<span class="native">{nativeOf(m)}</span>{/if}
            <span class="cult">{cultureLabel(m)}</span>
            <span class="mtools">
              <button class="tool" data-testid="family-member-change" aria-label={t('family.changeOf', { role: roleLabel(slot.role, slot.side), name: m.display })} onclick={() => void change(slot)}>{t('family.change')}</button>
              <button class="tool" data-testid="family-member-remove" aria-label={t('family.removeOf', { role: roleLabel(slot.role, slot.side), name: m.display })} onclick={() => void remove(slot)}>{t('family.remove')}</button>
            </span>
          </div>
        {:else}
          {#each slot.notes as note (note)}
            <p class="note" role="status" data-testid="family-note" data-note={note}>{t(noteKey(slot.role, note))}</p>
          {/each}
          <div
            class="cands"
            role="listbox"
            tabindex="0"
            data-testid="family-candidates"
            aria-label={t('family.candidates', { role: roleLabel(slot.role, slot.side) })}
            aria-describedby="{uid}-keys"
            aria-busy={slot.loading}
            aria-activedescendant={slot.candidates.length ? `${uid}-c${slot.key}-${slot.active}` : undefined}
            onkeydown={(e) => onListKey(e, slot)}
          >
            {#each slot.candidates as c, i (c.display)}
              <!-- svelte-ignore a11y_click_events_have_key_events, a11y_interactive_supports_focus (the keys and the focus stay on the listbox: Enter, S, L, F) -->
              <div
                class="cand"
                class:active={i === slot.active}
                id="{uid}-c{slot.key}-{i}"
                role="option"
                aria-selected={i === slot.active}
                data-testid="family-candidate"
                data-display={c.display}
                onclick={() => (slot.active = i)}
              >
                <span class="cname">
                  {#each c.parts as p, j (j)}
                    {@const derived = isDerived(slot, j, p)}
                    {@const lockable = !derived && !!lockKind(p)}
                    {@const locked = lockable && isLocked(slot, p)}
                    <span
                      class="cpart"
                      class:derived
                      class:locked
                      data-testid="family-candidate-part"
                      data-part={p.kind}
                      data-text={p.text}
                      data-native={p.native ?? ''}
                      data-derived={derived ? 'true' : 'false'}
                      title={derived ? t('family.linked', { part: t(PART[p.kind] ?? 'names.part.single') }) : undefined}
                      >{#if lockable}
                        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_interactive_supports_focus (the keys are the listbox's: L, F) -->
                        <span
                          class="lock"
                          role="button"
                          data-testid="family-part-lock"
                          aria-pressed={locked}
                          aria-label={t('names.lock', { part: `${t(PART[p.kind] ?? 'names.part.single')} ${p.text}` })}
                          title={t('names.lock', { part: t(PART[p.kind] ?? 'names.part.single') })}
                          onclick={(e) => {
                            e.stopPropagation();
                            toggleLock(slot, p);
                          }}>{p.text}{#if locked}<Icon name="lock" size={10} class="pad" />{/if}</span
                        >{:else}{p.text}{/if}</span
                    >
                  {/each}
                </span>
                {#if nativeOf(c)}<span class="native">{nativeOf(c)}</span>{/if}
                <span class="ctools">
                  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_interactive_supports_focus (the keys are the listbox's: S) -->
                  <span
                    class="star"
                    role="button"
                    data-testid="family-candidate-star"
                    aria-pressed={names.starred(c.display)}
                    aria-label={t('names.star', { name: c.display })}
                    onclick={(e) => {
                      e.stopPropagation();
                      void names.toggleStar($state.snapshot(c));
                    }}><Icon name="star" size={12} /></span
                  >
                  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_interactive_supports_focus (the keys are the listbox's: Enter) -->
                  <span
                    class="choose"
                    role="button"
                    data-testid="family-candidate-choose"
                    aria-label={t('family.chooseName', { name: c.display })}
                    onclick={(e) => {
                      e.stopPropagation();
                      void choose(slot, i);
                    }}>{t('family.choose')}</span
                  >
                </span>
              </div>
            {:else}
              <div class="quiet">{slot.loading ? t('family.loading') : t('family.none')}</div>
            {/each}
          </div>
          <footer class="sfoot">
            <button class="tool" data-testid="family-reroll" onclick={() => void ask(slot)}><Icon name="reroll" size={12} />{t('family.reroll')}</button>
            <button class="tool" data-testid="family-slot-cancel" onclick={() => void cancel(slot)}>{t('family.cancel')}</button>
          </footer>
        {/if}
      </section>
    {:else}
      <p class="quiet empty">{t('family.empty')}</p>
    {/each}
  </div>
  <p class="visually-hidden" id="{uid}-keys">{t('family.keys')}</p>
      </div>
    </div>
  </div>

  <footer class="foot" class:more-below={hasMoreBelow}>
    <div class="sheet-actions">
      <button class="btn-cancel" data-testid="family-cancel" onclick={onclose}>{t('family.cancel')}</button>
      <button class="btn-action" data-testid="family-create-all" aria-disabled={!chosen.length || creating ? 'true' : undefined} onclick={() => void createAll()}>{t('family.createAll')}</button>
    </div>
  </footer>
</div>

<style>
  .scrim {
    position: fixed;
    inset: var(--titlebar-h) 0 0 0;
    background: color-mix(in oklch, var(--bg) 60%, transparent);
    z-index: 40;
    animation: fade 0.2s var(--ease);
  }
  .sheet {
    position: fixed;
    top: var(--titlebar-h);
    right: 0;
    bottom: 0;
    width: min(560px, 100vw);
    display: flex;
    flex-direction: column;
    overflow: hidden;
    background: var(--bg-drawer);
    border-left: 1px solid var(--line-soft);
    box-shadow: -12px 0 32px -24px var(--shadow);
    z-index: 41;
    animation: slide 0.32s var(--ease);
    outline: none;
  }
  .head {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 14px 24px 12px;
    border-bottom: 1px solid var(--line-soft);
  }
  .body-wrap {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 0 24px 24px;
    scrollbar-width: thin;
    scrollbar-color: var(--line) transparent;
  }
  h2 {
    margin: 0;
    font-family: var(--serif);
    font-weight: 400;
    font-size: 21px;
    color: var(--ink);
    text-wrap: balance;
  }
  .x {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border-radius: 6px;
    color: var(--ink-3);
  }
  .x:hover {
    color: var(--ink);
    background: var(--bg-raise);
  }

  .person {
    padding: 22px 0 18px;
    text-align: center;
    border-bottom: 1px solid var(--line-soft);
  }
  .pname {
    display: inline-flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 0 0.28em;
    font-family: var(--serif);
    font-size: 28px;
    line-height: 1.2;
    color: var(--ink);
  }
  .pmeta {
    margin-top: 6px;
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    align-items: center;
    gap: 6px 12px;
    font-size: 13px;
    color: var(--ink-3);
  }
  .native {
    color: var(--ink-3);
    font-size: 14px;
  }
  .lab,
  .role {
    font-size: 12px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .cult {
    font-size: 12px;
    letter-spacing: 0.04em;
    color: var(--ink-3);
  }
  .existing {
    margin-top: 10px;
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    align-items: center;
    gap: 4px 12px;
    font-size: 13px;
    color: var(--ink-2);
  }
  .etile {
    display: inline-grid;
    color: var(--ink-3);
  }

  .rules {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 16px;
    padding: 14px 0;
    border-bottom: 1px solid var(--line-soft);
    font-size: 13px;
    color: var(--ink-2);
  }
  .rules > .lab {
    flex: 0 0 100%;
    margin-bottom: 2px;
  }
  .check {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    cursor: pointer;
    color: var(--ink);
  }
  .check input {
    appearance: none;
    -webkit-appearance: none;
    position: relative;
    flex: none;
    width: 14px;
    height: 14px;
    margin: 0;
    border-radius: 3px;
    border: 1px solid var(--ink-3);
    background: var(--bg);
    cursor: pointer;
    transition:
      background-color 0.15s,
      border-color 0.15s;
  }
  .check:hover input:not(:checked) {
    border-color: var(--ink-2);
  }
  .check input:checked {
    background: var(--akari);
    border-color: var(--akari);
  }
  .check input:checked::after {
    content: '';
    position: absolute;
    left: 3px;
    top: 2px;
    width: 6.5px;
    height: 3.5px;
    border-left: 1.7px solid var(--bg);
    border-bottom: 1.7px solid var(--bg);
    transform: rotate(-45deg);
  }
  .rule {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .rl {
    color: var(--ink-2);
  }
  .quiet {
    color: var(--ink-3);
    font-size: 13px;
  }

  .adds {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    padding: 14px 0 6px;
  }
  .add {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 2px 10px 2px 8px;
    border: 1px solid var(--line);
    border-radius: 999px;
    font-size: 13px;
    color: var(--ink-2);
  }
  .add:hover:not([aria-disabled='true']) {
    color: var(--ink);
    border-color: var(--ink-3);
  }
  .add[aria-disabled='true'] {
    color: var(--ink-3);
    border-style: dashed;
    cursor: default;
  }

  .slots {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding-top: 10px;
  }
  .slot {
    padding: 10px 12px 8px;
    border: 1px solid var(--line-soft);
    border-radius: 8px;
    background: var(--bg-raise);
  }
  .slot.chosen {
    background: transparent;
    padding: 8px 12px;
  }
  .shead {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 12px;
    margin-bottom: 4px;
  }
  .genders {
    display: inline-flex;
    gap: 2px;
  }
  .opt {
    position: relative;
    padding: 1px 8px;
    border: 1px solid transparent;
    border-radius: 999px;
    font-size: 12px;
    color: var(--ink-3);
    cursor: pointer;
  }
  .opt input {
    position: absolute;
    inset: 0;
    margin: 0;
    opacity: 0;
    cursor: pointer;
  }
  .opt:hover {
    color: var(--ink);
  }
  .opt:has(input:checked) {
    color: var(--ink);
    font-weight: 500;
    background: var(--bg-hover);
    border-color: var(--line);
  }
  .opt:has(input:focus-visible) {
    outline: var(--focus-ring-width) solid var(--focus-ring);
  }
  .note {
    margin: 2px 0 6px;
    font-size: 12px;
    font-style: italic;
    color: var(--ink-3);
  }
  .cands {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr) auto;
    margin: 0 -6px;
    border-radius: 6px;
    outline: none;
  }
  .cands > .quiet {
    grid-column: 1 / -1;
    padding: 4px 6px;
  }
  .cands:focus-visible {
    box-shadow: 0 0 0 var(--focus-ring-width) var(--focus-ring);
  }
  .cand {
    grid-column: 1 / -1;
    display: grid;
    grid-template-columns: subgrid;
    align-items: baseline;
    column-gap: 12px;
    padding: 4px 6px;
    border-radius: 5px;
    cursor: default;
  }
  .cand:hover {
    background: var(--bg-hover);
  }
  .cands:focus-visible .cand.active,
  .cand.active {
    background: var(--bg-hover);
  }
  .cname {
    display: inline-flex;
    flex-wrap: wrap;
    gap: 0 0.3em;
    font-family: var(--serif);
    font-size: 17px;
    color: var(--ink);
  }
  .cpart {
    display: inline-flex;
    align-items: baseline;
    gap: 2px;
  }
  .cpart.derived {
    color: color-mix(in oklch, var(--kaki) 72%, var(--ink));
    text-decoration: underline dotted color-mix(in oklch, var(--kaki) 60%, transparent);
    text-underline-offset: 4px;
  }
  .lock {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    padding: 0 2px 1px;
    margin-inline: -2px;
    border-radius: 3px 3px 0 0;
    border-bottom: 1px dotted color-mix(in srgb, var(--ink-3) 45%, transparent);
    color: inherit;
    cursor: pointer;
    transition: border-color 0.15s;
  }
  .cand:hover .lock,
  .cand.active .lock,
  .lock:hover {
    border-bottom-color: color-mix(in srgb, var(--ink-2) 72%, transparent);
  }
  .lock[aria-pressed='true'] {
    border-bottom: 1px solid color-mix(in oklch, var(--akari) 75%, transparent);
  }
  .lock :global(.pad) {
    color: var(--akari);
  }
  .ctools {
    opacity: 0;
    transition: opacity 0.15s;
  }
  .cand:hover .ctools,
  .cand.active .ctools {
    opacity: 1;
  }
  .ctools:has(.star[aria-pressed='true']) {
    opacity: 1;
  }
  .ctools {
    grid-column: 3;
    justify-self: end;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    align-self: center;
  }
  .star,
  .choose {
    display: inline-grid;
    place-items: center;
    height: 22px;
    border-radius: 5px;
    color: var(--ink-3);
    cursor: pointer;
  }
  .star {
    width: 22px;
  }
  .star[aria-pressed='true'] {
    color: var(--akari);
  }
  .star[aria-pressed='true'] :global(svg) {
    fill: currentColor;
  }
  .choose {
    padding: 0 8px;
    font-size: 12px;
    border: 1px solid var(--line);
    border-radius: 999px;
    color: var(--ink-2);
  }
  .star:hover,
  .choose:hover {
    color: var(--ink);
  }
  .sfoot {
    display: flex;
    gap: 6px;
    margin-top: 4px;
  }
  .tool {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 2px 8px;
    border-radius: 999px;
    font-size: 12px;
    color: var(--ink-3);
  }
  .tool:hover {
    color: var(--ink);
    background: var(--bg-hover);
  }
  .member {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 4px 10px;
  }
  .mname {
    font-family: var(--serif);
    font-size: 17px;
    color: var(--ink);
  }
  .mtools {
    margin-left: auto;
    display: inline-flex;
    gap: 2px;
  }
  .empty {
    margin: 6px 0;
  }
  .foot {
    position: relative;
    z-index: 1;
    flex: none;
    padding: 14px 24px 20px;
    background: var(--bg-drawer);
    border-top: 1px solid var(--line-soft);
    transition:
      border-color 0.15s,
      box-shadow 0.15s;
  }
  .foot.more-below {
    border-top-color: var(--line);
    box-shadow: 0 -8px 18px -8px color-mix(in oklch, var(--shadow) 65%, transparent);
  }
  .sheet :global(.quiet-select) {
    padding: 2px 8px;
    font-size: 12px;
    background: transparent;
  }
  .x:focus-visible,
  .add:focus-visible,
  .tool:focus-visible,
  .check input:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
  @keyframes slide {
    from {
      transform: translateX(24px);
      opacity: 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .scrim,
    .sheet {
      animation: none;
    }
    .lock,
    .ctools {
      transition: none;
    }
  }
</style>
