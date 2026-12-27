import { Link } from 'react-router-dom';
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
  let text: string;
  let cls = btnLinkText;
  if (state.asks.length > 0) {
    const from = state.asks[0].from_name;
    const n = state.asks.length;
    text = n === 1 ? `1 removed on ${from}. Keep it here?` : `${formatNumber(n)} removed on ${from}. Keep them here?`;
  } else if (!peer) {
    text = phone ? 'Sync with your PC' : 'Sync with your phone';
  } else if (state.activity.kind === 'syncing') {
    text = 'Syncing';
  } else if (syncNeedsLook(state)) {
    text = 'Sync needs a look';
    cls = `${btnLinkText} text-warnLight`;
  } else {
    text = peer.last_sync ? `Synced with ${peer.name} ${relativeAgo(peer.last_sync, now)}` : `Not synced with ${peer.name} yet`;
    cls = `${btnLinkText} text-muted`;
  }
  return (
    <Link to="/sync" className={cls}>
      {text}
    </Link>
  );
}
