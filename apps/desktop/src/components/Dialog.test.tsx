import { act, fireEvent, render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { useState } from 'react';
import { describe, expect, it, vi } from 'vitest';
import { Dialog } from './Dialog';

function Harness({ onClose = () => {} }: { onClose?: () => void }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>
        Open it
      </button>
      <Dialog
        open={open}
        onClose={() => {
          onClose();
          setOpen(false);
        }}
        title="A test dialog"
      >
        <button type="button">First</button>
        <button type="button">Second</button>
      </Dialog>
    </>
  );
}

describe('Dialog focus and keys', () => {
  it('moves focus inside on open and traps Tab', async () => {
    const user = userEvent.setup();
    render(<Harness />);
    await user.click(screen.getByText('Open it'));
    // The first focusable thing in the dialog is its Close button.
    const close = screen.getByRole('button', { name: 'Close' });
    expect(document.activeElement).toBe(close);
    // Tab from the last focusable element wraps to the first; Shift+Tab from the first wraps to the last.
    screen.getByText('Second').focus();
    await user.tab();
    expect(document.activeElement).toBe(close);
    await user.tab({ shift: true });
    expect(document.activeElement).toBe(screen.getByText('Second'));
  });

  it('closes on Escape and returns focus to the button that opened it', async () => {
    const user = userEvent.setup();
    const onClose = vi.fn();
    render(<Harness onClose={onClose} />);
    const opener = screen.getByText('Open it');
    await user.click(opener);
    expect(screen.getByRole('dialog', { name: 'A test dialog' })).toBeTruthy();
    fireEvent.keyDown(document.activeElement ?? document.body, { key: 'Escape' });
    expect(onClose).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(document.activeElement).toBe(opener);
  });

  it('locks the page behind while open and releases it on close', async () => {
    const user = userEvent.setup();
    render(<Harness />);
    expect(document.body.style.overflow).toBe('');
    await user.click(screen.getByText('Open it'));
    expect(document.body.style.overflow).toBe('hidden');
    fireEvent.keyDown(document.activeElement ?? document.body, { key: 'Escape' });
    expect(document.body.style.overflow).toBe('');
  });
});

describe('Dialog and the Android back button', () => {
  it('closes an open dialog when the back button is pressed, and says so', () => {
    const onClose = vi.fn();
    render(<Harness onClose={onClose} />);
    fireEvent.click(screen.getByText('Open it'));
    expect(screen.getByRole('dialog')).toBeTruthy();

    let handled = false;
    act(() => {
      handled = window.__atlasBack?.() ?? false;
    });

    expect(handled).toBe(true);
    expect(onClose).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('is not registered once closed, so a later press passes through to the page', () => {
    render(<Harness />);
    fireEvent.click(screen.getByText('Open it'));
    fireEvent.click(screen.getByRole('button', { name: 'Close' }));

    let handled = true;
    act(() => {
      handled = window.__atlasBack?.() ?? true;
    });
    expect(handled).toBe(false);
  });
});
