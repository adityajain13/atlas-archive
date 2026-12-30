import { Link } from 'react-router-dom';

// The way back to the menu, over the title of a page under Settings.
export function SettingsBack() {
  return (
    <Link to="/settings" className="-mt-3 mb-1 inline-flex min-h-11 items-center text-sm text-muted hover:text-text lg:text-base">
      ‹ Settings
    </Link>
  );
}
