// Small line icons for the app's own interface. Each sits next to its words,
// so icons are decoration (aria-hidden) and never the only label.

const PATHS = {
  book: "M12 7v13 M3 5h5a4 4 0 0 1 4 4 4 4 0 0 1 4-4h5v13h-6a3 3 0 0 0-3 2 3 3 0 0 0-3-2H3Z",
  home: "M4 11 12 4l8 7 M6 10v10h12V10 M10 20v-6h4v6",
  folder: "M3 7h6l2 2h10v10H3Z",
  gauge: "M4 18a9 9 0 1 1 16 0 M12 14l4-5 M12 14h.01",
  overview: "M4 4h7v7H4Z M13 4h7v7h-7Z M4 13h7v7H4Z M13 13h7v7h-7Z",
  sliders: "M4 7h10 M18 7h2 M4 17h4 M12 17h8 M14 5v4 M10 15v4",
  cards: "M8 3h10a1 1 0 0 1 1 1v13 M5 6h10a1 1 0 0 1 1 1v13a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1Z",
  layout: "M4 4h16v16H4Z M4 9h16 M9 9v11",
  sparkle: "M12 3v4 M12 17v4 M3 12h4 M17 12h4 M6 6l2.5 2.5 M15.5 15.5 18 18 M18 6l-2.5 2.5 M8.5 15.5 6 18",
  package: "M4 8l8-4 8 4v8l-8 4-8-4Z M4 8l8 4 8-4 M12 12v8",
  layers: "M12 4 3 9l9 5 9-5Z M3 14l9 5 9-5",
  board: "M3 5h18v14H3Z M3 12h18 M7 8h2 M11 8h2 M15 8h2 M7 15v1 M12 15v1 M17 15v1",
  flask: "M9 3h6 M10 3v6L4 19a1 1 0 0 0 1 2h14a1 1 0 0 0 1-2l-6-10V3 M7 15h10",
  checklist: "M4 6l1.5 1.5L8 5 M4 12l1.5 1.5L8 11 M4 18l1.5 1.5L8 17 M11 6h9 M11 12h9 M11 18h9",
  shop: "M4 9l2-5h12l2 5 M4 9h16 M5 9v11h14V9 M10 20v-6h4v6",
  palette: "M12 3a9 9 0 1 0 0 18c1.6 0 2-1 1.6-2.2C13 17 14 16 15.500 16H18c2 0 3-1.600 3-4 0-5-4-9-9-9Z M8 11h.01 M10.500 7.500h.01 M14.500 7.500h.01",
  calendar: "M4 6h16v14H4Z M4 10h16 M8 3v5 M16 3v5 M9 14h2 M13 14h2 M9 17h2",
  gift: "M4 10h16v4H4Z M6 14v6h12v-6 M12 10v10 M12 10C10 6 7 6 7 8s3 2 5 2c2 0 5 0 5-2s-3-2-5 2Z",
  shuffle: "M4 7h3c4 0 6 10 10 10h3 M17 14l3 3-3 3 M4 17h3c1.5 0 2.6-1.4 3.6-3 M13.4 10c1-1.6 2.1-3 3.6-3h3 M17 4l3 3-3 3",
  cpu: "M7 7h10v10H7Z M10 10h4v4h-4Z M9 3v4 M15 3v4 M9 17v4 M15 17v4 M3 9h4 M3 15h4 M17 9h4 M17 15h4",
  message: "M4 5h16v11H11l-5 4v-4H4Z M8 9h8 M8 12h5",
  play: "M7 4v16l13-8Z",
  map: "M3 6l6-2 6 2 6-2v14l-6 2-6-2-6 2Z M9 4v14 M15 6v14",
  monitor: "M3 5h18v11H3Z M8 20h8 M12 16v4",
  puzzle: "M5 8h3a2 2 0 1 1 4 0h3v3a2 2 0 1 1 0 4v3h-3a2 2 0 1 0-4 0H5v-3a2 2 0 1 0 0-4Z",
  signal: "M12 11a1.5 1.5 0 1 0 0 3 1.5 1.5 0 0 0 0-3Z M8.5 9a5 5 0 0 0 0 7 M15.5 9a5 5 0 0 1 0 7 M5.5 6a9.5 9.5 0 0 0 0 13 M18.5 6a9.5 9.5 0 0 1 0 13",
  send: "M21 3 10 14 M21 3l-7 18-4-7-7-4Z",
  settings: "M12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6Z M19 12l2-1-1-3-2.3.2-1.4-1.4L16.5 4.5 13.5 3.6 12 5.5 10.5 3.6 7.5 4.5l.2 2.3-1.4 1.4L4 8 3 11l2 1-2 1 1 3 2.3-.2 1.4 1.4-.2 2.3 3 .9 1.5-1.9 1.5 1.9 3-.9-.2-2.3 1.4-1.4L20 16l1-3Z",
  plus: "M12 5v14 M5 12h14",
  image: "M4 5h16v14H4Z M4 16l5-5 4 4 3-3 4 4 M15 9h.01",
  text: "M5 6h14 M12 6v13 M9 19h6 M5 6v3 M19 6v3",
  shape: "M4 4h10v10H4Z M15 10a5 5 0 1 1-5 5",
  button: "M3 8h18v8H3Z M8 12h8",
  menu: "M4 5h16v4H4Z M4 11h16v4H4Z M4 17h16v3H4Z",
  title: "M4 18 12 5l8 13 M7 14h10 M4 21h16",
  person: "M12 4a4 4 0 1 0 0 8 4 4 0 0 0 0-8Z M4 20c1-4 4-6 8-6s7 2 8 6",
  scenery: "M3 20h18 M7 20v-5 M7 15c-4 0-3-6 0-9 3 3 4 9 0 9Z M16 20c0-4 1-6 3-8 M16 20c0-3-1-5-2-6",
  grid: "M4 4h6v7H4Z M14 4h6v7h-6Z M4 14h6v6H4Z M14 14h6v6h-6Z",
  coin: "M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16Z M12 8v8 M10 10h3a1.5 1.5 0 0 1 0 3h-3",
  arrowRight: "M4 12h15 M13 6l6 6-6 6",
  eye: "M2 12c3-5 6-7 10-7s7 2 10 7c-3 5-6 7-10 7s-7-2-10-7Z M12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6Z",
  eyeOff: "M4 4l16 16 M9 5.5c5-1.5 9 1 13 6.5l-3 3.5 M6 7.5 2 12c4 6 9 8 14 5.5",
  copy: "M8 8h12v12H8Z M4 16V4h12",
  trash: "M4 7h16 M9 7V4h6v3 M6 7l1 13h10l1-13 M10 11v5 M14 11v5",
  front: "M4 4h9v9H4Z M11 16v4h9v-9h-4 M16 7V3 M14 5l2-2 2 2",
  back: "M11 11h9v9h-9Z M8 13H4V4h9v4 M7 16v4 M5 18l2 2 2-2",
  centerX: "M12 3v18 M5 8h14v8H5Z",
  centerY: "M3 12h18 M8 5h8v14H8Z",
  chevronDown: "m7 10 5 5 5-5",
  swap: "M7 4 3 8l4 4 M3 8h14 M17 20l4-4-4-4 M21 16H7",
} as const;

export type IconName = keyof typeof PATHS;

export function Icon({ name, size = 16, className }: { name: IconName; size?: number; className?: string }) {
  return (
    <svg
      className={className ? `icon-svg ${className}` : "icon-svg"}
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.8}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      focusable="false"
    >
      {PATHS[name].split(" M").map((d, i) => (
        <path key={i} d={i === 0 ? d : `M${d}`} />
      ))}
    </svg>
  );
}
