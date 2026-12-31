import { useState } from 'react';
import { api } from '../../api';
import type { RemovalAsk } from '../../api/types';
import { ConfirmDialog } from '../ConfirmDialog';
import { btnDangerText, btnSecondary } from '../ui';
import { errorText } from '../../lib/errors';
import { plural } from '../../lib/format';
import { CARD, H2 } from './styles';

// Removed on the other device. Each fic is kept here or removed here too, and only when the person answers.
export function Asks({ asks, onDone, onError }: { asks: RemovalAsk[]; onDone: () => Promise<void>; onError: (m: string | null) => void }) {
  const [busy, setBusy] = useState<Set<number>>(new Set());
  const [confirm, setConfirm] = useState<{ fromName: string; list: RemovalAsk[] } | null>(null);

  const groups = new Map<string, RemovalAsk[]>();
  for (const a of asks) groups.set(a.from_name, [...(groups.get(a.from_name) ?? []), a]);

  const answer = async (ficId: number, remove: boolean) => {
    setBusy((b) => new Set(b).add(ficId));
    onError(null);
    try {
      await api.syncAnswerRemoval(ficId, remove);
      await onDone();
    } catch (e) {
      onError(errorText(e, 'That could not be saved. Try again.'));
    } finally {
      setBusy((b) => {
        const next = new Set(b);
        next.delete(ficId);
        return next;
      });
    }
  };

  const removeAll = async (list: RemovalAsk[]) => {
    setConfirm(null);
    for (const a of list) await answer(a.fic_id, true);
  };

  return (
    <>
      {[...groups.entries()].map(([fromName, list]) => {
        const headingId = `asks-${fromName.replace(/\W+/g, '-')}`;
        return (
          <section key={fromName} aria-labelledby={headingId} className={CARD}>
            <h2 id={headingId} title={fromName} className={`${H2} truncate`}>
              Removed on {fromName}
            </h2>
            <ul className="mt-4 flex flex-col gap-4">
              {list.map((a) => (
                <li key={a.fic_id} className="flex flex-col gap-3 border-t border-line pt-4 first:border-t-0 first:pt-0 sm:flex-row sm:items-center sm:justify-between">
                  <div className="min-w-0">
                    <p className="font-medium text-text">{a.title}</p>
                    <p className="text-sm text-muted">{a.author}</p>
                  </div>
                  <div className="flex flex-wrap gap-2">
                    <button type="button" disabled={busy.has(a.fic_id)} onClick={() => void answer(a.fic_id, true)} className={btnDangerText}>
                      Remove here too
                    </button>
                    <button type="button" disabled={busy.has(a.fic_id)} onClick={() => void answer(a.fic_id, false)} className={btnSecondary}>
                      Keep it here
                    </button>
                  </div>
                </li>
              ))}
            </ul>
            {list.length > 1 && (
              <div className="mt-4">
                <button type="button" onClick={() => setConfirm({ fromName, list })} className={btnDangerText}>
                  Remove all here too
                </button>
              </div>
            )}
          </section>
        );
      })}
      <ConfirmDialog
        open={confirm !== null}
        title="Remove all here too?"
        message={confirm ? `${plural(confirm.list.length, 'fic', 'fics')} removed on ${confirm.fromName} will be removed here too.` : ''}
        confirmLabel="Remove all here too"
        danger
        onConfirm={() => confirm && void removeAll(confirm.list)}
        onCancel={() => setConfirm(null)}
      />
    </>
  );
}
