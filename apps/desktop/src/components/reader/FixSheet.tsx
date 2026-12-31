// The "Fix this line" sheet: the sentence around a held word, in a text field, with the word selected. Saving changes
// the clean copy only; the original file is never touched. When the same word is in other places, it offers to change
// those too.
import { isSaveKey } from '../../lib/keys';
import { useEffect, useRef, useState } from 'react';
import { api } from '../../api';
import type { EditOffer, SentenceAt, SpotPlace } from '../../api/types';
import { errorText } from '../../lib/errors';
import { plural } from '../../lib/format';
import { wordRange } from '../../lib/reader/hold';
import { btnPrimary } from '../ui';
import { PanelShell } from './Panels';

interface Props {
  ficId: number;
  spot: SpotPlace;
  wide: boolean;
  onClose(): void;
  // The text changed: the open chapters are read again.
  onChanged(): void;
  // Done: the sheet closes and the message is shown once.
  onDone(message: string): void;
}

const outlineBtn = 'inline-flex min-h-11 items-center rounded-lg border px-4 text-sm font-sans';

export function FixSheet({ ficId, spot, wide, onClose, onChanged, onDone }: Props) {
  const [read, setRead] = useState<SentenceAt | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [draft, setDraft] = useState('');
  const [busy, setBusy] = useState(false);
  const [saveError, setSaveError] = useState<string | null>(null);
  const [offer, setOffer] = useState<EditOffer | null>(null);
  const areaRef = useRef<HTMLTextAreaElement>(null);
  const offerRef = useRef<HTMLButtonElement>(null);
  const selected = useRef(false);

  useEffect(() => {
    let live = true;
    api
      .editSentenceAt(ficId, spot)
      .then((s) => {
        if (!live) return;
        setRead(s);
        setDraft(s.sentence);
      })
      .catch((e: unknown) => {
        if (live) setLoadError(errorText(e, 'This line could not be read.'));
      });
    return () => {
      live = false;
    };
    // The place is the same for the life of the sheet; a new hold opens a new sheet.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [ficId, spot.chapter, spot.block, spot.char]);

  // Once the text is in the field, the held word is selected and the field has the focus.
  const pickWord = useRef(() => {});
  pickWord.current = () => {
    const el = areaRef.current;
    if (!el || !read) return;
    const r = wordRange(read.sentence, read.word_start, read.word);
    el.focus();
    el.setSelectionRange(r.start, r.end);
  };
  useEffect(() => {
    if (!areaRef.current || !read || selected.current) return;
    selected.current = true;
    pickWord.current();
  }, [read]);

  // On a phone the sheet opens while the finger is still down on the story. Lifting it would count as a click there and
  // take the cursor out of the field, so that one lift does nothing but put the cursor back. It also brings the keyboard.
  useEffect(() => {
    const lift = (e: TouchEvent) => {
      if ((e.target as Element | null)?.closest('[role="dialog"]')) return;
      if (e.cancelable) e.preventDefault();
      pickWord.current();
    };
    window.addEventListener('touchend', lift, { capture: true, passive: false, once: true });
    return () => window.removeEventListener('touchend', lift, { capture: true });
  }, []);

  useEffect(() => {
    if (offer) offerRef.current?.focus();
  }, [offer]);

  const changed = read !== null && draft !== read.sentence;

  const save = async () => {
    if (!read || !changed || busy) return;
    setBusy(true);
    setSaveError(null);
    try {
      const saved = await api.editSave(ficId, spot, read.sentence, draft);
      if (!saved.changed) {
        setSaveError('Nothing was changed.');
        return;
      }
      onChanged();
      if (saved.offer) setOffer(saved.offer);
      else onDone('Saved.');
    } catch (e) {
      setSaveError(errorText(e, 'That change could not be saved. Try again.'));
    } finally {
      setBusy(false);
    }
  };

  const changeAll = async () => {
    if (!offer || busy) return;
    setBusy(true);
    setSaveError(null);
    try {
      await api.editEverywhere(ficId, offer.old, offer.new);
      onChanged();
      onDone('Saved.');
    } catch (e) {
      setSaveError(errorText(e, 'The other places could not be changed. Try again.'));
    } finally {
      setBusy(false);
    }
  };

  const textStyle = { background: 'transparent', color: 'var(--r-text)', borderColor: 'var(--r-muted)', fontSize: 16 };
  const outlineStyle = { borderColor: 'var(--r-muted)', color: 'var(--r-text)' };

  return (
    <PanelShell title="Fix this line" wide={wide} onClose={onClose} fit>
      {loadError && (
        <p role="alert" className="text-sm font-sans" style={{ color: 'var(--r-text)' }}>
          {loadError}
        </p>
      )}
      {!loadError && !read && <p className="text-sm font-sans" style={{ color: 'var(--r-muted)' }}>Opening</p>}

      {read && !offer && (
        <div className="flex flex-col gap-4 font-sans">
          <textarea
            ref={areaRef}
            data-autofocus
            aria-label="The line"
            value={draft}
            rows={4}
            onChange={(e) => setDraft(e.target.value)}
            onKeyDown={(e) => {
              if (!isSaveKey(e)) return;
              e.preventDefault();
              if (!e.repeat) void save();
            }}
            className="w-full resize-none rounded-lg border px-3 py-2 leading-6 outline-none"
            style={textStyle}
          />
          {saveError && (
            <p role="alert" className="text-sm" style={{ color: 'var(--r-text)' }}>
              {saveError}
            </p>
          )}
          <div className="flex flex-wrap justify-end gap-2">
            <button type="button" onClick={onClose} className={outlineBtn} style={outlineStyle}>
              Cancel
            </button>
            <button type="button" onClick={() => void save()} disabled={!changed || busy} className={btnPrimary}>
              Save
            </button>
          </div>
        </div>
      )}

      {read && offer && (
        <div className="flex flex-col gap-4 font-sans">
          <p className="text-base" style={{ color: 'var(--r-text)' }}>
            Change “{offer.old}” to “{offer.new}” in {plural(offer.places, 'more place', 'more places')}?
          </p>
          {saveError && (
            <p role="alert" className="text-sm" style={{ color: 'var(--r-text)' }}>
              {saveError}
            </p>
          )}
          <div className="flex flex-wrap justify-end gap-2">
            <button type="button" onClick={() => void changeAll()} disabled={busy} className={outlineBtn} style={outlineStyle}>
              Change them all
            </button>
            {/* It has the focus, and stands where Save was, so a second press by accident changes nothing more. */}
            <button
              ref={offerRef}
              type="button"
              onClick={() => onDone('Saved.')}
              // The keys that saved the line may still be down, which would close the question unread.
              onKeyDown={(e) => {
                if (e.key === 'Enter' && e.repeat) e.preventDefault();
              }}
              className={btnPrimary}
            >
              Only this one
            </button>
          </div>
        </div>
      )}
    </PanelShell>
  );
}
