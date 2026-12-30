type RichCopyOutcome = 'rich' | 'plain_fallback' | 'failed';

export async function copyRichHtml(html: string, plain: string): Promise<RichCopyOutcome> {
  try {
    if (typeof ClipboardItem !== 'undefined' && navigator.clipboard?.write) {
      const item = new ClipboardItem({
        'text/html': new Blob([html], { type: 'text/html' }),
        'text/plain': new Blob([plain], { type: 'text/plain' }),
      });
      await navigator.clipboard.write([item]);
      return 'rich';
    }
  } catch {
  }
  try {
    await navigator.clipboard.writeText(plain);
    return 'plain_fallback';
  } catch {
    return 'failed';
  }
}

export async function copyPlainText(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    return false;
  }
}
