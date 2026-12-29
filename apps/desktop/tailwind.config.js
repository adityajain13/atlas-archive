/** @type {import('tailwindcss').Config} */
export default {
  content: ['./index.html', './src/**/*.{ts,tsx}'],
  theme: {
    extend: {
      // Plain hex values. The palette is dark only. The accent is moss, not herb.
      colors: {
        ink: '#0f1110',
        surface: '#171a18',
        line: '#262a27',
        // A row under the pointer. Solid, since cells that stay put hide what is behind them.
        lineSoft: '#1f2321',
        // Inputs and the inside of selects: a lighter fill with a clearer edge.
        field: '#222624',
        fieldEdge: '#3d443f',
        text: '#ecebe6',
        muted: '#a9aca5',
        faint: '#8f928b',
        moss: '#a9bd5f',
        mossLight: '#cbdb93',
        mossDeep: '#262b17',
        mossEdge: '#525e30',
        warn: '#e06c75',
        warnLight: '#f0959c',
        // A cell over its limit and the rows of the review list that are cut. Rose, never orange.
        panelWarn: '#1f1617',
        edgeWarn: '#4a2a2e',
        rowWarn: '#2a1d1f',
        mutedWarn: '#b89c9f',
        axis: '#333833',
      },
      fontFamily: {
        sans: ['Inter', 'system-ui', 'sans-serif'],
      },
    },
  },
  plugins: [],
};
