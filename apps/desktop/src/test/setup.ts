import { cleanup } from '@testing-library/react';
import { afterEach } from 'vitest';

// jsdom has no layout, no scrolling and no ResizeObserver. These stubs let the components run as they do in a browser.
afterEach(() => {
  cleanup();
});

window.scrollTo = (() => {}) as typeof window.scrollTo;

if (!('ResizeObserver' in window)) {
  class ResizeObserverStub {
    observe() {}
    unobserve() {}
    disconnect() {}
  }
  (window as unknown as { ResizeObserver: unknown }).ResizeObserver = ResizeObserverStub;
}

// Desktop widths by default (the table); a test can stub a phone width itself.
window.matchMedia = ((query: string) => ({
    matches: query.includes('min-width: 1024px'),
    media: query,
    onchange: null,
    addListener: () => {},
    removeListener: () => {},
    addEventListener: () => {},
    removeEventListener: () => {},
    dispatchEvent: () => false,
  })) as unknown as typeof window.matchMedia;
