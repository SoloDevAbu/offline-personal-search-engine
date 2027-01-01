const paths: Record<string, string> = {
  check: "M4 12l5 5L20 6",
  filter: "M3 5h18 M6 12h12 M10 19h4",
  brand: "M2 7l10-5 10 5-10 5z M2 12l10 5 10-5 M2 17l10 5 10-5",
  search: "M17 17l5 5 M19 10.5a8.5 8.5 0 1 1-17 0 8.5 8.5 0 1 1 17 0",
  all: "M3 3h7v7H3zm11 0h7v7h-7zM3 14h7v7H3zm11 0h7v7h-7z",
  document: "M5 2h9l5 5v15H5z M14 2v6h5 M8 12h8 M8 16h6",
  image:
    "M3 3h18v18H3z M3 17l6-6 5 5 3-3 4 4 M14 8a1 1 0 1 0 2 0 1 1 0 1 0-2 0",
  video: "M2 5h14v14H2z M16 10l6-4v12l-6-4",
  audio:
    "M9 17V5l12-3v13 M9 17a3 3 0 1 1-6 0 3 3 0 1 1 6 0 M21 15a3 3 0 1 1-6 0 3 3 0 1 1 6 0",
  archive: "M2 3h20v5H2z M4 8v13h16V8 M10 13h4",
  other: "M5 2h9l5 5v15H5z M14 2v6h5",
  folder: "M2 4h7l3 3h10v13H2zM2 10h20",
  settings:
    "M3 7h5m4 0h9M3 17h9m4 0h5M12 7a2 2 0 1 1-4 0 2 2 0 0 1 4 0M16 17a2 2 0 1 1-4 0 2 2 0 0 1 4 0",
  lock: "M5 10h14v11H5z M8 10V7a4 4 0 1 1 8 0v3 M12 14v3",
  add: "M12 4v16 M4 12h16",
  panel: "M3 4h18v16H3z M14 4v16",
  expand: "M4 10V4h6 M14 4h6v6 M20 14v6h-6 M10 20H4v-6",
  more: "M5 11a1 1 0 1 1 0 2 1 1 0 1 1 0-2 M12 11a1 1 0 1 1 0 2 1 1 0 1 1 0-2 M19 11a1 1 0 1 1 0 2 1 1 0 1 1 0-2",
  close: "M5 5l14 14 M5 19L19 5",
  open: "M13 3h8v8 M21 3L10 14 M10 4H4v16h16v-6",
  copy: "M9 8h11v13H9z M5 16H3V3h12v2",
};
export function Icon({ name }: { name: string }) {
  return (
    <svg
      width="18"
      height="18"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.75"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <path d={paths[name]} />
    </svg>
  );
}

export function FolderArt() {
  return (
    <svg className="art" viewBox="0 0 200 140" aria-hidden="true">
      <ellipse cx="102" cy="122" rx="70" ry="6" fill="#214d4120" />
      <path
        fill="#176958"
        d="M37 46q0-8 8-8h38l11 10h60q8 0 8 9v54q0 9-10 9H47q-10 0-10-10z"
      />
      <g transform="rotate(-12 100 60)">
        <rect
          x="64"
          y="20"
          width="76"
          height="84"
          rx="5"
          fill="#fff"
          stroke="#abc7bc"
        />
        <path
          stroke="#afc8bf"
          strokeWidth="4"
          d="M76 34h40M76 45h51M76 56h48"
        />
      </g>
      <g transform="rotate(11 130 60)">
        <rect
          x="104"
          y="24"
          width="57"
          height="58"
          rx="4"
          fill="#c4e3ec"
          stroke="white"
          strokeWidth="4"
        />
        <circle cx="145" cy="38" r="6" fill="#fff4bc" />
        <path fill="#719eac" d="M104 68l19-24 13 15 8-6 17 17H104" />
      </g>
      <path
        fill="#5eb197"
        d="M32 66q-1-7 7-7h125q8 0 6 8l-8 45q-1 8-11 8H47q-9 0-10-8z"
      />
      <path fill="#85ccb3" d="M34 69h134l-7 44q-1 6-9 6H46q-7 0-8-6z" />
      <path
        d="M145 106l20 20"
        stroke="#183f37"
        strokeWidth="10"
        strokeLinecap="round"
      />
      <circle
        cx="131"
        cy="91"
        r="23"
        fill="#e9fff6"
        fillOpacity=".85"
        stroke="#183f37"
        strokeWidth="6"
      />
      <path
        d="M119 90q1-10 12-11"
        fill="none"
        stroke="white"
        strokeWidth="4"
        strokeLinecap="round"
      />
      <path
        stroke="#62a88e"
        strokeWidth="3"
        d="M28 20v14m-7-7h14m144 12v10m-5-5h10M21 87v8m-4-4h8"
      />
    </svg>
  );
}
