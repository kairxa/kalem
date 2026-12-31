import type { WebCopyScope } from '../ipc';

function captureOpener(): HTMLElement | null {
  if (typeof document === 'undefined') return null;
  const el = document.activeElement;
  return el instanceof HTMLElement && el !== document.body ? el : null;
}

class EditorialModalsStore {
  docxReviewOpen = $state(false);
  webCopyOpen = $state(false);
  webCopyScope = $state.raw<WebCopyScope | null>(null);
  bookStudioOpen = $state(false);
  #queuedBookStudioSession: number | null = null;
  docxReviewOpener: HTMLElement | null = null;
  webCopyOpener: HTMLElement | null = null;
  bookStudioOpener: HTMLElement | null = null;

  get anyOpen(): boolean {
    return this.docxReviewOpen || this.webCopyOpen || this.bookStudioOpen;
  }

  openDocxReview(): void {
    this.docxReviewOpener = captureOpener();
    this.docxReviewOpen = true;
  }

  closeDocxReview(): HTMLElement | null {
    const opener = this.docxReviewOpener;
    this.docxReviewOpener = null;
    this.docxReviewOpen = false;
    return opener;
  }

  openWebCopy(scope: WebCopyScope): void {
    this.webCopyOpener = captureOpener();
    this.webCopyScope = scope;
    this.webCopyOpen = true;
  }

  closeWebCopy(): HTMLElement | null {
    const opener = this.webCopyOpener;
    this.webCopyOpener = null;
    this.webCopyOpen = false;
    this.webCopyScope = null;
    return opener;
  }

  openBookStudio(): void {
    this.#queuedBookStudioSession = null;
    this.bookStudioOpener = captureOpener();
    this.bookStudioOpen = true;
  }

  queueBookStudio(session: number): void {
    this.#queuedBookStudioSession = session;
  }

  consumeQueuedBookStudio(session: number): boolean {
    const match = this.#queuedBookStudioSession === session;
    this.#queuedBookStudioSession = null;
    return match;
  }

  clearQueuedBookStudio(): void {
    this.#queuedBookStudioSession = null;
  }

  closeBookStudio(): HTMLElement | null {
    this.#queuedBookStudioSession = null;
    const opener = this.bookStudioOpener;
    this.bookStudioOpener = null;
    this.bookStudioOpen = false;
    return opener;
  }

  closeAll(): void {
    this.#queuedBookStudioSession = null;
    this.docxReviewOpen = false;
    this.webCopyOpen = false;
    this.webCopyScope = null;
    this.bookStudioOpen = false;
    this.docxReviewOpener = null;
    this.webCopyOpener = null;
    this.bookStudioOpener = null;
  }
}

export const editorialModals = new EditorialModalsStore();
