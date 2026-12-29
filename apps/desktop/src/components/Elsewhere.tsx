import { useId, useState } from 'react';
import { api } from '../api';
import { errorText } from '../lib/errors';
import { searchUrl, type StorySite } from '../lib/elsewhere';
import { SITE_LABEL } from '../lib/labels';
import { Notice } from './Notice';
import { btnSecondary, fieldCls } from './ui';

// A fic that its site lost may be on the other one. The button searches there in the person's own browser, and the link
// they find goes in the box.
export function Elsewhere({ title, sites, onFound }: { title: string | null; sites: StorySite[]; onFound: (url: string) => Promise<void> }) {
  const id = useId();
  const [open, setOpen] = useState(false);
  const [url, setUrl] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const look = async (site: StorySite) => {
    setOpen(true);
    setError(null);
    try {
      await api.openUrl(searchUrl(site, title));
    } catch (e) {
      setError(errorText(e, 'The browser could not be opened. Look for the fic there, and paste its link here.'));
    }
  };

  const get = async () => {
    setBusy(true);
    setError(null);
    try {
      await onFound(url.trim());
    } catch (e) {
      setError(errorText(e, 'That is not an AO3 or FF.net fic link.'));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="flex w-full flex-col gap-3">
      <div className="flex flex-wrap gap-2">
        {sites.map((s) => (
          <button key={s} type="button" onClick={() => void look(s)} className={btnSecondary}>
            Look on {SITE_LABEL[s]}
          </button>
        ))}
      </div>
      {open && (
        <form
          className="flex flex-col gap-2"
          onSubmit={(e) => {
            e.preventDefault();
            if (url.trim()) void get();
          }}
        >
          <label htmlFor={id} className="text-sm text-muted lg:text-base">
            Found it? Paste its link
          </label>
          <div className="flex flex-wrap gap-2">
            <input id={id} value={url} onChange={(e) => setUrl(e.target.value)} spellCheck={false} autoCapitalize="off" autoComplete="off" className={`${fieldCls} min-w-0 flex-1 basis-60`} />
            <button type="submit" disabled={busy || url.trim() === ''} className={btnSecondary}>
              Get it
            </button>
          </div>
        </form>
      )}
      {error && <Notice>{error}</Notice>}
    </div>
  );
}
