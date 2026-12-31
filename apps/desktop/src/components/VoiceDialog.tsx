import { useEffect, useRef, useState } from 'react';
import type { ListenShell } from '../api/backend';
import type { ListenReady } from '../api/types';
import { errorText } from '../lib/errors';
import { Dialog } from './Dialog';
import { Notice } from './Notice';
import { Spinner } from './Spinner';
import { btnPrimary } from './ui';

const mb = (bytes: number) => Math.round(bytes / 1e6);

// The voice is downloaded the first time a fic is read aloud.
export function VoiceDialog({ shell, ready, onClose, onVoice }: { shell: ListenShell; ready: ListenReady; onClose: () => void; onVoice: (folder: string) => void }) {
  // Null before it begins; 1 when all of it is here and it is being unpacked.
  const [share, setShare] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const done = useRef(onVoice);
  done.current = onVoice;
  useEffect(() => {
    let here = true;
    const fail = (text: string) => {
      setShare(null);
      setError(text);
    };
    const off = shell.onVoice((step) => {
      if ('done' in step) setShare(Math.min(0.99, step.done / step.total));
      else if ('failed' in step) fail('The voice could not be downloaded. Check the internet and try again.');
      else {
        setShare(1);
        shell.voiceUnpack().then(
          (folder) => here && done.current(folder),
          (e: unknown) => here && fail(errorText(e, 'The voice could not be made ready. Try again.')),
        );
      }
    });
    return () => {
      here = false;
      off();
    };
  }, [shell]);

  return (
    <Dialog open onClose={onClose} title="Get the voice" dismissable={share === null}>
      <div className="flex flex-col gap-5">
        <p className="text-base">Reading aloud needs a voice, {mb(ready.bytes)} MB. It is downloaded once and stays on this phone. After that it works without the internet.</p>
        {error && <Notice>{error}</Notice>}
        {share === null ? (
          <button
            type="button"
            onClick={() => {
              setError(null);
              setShare(0);
              shell.voiceGet(ready.url, ready.bytes);
            }}
            className={btnPrimary}
          >
            Download the voice
          </button>
        ) : (
          <div className="flex flex-col gap-3" aria-live="polite">
            <p className="flex items-center gap-2 text-base">
              {share === 1 ? (
                <>
                  <Spinner /> Getting it ready
                </>
              ) : (
                `Downloading, ${mb(share * ready.bytes)} of ${mb(ready.bytes)} MB`
              )}
            </p>
            <div className="h-1 w-full overflow-hidden rounded-full bg-field" aria-hidden="true">
              <div className="h-full bg-moss" style={{ width: `${share * 100}%` }} />
            </div>
          </div>
        )}
      </div>
    </Dialog>
  );
}
