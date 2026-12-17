const paths: Record<string, React.ReactNode> = {
  plus: <path d="M12 5v14M5 12h14"/>, search: <><circle cx="10.5" cy="10.5" r="5.5"/><path d="m15 15 4 4"/></>,
  folder: <path d="M3 7a2 2 0 0 1 2-2h5l2 2h7a2 2 0 0 1 2 2v9a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1z"/>,
  file: <><path d="M6 3h8l4 4v14H6zM14 3v5h4M9 13h6M9 16h6"/></>,
  prompt: <path d="m3 7 5 5-5 5m9 1h9"/>,
  extension: <path d="M5 4h5a2 2 0 1 1 4 0h5v5a2 2 0 1 1 0 4v6h-5a2 2 0 1 0-4 0H5v-6a2 2 0 1 0 0-4z"/>,
  skill: <path d="M12 3v3m0 12v3M3 12h3m12 0h3m-3.5-5.5-2 2m-7 7-2 2m0-11 2 2m7 7 2 2M12 8l4 4-4 4-4-4z"/>,
  settings: <><circle cx="12" cy="12" r="3"/><circle cx="12" cy="12" r="8" strokeDasharray="7 3"/></>,
  chat: <path d="M5 5h14v11H9l-4 3z"/>,
  panel: <path d="M3 5h18v14H3zM9 5v14"/>, context: <path d="M3 5h18v14H3zM15 5v14"/>,
  clip: <path d="m8 13 6-6a2 2 0 0 1 3 3l-7 7a4 4 0 0 1-6-6l8-8"/>,
  mic: <><rect x="9" y="3" width="6" height="12" rx="3"/><path d="M6 11v1a6 6 0 0 0 12 0v-1m-6 7v3m-3 0h6"/></>,
  up: <path d="M12 19V5m-6 6 6-6 6 6"/>, stop: <rect x="7" y="7" width="10" height="10" rx="1"/>,
  chevron: <path d="m9 6 6 6-6 6"/>, down: <path d="m6 9 6 6 6-6"/>, more: <path d="M5 12h1m5 0h2m5 0h1"/>,
  close: <path d="m6 6 12 12M18 6 6 18"/>,
  copy: <><rect x="8" y="8" width="12" height="12" rx="2"/><path d="M16 5V4H4v12h1"/></>,
  reset: <path d="M5 10a7 7 0 1 1 2 8M5 5v5h5"/>,
  edit: <path d="m4 15 11-11 4 4L8 19H4zM13 6l4 4"/>,
  check: <path d="m5 12 4 4 10-10"/>,
  contrast: <><circle cx="12" cy="12" r="8.5"/><path fill="currentColor" d="M12 3.5a8.5 8.5 0 0 1 0 17Z"/></>,
  layers: <path d="m3 8 9-5 9 5-9 5zM3 12l9 5 9-5M3 16l9 5 9-5"/>,
  pulse: <path d="M2 12h5l3-8 4 16 3-8h5"/>,
  diagonal: <path d="M6 18 18 6M9 6h9v9" />,
  clock: <><circle cx="12" cy="12" r="8"/><path d="M12 7v5l3 2"/></>,
  branch: <><circle cx="7" cy="5" r="2"/><circle cx="7" cy="19" r="2"/><circle cx="17" cy="6" r="2"/><path d="M7 7v10m0-3a10 10 0 0 0 10-6"/></>,
  pin: <path d="m14 3 7 7-5 1-2 5-2 1-5-5 1-2 5-2zM9 15l-5 5"/>,
}
export function Icon({ name, size = 17 }: { name: string; size?: number }) {
  return <svg aria-hidden="true" viewBox="0 0 24 24" width={size} height={size} fill="none" stroke="currentColor" strokeWidth="1.55" strokeLinecap="round" strokeLinejoin="round">{paths[name] || paths.file}</svg>
}
export function Logo({ size = 30 }: { size?: number }) {
  return <img src="/snowman.svg" alt="" width={size} height={size} />
}
