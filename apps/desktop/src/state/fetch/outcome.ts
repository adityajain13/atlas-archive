import type { ImportOutcome } from '../../api/types';
import type { FetchRow } from '../../lib/fetchRows';

// What a fetched fic's row shows once the library has taken it in, or has not.
export function rowAfterImport(r: FetchRow, o: ImportOutcome | undefined): FetchRow {
  if (!o) return { ...r, state: { status: 'cancelled' } };
  switch (o.kind) {
    case 'added':
      return { ...r, state: { status: 'added', fic_id: o.fic_id, title: o.title, cut: o.cut, review: o.review } };
    case 'already_here':
      return { ...r, state: { status: 'already', fic_id: o.fic_id, title: o.title, removed: false } };
    case 'newer_copy':
      return {
        ...r,
        decided: null,
        state: {
          status: 'newer',
          token: o.token,
          fic_id: o.fic_id,
          title: o.title,
          old_chapters: o.old_chapters,
          new_chapters: o.new_chapters,
        },
      };
    case 'pdf_queued':
    case 'pdf_here':
    case 'pdf_no_link':
      return { ...r, state: { status: 'failed', reason: 'This is a PDF, not a fic link.' } };
    case 'failed':
      return { ...r, state: { status: 'failed', reason: o.reason } };
  }
}
