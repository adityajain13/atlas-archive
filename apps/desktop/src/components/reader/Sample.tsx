import { useCallback, useEffect, useLayoutEffect, useRef, useState, type CSSProperties } from 'react';
import { canMove } from '../../lib/motion';
import { PHONE_PADDING, pcMeasure } from '../../lib/reader/pages';
import { LINE_SPACING, SPREAD_MIN_WIDTH, type ReaderSettings } from '../../lib/reader/settings';
import { themeOf } from '../../lib/reader/themes';
import { useWindowWidth } from '../../lib/useWindowWidth';
import { ProgressLine } from './Chrome';

const GAP = 32;

// A small reader for the settings page: the same margins, pages, and line at the foot as the real one, so that every
// setting can be seen. It scrolls, or turns its pages at a press, as the reader does.
export function Sample({ settings, wide, family }: { settings: ReaderSettings; wide: boolean; family: string }) {
  const screenW = useWindowWidth();
  const box = useRef<HTMLDivElement>(null);
  const text = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);
  const [page, setPage] = useState(0);
  const [pages, setPages] = useState(1);
  const [scrolled, setScrolled] = useState(0);
  useLayoutEffect(() => {
    const el = box.current;
    if (!el) return;
    const measure = () => setWidth(el.clientWidth);
    measure();
    if (typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const paged = settings.mode === 'pages';
  const spread = wide && paged && settings.spread === 'auto' && screenW >= SPREAD_MIN_WIDTH;
  // On the PC the text takes the same share of this box as it takes of the window.
  const content = wide ? Math.round((width * pcMeasure(settings.margins, screenW, spread)) / screenW) : width - 2 * PHONE_PADDING[settings.margins];
  const theme = themeOf(settings.theme);

  useLayoutEffect(() => {
    const el = text.current;
    if (!paged || !el || content <= 0) return;
    const n = Math.max(1, Math.round((el.scrollWidth + GAP) / (content + GAP)));
    setPages(n);
    setPage((p) => Math.min(p, n - 1));
  }, [paged, content, spread, family, settings.size, settings.spacing, settings.justify]);

  const onScroll = useCallback(() => {
    const el = box.current;
    if (el) setScrolled(el.scrollTop / Math.max(1, el.scrollHeight - el.clientHeight));
  }, []);

  // A new way of reading shows itself once: the text glides up and back, or a page turns.
  const first = useRef(true);
  useEffect(() => {
    if (first.current) {
      first.current = false;
      return;
    }
    const el = box.current;
    el?.scrollTo?.({ top: 0 });
    setPage(0);
    if (!canMove()) return;
    const go = (there: boolean) => (paged ? setPage(there ? 1 : 0) : el?.scrollTo?.({ top: there ? 120 : 0, behavior: 'smooth' }));
    const timers = [setTimeout(() => go(true), 350), setTimeout(() => go(false), 1300)];
    return () => timers.forEach(clearTimeout);
  }, [paged, spread]);

  const share = paged ? (page + 1) / pages : scrolled;
  const style: CSSProperties = {
    color: theme.text,
    fontFamily: family,
    fontSize: settings.size,
    lineHeight: LINE_SPACING[settings.spacing],
    textAlign: settings.justify ? 'justify' : 'left',
    width: content > 0 ? content : undefined,
  };
  const story = (
    <>
      <p>
        The lamp on the harbour wall had been out for <em>three nights</em> before anyone asked who was meant to light it.
      </p>
      <p>
        “Not me,” said the ferryman, and he sounded <strong>very sure</strong>.
      </p>
      <p>Nobody believed him, least of all the gulls, who had watched him climb the wall every evening since the spring and come down again with oil on his sleeves.</p>
      <p>Wren found the matches in the end. They were in the ledger, between two pages that ought not to have been stuck together, and the last one was still dry.</p>
      <p>“That proves nothing,” said the ferryman.</p>
      <p>“It proves somebody wanted them found.” She turned the box over. On the back, in pencil, was the time of a tide that had not come in yet.</p>
      <p>They went down to the steps together and waited for it. The town behind them put out its windows one by one, and the water went on being ordinary for longer than either of them liked.</p>
      <p>Then, far out, where there had never been a lamp at all, somebody lit one.</p>
    </>
  );

  return (
    <div className="relative h-[34vh] overflow-hidden rounded-2xl border border-line lg:h-[min(60vh,560px)]" style={{ background: theme.bg, '--r-link': theme.link } as CSSProperties}>
      <div
        ref={box}
        role="group"
        aria-label="Sample"
        tabIndex={0}
        onScroll={onScroll}
        onClick={() => paged && setPage((p) => (p + 1) % pages)}
        className={`h-full [scrollbar-width:none] ${paged ? 'cursor-pointer overflow-hidden py-6 lg:py-10' : 'overflow-y-auto overscroll-contain'}`}
      >
        {paged ? (
          <div className="mx-auto h-full overflow-hidden" style={{ width: style.width }}>
            <div
              ref={text}
              className="h-full transition-transform duration-300 motion-reduce:transition-none [&>p+p]:mt-[0.9em]"
              style={{ ...style, columnCount: spread ? 2 : 1, columnGap: GAP, columnFill: 'auto', transform: `translateX(${-page * (content + GAP)}px)` }}
            >
              {story}
            </div>
          </div>
        ) : (
          <div className="mx-auto py-6 lg:py-10 [&>p+p]:mt-[0.9em]" style={style}>
            {story}
          </div>
        )}
      </div>
      {settings.progress !== 'off' && (
        // The sample is the third of ten chapters, so the line for the whole fic is a short one.
        <ProgressLine share={settings.progress === 'chapter' ? share : (2 + share) / 10} label={settings.progress === 'chapter' ? 'Progress in this chapter' : 'Progress in this fic'} />
      )}
    </div>
  );
}
