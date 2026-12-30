const LAND =
  'M41 33C44 29 50 27 54 28.5C56.5 30 54.5 32.5 52.5 33.5C50.5 34.5 51.5 36.5 49.5 38C47.5 39.5 45.5 38.5 44.5 40.5C43.5 42 41 41 40 39Z' +
  'M49 42C52 40.8 56 42.5 56.2 45C56.3 47.5 53.5 48.5 52.8 51C52.3 53 50.5 53.5 49.8 51C49.2 48.5 46.8 44 49 42Z' +
  'M59.5 32.5C62 31 66 33 68 37V47C65 47.5 64.5 44.5 62.5 43C60 41.5 58.3 39.5 58.5 37C58.6 35 57.8 33.5 59.5 32.5Z';

// The app's icon without its ground: a desk globe on two books on a shelf. The name stands beside it, so it says nothing.
// `opening` is the one of the opening screen: the books drop onto the shelf, the globe after them, and it turns.
export function Logo({ className = '', opening = false }: { className?: string; opening?: boolean }) {
  const globe = opening ? 'opening-globe' : 'logo-globe';
  const drops = (part: string) => (opening ? `opening-drop opening-${part}` : undefined);
  return (
    <svg viewBox="22 21.7 64 64" aria-hidden="true" className={className}>
      <g transform="translate(0 -1.7)">
        <g className={drops('third')}>
          <g transform="translate(0 3.6)">
            <g transform="translate(108 0) scale(-1 1)">
              <path d="M60.1 26.64A15.6 15.6 0 0 1 47.9 55.36" fill="none" stroke="#cdb566" strokeWidth="2.8" strokeLinecap="round"/>
              <path d="M60.1 26.64L58.53 30.32" stroke="#cdb566" strokeWidth="2.4"/>
              <path d="M47.9 55.36L49.47 51.68" stroke="#cdb566" strokeWidth="2.4"/>
              <path d="M46 59.4C46 57.6 49.5 57.3 51.5 56V55H56.5V56C58.5 57.3 62 57.6 62 59.4Z" fill="#cdb566"/>
            </g>
            <clipPath id={globe}>
              <circle cx="54" cy="41" r="12.2"/>
            </clipPath>
            <circle cx="54" cy="41" r="12.2" fill="#4f86a0"/>
            <g clipPath={`url(#${globe})`} fill="#a9bd5f">
              <g className={opening ? 'opening-turn' : undefined}>
                <path d={LAND} />
                {/* The far side, which comes round. */}
                {opening && <path d={LAND} transform="translate(-34 0)" />}
              </g>
            </g>
          </g>
        </g>
        <g className={drops('second')}>
          <rect x="35.5" y="62.8" width="37" height="7.9" rx="1.7" fill="#e7e7ce"/>
          <rect x="62.5" y="62.8" width="2.6" height="7.9" fill="#0f1110" opacity=".55"/>
        </g>
        <g className={drops('first')}>
          <rect x="30.5" y="70.6" width="47" height="7.9" rx="1.7" fill="#4d6b3c"/>
          <rect x="40.5" y="70.6" width="2.6" height="7.9" fill="#0f1110" opacity=".55"/>
        </g>
        <rect x="24" y="78.4" width="60" height="5" rx="2" fill="#9b6f47"/>
      </g>
    </svg>
  );
}
