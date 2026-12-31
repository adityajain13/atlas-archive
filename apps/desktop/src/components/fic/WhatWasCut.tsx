import { useCallback, useEffect, useState } from 'react';
import { api } from '../../api';
import type { Decision, PassageItem } from '../../api/types';
import { Dialog } from '../Dialog';
import { Notice } from '../Notice';
import { btnSecondary } from '../ui';
import { errorText } from '../../lib/errors';
import { sentences } from '../../lib/format';
import { POSITION_LABEL } from '../../lib/labels';

// Passages grouped by chapter. A cut can be put back, and a kept one cut again.
export function WhatWasCut({ open, ficId, onClose, onChanged }: { open: boolean; ficId: number; onClose: () => void; onChanged: () => Promise<void> }) {
  const [items, setItems] = useState<PassageItem[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      setItems(await api.listCuts(ficId));
      setError(null);
    } catch (e) {
      setError(errorText(e, 'The cut notes could not be read. Try again.'));
    }
  }, [ficId]);

  useEffect(() => {
    if (open) void load();
  }, [open, load]);

  const answer = async (item: PassageItem, decision: Decision) => {
    try {
      await api.answer([{ fic_id: item.fic_id, id: item.id }], decision);
      await load();
      await onChanged();
    } catch (e) {
      setError(errorText(e, 'That change could not be saved. Try again.'));
    }
  };

  const groups = new Map<string, PassageItem[]>();
  for (const item of items ?? []) {
    const list = groups.get(item.chapter) ?? [];
    list.push(item);
    groups.set(item.chapter, list);
  }

  return (
    <Dialog open={open} onClose={onClose} title="What was cut" full>
      {error && <Notice className="mb-4">{error}</Notice>}
      {!items && !error && <p className="text-sm text-muted">Loading</p>}
      {items && items.length === 0 && <p className="text-base text-muted">Nothing was cut from this fic.</p>}
      <div className="flex flex-col gap-8">
        {[...groups.entries()].map(([chapter, list]) => (
          <section key={chapter} aria-label={chapter}>
            <h3 className="mb-3 text-sm font-medium uppercase tracking-wider text-muted">{chapter}</h3>
            <ul className="flex flex-col gap-3">
              {list.map((item) => (
                <li key={`${item.fic_id}:${item.id}`} className="rounded-lg border border-line p-4">
                  <p className="text-base">{item.text}</p>
                  <p className="mt-2 text-sm text-faint">
                    {item.kind}, {POSITION_LABEL[item.position]}
                    {item.why.length > 0 ? `. ${sentences(item.why).join(' ')}` : ''}
                  </p>
                  <div className="mt-3">
                    {item.state === 'cut' ? (
                      <button type="button" onClick={() => void answer(item, 'keep')} className={btnSecondary}>
                        Put it back
                      </button>
                    ) : (
                      <button type="button" onClick={() => void answer(item, 'cut')} className={btnSecondary}>
                        Cut again
                      </button>
                    )}
                  </div>
                </li>
              ))}
            </ul>
          </section>
        ))}
      </div>
    </Dialog>
  );
}
