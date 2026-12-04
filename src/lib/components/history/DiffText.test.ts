import { afterEach, describe, expect, it } from 'vitest';
import { cleanup, render } from '@testing-library/svelte';
import '../../test/dom';
import DiffText from './DiffText.svelte';

afterEach(() => {
  cleanup();
});

describe('DiffText', () => {
  it('preserves a semantic cue on CRLF newline-only edits without using the .ws pipe class', () => {
    const { container } = render(DiffText, {
      props: {
        ops: [
          { kind: 'equal', text: 'First.' },
          { kind: 'insert', text: '\r\n\r\n' },
          { kind: 'delete', text: '\r\n\r\n' },
          { kind: 'equal', text: 'Second.' },
        ],
      },
    });
    const ins = container.querySelector('ins');
    const del = container.querySelector('del');
    expect(ins).not.toBeNull();
    expect(ins?.classList.contains('nl')).toBe(true);
    expect(ins?.classList.contains('ws')).toBe(false);
    expect(ins?.getAttribute('data-sr-start')).toBeTruthy();
    expect(del).not.toBeNull();
    expect(del?.classList.contains('nl')).toBe(true);
    expect(del?.getAttribute('data-sr-start')).toBeTruthy();
  });

  it('keeps CRLF separators outside <ins> when mixed with text', () => {
    const { container } = render(DiffText, {
      props: {
        ops: [{ kind: 'insert', text: '\r\n\r\nAdded line.' }],
      },
    });
    const insList = [...container.querySelectorAll('ins')];
    expect(insList).toHaveLength(1);
    expect(insList[0].textContent).toBe('Added line.');
    expect(insList[0].classList.contains('nl')).toBe(false);
    expect(container.querySelector('.diff')?.textContent).toBe('\r\n\r\nAdded line.');
  });
});
