export const fieldCls =
  'h-11 w-full rounded-lg border border-fieldEdge bg-field px-3 text-base text-text placeholder:text-faint focus:border-moss focus:outline-none';

// The paste box for links. 16px like the other inputs; its rows are set by the sheet.
export const areaCls =
  'w-full resize-none rounded-lg border border-fieldEdge bg-field px-3 py-2 text-base leading-6 text-text placeholder:text-faint focus:border-moss focus:outline-none';

// The filter selects above the fic table and in the review list.
// 16px on every screen, so a phone does not zoom in on it.
export const selectCls =
  'h-11 max-w-full rounded-full border border-fieldEdge bg-field px-4 text-base text-text focus:border-moss focus:outline-none';

// A warning or error line on a screen (the role="alert" box). A caller adds its own margin.
export const noticeCls = 'on-ground rounded-lg border border-warn px-3 py-2 text-sm lg:text-base text-warnLight';

// The three button looks used app-wide. Each carries its own size: 44px tall (the tap minimum), padding, radius and
// type. A caller adds only layout (width, flex, margin).
const btn =
  'inline-flex min-h-11 items-center justify-center rounded-lg px-4 text-sm font-medium lg:text-base transition-[color,background-color,transform] duration-100 active:scale-[0.97] disabled:transform-none disabled:cursor-not-allowed disabled:opacity-40';
/** Primary: the one filled action in a view or a dialog. */
export const btnPrimary = `${btn} bg-moss text-ink hover:bg-mossLight`;
/** Secondary: a second action, drawn as an outline. */
export const btnSecondary = `${btn} on-ground border border-fieldEdge text-text hover:bg-line`;
/** Danger, as a fill: the confirm button of a destructive dialog. */
export const btnDanger = `${btn} bg-warn text-ink hover:bg-warnLight`;
/** Danger, as text: a Remove link on a fic page. */
export const btnDangerText = 'inline-flex min-h-11 items-center rounded-lg px-2 text-sm lg:text-base text-warnLight hover:underline disabled:opacity-40';
/** A link-style action on a line of text, such as "See what was cut". */
export const btnLinkText = 'inline-flex min-h-11 items-center rounded-lg px-0 text-sm lg:text-base text-mossLight hover:underline disabled:opacity-40';
/** A filter chip: round, edged, filled moss deep when on. */
export const chipCls =
  'on-ground inline-flex min-h-11 items-center rounded-full border border-fieldEdge px-4 text-sm lg:text-base text-text transition-[color,background-color,transform] duration-100 active:scale-[0.97] hover:bg-line aria-pressed:border-moss aria-pressed:bg-mossDeep aria-pressed:text-mossLight';

/** The guessed answer in a review: the same size as a secondary button, filled moss deep with a moss edge. */
export const btnGuess =
  'inline-flex min-h-11 items-center justify-center rounded-lg border border-mossEdge bg-mossDeep px-4 text-sm font-medium text-mossLight transition-[color,background-color,transform] duration-100 active:scale-[0.97] lg:text-base';
