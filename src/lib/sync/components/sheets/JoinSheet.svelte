<script lang="ts">
  import { ts } from '../../i18n';
  import BookSheet from './BookSheet.svelte';

  let { title, busy, line, answer, returnFocus }: {
    title: string;
    busy: boolean;
    line: string;
    answer: (choice: 'join' | 'cancel') => void;
    returnFocus: () => void;
  } = $props();
</script>

<BookSheet
  testid="sync-book-join-sheet"
  title={ts('sync.books.joinTitle', { title })}
  body={`${ts('sync.books.joinQuestion')} ${ts('sync.books.joinBody')}`}
  action={ts('sync.books.join')}
  {busy}
  {line}
  onconfirm={() => answer('join')}
  oncancel={() => answer('cancel')}
  {returnFocus}
/>
