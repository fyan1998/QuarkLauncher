import {
  $,
  ui,
  h,
  t,
  en,
  icon,
  count,
  attr,
  menu,
  button,
  tool,
  actions,
  call,
  confirm,
  empty,
  reportAdded,
  toast,
  failure,
  errorMessage,
} from './ui.js';
import {
  groups,
  matchesStatus,
  completed,
  inProgress,
  combined,
  ratio,
  formatSize,
  eta,
  visibleRange,
} from './model.js';
import { fileIcon } from './icons.js';

let inflight = false,
  observer,
  frame;
let filtered = [],
  index = new Map();
const rowHeight = 105;
const translated = () => ({
  queued: t('排队中', 'Queued'),
  running: ui.kind === 'upload' ? t('上传中', 'Uploading') : t('下载中', 'Downloading'),
  done: t('已完成', 'Done'),
  skipped: t('同名已跳过', 'Skipped'),
  failed: t('失败', 'Failed'),
  external: t('外部任务', 'External'),
  paused: t('已暂停', 'Paused'),
});
function trend(samples) {
  if (!samples.length) samples = [0];
  const values = [...Array(Math.max(0, 60 - samples.length)).fill(0), ...samples.slice(-60)];
  const max = Math.max(1, ...values) * 1.08;
  const line = values
    .map(
      (n, i) =>
        `${i ? 'L' : 'M'}${((i * 280) / 59).toFixed(1)},${(55 - (52 * n) / max).toFixed(1)}`,
    )
    .join(' ');
  return `<svg viewBox="0 0 280 60" aria-hidden="true" class="chart" preserveAspectRatio="none">
 <defs><linearGradient id="fade" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="currentColor" stop-opacity=".22"/><stop offset="1" stop-color="currentColor" stop-opacity=".02"/></linearGradient></defs>
 <path d="M0 15H280M0 35H280M0 55H280" opacity=".14" stroke="currentColor" stroke-dasharray="3 4"/>
 <path d="${line} V60H0Z" fill="url(#fade)"/><path d="${line}" stroke="currentColor" stroke-width="2" stroke-linejoin="round" fill="none"/></svg>`;
}
export function updateBadge() {
  const n = ui.jobs
    .filter(inProgress)
    .reduce((sum, j) => sum + (j.external ? Math.max(0, j.total - j.count) : 1), 0);
  const badge = $('#transfer-badge');
  if (badge) {
    badge.hidden = !n;
    badge.textContent = n > 999 ? '999+' : String(n);
  }
  const speed = $('#mini-speed');
  if (speed) {
    const current = ui.stats.speed || 0,
      scanning = ui.stats.scanning || 0;
    speed.hidden = !n && !scanning;
    speed.innerHTML =
      icon('transfers', 15) +
      h(
        scanning
          ? t(`已检查 ${scanning} 项`, `Scanning ${scanning}`)
          : current
            ? formatSize(current, true) + '/s'
            : t(`${n} 个传输任务`, `${n} active`),
      );
  }
}
export async function poll(refresh = false) {
  if (inflight || !ui.config?.active) return;
  inflight = true;
  const user = ui.config.active;
  try {
    const result = await call('jobs', { revision: refresh ? null : ui.revision });
    if (user !== ui.config?.active) return;
    const { jobs, changes, external, ...stats } = result;
    const previous = ui.jobs;
    if (jobs) {
      index = new Map(jobs.map((j) => [j.id, j]));
    } else for (const j of changes || []) index.set(j.id, j);
    ui.jobs = [...index.values(), ...(external || [])];
    if (previous.length && jobs) {
      const before = new Set(previous.filter((j) => !completed(j)).map((j) => j.id));
      if (jobs.some((j) => j.upload && completed(j) && before.has(j.id)))
        window.dispatchEvent(new Event('uploaded'));
      if (jobs.some((j) => j.status === 'failed' && j.error === 'expired' && before.has(j.id)))
        window.dispatchEvent(new Event('expired'));
    }
    ui.stats = stats;
    ui.revision = stats.revision;
    updateBadge();
    if (ui.page === 'transfers') renderTransfers();
  } catch (e) {
    if (refresh) failure(e);
  } finally {
    inflight = false;
  }
}
export function displayTransfers() {
  const main = $('#main');
  main.className = 'transfer-page';
  main.innerHTML = `<div class="heading"><div class="row"><h1>${t('传输中心', 'Transfers')}</h1><span class="live-dot">${t('实时', 'Live')}</span></div>
  <div class="row toolbar">${button('open-default', t('下载目录', 'Downloads folder'), 'all', 'outline')}${tool('reload', actions().reload, 'refresh')}</div></div>
  <div id="overview"></div><div id="directions" class="row"></div><div class="row" id="transfer-filter"></div>
  <div id="job-viewport" tabindex="0"><div id="job-items"></div></div>`;
  const vp = $('#job-viewport');
  vp.onscroll = () => {
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(drawRows);
  };
  observer?.disconnect();
  observer = new ResizeObserver(drawRows);
  observer.observe(vp);
  renderTransfers();
  poll();
}
export function renderTransfers() {
  if (!$('#job-viewport')) return;
  const raw = ui.jobs.filter((j) => Boolean(j.upload) === (ui.kind === 'upload'));
  const query = ui.query.trim().toLocaleLowerCase();
  const items = raw.filter(
    (j) =>
      !query ||
      j.name.toLocaleLowerCase().includes(query) ||
      j.title?.toLocaleLowerCase().includes(query),
  );
  const now = combined(raw.filter(inProgress));
  const speed =
    ui.stats.speed + ui.jobs.filter((j) => j.external).reduce((sum, j) => sum + j.speed, 0);
  const remaining = now.size - now.got;
  const mode = {
    auto: t('智能提速', 'Adaptive'),
    fast: t('极速', 'Fast'),
    balanced: t('均衡', 'Balanced'),
    manual: t('自定义', 'Manual'),
    limited: t('限速', 'Limited'),
  }[ui.prefs.mode];
  $('#overview').innerHTML =
    `<div class="metric speed"><small>${t('总传输速度', 'Total speed')}</small><strong>${h(formatSize(speed || 0, true))}<em>/s</em></strong></div>
 <div class="spark" title="${t('最近 60 秒', 'Last 60 seconds')}">${trend(ui.stats.history || [])}</div>
 <div class="metric"><small>${t('剩余数据', 'Remaining')}</small><b>${formatSize(remaining)}</b></div>
 <div class="metric"><small>${t('预计剩余', 'Time left')}</small><b>${eta(remaining / now.speed, en())}</b></div>
 <button class="speed-profile" data-act="download-settings">${icon('speed', 21)}<span>${ui.stats.throttled ? t('正在降速重试', 'Backing off') : mode}<small>${t(`当前上限 ${ui.stats.limit} 路`, `Up to ${ui.stats.limit} lanes`)}</small></span>${icon('right', 14)}</button>`;
  $('#directions').innerHTML = `<div class="switch large">
 ${button('downloads', t('下载到本机', 'Downloads'), 'download', ui.kind === 'download' ? 'active' : '')}
 ${button('uploads', t('上传到网盘', 'Uploads'), 'upload', ui.kind === 'upload' ? 'active' : '')}</div>
 <div class="row mass-actions">
 ${items.some((j) => inProgress(j) && !j.external) ? button('pause-all', t('全部暂停', 'Pause all'), 'pause', 'ghost small') : ''}
 ${items.some((j) => ['paused', 'failed'].includes(j.status)) ? button('resume-all', t('全部继续', 'Resume all'), 'play', 'ghost small') : ''}
 ${items.some((j) => completed(j) && !j.external) ? button('clear-all', t('清除已完成', 'Clear finished'), 'close', 'ghost small') : ''}
 </div>`;
  const tabs = {
    all: t('全部', 'All'),
    active: t('进行中', 'Active'),
    paused: t('已暂停', 'Paused'),
    failed: t('需要处理', 'Needs attention'),
    done: t('已完成', 'Done'),
  };
  $('#transfer-filter').innerHTML =
    Object.entries(tabs)
      .map(([k, label]) =>
        button(
          'tab',
          label + ' ' + items.filter((i) => matchesStatus(i, k)).length,
          '',
          ui.tab === k ? 'chip active' : 'chip',
          attr('tab', k),
        ),
      )
      .join('') +
    `<span class="muted">${ui.stats.scanning ? t(`正在扫描，已检查 ${ui.stats.scanning} 项`, `Scanning ${ui.stats.scanning}`) : query ? t(`筛选 “${h(query)}”`, `Filter “${h(query)}”`) : ''}</span>`;
  filtered = items;
  const weight = { running: 0, external: 0, failed: 1, queued: 2, paused: 3, done: 4, skipped: 4 };
  const sorted = items
    .filter((i) => matchesStatus(i, ui.tab))
    .sort(
      (a, b) => weight[a.status] - weight[b.status] || Number(!!b.priority) - Number(!!a.priority),
    );
  ui.rows = groups(sorted, ui.expanded);
  drawRows();
}
function row(j, n) {
  const pct = completed(j) ? 100 : ratio(j.got, j.size) * 100;
  const pctLabel =
    pct > 0 && pct < 0.1
      ? '<0.1%'
      : (pct >= 100 ? '100' : Math.min(99.9, pct).toFixed(1).replace('.0', '')) + '%';
  const target = j.upload ? j.remote : j.path;
  const status = translated()[j.status];
  const marker = j.external
    ? t('旧下载', 'External')
    : j.upload
      ? t('上传', 'Upload')
      : t('下载', 'Download');
  const descriptor =
    j.folder || j.external
      ? t(`${j.count}/${j.total} 个文件`, `${j.count}/${j.total} files`) +
        (j.previous
          ? t(` · 含 ${j.previous} 个已下载文件`, ` · ${j.previous} previously downloaded`)
          : '')
      : target;
  const problem = j.status === 'failed' && !j.folder ? errorMessage(j.error) : '';
  const command = j.external
    ? !completed(j)
      ? 'takeover'
      : ''
    : inProgress(j)
      ? 'pause'
      : j.status === 'paused'
        ? 'resume'
        : j.status === 'failed'
          ? 'retry'
          : '';
  const countLabel = j.lanes ? t(`${j.lanes} 路`, `${j.lanes} lanes`) : '';
  const speed = j.speed > 0 ? formatSize(j.speed, true) + '/s' : '';
  const expanded = ui.expanded.has(j.group);
  return `<article class="job ${j.status} ${j.nested ? 'nested' : ''}" data-job="${h(j.id)}" style="top:${n * rowHeight}px">
   <div class="job-symbol">${j.folder ? tool('expand', t('展开或收起', 'Toggle folder'), expanded ? 'down' : 'right') : ''}${fileIcon(j.external ? { folder: true } : j, 38)}</div>
   <div class="job-content">
    <div class="job-name">
      <div class="job-label">
       <div class="row">${j.priority ? icon('priority', 16) : ''}<button class="truncate" title="${h(j.name)}" data-act="${j.folder ? 'expand' : 'job-details'}">${h(j.name)}</button></div>
       <span class="truncate subtitle ${problem ? 'red' : ''}" title="${h(problem || descriptor)}">${h(problem || `${marker} · ${descriptor}`)}</span>
      </div>
      <div class="row job-actions">
       <span class="status"><i></i>${h(status)}</span>
       ${command ? button('job-' + command, actions()[command], '', 'job-button', j.external && j.busy ? 'disabled' : '') : ''}
       ${!j.external ? tool('job-more', actions().more, 'more') : ''}
      </div>
    </div>
    <div class="job-progress">
     <div class="track" role="progressbar" aria-valuenow="${pct.toFixed(1)}" aria-label="${h(j.name)}"><i style="width:${pct}%"></i></div>
     <b>${h(pctLabel)}</b><span>${formatSize(j.got)} / ${formatSize(j.size)}</span>
     ${speed ? `<span class="rate">${speed}</span><span class="job-eta">${eta((j.size - j.got) / j.speed, en())}</span>` : ''}
     ${countLabel ? `<span class="lane-count">${countLabel}</span>` : ''}
    </div>
   </div>
 </article>`;
}
function drawRows() {
  const wrap = $('#job-items'),
    vp = $('#job-viewport');
  if (!wrap || !vp || wrap.querySelector('button:active')) return;
  const { start, end, height } = visibleRange(
    ui.rows.length,
    vp.scrollTop,
    vp.clientHeight,
    rowHeight,
  );
  wrap.style.height = height ? height + 'px' : '100%';
  wrap.innerHTML = ui.rows.length
    ? ui.rows
        .slice(start, end)
        .map((j, n) => row(j, n + start))
        .join('')
    : empty(
        'transfers',
        t('没有符合条件的任务', 'No matching transfers'),
        ui.tab === 'all'
          ? t('在文件页选择文件，即可开始传输。', 'Select files in All files to start a transfer.')
          : '',
        button('goto', t('浏览网盘', 'Browse files'), 'all', 'outline', attr('page', 'all')),
      );
}
async function control(action, items) {
  const ids = items.map((j) => j.id);
  if (!ids.length) return;
  await call('control', { ids, action, confirm: true });
  await poll(true);
}
export async function transferAction(cmd, el) {
  const vp = $('#job-viewport');
  if (cmd === 'downloads' || cmd === 'uploads' || cmd === 'tab') {
    if (cmd === 'tab') ui.tab = el.dataset.tab;
    else {
      ui.kind = cmd === 'uploads' ? 'upload' : 'download';
      ui.tab = 'all';
    }
    vp.scrollTop = 0;
    renderTransfers();
    return;
  }
  if (cmd.endsWith('-all')) {
    const op = cmd.split('-')[0];
    const items = filtered.filter(
      (j) =>
        !j.external &&
        (op === 'clear'
          ? completed(j)
          : op === 'pause'
            ? inProgress(j)
            : ['paused', 'failed'].includes(j.status)),
    );
    if (op === 'clear')
      confirm(
        t('清除已完成记录', 'Clear finished transfers'),
        t(
          `将清除 ${items.length} 条记录。磁盘和网盘文件都会保留。`,
          `Clear ${items.length} records? Local and cloud files will be kept.`,
        ),
        t('清除', 'Clear'),
        () => control(op, items),
      );
    else await control(op, items);
    return;
  }
  const id = el.dataset.job || el.closest('[data-job]')?.dataset.job;
  const j = ui.rows.find((r) => r.id === id);
  if (!j) return;
  const items = j.children || [j];
  switch (cmd) {
    case 'expand':
      if (ui.expanded.has(j.group)) ui.expanded.delete(j.group);
      else ui.expanded.add(j.group);
      renderTransfers();
      break;
    case 'job-more': {
      const options = [
        ['job-details', actions().detail, 'info'],
        ['job-open', t('打开所在文件夹', 'Open local folder'), 'all'],
      ];
      if (!completed(j))
        options.push([
          'job-priority',
          j.priority ? t('取消优先', 'Normal priority') : actions().priority,
          'priority',
        ]);
      if (j.failed) options.push(['job-retry', t('重试失败项', 'Retry failed tasks'), 'refresh']);
      if (!items.some((i) => i.busy))
        options.push(
          completed(j)
            ? ['job-clear', actions().clear, 'close']
            : ['job-remove', actions().remove, 'trash', 'red'],
        );
      menu(
        el,
        options.map(([key, label, glyph, c]) => [key, label, glyph, c, attr('job', j.id)]),
      );
      break;
    }
    case 'job-open':
      await call('open-job', { id: items[0].id, group: Boolean(j.folder) });
      break;
    case 'job-details': {
      const { modal } = await import('./ui.js');
      modal(
        j.name,
        `<dl><dt>${t('状态', 'Status')}</dt><dd>${translated()[j.status]}</dd><dt>${t('大小', 'Size')}</dt><dd>${formatSize(j.size, true)}</dd>
    <dt>${t('本地路径', 'Local path')}</dt><dd>${h(j.path)}</dd>${j.remote ? `<dt>${t('网盘路径', 'Remote path')}</dt><dd>${h(j.remote)}</dd>` : ''}</dl>
    ${j.external && !completed(j) ? `<p class="message">${t('接管前先停止旧下载，等待 10 秒后再导入。原下载缓存会保留。', 'Stop the external client and wait 10 seconds before importing. Its cache is preserved.')}</p>` : ''}
    ${j.error ? `<p class="message red">${h(errorMessage(j.error))}</p>` : ''}`,
      );
      break;
    }
    case 'job-remove':
      confirm(
        t('移除未完成任务', 'Remove unfinished transfers'),
        t(
          '会删除所选任务的 QuarkLauncher 临时分段。已完成文件、上传源文件和旧客户端缓存均会保留。',
          'This deletes the selected QuarkLauncher partial files. Completed files, upload sources and external caches are preserved.',
        ),
        actions().remove,
        () => control('remove', items),
        true,
      );
      break;
    case 'job-takeover':
      confirm(
        t('接管外部下载', 'Import external transfers'),
        t(
          '请先停止旧任务并等待 10 秒。将核对文件标识、大小和断点首尾数据，复制可续传的缓存。',
          'Stop the old client and wait 10 seconds. This verifies file IDs, sizes and both ends of each cached prefix before copying.',
        ),
        t('核对并接管', 'Verify and import'),
        async () => {
          reportAdded(await call('takeover', { id: j.id, confirm: true }));
          await poll(true);
        },
      );
      break;
    case 'job-priority':
      await control(
        'priority',
        items.filter((i) => !!i.priority === !!j.priority && !completed(i)),
      );
      break;
    default:
      await control(cmd.slice(4), items);
  }
}
