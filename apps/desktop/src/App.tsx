
import { lazy, Suspense } from 'react';
import { HashRouter, Navigate, Route, Routes } from 'react-router-dom';
import { Opening } from './components/Opening';
import { Shell } from './components/Shell';
import { ImportProvider } from './state/ImportContext';
import { ListenProvider } from './state/ListenContext';
import { FetchProvider } from './state/FetchContext';
import { LibraryProvider } from './state/LibraryContext';
import { SyncProvider } from './state/SyncContext';
import { Sync } from './screens/Sync';
import { AllFics } from './screens/AllFics';
import { Fandoms } from './screens/Fandoms';
import { FicPage } from './screens/FicPage';
import { Library } from './screens/Library';
import { Review } from './screens/Review';
import { Settings } from './screens/Settings';
import { Backup } from './screens/Backup';
import { SearchAll } from './screens/SearchAll';
import { Stats } from './screens/Stats';
import { OwnListPage } from './screens/OwnListPage';
import { NotFound } from './screens/NotFound';
import { Loading } from './components/Loading';

// The reader has its own fonts and chapter styles, so it is loaded only when a fic is opened.
const Reader = lazy(() => import('./screens/Reader').then((m) => ({ default: m.Reader })));

// The text settings show the reader's fonts, so they come with them.
const ReadingSettings = lazy(() => import('./screens/ReadingSettings').then((m) => ({ default: m.ReadingSettings })));

// Hash routes, so the app works from a file with no server. Filters and the fic in review live in the address.
export function App() {
  return (
    <HashRouter>
      <LibraryProvider>
        <Opening />
        <SyncProvider>
          <ImportProvider>
            <FetchProvider>
              <ListenProvider>
              <Routes>
                {/* The reader is full screen: no header and no bottom bar. */}
                <Route
                  path="/read/:id"
                  element={
                    <Suspense fallback={<Loading label="Opening" />}>
                      <Reader />
                    </Suspense>
                  }
                />
                <Route
                  path="*"
                  element={
                    <Shell>
                      <Routes>
                        <Route path="/" element={<Navigate to="/library" replace />} />
                        <Route path="/library" element={<Library />} />
                        <Route path="/all" element={<AllFics />} />
                        <Route path="/search" element={<SearchAll />} />
                        <Route path="/stats" element={<Stats />} />
                        <Route path="/settings/backup" element={<Backup />} />
                        <Route path="/fic/:id" element={<FicPage />} />
                        <Route path="/review" element={<Review />} />
                        <Route path="/fandoms" element={<Fandoms />} />
                        <Route path="/settings" element={<Settings />} />
                        <Route
                          path="/settings/reading"
                          element={
                            <Suspense fallback={<Loading label="Opening" />}>
                              <ReadingSettings />
                            </Suspense>
                          }
                        />
                        <Route path="/mine/:list" element={<OwnListPage />} />
                        <Route path="/sync" element={<Sync />} />
                        <Route path="*" element={<NotFound />} />
                      </Routes>
                    </Shell>
                  }
                />
              </Routes>
              </ListenProvider>
            </FetchProvider>
          </ImportProvider>
        </SyncProvider>
      </LibraryProvider>
    </HashRouter>
  );
}
