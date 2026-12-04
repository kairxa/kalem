export type KeysHoldFlow = 'signup' | 'signin' | 'recover';
export type KeysHoldAnswer = (outcome: 'retried' | 'discarded' | 'invalid', orphaned: boolean) => void;

let stands = $state(false);
let flow = $state<KeysHoldFlow | null>(null);
let answer: KeysHoldAnswer | null = null;
let opener = $state.raw<HTMLElement | null>(null);

export const keysHold = {
  get stands() {
    return stands;
  },
  get flow() {
    return flow;
  },
  get opener() {
    return opener;
  },
  raise(which: KeysHoldFlow, ondone: KeysHoldAnswer, from: HTMLElement | null = null): void {
    stands = true;
    flow = which;
    answer = ondone;
    opener = from;
  },
  release(ondone: KeysHoldAnswer): void {
    if (answer === ondone) answer = null;
  },
  take(): KeysHoldAnswer | null {
    const lined = answer;
    answer = null;
    flow = null;
    opener = null;
    return lined;
  },
  clear(): void {
    stands = false;
  },
  reset(): void {
    stands = false;
    flow = null;
    answer = null;
    opener = null;
  },
};
