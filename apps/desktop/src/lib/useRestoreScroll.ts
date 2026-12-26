import { useEffect } from 'react';
import { useLocation, useNavigationType } from 'react-router-dom';
import { scrollMemory } from './scrollMemory';

// Going back to a list returns to where it was scrolled. Waits until the list has its content (ready). The restore
// waits one frame, so the shelves have measured their columns and the page is as tall as it was; a restore
// before that clamps the position to a shorter page.
export function useRestoreScroll(ready: boolean) {
  const location = useLocation();
  const navType = useNavigationType();
  useEffect(() => {
    if (!ready || navType !== 'POP') return;
    const y = scrollMemory.get(location.key);
    if (y === undefined) return;
    const frame = requestAnimationFrame(() => window.scrollTo(0, y));
    return () => cancelAnimationFrame(frame);
  }, [ready, location.key, navType]);
}
