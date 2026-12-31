import { useEffect, useMemo, useRef, useState } from 'react';
import { useNavigate } from 'react-router-dom';
import { api } from '../../api';
import type { FicSummary } from '../../api/types';
import { LENGTHS, type LengthBucket } from '../../lib/filters';
import { formatNumber, plural } from '../../lib/format';
import { canMove } from '../../lib/motion';
import { pickFrom, pickOne } from '../../lib/pickFor';
import { Cover } from '../Cover';
import { Dialog } from '../Dialog';
import { ManyPicker } from '../Picker';
import { Switch } from '../Switch';
import { btnLinkText, btnPrimary, btnSecondary } from '../ui';

// The covers that flick by before it settles, and how long each stays: slower towards the end.
const FLICKS = [60, 60, 70, 80, 100, 130, 170, 220];

export function PickForMe({ open, fics, onClose }: { open: boolean; fics: FicSummary[]; onClose: () => void }) {
  return (
    <Dialog open={open} onClose={onClose} title="Pick for me">
      <Body fics={fics} onClose={onClose} />
    </Dialog>
  );
}

function Body({ fics, onClose }: { fics: FicSummary[]; onClose: () => void }) {
  const navigate = useNavigate();
  const [lengths, setLengths] = useState<LengthBucket[]>([]);
  const [fandoms, setFandoms] = useState<string[]>([]);
  const [unread, setUnread] = useState(true);
  const wish = useMemo(() => ({ lengths, fandoms, unread }), [lengths, fandoms, unread]);
  const from = useMemo(() => pickFrom(fics, wish), [fics, wish]);
  const choices = useMemo(() => {
    const names = new Map(fics.filter((f) => !f.removed).flatMap((f) => f.fandoms.map((x) => [String(x.id), x.name] as const)));
    return [...names].map(([value, label]) => ({ value, label })).sort((a, b) => a.label.localeCompare(b.label, 'en', { sensitivity: 'base' }));
  }, [fics]);
  const [picked, setPicked] = useState<FicSummary | null>(null);
  const [summary, setSummary] = useState<string | null>(null);
  // The cover that flicks by. Null once it has settled.
  const [flick, setFlick] = useState<FicSummary | null>(null);
  const shown = useRef(new Set<number>());
  const timers = useRef<ReturnType<typeof setTimeout>[]>([]);
  const stop = () => {
    timers.current.forEach(clearTimeout);
    timers.current = [];
  };
  useEffect(() => stop, []);

  const go = () => {
    const fic = pickOne(fics, wish, shown.current);
    if (!fic) return;
    if (from.every((f) => shown.current.has(f.id))) shown.current.clear();
    shown.current.add(fic.id);
    stop();
    setSummary(null);
    setPicked(fic);
    void api.getFic(fic.id).then(
      (d) => setSummary(d.summary),
      () => {},
    );
    if (!canMove() || from.length < 3) return;
    let at = 0;
    FLICKS.forEach((ms, i) => {
      timers.current.push(setTimeout(() => setFlick(from[Math.floor(Math.random() * from.length)]), at));
      at += ms;
      if (i === FLICKS.length - 1) timers.current.push(setTimeout(() => setFlick(null), at));
    });
  };

  const show = flick ?? picked;
  return (
    <div className="flex flex-col gap-6">
      <div className="flex flex-wrap items-center gap-2">
        <ManyPicker label="Length" any="Any length" many="lengths" values={lengths} onChange={setLengths} choices={LENGTHS} />
        {choices.length > 1 && <ManyPicker label="Fandom" any="Any fandom" many="fandoms" values={fandoms} onChange={setFandoms} choices={choices} className="!max-w-[14rem]" />}
        <span className="flex min-h-11 items-center gap-3 px-2">
          <span id="pick-unread" className="text-base">
            Unread only
          </span>
          <Switch on={unread} labelledBy="pick-unread" onChange={() => setUnread(!unread)} />
        </span>
      </div>
      {show && (
        <div className="flex gap-5" aria-live="polite">
          <div key={flick ? 'flick' : show.id} className={`w-28 shrink-0 sm:w-36 ${flick ? '' : 'cover-land'}`}>
            <Cover key={show.id} fic={show} eager />
          </div>
          {/* The words wait for the cover, and keep their room meanwhile. */}
          <div className={`flex min-w-0 flex-col gap-1 transition-opacity duration-200 ${flick ? 'opacity-0' : ''}`}>
            <p className="text-xl font-semibold tracking-tight [overflow-wrap:anywhere]">{picked?.title}</p>
            <p className="text-sm text-muted lg:text-base">{picked?.author}</p>
            <p className="text-sm text-muted lg:text-base">
              {[picked?.fandoms.map((x) => x.name).join(' / '), `${formatNumber(picked?.words ?? 0)} words`].filter(Boolean).join(' · ')}
            </p>
            <p className="mt-2 line-clamp-5 text-base">{summary}</p>
          </div>
        </div>
      )}
      <div className="flex flex-wrap items-center justify-end gap-3">
        <p className="mr-auto text-sm max-sm:w-full text-muted lg:text-base">{from.length === 0 ? 'No fic fits this.' : `${plural(from.length, 'fic fits', 'fics fit')}`}</p>
        {picked && (
          <button
            type="button"
            onClick={() => {
              onClose();
              navigate(`/fic/${picked.id}`);
            }}
            className={`${btnLinkText} !px-2`}
          >
            Details
          </button>
        )}
        <button type="button" disabled={from.length === 0} onClick={go} className={picked ? btnSecondary : btnPrimary}>
          {picked ? 'Another one' : 'Pick one'}
        </button>
        {picked && (
          <button
            type="button"
            disabled={flick !== null}
            onClick={() => {
              onClose();
              navigate(`/read/${picked.id}`);
            }}
            className={btnPrimary}
          >
            Read it
          </button>
        )}
      </div>
    </div>
  );
}
