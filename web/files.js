import {
  $,
  $$,
  ui,
  h,
  icon,
  t,
  pages,
  categories,
  actions,
  attr,
  checked,
  count,
  tool,
  button,
  action,
  call,
  busy,
  spinner,
  empty,
  failure,
  errorMessage,
  menu,
} from './ui.js';
import { formatSize, dateLabel, filtered, category, visibleRange, selection } from './model.js';
import { fileIcon } from './icons.js';

export const isFilePage = () =>
  ['all', 'recent', 'favorites', 'search', 'trash', 'shares'].includes(ui.page);
export const keyOf = (i) => (ui.page === 'trash' ? i.record : ui.page === 'shares' ? i.id : i.fid);
export const chosen = () => ui.visible.filter((i) => ui.chosen.has(keyOf(i)));
export const chosenKeys = () => chosen().map(keyOf);
const listOnly = () => ['shares', 'trash'].includes(ui.page);
const gridMode = () => !listOnly() && ui.grid;
const thumbs = new Map();
const loading = new Set();
let generation = 0;
let observer;
let frame;
let lastRange = '';
export function resetFiles() {
  generation++;
  thumbs.clear();
  loading.clear();
  observer?.disconnect();
  ui.items = [];
  ui.visible = [];
  ui.chosen.clear();
  ui.anchor = '';
  ui.crumbs = [];
  ui.filter = 'all';
  ui.query = '';
}
export async function loadFiles(append = false) {
  const page = ui.page;
  if (!isFilePage()) return;
  const request = ++generation;
  ui.loading = true;
  ui.loadingError = '';
  if (!append) {
    ui.chosen.clear();
    ui.anchor = '';
    ui.items = [];
    ui.visible = [];
    ui.recentPage = 1;
    ui.more = false;
    display();
  } else if ($('#next-page')) $('#next-page').innerHTML = busy();
  try {
    const response = await call(page === 'all' ? 'list' : page, {
      id: ui.parent,
      query: ui.search,
      page: ui.recentPage + (append ? 1 : 0),
    });
    if (request !== generation || ui.page !== page) return;
    const rows = page === 'shares' ? response : response.items;
    if (page === 'all') ui.crumbs = response.crumbs;
    if (append) {
      const known = new Set(ui.items.map(keyOf));
      const incoming = rows.filter((row) => !known.has(keyOf(row)));
      ui.items.push(...incoming);
      ui.recentPage++;
      ui.more = incoming.length > 0 && rows.length >= 100;
    } else {
      ui.items = rows;
      ui.more = page === 'recent' && rows.length >= 100;
    }
  } catch (e) {
    if (request !== generation || ui.page !== page) return;
    if (append) failure(e);
    else ui.loadingError = String(e);
    if (e === 'expired') window.dispatchEvent(new Event('expired'));
  } finally {
    if (request === generation && ui.page === page) {
      ui.loading = false;
      if (append) refilter(false);
      else display();
    }
  }
}
export function contextOptions(row) {
  if (ui.page === 'shares')
    return [
      ...(ui.chosen.size === 1 ? ['link', null] : []),
      ['revoke', actions().revoke, 'close', 'red'],
    ];
  if (ui.page === 'trash') return ['restore'];
  const one = ui.chosen.size === 1;
  const starred = chosen().every((i) => i.starred);
  return [
    ...(one ? [row?.folder ? 'open' : 'preview'] : []),
    'download',
    'share',
    starred ? 'unstar' : 'star',
    null,
    ...(one ? ['rename'] : []),
    'copy',
    'move',
    ...(one ? ['locate', 'detail'] : []),
    null,
    ['delete', actions().delete, 'trash', 'red'],
  ];
}
function top() {
  const trail =
    ui.page === 'all' && ui.crumbs.length
      ? `<div class="trail">${button('folder', pages().all, '', 'crumb', attr('id', '0'))}${ui.crumbs.map((i, n) => icon('right', 15) + (n === ui.crumbs.length - 1 ? `<h1 class="truncate" title="${h(i.name)}">${h(i.name)}</h1>` : button('folder', i.name, '', 'crumb', attr('id', i.fid)))).join('')}</div>`
      : `<h1 class="truncate">${h(pages()[ui.page])}${ui.page === 'search' ? `<span class="light-title">“${h(ui.search)}”</span>` : ''}</h1>`;
  return `<div class="heading">
  <div class="row title-wrap">${trail}<span id="total-label" class="muted"></span></div>
  <div class="row toolbar">
   ${ui.page === 'all' ? action('mkdir', 'outline') : ''}
   ${tool('reload', actions().reload, 'refresh')}
   ${!listOnly() ? `<div class="switch">${tool('view-list', t('列表视图', 'List view'), 'list', !gridMode() ? 'active' : '')}${tool('view-grid', t('网格视图', 'Grid view'), 'grid', gridMode() ? 'active' : '')}</div>` : ''}
  </div>
 </div>
 ${ui.page === 'trash' ? `<p class="quiet">${icon('info', 15)}${t('可将文件还原到原位置。保留期限以夸克网盘为准。', 'Restore items to their original location. Quark determines retention.')}</p>` : ''}
 <div class="file-tools">
  <div id="file-actions" class="row"></div>
  <div class="row controls">
   <label class="quick-search">${icon('filter', 16)}<input id="within" type="search" placeholder="${t('筛选当前列表', 'Filter this list')}" value="${h(ui.query)}" aria-label="${t('筛选当前列表', 'Filter this list')}"></label>
   ${tool('order', t('排序方式', 'Sort by'), 'sort')}
  </div>
 </div>`;
}
export function display() {
  observer?.disconnect();
  $('#main').className = 'file-page';
  $('#main').innerHTML =
    top() +
    `<section id="listing" class="${gridMode() ? 'tile-mode' : ''}"><div id="list-head" class="table-row"></div><div id="viewport" tabindex="0"><div id="virtual"></div></div></section>`;
  $('#within').oninput = (e) => {
    ui.query = e.currentTarget.value;
    refilter();
  };
  $('#viewport').onscroll = () => {
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(() => paint());
  };
  observer = new ResizeObserver(() => paint(true));
  observer.observe($('#viewport'));
  refilter();
}
function refilter(reset = true) {
  ui.visible = filtered(ui.items, ui.query, ui.filter, ui.order, ui.desc);
  const ids = new Set(ui.visible.map(keyOf));
  ui.chosen = new Set([...ui.chosen].filter((key) => ids.has(key)));
  if (reset) $('#viewport').scrollTop = 0;
  refreshSelection();
}
export function selectKey(key, ctrl = false, shift = false) {
  ui.chosen = selection(ui.visible.map(keyOf), ui.chosen, key, ui.anchor, ctrl, shift);
  if (!shift) ui.anchor = key;
  refreshSelection();
}
export function refreshSelection() {
  if (!$('#file-actions')) return;
  const n = ui.chosen.size;
  const label = $('#total-label');
  label.textContent = ui.loading ? '' : count(ui.visible.length) + (ui.more ? '+' : '');
  const selected = chosen();
  const id = selected[0];
  const all = n > 0 && n === ui.visible.length;
  const select = `<button type="button" class="select-btn" data-act="all-check" aria-label="${t('全选', 'Select all')}">${checked(all, n > 0 && !all)}</button>`;
  $('#file-actions').innerHTML = n
    ? `<button data-act="unselect" class="chosen-count">${icon('close', 15)}${t(`已选 ${n} 项`, `${n} selected`)}</button>
   ${
     ui.page === 'trash'
       ? action('restore', 'primary small')
       : ui.page === 'shares'
         ? (n === 1 ? action('link', 'outline small') : '') + action('revoke', 'small red')
         : action('download', 'primary small') +
           action('share', 'outline small') +
           tool(
             selected.every((i) => i.starred) ? 'unstar' : 'star',
             selected.every((i) => i.starred) ? actions().unstar : actions().star,
             'star',
             selected.every((i) => i.starred) ? 'gold' : '',
           ) +
           tool('move', actions().move, 'move', 'wide') +
           tool('copy', actions().copy, 'copy', 'wide') +
           tool('delete', actions().delete, 'trash', 'red-hover') +
           tool('more', actions().more)
   }
   <span class="selection-size muted">${!selected.some((i) => i.folder || !i.size) ? formatSize(selected.reduce((total, item) => total + item.size, 0)) : ''}</span>`
    : listOnly()
      ? `<span class="muted">${ui.page === 'shares' ? t('管理已创建的分享链接', 'Manage your shared links') : t('已删除的文件', 'Deleted items')}</span>`
      : Object.entries(categories())
          .map(([key, title]) =>
            button(
              'category',
              title,
              '',
              ui.filter === key ? 'chip active' : 'chip',
              attr('type', key),
            ),
          )
          .join('');
  $('#file-actions').classList.toggle('selected', !!n);
  const column = (k, title) =>
    `<button class="col-head" data-act="sort" data-key="${k}">${h(title)}${ui.order === k ? icon(ui.desc ? 'down' : 'up', 13) : ''}</button>`;
  $('#list-head').innerHTML =
    select +
    column('name', t('名称', 'Name')) +
    (gridMode()
      ? `<span class="muted">${t('全选', 'Select all')}</span>`
      : ui.page === 'shares'
        ? column('count', t('文件数', 'Files')) +
          column('created', t('创建时间', 'Created')) +
          column('expires', t('到期时间', 'Expires'))
        : `<span></span>${column('size', t('大小', 'Size'))}${column(ui.page === 'recent' ? 'created' : ui.page === 'trash' ? 'deleted' : 'updated', ui.page === 'recent' ? t('添加时间', 'Added') : ui.page === 'trash' ? t('删除时间', 'Deleted') : t('修改时间', 'Modified'))}`);
  $('#listing').classList.toggle('shares', ui.page === 'shares');
  $('#listing').classList.toggle('has-selected', !!n);
  paint(true);
}
function thumb(row) {
  if (
    ui.page === 'trash' ||
    category(row) !== 'image' ||
    !/\.(png|jpe?g|jfif|webp|gif)$/i.test(row.name)
  )
    return '';
  const uri = thumbs.get(row.fid);
  return uri ? `<img alt="" src="${h(uri)}">` : '';
}
function thumbnails(visible) {
  if (listOnly() || loading.size >= 3 || ui.loading) return;
  for (const i of visible) {
    if (loading.size >= 3) break;
    if (
      category(i) !== 'image' ||
      !/\.(png|jpe?g|jfif|webp|gif)$/i.test(i.name) ||
      loading.has(i.fid) ||
      thumbs.has(i.fid)
    )
      continue;
    loading.add(i.fid);
    const user = ui.config.active;
    call('thumbnail', { id: i.fid })
      .then((res) => {
        if (user === ui.config.active) thumbs.set(i.fid, res.src);
      })
      .catch(() => {
        if (user === ui.config.active) thumbs.set(i.fid, null);
      })
      .finally(() => {
        loading.delete(i.fid);
        if (thumbs.size > 500) thumbs.delete(thumbs.keys().next().value);
        if ($('#virtual')) paint(true);
      });
  }
}
function fileRow(i, pos, columns, stride) {
  const key = keyOf(i);
  const picked = ui.chosen.has(key);
  const share = ui.page === 'shares',
    trash = ui.page === 'trash';
  const data = attr('key', key);
  const star = i.starred ? `<span class="gold solid">${icon('star', 13)}</span>` : '';
  const tile = gridMode();
  const checkedBtn = `<button data-act="check" class="select-btn" aria-label="${h(i.name)}">${checked(picked)}</button>`;
  const preview = thumb(i);
  const picture = `<span class="picture">${share ? icon(i.protected ? 'lock' : 'link', 21) : preview || fileIcon(i, tile ? 60 : 34)}</span>`;
  const actionKey = share ? 'link' : trash ? 'restore' : i.folder ? 'folder' : 'preview';
  const label = `<button data-act="${actionKey}" class="item-name" ${attr('id', key)} title="${h(i.name)}">${h(i.name)}</button>`;
  const type = i.folder
    ? i.children
      ? count(i.children)
      : t('文件夹', 'Folder')
    : formatSize(i.size);
  if (tile) {
    return `<article class="tile ${picked ? 'picked' : ''}" ${data} style="top:${Math.floor(pos / columns) * stride}px;left:${((pos % columns) * 100) / columns}%;width:${100 / columns}%"><div>
   ${checkedBtn}${tool('more', actions().more, 'more', 'tile-more')}${picture}<div class="row">${label}${star}</div><small>${h(type)}</small></div></article>`;
  }
  const acts = share
    ? ''
    : `<span class="hover-actions">${trash ? tool('restore', actions().restore) : tool('download', actions().download) + tool('share', actions().share)}${tool('more', actions().more)}</span>`;
  return `<article class="table-row file-row ${picked ? 'picked' : ''}" ${data} style="top:${pos * stride}px">
   ${checkedBtn}<div class="filename">${picture}${label}${star}</div>
   ${
     share
       ? `<span class="size">${i.count || '—'}</span><span class="time">${dateLabel(i.created)}</span><span class="time">${i.expires ? dateLabel(i.expires) : t('永久', 'No expiry')}</span><div class="share-buttons">${tool('link', actions().link, 'copy') + tool('revoke', actions().revoke, 'close', 'red-hover')}</div>`
       : `${acts}<span class="size">${i.folder ? '—' : type}</span><span class="time">${dateLabel(ui.page === 'recent' ? i.created || i.updated : i.updated)}</span>`
   }
  </article>`;
}
function paint(force = false) {
  const vp = $('#viewport');
  const list = $('#virtual');
  if (!vp || !list) return;
  const tile = gridMode();
  const columns = tile ? Math.max(3, Math.floor(vp.clientWidth / 158)) : 1;
  const stride = tile ? 156 : 57;
  const { start, end, height } = visibleRange(
    ui.visible.length,
    vp.scrollTop,
    vp.clientHeight,
    stride,
    columns,
  );
  const key = `${start}.${end}.${columns}.${tile}`;
  if (!force && key === lastRange) return;
  lastRange = key;
  const loadMore = ui.more && !ui.query;
  const fallback = ui.loading
    ? spinner()
    : ui.loadingError
      ? empty('warning', errorMessage(ui.loadingError), '', action('reload', 'outline'))
      : empty(
          ui.page === 'trash'
            ? 'trash'
            : ui.page === 'favorites'
              ? 'star'
              : ui.page === 'shares'
                ? 'share'
                : ui.query || ui.page === 'search'
                  ? 'search'
                  : 'all',
          ui.query || ui.filter !== 'all' || ui.page === 'search'
            ? t('没有匹配的文件', 'No matches')
            : ui.page === 'trash'
              ? t('回收站是空的', 'Your trash is empty')
              : ui.page === 'favorites'
                ? t('还没有星标', 'No starred files')
                : ui.page === 'shares'
                  ? t('还没有分享', 'No shares yet')
                  : t('这里还没有文件', 'No files here'),
          ui.page === 'all' && !ui.query
            ? t('拖入文件或文件夹即可上传', 'Drop files and folders here to upload')
            : ui.page === 'favorites'
              ? t('给文件加星标，方便在这台电脑上查找。', 'Star items to find them on this device.')
              : '',
        );
  const items = ui.visible.slice(start, end);
  list.style.height = height ? `${height + (loadMore ? 52 : 0)}px` : '100%';
  list.innerHTML =
    (ui.visible.length
      ? items.map((item, n) => fileRow(item, n + start, columns, stride)).join('')
      : fallback) +
    (loadMore
      ? `<div class="load-more" style="top:${height}px">${button('load-more', t('加载更多', 'Load more'), 'down', 'outline', 'id="next-page"')}</div>`
      : '');
  if (ui.visible.length) thumbnails(items);
}
export function fileAction(cmd, el) {
  switch (cmd) {
    case 'sort':
      if (ui.order === el.dataset.key) ui.desc = !ui.desc;
      else {
        ui.order = el.dataset.key;
        ui.desc = ui.order !== 'name';
      }
      refilter();
      break;
    case 'order': {
      const keys = {
        name: t('名称', 'Name'),
        size: t('大小', 'Size'),
        updated: t('修改时间', 'Modified'),
        created: t('创建时间', 'Created'),
      };
      if (ui.page === 'shares') {
        delete keys.size;
        delete keys.updated;
        keys.expires = t('到期时间', 'Expires');
      }
      menu(
        el,
        Object.entries(keys).map(([key, text]) => [
          'sort',
          text,
          key === ui.order ? (ui.desc ? 'down' : 'up') : 'sort',
          '',
          attr('key', key),
        ]),
      );
      break;
    }
    case 'view-list':
    case 'view-grid':
      ui.grid = cmd === 'view-grid';
      localStorage.setItem('view', ui.grid ? 'grid' : 'list');
      display();
      break;
    case 'category':
      ui.filter = el.dataset.type;
      refilter();
      break;
    case 'check':
      selectKey(el.closest('article').dataset.key, true);
      break;
    case 'all-check':
      ui.chosen = ui.chosen.size === ui.visible.length ? new Set() : new Set(ui.visible.map(keyOf));
      refreshSelection();
      break;
    case 'unselect':
      ui.chosen.clear();
      refreshSelection();
      break;
    case 'more':
      menu(el, contextOptions(chosen()[0]));
      break;
    case 'load-more':
      if (!ui.loading) loadFiles(true);
      break;
    default:
      return false;
  }
  return true;
}
