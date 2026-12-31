import { Link } from 'react-router-dom';
import { useImport } from '../../state/ImportContext';
import { btnSecondary } from '../ui';

// The person's own lists on the two sites. Each opens on its own page, as it can be long.
export function AccountsSection() {
  const { closeSheet } = useImport();
  return (
    <section className="flex flex-col gap-3" aria-labelledby="from-accounts">
      <h3 id="from-accounts" className="text-base font-medium">
        From your accounts
      </h3>
      <div className="flex flex-col gap-3 sm:flex-row">
        <Link to="/mine/ao3" onClick={closeSheet} className={btnSecondary}>
          AO3 bookmarks
        </Link>
        <Link to="/mine/ffnet" onClick={closeSheet} className={btnSecondary}>
          FF.net favourites
        </Link>
      </div>
    </section>
  );
}
