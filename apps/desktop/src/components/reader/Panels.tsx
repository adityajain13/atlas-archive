// The panels of the reader: contents with bookmarks, search, and text settings. On a PC they are a side panel; on a
// phone, a full sheet. They trap focus and close on Escape or the Android back button, the same as the app's dialogs.
import { isSaveKey } from '../../lib/keys';
import { useEffect, useRef, useState, type CSSProperties, type ReactNode } from 'react';
import type { Bookmark, FontRow, SearchHit, Spot } from '../../api/types';
import { focusables } from '../Dialog';
import { registerBack } from '../../lib/backStack';
import { BUNDLED_FONTS, LINE_SPACING, SIZE_MAX, SIZE_MIN, type Margins, type Mode, type ProgressPref, type ReaderSettings, type Spacing, type SpreadPref, type ThemeId } from '../../lib/reader/settings';
import { THEMES } from '../../lib/reader/themes';
import { btnLinkText } from '../ui';
import { useSwipeAway } from './useSwipeAway';

export function PanelShell({
  title,
  wide,
  onClose,
  fit = false,
  children,
}: {
  title: string;
  wide: boolean;
  onClose: () => void;
  // fit: a phone sheet is as tall as its content (up to most of the screen) and sits above the keyboard.
  fit?: boolean;
  children: ReactNode;
}) {
  const panel = useRef<HTMLElement>(null);
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;
  const [keyboard, setKeyboard] = useState(0);

  useEffect(() => {
    const vv = typeof window !== 'undefined' ? window.visualViewport : null;
    if (!fit || !vv) return;
    // The part of the screen under the phone's keyboard: the sheet's bottom edge sits on top of it.
    const measure = () => setKeyboard(Math.max(0, Math.round(window.innerHeight - vv.height - vv.offsetTop)));
    measure();
    vv.addEventListener('resize', measure);
    vv.addEventListener('scroll', measure);
    return () => {
      vv.removeEventListener('resize', measure);
      vv.removeEventListener('scroll', measure);
    };
  }, [fit]);

  useEffect(() => {
    const returnTo = document.activeElement as HTMLElement | null;
    const root = panel.current;
    const first = root?.querySelector<HTMLElement>('[data-autofocus]') ?? (root ? focusables(root)[0] : null);
    first?.focus();
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        onCloseRef.current();
        return;
      }
      if (e.key !== 'Tab' || !root) return;
      const items = focusables(root);
      if (items.length === 0) {
        e.preventDefault();
        return;
      }
      const firstEl = items[0];
      const lastEl = items[items.length - 1];
      if (e.shiftKey && (document.activeElement === firstEl || !root.contains(document.activeElement))) {
        e.preventDefault();
        lastEl.focus();
      } else if (!e.shiftKey && (document.activeElement === lastEl || !root.contains(document.activeElement))) {
        e.preventDefault();
        firstEl.focus();
      }
    };
    document.addEventListener('keydown', onKey, true);
    const unregister = registerBack(() => onCloseRef.current());
    return () => {
      document.removeEventListener('keydown', onKey, true);
      unregister();
      if (returnTo && document.contains(returnTo)) returnTo.focus();
    };
  }, []);

  useSwipeAway(panel, !wide, onCloseRef);

  const style: CSSProperties = wide
    ? { width: 360, top: 0, bottom: 0, left: 0, background: 'var(--r-raised)', color: 'var(--r-text)', borderRight: '1px solid var(--r-muted)' }
    : fit
      ? { left: 0, right: 0, bottom: keyboard, maxHeight: '85%', background: 'var(--r-raised)', color: 'var(--r-text)', borderTop: '1px solid var(--r-muted)', borderRadius: '16px 16px 0 0' }
      : { left: 0, right: 0, bottom: 0, height: '85%', background: 'var(--r-raised)', color: 'var(--r-text)', borderTop: '1px solid var(--r-muted)', borderRadius: '16px 16px 0 0' };
  return (
    <aside
      ref={panel}
      role="dialog"
      aria-modal="true"
      aria-label={title}
      className="reader-bar absolute z-30 flex flex-col overflow-hidden font-sans"
      style={style}
    >
      {!wide && (
        <div aria-hidden="true" className="flex justify-center pt-2">
          <span className="block h-1 w-9 rounded-full" style={{ background: 'var(--r-muted)', opacity: 0.6 }} />
        </div>
      )}
      <div className="flex items-center justify-between gap-3 border-b px-4 py-2" style={{ borderColor: 'var(--r-muted)' }}>
        <h2 className="text-lg font-semibold">{title}</h2>
        <button type="button" onClick={onClose} className="inline-flex min-h-11 items-center rounded-lg px-3 text-sm lg:text-base" style={{ color: 'var(--r-muted)' }}>
          Close
        </button>
      </div>
      <div data-scroller className="min-h-0 flex-1 overflow-y-auto overscroll-contain px-4 py-4">{children}</div>
    </aside>
  );
}

function segCls(on: boolean) {
  return `inline-flex min-h-11 items-center rounded-lg border px-3 text-sm lg:text-base ${on ? 'font-semibold' : ''}`;
}
function segStyle(on: boolean): CSSProperties {
  return on
    ? { borderColor: 'var(--r-link)', background: 'var(--r-bg)', color: 'var(--r-text)' }
    : { borderColor: 'var(--r-muted)', background: 'transparent', color: 'var(--r-text)' };
}

export interface ContentsProps {
  tab: 'chapters' | 'bookmarks';
  onTab(tab: 'chapters' | 'bookmarks'): void;
  chapters: { title: string; words: number }[];
  current: number;
  bookmarks: Bookmark[];
  chapterTitleOf(spot: Spot): string;
  onGoChapter(c: number): void;
  onGoSpot(spot: Spot): void;
  onEditNote(id: string, note: string | null): void;
  onRemove(id: string): void;
  undo: { id: string } | null;
  onUndo(): void;
  wide: boolean;
  onClose(): void;
}

export function ContentsPanel(p: ContentsProps) {
  const [editing, setEditing] = useState<string | null>(null);
  const [draft, setDraft] = useState('');
  const tabBtn = (tab: 'chapters' | 'bookmarks', label: string) => (
    <button
      key={tab}
      type="button"
      role="tab"
      aria-selected={p.tab === tab}
      onClick={() => p.onTab(tab)}
      className={segCls(p.tab === tab)}
      style={segStyle(p.tab === tab)}
    >
      {label}
    </button>
  );
  const saveNote = (id: string) => {
    p.onEditNote(id, draft.trim() === '' ? null : draft.trim());
    setEditing(null);
  };
  return (
    <PanelShell title="Contents" wide={p.wide} onClose={p.onClose}>
      <div role="tablist" aria-label="Contents" className="mb-4 flex gap-2">
        {tabBtn('chapters', 'Chapters')}
        {tabBtn('bookmarks', `Bookmarks${p.bookmarks.length ? ` (${p.bookmarks.length})` : ''}`)}
      </div>
      {p.tab === 'chapters' && (
        <ol className="flex flex-col">
          {p.chapters.map((c, i) => {
            const isCur = i === p.current;
            return (
              <li key={i}>
                <button
                  type="button"
                  aria-current={isCur ? 'true' : undefined}
                  ref={(el) => {
                    if (el && isCur) el.scrollIntoView({ block: 'center' });
                  }}
                  onClick={() => p.onGoChapter(i)}
                  className="flex min-h-11 w-full items-baseline justify-between gap-3 rounded-lg px-2 py-2 text-left text-sm lg:text-base"
                  style={{ color: 'var(--r-text)', background: isCur ? 'var(--r-bg)' : 'transparent' }}
                >
                  <span className="min-w-0 break-words">
                    {/^(chapter )?\d/i.test(c.title) ? c.title : `${i + 1}. ${c.title}`}
                  </span>
                  <span className="shrink-0 tabular-nums text-xs" style={{ color: 'var(--r-muted)' }}>
                    {c.words.toLocaleString('en-US')} words
                  </span>
                </button>
              </li>
            );
          })}
        </ol>
      )}
      {p.tab === 'bookmarks' && (
        <div className="flex flex-col gap-3">
          {p.undo && (
            <div role="status" className="flex items-center justify-between gap-3 rounded-lg border px-3 py-2 text-sm" style={{ borderColor: 'var(--r-muted)' }}>
              <span>Bookmark removed.</span>
              <button type="button" onClick={p.onUndo} className="inline-flex min-h-11 items-center px-2" style={{ color: 'var(--r-link)' }}>
                Undo
              </button>
            </div>
          )}
          {p.bookmarks.length === 0 && <p className="text-sm" style={{ color: 'var(--r-muted)' }}>No bookmarks yet. Press the bookmark button on a screen to save it.</p>}
          <ul className="flex flex-col gap-3">
            {p.bookmarks.map((b) => (
              <li key={b.id} className="rounded-lg border px-3 py-3" style={{ borderColor: 'var(--r-muted)' }}>
                <button type="button" onClick={() => p.onGoSpot(b.spot)} className="block w-full text-left">
                  <span className="block text-xs" style={{ color: 'var(--r-muted)' }}>
                    {p.chapterTitleOf(b.spot)}
                  </span>
                  <span className="mt-1 block break-words text-sm">{b.spot.text || 'Bookmark'}</span>
                </button>
                {editing === b.id ? (
                  <div className="mt-2 flex flex-col gap-2">
                    <label className="text-sm" htmlFor={`note-${b.id}`}>
                      Note
                    </label>
                    <textarea
                      id={`note-${b.id}`}
                      data-autofocus
                      value={draft}
                      onChange={(e) => setDraft(e.target.value)}
                      onKeyDown={(e) => {
                        if (!isSaveKey(e)) return;
                        e.preventDefault();
                        saveNote(b.id);
                      }}
                      rows={3}
                      className="w-full rounded-lg border bg-transparent p-2 text-base"
                      style={{ borderColor: 'var(--r-muted)', color: 'var(--r-text)' }}
                    />
                    <div className="flex gap-2">
                      <button
                        type="button"
                        onClick={() => saveNote(b.id)}
                        className="inline-flex min-h-11 items-center rounded-lg border px-3 text-sm"
                        style={segStyle(true)}
                      >
                        Save note
                      </button>
                      <button type="button" onClick={() => setEditing(null)} className="inline-flex min-h-11 items-center px-3 text-sm" style={{ color: 'var(--r-muted)' }}>
                        Cancel
                      </button>
                    </div>
                  </div>
                ) : (
                  <div className="mt-2 flex flex-wrap items-center gap-3">
                    {b.note && <p className="w-full break-words text-sm">{b.note}</p>}
                    <button
                      type="button"
                      onClick={() => {
                        setDraft(b.note ?? '');
                        setEditing(b.id);
                      }}
                      className="inline-flex min-h-11 items-center px-2 text-sm"
                      style={{ color: 'var(--r-link)' }}
                    >
                      {b.note ? 'Edit note' : 'Add note'}
                    </button>
                    <button type="button" onClick={() => p.onRemove(b.id)} className="inline-flex min-h-11 items-center px-2 text-sm" style={{ color: 'var(--r-muted)' }}>
                      Remove
                    </button>
                  </div>
                )}
              </li>
            ))}
          </ul>
        </div>
      )}
    </PanelShell>
  );
}

export interface SearchProps {
  query: string;
  onQuery(q: string): void;
  hits: SearchHit[];
  more: boolean;
  busy: boolean;
  error: string | null;
  chapterTitle(c: number): string;
  onPick(index: number): void;
  wide: boolean;
  onClose(): void;
}

export function SearchPanel(p: SearchProps) {
  const groups: { chapter: number; items: { hit: SearchHit; index: number }[] }[] = [];
  p.hits.forEach((hit, index) => {
    const last = groups[groups.length - 1];
    if (last && last.chapter === hit.chapter) last.items.push({ hit, index });
    else groups.push({ chapter: hit.chapter, items: [{ hit, index }] });
  });
  return (
    <PanelShell title="Search in this fic" wide={p.wide} onClose={p.onClose}>
      <label htmlFor="reader-search" className="mb-2 block text-sm">
        Search the text
      </label>
      <input
        id="reader-search"
        data-autofocus
        type="search"
        value={p.query}
        onChange={(e) => p.onQuery(e.target.value)}
        className="h-11 w-full rounded-lg border bg-transparent px-3 text-base"
        style={{ borderColor: 'var(--r-muted)', color: 'var(--r-text)' }}
      />
      <div aria-live="polite" className="mt-3 text-sm" style={{ color: 'var(--r-muted)' }}>
        {p.busy && 'Searching'}
        {!p.busy && p.query.trim() !== '' && !p.error && (p.hits.length === 0 ? 'No results' : `${p.hits.length.toLocaleString('en-US')}${p.more ? '+' : ''} ${p.hits.length === 1 ? 'result' : 'results'}`)}
        {p.more && <span className="block">Showing the first 300</span>}
      </div>
      {p.error && (
        <p role="alert" className="mt-3 text-sm" style={{ color: 'var(--r-text)' }}>
          {p.error}
        </p>
      )}
      <div className="mt-4 flex flex-col gap-4">
        {groups.map((g) => (
          <section key={`${g.chapter}-${g.items[0].index}`}>
            <h3 className="mb-1 text-xs font-semibold uppercase tracking-wider" style={{ color: 'var(--r-muted)' }}>
              {p.chapterTitle(g.chapter)}
            </h3>
            <ul className="flex flex-col">
              {g.items.map(({ hit, index }) => (
                <li key={index}>
                  <button type="button" onClick={() => p.onPick(index)} className="block min-h-11 w-full rounded-lg px-2 py-2 text-left text-sm">
                    <span className="break-words">
                      {hit.before}
                      <strong className="font-bold" style={{ color: 'var(--r-link)' }}>
                        {hit.hit}
                      </strong>
                      {hit.after}
                    </span>
                  </button>
                </li>
              ))}
            </ul>
          </section>
        ))}
      </div>
    </PanelShell>
  );
}

export interface TextSettingsProps {
  settings: ReaderSettings;
  onChange(patch: Partial<ReaderSettings>): void;
  fonts: FontRow[];
  fontProblems: string[];
  badFonts: Set<string>;
  onAddFont(): void;
  onRemoveFont(id: string): void;
  spreadAvailable: boolean;
}

export interface SettingsProps extends TextSettingsProps {
  wide: boolean;
  onClose(): void;
}

export function SettingsPanel(p: SettingsProps) {
  return (
    <PanelShell title="Text settings" wide={p.wide} onClose={p.onClose}>
      <TextSettings {...p} />
      <p className="text-xs" style={{ color: 'var(--r-muted)' }}>
        Changes apply at once and keep your place.
      </p>
    </PanelShell>
  );
}

// The settings themselves, in the reader's panel and on their page in Settings. They are drawn in the theme's colours.
export function TextSettings(p: TextSettingsProps) {
  const s = p.settings;
  const label = (text: string) => <h3 className="mb-2 text-sm font-semibold">{text}</h3>;
  const row = 'mb-6';
  return (
    <>
      <div className={row}>
        {label('Mode')}
        <div className="flex gap-2" role="group" aria-label="Mode">
          {(['scroll', 'pages'] as Mode[]).map((m) => (
            <button key={m} type="button" aria-pressed={s.mode === m} onClick={() => p.onChange({ mode: m })} className={segCls(s.mode === m)} style={segStyle(s.mode === m)}>
              {m === 'scroll' ? 'Scroll' : 'Pages'}
            </button>
          ))}
        </div>
      </div>

      <div className={row}>
        {label('Theme')}
        <div className="grid grid-cols-2 gap-2" role="group" aria-label="Theme">
          {THEMES.map((t) => (
            <button
              key={t.id}
              type="button"
              aria-pressed={s.theme === (t.id as ThemeId)}
              onClick={() => p.onChange({ theme: t.id })}
              className="flex min-h-11 items-center gap-2 rounded-lg border px-2 text-sm"
              style={{ borderColor: s.theme === t.id ? 'var(--r-link)' : 'var(--r-muted)', color: 'var(--r-text)' }}
            >
              <span aria-hidden="true" className="inline-block h-6 w-6 rounded-full border" style={{ background: t.bg, borderColor: t.muted }} />
              <span>{t.name}</span>
            </button>
          ))}
        </div>
      </div>

      <div className={row}>
        {label('Font')}
        <div className="flex flex-col gap-1" role="radiogroup" aria-label="Font">
          {BUNDLED_FONTS.map((f) => (
            <FontChoice key={f.id} id={f.id} name={f.name} family={f.family} selected={s.font === f.id} onPick={() => p.onChange({ font: f.id })} />
          ))}
          {p.fonts.map((f) => {
            const id = `own:${f.id}`;
            const bad = p.badFonts.has(f.id);
            return (
              <div key={f.id} className="flex items-center gap-2">
                <div className="min-w-0 flex-1">
                  <FontChoice id={id} name={bad ? `${f.name} (could not be loaded)` : f.name} family={bad ? BUNDLED_FONTS[0].family : `'own-${f.id}', Georgia, serif`} selected={s.font === id} onPick={() => p.onChange({ font: id })} />
                </div>
                <button type="button" onClick={() => p.onRemoveFont(f.id)} className="inline-flex min-h-11 shrink-0 items-center px-2 text-sm" style={{ color: 'var(--r-muted)' }}>
                  Remove
                </button>
              </div>
            );
          })}
        </div>
        <button type="button" onClick={p.onAddFont} className={`${btnLinkText} mt-2`} style={{ color: 'var(--r-link)' }}>
          Add your own font
        </button>
        {p.fontProblems.map((msg) => (
          <p key={msg} role="status" className="mt-1 text-sm">
            {msg}
          </p>
        ))}
      </div>

      <div className={row}>
        {label('Size')}
        <div className="flex items-center gap-3">
          <button type="button" aria-label="Smaller text" disabled={s.size <= SIZE_MIN} onClick={() => p.onChange({ size: Math.max(SIZE_MIN, s.size - 1) })} className="inline-flex h-11 w-11 items-center justify-center rounded-lg border text-lg disabled:opacity-40" style={{ borderColor: 'var(--r-muted)', color: 'var(--r-text)' }}>
            −
          </button>
          <span className="w-16 text-center tabular-nums" aria-live="polite">
            {s.size} px
          </span>
          <button type="button" aria-label="Larger text" disabled={s.size >= SIZE_MAX} onClick={() => p.onChange({ size: Math.min(SIZE_MAX, s.size + 1) })} className="inline-flex h-11 w-11 items-center justify-center rounded-lg border text-lg disabled:opacity-40" style={{ borderColor: 'var(--r-muted)', color: 'var(--r-text)' }}>
            +
          </button>
        </div>
      </div>

      <div className={row}>
        {label('Line spacing')}
        <div className="flex flex-wrap gap-2" role="group" aria-label="Line spacing">
          {(['tight', 'normal', 'loose'] as Spacing[]).map((v) => (
            <button key={v} type="button" aria-pressed={s.spacing === v} onClick={() => p.onChange({ spacing: v })} className={segCls(s.spacing === v)} style={segStyle(s.spacing === v)}>
              {v === 'tight' ? 'Tight' : v === 'normal' ? 'Normal' : 'Loose'} <span className="sr-only">{LINE_SPACING[v]}</span>
            </button>
          ))}
        </div>
      </div>

      <div className={row}>
        {label('Margins')}
        <div className="flex flex-wrap gap-2" role="group" aria-label="Margins">
          {(['narrow', 'normal', 'wide'] as Margins[]).map((v) => (
            <button key={v} type="button" aria-pressed={s.margins === v} onClick={() => p.onChange({ margins: v })} className={segCls(s.margins === v)} style={segStyle(s.margins === v)}>
              {v === 'narrow' ? 'Narrow' : v === 'normal' ? 'Normal' : 'Wide'}
            </button>
          ))}
        </div>
      </div>

      <div className={`${row} flex items-center justify-between gap-4`}>
        <span className="text-sm font-semibold">Justify text</span>
        <button
          type="button"
          role="switch"
          aria-checked={s.justify}
          onClick={() => p.onChange({ justify: !s.justify })}
          className="relative inline-flex h-11 w-16 shrink-0 items-center rounded-full border"
          style={{ borderColor: 'var(--r-muted)', background: s.justify ? 'var(--r-link)' : 'transparent' }}
        >
          <span className="sr-only">Justify text</span>
          <span aria-hidden="true" className="inline-block h-6 w-6 rounded-full" style={{ background: s.justify ? 'var(--r-bg)' : 'var(--r-muted)', marginLeft: s.justify ? 36 : 6 }} />
        </button>
      </div>

      <div className={row}>
        {label('Thin progress line')}
        <div className="flex flex-wrap gap-2" role="group" aria-label="Thin progress line">
          {(['off', 'chapter', 'fic'] as ProgressPref[]).map((v) => (
            <button key={v} type="button" aria-pressed={s.progress === v} onClick={() => p.onChange({ progress: v })} className={segCls(s.progress === v)} style={segStyle(s.progress === v)}>
              {v === 'off' ? 'Off' : v === 'chapter' ? 'This chapter' : 'Whole fic'}
            </button>
          ))}
        </div>
      </div>

      {p.spreadAvailable && s.mode === 'pages' && (
        <div className={row}>
          {label('Two pages side by side')}
          <div className="flex gap-2" role="group" aria-label="Two pages side by side">
            {(['auto', 'off'] as SpreadPref[]).map((v) => (
              <button key={v} type="button" aria-pressed={s.spread === v} onClick={() => p.onChange({ spread: v })} className={segCls(s.spread === v)} style={segStyle(s.spread === v)}>
                {v === 'auto' ? 'Auto' : 'Off'}
              </button>
            ))}
          </div>
        </div>
      )}
    </>
  );
}

function FontChoice({ id, name, family, selected, onPick }: { id: string; name: string; family: string; selected: boolean; onPick: () => void }) {
  return (
    <button
      type="button"
      role="radio"
      aria-checked={selected}
      data-font={id}
      onClick={onPick}
      className="flex min-h-11 w-full items-center gap-3 rounded-lg border px-3 text-left text-base"
      style={{ borderColor: selected ? 'var(--r-link)' : 'transparent', fontFamily: family, color: 'var(--r-text)', background: selected ? 'var(--r-bg)' : 'transparent' }}
    >
      <span aria-hidden="true" className="inline-block w-4 shrink-0 text-center">{selected ? '•' : ''}</span>
      <span className="min-w-0 break-words">{name}</span>
    </button>
  );
}
