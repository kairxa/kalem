import type { IpcError } from '../lib/ipc/types/IpcError';
import type { ReportDetails } from '../lib/ipc/types/ReportDetails';
import type { ReportDraft } from '../lib/ipc/types/ReportDraft';
import type { ReportResult } from '../lib/ipc/types/ReportResult';
import { os } from '../lib/platform';

const STORY_MAX = 10_000;
const EMAIL_MAX = 254;
export const SCREENSHOT_MAX = 2 * 1024 * 1024;
export const MOCK_INSTALL_ID = '1b4e28ba-2fa1-41d2-883f-0016d3cca427';

const invalid = (message: string): IpcError => ({ kind: 'invalid', message: `invalid request: ${message}` });

function emailLike(e: string): boolean {
  const at = e.indexOf('@');
  if (at <= 0) return false;
  const host = e.slice(at + 1);
  return host.includes('.') && !host.startsWith('.') && !host.endsWith('.') && !/\s/.test(e) && !host.includes('@');
}

export function checkDraft(d: ReportDraft): IpcError | null {
  const story = d.story.trim();
  if (!story) return invalid('the report is empty');
  if ([...story].length > STORY_MAX) return invalid(`the report is longer than ${STORY_MAX} characters`);
  const email = d.email?.trim();
  if (email && (email.length > EMAIL_MAX || !emailLike(email))) return invalid("that email address doesn't look right");
  if (d.screenshot) {
    if (d.screenshot.media_type !== 'image/png' && d.screenshot.media_type !== 'image/jpeg') return invalid('a screenshot must be a PNG or a JPEG');
    const data = d.screenshot.data.trim().replace(/^data:[^,]*base64,/, '');
    if (!/^[A-Za-z0-9+/]+={0,2}$/.test(data)) return invalid("the screenshot isn't readable");
    const bytes = Math.floor((data.length * 3) / 4) - (data.endsWith('==') ? 2 : data.endsWith('=') ? 1 : 0);
    if (bytes > SCREENSHOT_MAX) return invalid('the screenshot is larger than 2 MB');
  }
  return null;
}

export class MockReport {
  sent: ReportDraft[] = [];
  next: ReportResult = { kind: 'sent', id: 'r3f8a2c91d' };
  crashLog: string | null = null;
  #held: Promise<void> | null = null;
  #release: (() => void) | null = null;

  constructor(private readonly running: () => { version: string; flavour: 'plain' | 'ai' }) {}

  details(): ReportDetails {
    const { version, flavour } = this.running();
    const android = os === 'android' || (typeof document !== 'undefined' && document.documentElement.dataset.platform === 'android');
    return {
      version,
      edition: flavour,
      os: android ? 'android' : 'windows',
      os_version: android ? '15' : '10.0.26100',
      arch: android ? 'aarch64' : 'x86_64',
      install_id: MOCK_INSTALL_ID,
      ...(this.crashLog ? { crash_log: this.crashLog } : {}),
    };
  }

  async send(draft: ReportDraft): Promise<ReportResult> {
    const refused = checkDraft(draft);
    if (refused) throw refused;
    this.sent.push(structuredClone(draft));
    if (this.#held) await this.#held;
    return structuredClone(this.next);
  }

  hold(): void {
    this.#held = new Promise((r) => (this.#release = r));
  }

  release(): void {
    this.#release?.();
    this.#held = null;
    this.#release = null;
  }
}
