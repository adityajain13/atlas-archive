import { useState } from 'react';
import type { FicDetail } from '../../api/types';
import { checkWords } from '../../lib/checks';
import { errorText } from '../../lib/errors';
import { SITE_LABEL } from '../../lib/labels';
import { useFetch } from '../../state/FetchContext';
import { btnLinkText } from '../ui';

interface Props {
  ficId: number;
  onProblem: (problem: string | null) => void;
  onChanged: () => Promise<void>;
}

// Gets a summary that the phone page of FF.net left out.
export function FindSummary({ ficId, storyUrl, onProblem, onChanged }: Props & { storyUrl: string }) {
  const { getSummary } = useFetch();
  const [busy, setBusy] = useState(false);
  // Takes some seconds: it opens the story and maybe its author's page, at the site's pace. The page stays usable.
  const find = async () => {
    setBusy(true);
    onProblem(null);
    try {
      if (await getSummary(ficId, storyUrl)) await onChanged();
      else onProblem('FF.net has no summary for this fic.');
    } catch (e) {
      onProblem(errorText(e, 'The summary could not be fetched. Try again.'));
    } finally {
      setBusy(false);
    }
  };

  return (
    <button type="button" disabled={busy} onClick={() => void find()} className={`${btnLinkText} -mt-3 w-fit`}>
      {busy ? 'Looking on FF.net' : 'Get it from FF.net'}
    </button>
  );
}

export function CheckNow({ ficId, site, onProblem, onChanged }: Props & { site: FicDetail['site'] }) {
  const { checkNow } = useFetch();
  const [busy, setBusy] = useState(false);
  const [words, setWords] = useState<string | null>(null);
  // Checks now, ignoring the times. The words say what the check found; new chapters reload the page.
  const check = async () => {
    setBusy(true);
    setWords(null);
    onProblem(null);
    try {
      const r = await checkNow(ficId);
      if ('failed' in r) setWords(checkWords('failed', 0, r.failed, SITE_LABEL[site]));
      else if ('cancelled' in r) setWords('The check was stopped. Try again.');
      else if ('paused' in r) setWords('The check is paused while other fics are added. It will finish after them.');
      else {
        setWords(checkWords(r.result, r.added));
        if (r.result === 'added' || r.result === 'filled' || r.result === 'asks') await onChanged();
      }
    } catch (e) {
      onProblem(errorText(e, 'The check could not be started. Try again.'));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="-mt-3 flex flex-col items-start gap-2">
      <button type="button" disabled={busy} onClick={() => void check()} className={`${btnLinkText} w-fit`}>
        {busy ? 'Checking' : 'Check for new chapters'}
      </button>
      {words && (
        <p role="status" className="text-sm text-mossLight lg:text-base">
          {words}
        </p>
      )}
    </div>
  );
}
