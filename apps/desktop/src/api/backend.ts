import type {
  Decision,
  FandomRow,
  FicDetail,
  FicPatch,
  FicSummary,
  ImportProgress,
  ItemRef,
  LibraryInfo,
  PassageItem,
  ReadingStatus,
} from './types';

export type DropEvent = { kind: 'enter' } | { kind: 'leave' } | { kind: 'drop'; paths: string[] };

// The commands the UI uses. The Tauri backend and the in-browser mock both implement this.
// Argument keys are camelCase on the JS side (Tauri maps them to the Rust parameter names); item objects keep the
// contract's snake_case fields.
export interface Backend {
  listFics(): Promise<FicSummary[]>;
  getFic(id: number): Promise<FicDetail>;
  updateFic(id: number, patch: FicPatch): Promise<FicDetail>;
  setReadingStatus(ids: number[], status: ReadingStatus): Promise<void>;
  removeFic(id: number): Promise<void>;
  putBackFic(id: number): Promise<void>;
  listReview(ficId?: number): Promise<PassageItem[]>;
  listCuts(ficId: number): Promise<PassageItem[]>;
  answer(items: ItemRef[], decision: Decision): Promise<void>;
  acceptGuesses(items: ItemRef[]): Promise<void>;
  undoLastAnswer(): Promise<boolean>;
  listFandoms(): Promise<FandomRow[]>;
  setFandomColour(id: number, colour: string): Promise<void>;
  renameFandom(id: number, name: string): Promise<FandomRow[]>;
  importPaths(paths: string[]): Promise<number>;
  cancelImport(job: number): Promise<void>;
  useNewerCopy(token: string): Promise<void>;
  discardNewerCopy(token: string): Promise<void>;
  // Writes a clean copy. Resolves false when the person cancels the save. The desktop asks for a path; the phone
  // shows its own save screen.
  saveCopy(id: number, suggestedName: string): Promise<boolean>;
  openFic(id: number): Promise<void>;
  // Phone only: the share sheet. The desktop never shows the Share button, so this is never called there.
  shareFic(id: number): Promise<void>;
  openSource(id: number): Promise<void>;
  libraryInfo(): Promise<LibraryInfo>;
  onImportProgress(cb: (p: ImportProgress) => void): Promise<() => void>;
  onLibraryChanged(cb: () => void): Promise<() => void>;
  // Dialogs and drops. In the browser these come from the mock.
  pickFiles(): Promise<string[] | null>;
  pickFolder(): Promise<string[] | null>;
  onFileDrop(cb: (event: DropEvent) => void): Promise<() => void>;
  assetUrl(path: string): string;
}
