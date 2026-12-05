import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { longPress } from './longPress';

function pointerEvent(type: string, init: Partial<PointerEventInit> = {}): PointerEvent {
  const ev = new MouseEvent(type, { bubbles: true, cancelable: true, clientX: init.clientX ?? 0, clientY: init.clientY ?? 0 }) as unknown as PointerEvent;
  Object.defineProperty(ev, 'pointerType', { value: init.pointerType ?? 'touch' });
  Object.defineProperty(ev, 'pointerId', { value: init.pointerId ?? 1 });
  Object.defineProperty(ev, 'isPrimary', { value: init.isPrimary ?? true });
  return ev;
}

describe('longPress action', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => {
    vi.useRealTimers();
    document.body.innerHTML = '';
  });

  it('triggers after stationary touch hold and suppresses the follow-up click', () => {
    const el = document.createElement('button');
    document.body.appendChild(el);
    const onPress = vi.fn();
    const onClick = vi.fn();
    el.addEventListener('click', onClick);
    const action = longPress(el, { onPress });

    el.dispatchEvent(pointerEvent('pointerdown', { clientX: 40, clientY: 40 }));
    vi.advanceTimersByTime(449);
    expect(onPress).not.toHaveBeenCalled();

    vi.advanceTimersByTime(1);
    expect(onPress).toHaveBeenCalledTimes(1);

    el.dispatchEvent(pointerEvent('pointerup', { clientX: 40, clientY: 40 }));
    el.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true }));
    expect(onClick).not.toHaveBeenCalled();

    action.destroy();
  });

  it('cancels when finger moves beyond scroll threshold or lifts early', () => {
    const el = document.createElement('div');
    document.body.appendChild(el);
    const onPress = vi.fn();
    const action = longPress(el, { onPress });

    el.dispatchEvent(pointerEvent('pointerdown', { clientX: 20, clientY: 20 }));
    el.dispatchEvent(pointerEvent('pointermove', { clientX: 20, clientY: 36 }));
    vi.advanceTimersByTime(500);
    expect(onPress).not.toHaveBeenCalled();

    el.dispatchEvent(pointerEvent('pointerdown', { clientX: 20, clientY: 20 }));
    vi.advanceTimersByTime(200);
    el.dispatchEvent(pointerEvent('pointerup', { clientX: 20, clientY: 20 }));
    vi.advanceTimersByTime(400);
    expect(onPress).not.toHaveBeenCalled();

    action.destroy();
  });

  it('ignores mouse pointers and data-no-longpress children', () => {
    const el = document.createElement('div');
    const btn = document.createElement('button');
    btn.setAttribute('data-no-longpress', '');
    el.appendChild(btn);
    document.body.appendChild(el);
    const onPress = vi.fn();
    const action = longPress(el, { onPress });

    el.dispatchEvent(pointerEvent('pointerdown', { pointerType: 'mouse' }));
    vi.advanceTimersByTime(500);
    expect(onPress).not.toHaveBeenCalled();

    btn.dispatchEvent(pointerEvent('pointerdown', { pointerType: 'touch' }));
    vi.advanceTimersByTime(500);
    expect(onPress).not.toHaveBeenCalled();

    action.destroy();
  });
});
