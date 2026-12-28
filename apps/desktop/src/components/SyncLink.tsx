import { Link } from 'react-router-dom';
import { Globe } from './Globe';
import { btnLinkText } from './ui';
import { useSync } from '../state/SyncContext';
import { relativeAgo, syncNeedsLook } from '../lib/sync';
import { useNow } from '../lib/useNow';
import { formatNumber } from '../lib/format';

// The quiet way into the Sync screen, under the Library count. It says what sync is doing, or asks about removals.
export function SyncLink() {
  const { state } = useSync();
  const now = useNow(30_000);
  if (!state) return null;

  const phone = state.role === 'phone';
  const peer = state.peers[0];
  // Not the device's own name: a long one would take two lines here. The Sync screen shows it.
  const other = phone ? 'your PC' : 'your phone';
  let text: string;
  let cls = btnLinkText;
  if (state.asks.length > 0) {
    const n = state.asks.length;
    text = n === 1 ? `1 removed on ${other}. Keep it here?` : `${formatNumber(n)} removed on ${other}. Keep them here?`;
  } else if (!peer) {
    text = `Sync with ${other}`;
  } else if (state.activity.kind === 'syncing') {
    text = 'Syncing';
  } else if (syncNeedsLook(state)) {
    text = 'Sync needs a look';
    cls = `${btnLinkText} text-warnLight`;
  } else {
    text = peer.last_sync ? `Synced with ${other} ${relativeAgo(peer.last_sync, now)}` : `Not synced with ${other} yet`;
    cls = `${btnLinkText} text-muted`;
  }
  return (
    <Link to="/sync" className={`${cls} gap-2`}>
      {state.activity.kind === 'syncing' && text === 'Syncing' && <Globe />}
      {text}
    </Link>
  );
}
