export function focusSyncHeading(): void {
  document.getElementById('sync-settings-heading')?.focus();
}

export function focusKitGate(): void {
  const gate = document.getElementById('sync-kit-gate');
  gate?.scrollIntoView({ block: 'nearest' });
  gate?.focus({ preventScroll: true });
}

let reportOffer: string | null = null;

export function returnToReportOffer(id: string): void {
  reportOffer = id;
}

export function focusReturningReportOffer(): void {
  const id = reportOffer;
  reportOffer = null;
  if (id === null) return;
  const opener = document.getElementById(id);
  if (opener) opener.focus();
  else focusSyncHeading();
}
