import type { CSSProperties, ReactNode } from 'react';
import { Link } from 'react-router-dom';
import { useListen } from '../state/ListenContext';

function Press({ label, onClick, children }: { label: string; onClick: () => void; children: ReactNode }) {
  return (
    <button type="button" aria-label={label} onClick={onClick} className="inline-flex h-11 min-w-11 shrink-0 items-center justify-center rounded-lg px-1 text-sm tabular-nums">
      {children}
    </button>
  );
}
const Icon = ({ d }: { d: string }) => (
  <svg aria-hidden="true" viewBox="0 0 24 24" className="h-6 w-6" fill="currentColor">
    <path d={d} />
  </svg>
);

// The buttons for what is read aloud. In the reader it stands under the text, in the reader's own colours; in the rest of
// the app it stands over the bar at the bottom and leads back to the fic.
export function ListenBar({ inReader = false, style }: { inReader?: boolean; style?: CSSProperties }) {
  const { now, act, speed, nextSpeed } = useListen();
  const playing = now.state === 'playing';
  const words = now.state === 'loading' ? 'Getting the voice ready' : playing ? 'Reading aloud' : 'Paused';
  return (
    <div role="region" aria-label="Reading aloud" className="flex items-center gap-1 font-sans" style={style}>
      <p className="min-w-0 flex-1 truncate px-1 text-sm" aria-live="polite">
        {!inReader && now.fic !== undefined ? (
          <Link to={`/read/${now.fic}`} className="hover:underline">
            {now.title}
          </Link>
        ) : (
          words
        )}
      </p>
      <Press label={`Speed ${speed}, change it`} onClick={nextSpeed}>
        {speed}×
      </Press>
      <Press label="Back a paragraph" onClick={() => act('back')}>
        <Icon d="M11 6v12l-8-6zM20 6v12l-8-6z" />
      </Press>
      <Press label={playing ? 'Pause' : 'Play'} onClick={() => act(playing ? 'pause' : 'play')}>
        <Icon d={playing ? 'M7 5h3.5v14H7zM13.5 5H17v14h-3.5z' : 'M7 5l12 7-12 7z'} />
      </Press>
      <Press label="On a paragraph" onClick={() => act('on')}>
        <Icon d="M4 6v12l8-6zM13 6v12l8-6z" />
      </Press>
      <Press label="Stop reading aloud" onClick={() => act('stop')}>
        <svg aria-hidden="true" viewBox="0 0 14 14" width="14" height="14" fill="none" stroke="currentColor" strokeWidth="1.75" strokeLinecap="round">
          <path d="m2 2 10 10M12 2 2 12" />
        </svg>
      </Press>
    </div>
  );
}
