export interface AddQueue {
  run<T>(job: () => Promise<T>): Promise<T>;
  readonly pending: number;
}

export function addQueue(): AddQueue {
  let tail: Promise<unknown> = Promise.resolve();
  let pending = 0;
  return {
    run<T>(job: () => Promise<T>): Promise<T> {
      pending++;
      const p = tail.then(job).finally(() => pending--);
      tail = p.catch(() => undefined);
      return p;
    },
    get pending() {
      return pending;
    },
  };
}

export function mayMoveFocus(queue: AddQueue, box: HTMLInputElement): boolean {
  return queue.pending === 0 && document.activeElement === box && box.value === '';
}
