export const preview = (ready: boolean) => ({
  ready,
  en: {
    pill: 'Staging',
    off: 'Staging needs its header file, so Sync stays off.',
    account: 'This build uses the staging server, not your real Sync account.',
  },
  id: {
    pill: 'Staging',
    off: 'Staging perlu file header-nya, jadi Sync tetap mati.',
    account: 'Build ini memakai server staging, bukan akun Sync-mu yang asli.',
  },
});
