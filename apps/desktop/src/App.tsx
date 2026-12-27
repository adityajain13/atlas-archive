
import { HashRouter, Navigate, Route, Routes } from 'react-router-dom';
import { Shell } from './components/Shell';
import { ImportProvider } from './state/ImportContext';
import { FetchProvider } from './state/FetchContext';
import { LibraryProvider } from './state/LibraryContext';
import { SyncProvider } from './state/SyncContext';
import { Sync } from './screens/Sync';
import { AllFics } from './screens/AllFics';
import { Fandoms } from './screens/Fandoms';
import { FicPage } from './screens/FicPage';
import { Library } from './screens/Library';
import { Review } from './screens/Review';
import { NotFound } from './screens/NotFound';

// Hash routes, so the app works from a file with no server. Filters and the fic in review live in the address.
export function App() {
  return (
    <HashRouter>
      <LibraryProvider>
        <SyncProvider>
          <ImportProvider>
            <FetchProvider>
              <Shell>
                <Routes>
                  <Route path="/" element={<Navigate to="/library" replace />} />
                  <Route path="/library" element={<Library />} />
                  <Route path="/all" element={<AllFics />} />
                  <Route path="/fic/:id" element={<FicPage />} />
                  <Route path="/review" element={<Review />} />
                  <Route path="/fandoms" element={<Fandoms />} />
                  <Route path="/sync" element={<Sync />} />
                  <Route path="*" element={<NotFound />} />
                </Routes>
              </Shell>
            </FetchProvider>
          </ImportProvider>
        </SyncProvider>
      </LibraryProvider>
    </HashRouter>
  );
}
