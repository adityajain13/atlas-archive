import { afterEach, describe, expect, it, vi } from 'vitest';
import { handleBack, registerBack } from './backStack';

// Each test leaves the stack empty, so a failure in one test cannot leak into the next.
afterEach(() => {
  while (handleBack()) {
    // drain
  }
});

describe('back stack', () => {
  it('closes the newest layer first, one per press', () => {
    const order: string[] = [];
    registerBack(() => order.push('sheet'));
    registerBack(() => order.push('dialog'));
    registerBack(() => order.push('filters'));

    expect(handleBack()).toBe(true);
    expect(handleBack()).toBe(true);
    expect(handleBack()).toBe(true);
    expect(order).toEqual(['filters', 'dialog', 'sheet']);
  });

  it('says false when nothing is open', () => {
    expect(handleBack()).toBe(false);
  });

  it('forgets a layer that unregistered before the press', () => {
    const outer = vi.fn();
    const inner = vi.fn();
    registerBack(outer);
    const removeInner = registerBack(inner);

    removeInner();
    expect(handleBack()).toBe(true);

    expect(inner).not.toHaveBeenCalled();
    expect(outer).toHaveBeenCalledTimes(1);
    expect(handleBack()).toBe(false);
  });

  it('does not close a layer twice when its cleanup runs after it has closed', () => {
    const close = vi.fn();
    const remove = registerBack(close);

    expect(handleBack()).toBe(true);
    remove();
    remove();

    expect(close).toHaveBeenCalledTimes(1);
    expect(handleBack()).toBe(false);
  });

  it('removes a layer from the middle without touching the others', () => {
    const order: string[] = [];
    registerBack(() => order.push('a'));
    const removeB = registerBack(() => order.push('b'));
    registerBack(() => order.push('c'));

    removeB();

    handleBack();
    handleBack();
    expect(order).toEqual(['c', 'a']);
  });

  it('is what the shell calls through window.__atlasBack', () => {
    const close = vi.fn();
    registerBack(close);
    expect(window.__atlasBack?.()).toBe(true);
    expect(close).toHaveBeenCalledTimes(1);
    expect(window.__atlasBack?.()).toBe(false);
  });
});
