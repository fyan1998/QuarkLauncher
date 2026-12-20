import { category } from './model.js';
const paths = {
  all: 'M3 7a2 2 0 0 1 2-2h5l2 2h7a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2Z',
  recent: 'M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0ZM12 7v5l3.5 2',
  star: 'm12 3 2.8 5.6 6.3 1-4.6 4.3 1 6.3-5.5-3-5.5 3 1-6.3-4.6-4.3 6.3-1Z',
  transfers: 'M7 3v17l-4-4m4 4 4-4M17 21V4l-4 4m4-4 4 4',
  share:
    'M9 12a3 3 0 1 1-6 0 3 3 0 1 1 6 0ZM21 5a3 3 0 1 1-6 0 3 3 0 1 1 6 0ZM21 19a3 3 0 1 1-6 0 3 3 0 1 1 6 0ZM8.6 10.6l6.8-4.2M8.6 13.4l6.8 4.2',
  trash: 'M3 6h18M9 6V3h6v3M5.5 6l1.3 14a1 1 0 0 0 1 1h8.4a1 1 0 0 0 1-1l1.3-14M10 10v7m4-7v7',
  settings:
    'M10 2h4l.7 2.5 2.2 1.3 2.5-.6 2 3.5-1.8 1.9v2.8l1.8 1.9-2 3.5-2.5-.6-2.2 1.3L14 22h-4l-.7-2.5-2.2-1.3-2.5.6-2-3.5 1.8-1.9v-2.8L2.6 8.7l2-3.5 2.5.6 2.2-1.3ZM15.4 12a3.4 3.4 0 1 1-6.8 0 3.4 3.4 0 1 1 6.8 0Z',
  folderAdd:
    'M3 7V6a2 2 0 0 1 2-2h5l2 2h7a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2ZM12 10v6m-3-3h6',
  search: 'M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0Zm-2 5 6 6',
  filter: 'M3 5h18M6 12h12m-9 7h6',
  add: 'M12 5v14M5 12h14',
  close: 'M6 6l12 12M6 18 18 6',
  up: 'm6 15 6-6 6 6',
  down: 'm6 9 6 6 6-6',
  left: 'm15 6-6 6 6 6',
  right: 'm9 6 6 6-6 6',
  panel: 'M5 4h14q2 0 2 2v12q0 2-2 2H5q-2 0-2-2V6q0-2 2-2ZM9 4v16',
  upload: 'M12 16V3M7 8l5-5 5 5M4 15v4q0 2 2 2h12q2 0 2-2v-4',
  download: 'M12 3v13m-5-5 5 5 5-5M4 15v4q0 2 2 2h12q2 0 2-2v-4',
  refresh: 'M20 9a8.5 8.5 0 1 0-.9 8M20 4v5h-5',
  list: 'M9 5h12M9 12h12M9 19h12M3 5h1m-1 7h1m-1 7h1',
  grid: 'M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h6v6h-6z',
  check: 'm4 12 5 5L20 6',
  minus: 'M5 12h14',
  more: 'M5 12h.01M12 12h.01M19 12h.01',
  rename: 'm4 16 12-12a2 2 0 0 1 3 0l1 1a2 2 0 0 1 0 3L8 20l-5 1ZM14 6l4 4M13 21h8',
  info: 'M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0ZM12 11v5m0-9v.4',
  lock: 'M5 10h14v11H5zM8 10V7a4 4 0 0 1 8 0v3m-4 4v3',
  copy: 'M9 9h12v12H9zM5 15H3V3h12v2',
  move: 'M3 7V5h7l2 2h9v12H3V7Zm6 6h7m-3-3 3 3-3 3',
  restore: 'M4 11a8 8 0 1 1 2 7m-2-7V5m0 6h6M12 8v5l3 2',
  link: 'm10 14 4-4m-7 0-3 3a5 5 0 0 0 7 7l3-3m3-3 3-3a5 5 0 0 0-7-7l-3 3',
  cloud: 'M6 18a4.5 4.5 0 0 1 .3-9A6.3 6.3 0 0 1 18.5 10 4 4 0 1 1 18 18Z',
  cloudadd: 'M6 18a4.5 4.5 0 0 1 .3-9A6.3 6.3 0 0 1 18.5 10 4 4 0 1 1 18 18M12 12v8m-4-4h8',
  file: 'M6 2h8l5 5v15H5V2ZM14 2v6h5M9 13h6m-6 4h4',
  image: 'M4 4h16v16H4zM4 17l5-5 3 3 3-4 5 6M9 8h.1',
  video: 'M3 6h12v12H3zM15 10l6-3v10l-6-3',
  audio: 'M10 17V6l10-2v11M10 17a3 3 0 1 1-6 0 3 3 0 1 1 6 0ZM20 15a3 3 0 1 1-6 0 3 3 0 1 1 6 0Z',
  archive: 'M4 4h16v5H4zM5 9v11h14V9M10 13h4',
  pause: 'M8 5v14M16 5v14',
  play: 'M7 4v16l12-8Z',
  priority: 'M12 20V5m-6 6 6-6 6 6M5 3h14',
  warning: 'm12 3 10 17H2ZM12 9v5m0 3v.1',
  user: 'M16 8a4 4 0 1 1-8 0 4 4 0 1 1 8 0ZM5 21v-2a7 5 0 0 1 14 0v2',
  exit: 'M10 4H4v16h6m0-8h11l-5-5m5 5-5 5',
  open: 'M14 4h6v6M20 4 10 14M10 5H4v15h15v-6',
  sort: 'M4 7h10m-10 5h7m-7 5h5M18 4v16l-3-3m3 3 3-3',
  speed: 'M4 18a9.5 9.5 0 1 1 16 0M12 15l5-6M4 11l2 1m6-8v2m8 5-2 1',
  globe: 'M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0ZM3 12h18m-9-9q-8 9 0 18 8-9 0-18Z',
  keyboard: 'M3 5h18v14H3ZM7 9h.1m3 0h.1m3 0h.1m3 0h.1M7 12h.1m3 0h.1m3 0h.1m3 0h.1M8 15h8',
};
export function icon(name, size = 18) {
  return `<svg aria-hidden="true" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="${name === 'more' ? 3.6 : name === 'pause' ? 3 : 1.75}" stroke-linecap="round" stroke-linejoin="round"><path d="${paths[name] || paths.file}"/></svg>`;
}
export function fileIcon(row, size = 34) {
  const type = category(row);
  if (type === 'folder')
    return `<svg aria-hidden="true" class="folder-icon" width="${size}" height="${size}" viewBox="0 0 40 40"><path fill="#3988EF" d="M3 10a4 4 0 0 1 4-4h9l4 4h13a4 4 0 0 1 4 4v15a4 4 0 0 1-4 4H7a4 4 0 0 1-4-4Z"/><rect x="6" y="12" width="28" height="14" rx="2" fill="#E4F3FF"/><path fill="#6BB9FF" d="M2.4 17a3 3 0 0 1 3-3h29a3 3 0 0 1 3 3l-1 13a4 4 0 0 1-4 4h-25a4 4 0 0 1-4-4Z"/><path fill="#559EFA" opacity=".6" d="m3 24 34-5-.6 11a4 4 0 0 1-4 4h-25a4 4 0 0 1-4-4Z"/></svg>`;
  return `<span class="file-icon ${type}" style="--size:${size}px">${icon(type === 'document' || type === 'other' ? 'file' : type, Math.round(size * 0.61))}</span>`;
}
