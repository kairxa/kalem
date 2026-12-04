export type KeysHoldFlow = 'signup' | 'signin' | 'recover';
export type KeysHoldAnswer = (outcome: 'retried' | 'discarded' | 'invalid', orphaned: boolean) => void;

let stands = $state(false);
let flow = $state<KeysHoldFlow | null>(null);
let answer: KeysHoldAnswer | null = null;

export const keysHold = {
  get stands() {
    return stands;
  },
  get flow() {
    return flow;
  },
  raise(which: KeysHoldFlow, ondone: KeysHoldAnswer): void {
    stands = true;
    flow = which;
    answer = ondone;
  },
  release(ondone: KeysHoldAnswer): void {
    if (answer === ondone) answer = null;
  },
  take(): KeysHoldAnswer | null {
    const lined = answer;
    answer = null;
    flow = null;
    return lined;
  },
  clear(): void {
    stands = false;
  },
  reset(): void {
    stands = false;
    flow = null;
    answer = null;
  },
};
