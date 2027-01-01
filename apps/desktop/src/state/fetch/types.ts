import type { DueCheck, ListedFic } from '../../api/types';
import type { CheckRun } from '../../lib/checks';
import type { FetchRow, FetchSummary } from '../../lib/fetchRows';
import type { ListNeed, ListKey } from '../../lib/ownList';

export const NO_LINK = 'No AO3 or FF.net fic link found. Open the fic and copy its address.';

export interface AddResult {
  added: number;
  duplicates: number;
  // Lines that were not fic links.
  skipped: number;
  // AO3's numbers of the series among them. Each has a page to choose its fics on.
  series: string[];
}

export interface FetchState {
  rows: FetchRow[];
  summary: FetchSummary;
  // Get the fics in these links. Throws a plain sentence when no fic link is in the text. read: they arrive as read.
  addLinks: (text: string, read?: boolean) => Promise<AddResult>;
  cancel: (key: string) => void;
  cancelAll: () => void;
  retry: (key: string) => void;
  checkForNewer: (key: string) => void;
  // The person is here to do the site's check for a fic that was set aside: it goes first, and the page comes up.
  doCheck: (key: string) => void;
  // Resolves when the choice is saved; throws a plain sentence when it is not.
  decideNewer: (key: string, which: 'new' | 'mine') => Promise<void>;
  clearFinished: () => void;
  showSite: () => void;
  // Gets a missing summary from FF.net, after any fics that are waiting. Resolves to false when the site has none.
  getSummary: (ficId: number, storyUrl: string) => Promise<boolean>;
  // The button on a fic page: checks now, ignoring the times. Resolves to what the check found, or why it stopped.
  checkNow: (ficId: number) => Promise<CheckRun>;
  // Fics from the wanted list that the PDF stood in for this session, for the sheet's line about them.
  pdfsUsed: number;
  // Looks for the next wanted fic when nothing is running, and sets the failed ones waiting again.
  refreshWanted: () => void;
  retryWanted: () => void;
  // The link of a gone fic on the other site. ficId: the fic the copy belongs to. goneKey: the entry it replaces.
  getElsewhere: (url: string, from: { ficId?: number; goneKey?: string }) => Promise<void>;
  // The person's bookmarks and favourites, and the series they opened, as far as they were read since the app started.
  lists: Partial<Record<ListKey, OwnList>>;
  // Reads the list. It goes before the fics that are being fetched. goOn: from where it stopped.
  readList: (list: ListKey, goOn?: boolean) => void;
  stopList: (list: ListKey) => void;
  // Adds all that was found and whatever is found from now on, and reads on by itself. It also goes on after a restart.
  addAll: (list: ListKey, read: boolean) => Promise<void>;
  // No more by itself. What is in the queue stays there.
  stopAll: (list: ListKey) => void;
  // Puts fics from the list in the queue.
  addListed: (list: ListKey, fics: ListedFic[], read: boolean) => Promise<void>;
  // Takes a row out of the list when it is not being fetched now (the wanted list's Remove).
  forget: (key: string) => void;
  // Makes fics from these PDFs of the wanted list, one after another. It goes on when the sheet closes.
  usePdfs: (keys: string[]) => void;
  pdfUse: PdfUse;
  // Stops asking the site for this fic and makes it from the PDF the person added.
  usePdfNow: (key: string) => Promise<void>;
}

// How the PDFs being made into fics are doing: the keys still to do, the number made this session, and what went
// wrong, by key.
export interface PdfUse {
  left: string[];
  made: number;
  problems: Record<string, string>;
}

export interface OwnList {
  status: 'idle' | 'waiting' | 'reading' | 'done' | 'stopped';
  name: string | null; // of a series
  need: ListNeed | null;
  items: ListedFic[];
  total: number | null;
  others: number;
  // Why it stopped, and where it can go on from.
  reason: string | null;
  next: string | null;
  // Every fic is put in the queue as it is found, as read or not. Null: the person chooses them.
  all: { read: boolean } | null;
  // The keys that were put in the queue.
  added: ReadonlySet<string>;
}
export interface CheckJob {
  due: DueCheck;
  manual: boolean;
  done: (r: CheckRun) => void;
  failed: (e: unknown) => void;
}

export interface SummaryJob {
  ficId: number;
  url: string;
  asked: boolean;
  done: (found: boolean) => void;
  failed: (e: unknown) => void;
}
