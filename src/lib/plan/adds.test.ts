import { afterEach, describe, expect, it } from 'vitest';

import { addQueue, mayMoveFocus } from './adds';

const later = <T>(value: T, ms: number) => new Promise<T>((r) => setTimeout(() => r(value), ms));

describe('addQueue', () => {
  it('runs the jobs one after another, in order, even when an earlier one is slower', async () => {
    const q = addQueue();
    const log: string[] = [];
    const a = q.run(async () => (log.push('a start'), await later('a', 30), log.push('a end'), 'a'));
    const b = q.run(async () => (log.push('b start'), await later('b', 1), log.push('b end'), 'b'));
    expect(q.pending).toBe(2);
    expect(await Promise.all([a, b])).toEqual(['a', 'b']);
    expect(log).toEqual(['a start', 'a end', 'b start', 'b end']);
    expect(q.pending).toBe(0);
  });

  it('a failed job does not stop the queue, and pending counts down', async () => {
    const q = addQueue();
    const a = q.run(() => Promise.reject(new Error('busy')));
    const b = q.run(async () => 'b');
    await expect(a).rejects.toThrow('busy');
    expect(await b).toBe('b');
    expect(q.pending).toBe(0);
  });

  it('pending is already down when the awaiting caller resumes', async () => {
    const q = addQueue();
    await q.run(async () => 1);
    expect(q.pending).toBe(0);
  });
});

describe('mayMoveFocus', () => {
  afterEach(() => document.body.replaceChildren());

  it('only while nothing is queued and the box is focused and empty', async () => {
    const box = document.createElement('input');
    const other = document.createElement('input');
    document.body.append(box, other);
    const q = addQueue();
    box.focus();
    expect(mayMoveFocus(q, box)).toBe(true);
    box.value = 'Chap';
    expect(mayMoveFocus(q, box)).toBe(false);
    box.value = '';
    other.focus();
    expect(mayMoveFocus(q, box)).toBe(false);
    box.focus();
    const slow = q.run(() => later(1, 5));
    expect(mayMoveFocus(q, box)).toBe(false);
    await slow;
    expect(mayMoveFocus(q, box)).toBe(true);
  });
});
