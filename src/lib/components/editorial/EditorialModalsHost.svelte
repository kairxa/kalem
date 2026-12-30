<script lang="ts">
  import { tick } from 'svelte';
  import { isMobileOs } from '../../platform';
  import { editorialModals } from '../../stores/editorialModals.svelte';
  import { ui } from '../../stores/ui.svelte';

  let { onrestore }: { onrestore: (opener: HTMLElement | null) => void } = $props();

  function lazy<T>(importer: () => Promise<T>, onError?: (err: unknown) => void): () => Promise<T> {
    let cached: Promise<T> | null = null;
    return () =>
      (cached ??= importer().catch((e) => {
        cached = null;
        onError?.(e);
        throw e;
      }));
  }

  let docxReviewShown = $state(false);
  let webCopyShown = $state(false);
  let bookStudioShown = $state(false);

  function restoreAfterTick(opener: HTMLElement | null, fallbackSelector?: string) {
    void tick().then(() => {
      if (opener && opener.isConnected) {
        onrestore(opener);
        return;
      }
      if (fallbackSelector) {
        const fb = document.querySelector<HTMLElement>(fallbackSelector);
        if (fb) {
          fb.focus();
          return;
        }
      }
      onrestore(null);
    });
  }

  const loadDocxReview = lazy(
    () => import('./DocxReviewSheet.svelte'),
    (e) => {
      docxReviewShown = false;
      const opener = editorialModals.closeDocxReview();
      ui.report(e);
      restoreAfterTick(opener);
    },
  );
  const loadWebCopy = lazy(
    () => import('../compile/WebCopyModal.svelte'),
    (e) => {
      webCopyShown = false;
      const opener = editorialModals.closeWebCopy();
      ui.report(e);
      restoreAfterTick(opener);
    },
  );
  const loadBookStudio = lazy(
    () => import('../compile/BookStudioModal.svelte'),
    (e) => {
      bookStudioShown = false;
      const opener = editorialModals.closeBookStudio();
      ui.report(e);
      restoreAfterTick(opener, '[data-testid="compile-book-studio-open"]');
    },
  );

  $effect.pre(() => {
    if (editorialModals.docxReviewOpen) docxReviewShown = true;
    if (editorialModals.webCopyOpen) webCopyShown = true;
    if (editorialModals.bookStudioOpen) bookStudioShown = true;
  });

  function closeBookStudio() {
    const opener = editorialModals.closeBookStudio();
    restoreAfterTick(opener, '[data-testid="compile-book-studio-open"]');
  }

  function closeDocxReview() {
    const opener = editorialModals.closeDocxReview();
    restoreAfterTick(opener);
  }

  function closeWebCopy() {
    const opener = editorialModals.closeWebCopy();
    restoreAfterTick(opener);
  }
</script>

{#if !isMobileOs() && bookStudioShown}
  {#await loadBookStudio() then mod}
    <mod.default open={editorialModals.bookStudioOpen} onclose={closeBookStudio} />
  {:catch}{/await}
{/if}
{#if !isMobileOs() && docxReviewShown}
  {#await loadDocxReview() then mod}
    <mod.default open={editorialModals.docxReviewOpen} onclose={closeDocxReview} />
  {:catch}{/await}
{/if}
{#if webCopyShown}
  {#await loadWebCopy() then mod}
    <mod.default open={editorialModals.webCopyOpen} scope={editorialModals.webCopyScope} onclose={closeWebCopy} />
  {:catch}{/await}
{/if}
