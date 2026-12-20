// All text interpolated into markup goes through escapeHtml.
export const escapeHtml = (v = '') =>
  String(v ?? '').replace(
    /[&<>"']/g,
    (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c],
  );
export const clamp = (n, a, b) => Math.max(a, Math.min(n, b));
export const ratio = (a, b) => (b > 0 ? clamp(a / b, 0, 1) : 0);
export function formatSize(n, precise = false) {
  if (!Number.isFinite(n) || n < 0) return '—';
  const units = ['B', 'KB', 'MB', 'GB', 'TB', 'PB'];
  let i = 0;
  while (n >= 1000 && i < units.length - 1) {
    n /= 1000;
    ++i;
  }
  const digits = !i ? 0 : precise || n < 10 ? 2 : n < 100 ? 1 : 0;
  return `${Number(n.toFixed(digits))} ${units[i]}`;
}
export function eta(seconds, english = false) {
  if (!Number.isFinite(seconds) || seconds <= 0) return '—';
  const units = english ? ['d', 'h', 'm', 's'] : ['天', '小时', '分', '秒'];
  let rest = Math.ceil(seconds);
  const label = [];
  [86400, 3600, 60, 1].forEach((x, i) => {
    if (rest >= x) {
      label.push(Math.floor(rest / x) + units[i]);
      rest %= x;
    }
  });
  return label.slice(0, 2).join(english ? ' ' : '');
}
export function dateLabel(n) {
  if (!n) return '—';
  const date = new Date(n);
  if (!Number.isFinite(date.getTime())) return '—';
  const pad = (x) => String(x).padStart(2, '0');
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}  ${pad(date.getHours())}:${pad(date.getMinutes())}`;
}
export function category(row) {
  if (row.folder) return 'folder';
  const ext = row.name?.toLowerCase().split('.').pop() || '';
  if (/^(jpe?g|png|gif|webp|jfif|heic|bmp|avif|svg|tiff?)$/.test(ext)) return 'image';
  if (/^(mp4|m4v|mkv|avi|flv|wmv|webm|mov|mpg|ogv|m2ts|ts)$/.test(ext)) return 'video';
  if (/^(mp3|flac|wav|m4a|aac|ogg|wma|opus)$/.test(ext)) return 'audio';
  if (/^(zip|rar|7z|tar|gz|bz2|xz|tgz|zst|iso|cab|[0-9]{3})$/.test(ext)) return 'archive';
  if (
    /^(docx?|xlsx?|pptx?|pdf|md|txt|epub|csv|rtf|odt|pages|numbers|key|xlsm|odp|srt|json|log|vtt)$/.test(
      ext,
    )
  )
    return 'document';
  return 'other';
}
export function filtered(rows, query = '', type = 'all', order = 'updated', desc = true) {
  const needle = query.trim().toLocaleLowerCase();
  const items = rows.filter(
    (i) =>
      (!needle || i.name.toLocaleLowerCase().includes(needle)) &&
      (type === 'all' || category(i) === type),
  );
  const collator = new Intl.Collator('zh-CN', { numeric: true, sensitivity: 'base' });
  const sign = desc ? -1 : 1;
  return items.sort((a, b) => {
    const group = Number(!!b.folder) - Number(!!a.folder);
    if (group && order !== 'created' && order !== 'deleted') return group;
    const key = order === 'deleted' ? 'updated' : order;
    const byName = collator.compare(a.name, b.name);
    return (key === 'name' ? byName : (a[key] || 0) - (b[key] || 0)) * sign || byName;
  });
}
export const completed = (j) => ['done', 'skipped'].includes(j.status);
export const inProgress = (j) => ['running', 'queued', 'external'].includes(j.status);
export const matchesStatus = (j, status) =>
  status === 'all' ||
  (status === 'done' && completed(j)) ||
  (status === 'active' && inProgress(j)) ||
  j.status === status;
export function combined(items) {
  const total = {
    size: 0,
    got: 0,
    speed: 0,
    lanes: 0,
    count: 0,
    failed: 0,
    active: 0,
    total: items.length,
  };
  for (const j of items) {
    total.size += j.size || 0;
    total.got += clamp(j.got || 0, 0, j.size || 0);
    total.speed += j.speed || 0;
    total.lanes += j.lanes || 0;
    if (completed(j)) ++total.count;
    if (j.status === 'failed') ++total.failed;
    if (inProgress(j)) ++total.active;
  }
  return total;
}
export function groups(items, expanded) {
  const groups = new Map();
  // Completed legacy files contribute progress, never targets for controls.
  const imports = new Map(items.filter((j) => j.external && completed(j)).map((j) => [j.id, j]));
  const rows = [];
  for (const item of items) {
    if (!item.group || item.external) {
      rows.push(item);
      continue;
    }
    if (!groups.has(item.group)) {
      const group = {
        id: 'g_' + item.group,
        group: item.group,
        name: item.title,
        title: item.title,
        upload: item.upload,
        children: [],
        folder: true,
      };
      groups.set(item.group, group);
      rows.push(group);
    }
    groups.get(item.group).children.push(item);
  }
  for (const g of groups.values()) {
    Object.assign(g, combined(g.children));
    const prior = imports.get(g.group);
    if (prior) {
      g.got += prior.got;
      g.size += prior.size;
      g.total += prior.total;
      g.count += prior.count;
      g.previous = prior.count;
    }
    g.status = g.children.some((j) => j.status === 'running')
      ? 'running'
      : g.active
        ? 'queued'
        : g.failed
          ? 'failed'
          : g.count === g.total
            ? 'done'
            : 'paused';
    g.priority = g.children.some((j) => j.priority);
    g.path = g.children[0].folderPath || prior?.path || g.children[0].path;
    g.error = g.children.find((j) => j.error)?.error;
  }
  return rows
    .filter((r) => !(r.external && imports.has(r.id) && groups.has(r.id)))
    .flatMap((r) =>
      r.children && expanded.has(r.group)
        ? [r, ...r.children.map((j) => ({ ...j, nested: true }))]
        : [r],
    );
}
export function visibleRange(count, top, height, stride, columns = 1) {
  const n = Math.max(1, columns);
  const start = clamp(Math.floor(top / stride) - 3, 0, Math.ceil(count / n));
  const last = Math.min(Math.ceil(count / n), Math.ceil((top + height) / stride) + 3);
  return {
    start: start * n,
    end: Math.min(count, last * n),
    height: Math.ceil(count / n) * stride,
  };
}
export function inputShare(s) {
  const url = s.match(/https:\/\/pan\.quark\.cn\/s\/[A-Za-z0-9_-]+(?:\?[^\s，。；]*)?/i)?.[0];
  if (!url) return { link: '', code: '' };
  const code =
    s.match(/(?:提取码|访问码|密码|passcode|pwd)\s*[:：=]?\s*([a-zA-Z0-9]{4})\b/i)?.[1] || '';
  return { link: url.split('?')[0], code };
}
export function selection(rows, prior, key, anchor, multiple, extend) {
  const result = multiple ? new Set(prior) : new Set();
  const from = rows.indexOf(anchor),
    to = rows.indexOf(key);
  if (extend && from >= 0 && to >= 0) {
    for (let n = Math.min(from, to); n <= Math.max(from, to); ++n) result.add(rows[n]);
  } else if (multiple && result.has(key)) result.delete(key);
  else if (to >= 0) result.add(key);
  return result;
}
