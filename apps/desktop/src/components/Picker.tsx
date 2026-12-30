import { useEffect, useId, useLayoutEffect, useRef, useState, type KeyboardEvent as ReactKey } from 'react';
import { createPortal } from 'react-dom';
import { registerBack } from '../lib/backStack';
import { selectCls } from './ui';

export interface Choice<T extends string> {
  value: T;
  label: string;
}

interface Shared<T extends string> {
  id?: string;
  // Its name, when no <label> points at the id.
  label?: string;
  choices: Choice<T>[];
  className?: string;
}

interface PickerProps<T extends string> extends Shared<T> {
  value: T;
  onChange: (value: T) => void;
  // Words before the chosen label on the button, such as "Sort: ".
  prefix?: string;
}

interface ManyProps<T extends string> extends Shared<T> {
  values: T[];
  onChange: (values: T[]) => void;
  // The first line of the list, for no choice at all: "All fandoms".
  any: string;
  // What several are called on the button: "3 fandoms".
  many: string;
}

interface BaseProps<T extends string> extends Shared<T> {
  text: string;
  on: (index: number) => boolean;
  onPress: (index: number) => void;
  // Several can be chosen: each line has a box, and the list stays open.
  multi?: boolean;
}

interface Place {
  left: number;
  width: number;
  top?: number;
  bottom?: number;
  maxHeight: number;
}

const GAP = 6;
const EDGE = 8;
const TALLEST = 360;

// Where the list goes: under the button, or above it when there is more room there.
function placeFor(button: HTMLElement): Place {
  const r = button.getBoundingClientRect();
  const width = Math.min(Math.max(r.width, 208), window.innerWidth - 2 * EDGE);
  const left = Math.max(EDGE, Math.min(r.left, window.innerWidth - width - EDGE));
  const below = window.innerHeight - r.bottom - GAP - EDGE;
  const above = r.top - GAP - EDGE;
  if (below >= 240 || below >= above) return { left, width, top: r.bottom + GAP, maxHeight: Math.min(TALLEST, below) };
  return { left, width, bottom: window.innerHeight - r.top + GAP, maxHeight: Math.min(TALLEST, above) };
}

// One choice from a list.
export function Picker<T extends string>({ value, onChange, prefix = '', ...rest }: PickerProps<T>) {
  const { choices } = rest;
  const chosen = Math.max(0, choices.findIndex((c) => c.value === value));
  return (
    <PickerBase
      {...rest}
      text={`${prefix}${choices[chosen]?.label ?? ''}`}
      on={(i) => i === chosen}
      onPress={(i) => {
        const c = choices[i];
        if (c && c.value !== value) onChange(c.value);
      }}
    />
  );
}

// Any number of choices from a list. The first line takes them all back.
export function ManyPicker<T extends string>({ values, onChange, any, many, choices, ...rest }: ManyProps<T>) {
  const lines: Choice<string>[] = [{ value: '', label: any }, ...choices];
  const text = values.length === 0 ? any : values.length === 1 ? (choices.find((c) => c.value === values[0])?.label ?? any) : `${values.length} ${many}`;
  return (
    <PickerBase
      {...rest}
      multi
      choices={lines}
      text={text}
      on={(i) => (i === 0 ? values.length === 0 : values.includes(lines[i].value as T))}
      onPress={(i) => {
        const v = lines[i].value as T;
        if (i === 0) onChange([]);
        else onChange(values.includes(v) ? values.filter((x) => x !== v) : [...values, v]);
      }}
    />
  );
}

// The button and its list, drawn by the app and not by the system. The focus stays on the button; the keys are those of
// a normal select: arrows, Home, End, Enter, Space, Escape, and typing the start of a word.
function PickerBase<T extends string>({ id, label, choices, text, on, onPress, multi = false, className = '' }: BaseProps<T>) {
  const listId = useId();
  const button = useRef<HTMLButtonElement>(null);
  const list = useRef<HTMLUListElement>(null);
  const [place, setPlace] = useState<Place | null>(null);
  const [active, setActive] = useState(0);
  const typed = useRef({ text: '', at: 0 });
  const open = place !== null;
  const show = () => {
    if (!button.current) return;
    setActive(Math.max(0, choices.findIndex((_, i) => on(i))));
    setPlace(placeFor(button.current));
  };
  const hide = () => setPlace(null);
  const pick = (i: number) => {
    if (!multi) hide();
    onPress(i);
  };

  useEffect(() => {
    if (!open) return;
    const outside = (e: Event) => {
      const t = e.target as Node;
      if (!button.current?.contains(t) && !list.current?.contains(t)) hide();
    };
    // The list stays with its button when what is under it scrolls, and goes when the button is out of sight.
    const follow = (e: Event) => {
      if (list.current?.contains(e.target as Node)) return;
      const r = button.current?.getBoundingClientRect();
      if (!button.current || !r || r.bottom < 0 || r.top > window.innerHeight) hide();
      else setPlace(placeFor(button.current));
    };
    // On the window, so that Escape closes the list and not the dialog under it.
    const escape = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      e.preventDefault();
      e.stopPropagation();
      hide();
    };
    window.addEventListener('pointerdown', outside, true);
    window.addEventListener('scroll', follow, true);
    window.addEventListener('resize', follow);
    window.addEventListener('keydown', escape, true);
    const offBack = registerBack(hide);
    return () => {
      window.removeEventListener('pointerdown', outside, true);
      window.removeEventListener('scroll', follow, true);
      window.removeEventListener('resize', follow);
      window.removeEventListener('keydown', escape, true);
      offBack();
    };
  }, [open]);

  useLayoutEffect(() => {
    if (open) (list.current?.children[active] as HTMLElement | undefined)?.scrollIntoView?.({ block: 'nearest' });
  }, [open, active]);

  // The button can move or grow with its words while the list of a multiple choice is open.
  useLayoutEffect(() => {
    if (open && button.current) setPlace(placeFor(button.current));
  }, [text]);

  const jump = (letter: string) => {
    const now = Date.now();
    const start = (now - typed.current.at < 700 ? typed.current.text : '') + letter.toLowerCase();
    typed.current = { text: start, at: now };
    const at = choices.findIndex((c) => c.label.toLowerCase().startsWith(start));
    if (at !== -1) setActive(at);
  };

  const onKeyDown = (e: ReactKey) => {
    const last = choices.length - 1;
    if (!open) {
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        e.preventDefault();
        show();
      }
      return;
    }
    if (e.key === 'Tab') return hide();
    const typing = typed.current.text !== '' && Date.now() - typed.current.at < 700;
    if (e.key === 'Enter' || (e.key === ' ' && !typing)) pick(active);
    else if (e.key === 'ArrowDown') setActive(Math.min(active + 1, last));
    else if (e.key === 'ArrowUp') setActive(Math.max(active - 1, 0));
    else if (e.key === 'Home') setActive(0);
    else if (e.key === 'End') setActive(last);
    else if (e.key.length === 1 && !e.ctrlKey && !e.metaKey && !e.altKey) jump(e.key);
    else return;
    e.preventDefault();
  };

  return (
    <>
      <button
        ref={button}
        id={id}
        type="button"
        role="combobox"
        aria-label={label}
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-controls={open ? listId : undefined}
        aria-activedescendant={open ? `${listId}-${active}` : undefined}
        onClick={() => (open ? hide() : show())}
        onKeyDown={onKeyDown}
        className={`${selectCls} inline-flex items-center justify-between gap-3 text-left ${open ? 'border-moss' : ''} ${className}`}
      >
        <span className="min-w-0 truncate">
          {text}
        </span>
        <svg viewBox="0 0 12 12" width="12" height="12" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" className={`shrink-0 text-muted ${open ? 'rotate-180' : ''}`}>
          <path d="M2.5 4.5 6 8l3.5-3.5" />
        </svg>
      </button>
      {place &&
        createPortal(
          <ul
            ref={list}
            id={listId}
            role="listbox"
            aria-label={label}
            aria-multiselectable={multi || undefined}
            style={place}
            // The focus stays on the button.
            onMouseDown={(e) => e.preventDefault()}
            className="picker-enter fixed z-[60] overflow-y-auto rounded-lg border border-fieldEdge bg-surface p-1 text-base text-text shadow-xl shadow-ink"
          >
            {choices.map((c, i) => (
              <li
                key={c.value}
                id={`${listId}-${i}`}
                role="option"
                aria-selected={on(i)}
                onClick={() => pick(i)}
                onPointerMove={() => i !== active && setActive(i)}
                className={`flex min-h-11 cursor-pointer items-center justify-between gap-3 rounded-md px-3 py-2 ${i === active ? 'bg-line' : ''} ${on(i) ? 'text-mossLight' : ''}`}
              >
                <span className="min-w-0 break-words">{c.label}</span>
                {multi && i > 0 && (
                  <span aria-hidden="true" className={`flex h-5 w-5 shrink-0 items-center justify-center rounded border ${on(i) ? 'border-moss bg-moss text-ink' : 'border-fieldEdge bg-field'}`}>
                    {on(i) && (
                      <svg viewBox="0 0 14 14" width="12" height="12" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                        <path d="m2.5 7.5 3 3 6-7" />
                      </svg>
                    )}
                  </span>
                )}
                {(!multi || i === 0) && on(i) && (
                  <svg viewBox="0 0 14 14" width="14" height="14" fill="none" stroke="currentColor" strokeWidth="1.75" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" className="shrink-0">
                    <path d="m2.5 7.5 3 3 6-7" />
                  </svg>
                )}
              </li>
            ))}
          </ul>,
          document.body,
        )}
    </>
  );
}
