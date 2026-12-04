<script lang="ts">
  import type { SyncAccountView } from '../../ipc/types/SyncAccountView';
  import type { SyncUnavailable } from '../../ipc/types/SyncUnavailable';
  import { syncStatus } from '../status.svelte';
  import AccountBlock from './AccountBlock.svelte';
  import AccountSecurity from './AccountSecurity.svelte';
  import Books from './Books.svelte';
  import Billing from './Billing.svelte';
  import Devices from './Devices.svelte';
  import KitBlock from './KitBlock.svelte';
  import Notices from './Notices.svelte';
  import SignOut from './SignOut.svelte';
  import Storage from './Storage.svelte';

  let {
    view,
    unavailable,
    failed,
    checkout,
    onRetry,
    refreshAccount,
    registerRedeem,
    registerSubscribe,
    registerBilling,
  }: {
    view: SyncAccountView | null;
    unavailable: SyncUnavailable | null;
    failed: boolean;
    checkout: boolean;
    onRetry: () => void;
    refreshAccount: () => Promise<void>;
    registerRedeem: (el: HTMLInputElement | null) => void;
    registerSubscribe: (el: HTMLButtonElement | null) => void;
    registerBilling: (el: HTMLElement | null) => void;
  } = $props();
</script>

<AccountBlock {view} {unavailable} {failed} {onRetry} />
<KitBlock />
<Devices />
<Billing {view} {checkout} {refreshAccount} {registerRedeem} {registerSubscribe} {registerBilling} />
{#key syncStatus.accountEpoch}
  <Books />
{/key}
<Storage {view} />
<Notices />
<SignOut />
<AccountSecurity {view} />
