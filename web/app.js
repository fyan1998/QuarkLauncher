import {
  $,
  $$,
  ui,
  h,
  t,
  en,
  profile,
  pages,
  actions,
  icon,
  button,
  tool,
  attr,
  call,
  menu,
  dismiss,
  modal,
  hide,
  confirm,
  empty,
  spinner,
  errorMessage,
  failure,
  toast,
} from './ui.js';
import { formatSize, ratio } from './model.js';
import {
  isFilePage,
  chosen,
  chosenKeys,
  keyOf,
  resetFiles,
  loadFiles,
  selectKey,
  refreshSelection,
  contextOptions,
  fileAction,
} from './files.js';
import * as dialogs from './dialogs.js';
import {
  poll,
  renderTransfers,
  displayTransfers,
  updateBadge,
  transferAction,
} from './transfers.js';
import {
  applyTheme,
  accountCards,
  showNotice,
  displaySettings,
  saveSettings,
  shortcuts,
  chooseDestination,
  updateCheck,
} from './settings.js';

let pendingLogin = false;
const root = () => ({ page: 'all', parent: '0', search: '' });
const current = () => ({ page: ui.page, parent: ui.parent, search: ui.search });
const notFile = () => ['shares', 'trash'].includes(ui.page);
function updateNav() {
  $$('#sidebar [data-page]').forEach((el) =>
    el.classList.toggle('current', el.dataset.page === ui.page),
  );
  $('#back').disabled = !ui.stack.length;
  $('#forward').disabled = !ui.forward.length;
}
function accountBlock() {
  const user = profile();
  if (!user)
    return `<button class="user-button" data-act="login">${icon('user', 22)}${t('登录账号', 'Sign in')}</button>`;
  const percent = (ratio(user.used, user.total) * 100).toFixed(1);
  return `<div class="storage">
  <div class="row between"><span>${t('网盘空间', 'Storage')}</span><span>${percent}%</span></div>
  <div class="track"><i style="width:${percent}%"></i></div>
  <small>${formatSize(user.used, true)} / ${formatSize(user.total, true)}</small>
 </div>
 <button class="user-button" data-act="account"><span class="avatar">${h([...user.name][0])}</span>
 <span class="identity"><b>${h(user.name)}</b><small>${h({ SUPER_VIP: t('超级会员', 'Super VIP'), VIP: t('会员', 'VIP') }[user.member] || t('夸克账号', 'Quark account'))}</small></span>${icon('up', 16)}</button>`;
}
function chrome() {
  const nav = (key, glyph) =>
    `<button data-act="goto" data-page="${key}" title="${pages()[key]}">${icon(glyph, 19)}<span>${pages()[key]}</span>${key === 'transfers' ? '<b id="transfer-badge" hidden></b>' : ''}</button>`;
  const logged = !!ui.config.active;
  $('#shell').classList.toggle('compact', ui.compact);
  $('#shell').classList.toggle('signed-out', !logged);
  $('#sidebar').innerHTML =
    `<div class="brand"><img src="icon.svg" alt="" width="37" height="37"><div><strong>QuarkLauncher</strong><small>${t('夸克网盘 第三方工具', 'Third-party Quark tool')}</small></div></div>
  <button id="new" data-act="new" title="${t('新建', 'New')}" ${!logged ? 'disabled' : ''}>${icon('add', 19)}<span>${t('新建', 'New')}</span>${icon('down', 16)}</button>
  <nav>
  <div class="nav-group">${t('我的网盘', 'My drive')}</div>
  ${nav('all', 'all') + nav('recent', 'recent') + nav('favorites', 'star')}
  <div class="nav-group">${t('工具与服务', 'Tools & services')}</div>
  ${nav('transfers', 'transfers') + nav('shares', 'share') + nav('trash', 'trash')}
  </nav>
  <div class="sidebar-bottom">
   ${nav('settings', 'settings')}<div id="user-area">${accountBlock()}</div>
  </div>`;
  $('#bar').innerHTML = `${tool('sidebar', t('展开或收起侧栏', 'Toggle sidebar'), 'panel')}
   <div class="row history">${tool('back', t('后退', 'Back'), 'left', '', 'id="back"') + tool('forward', t('前进', 'Forward'), 'right', '', 'id="forward"')}</div>
   <label class="global-search">${icon('search', 19)}<input type="search" id="search" aria-label="${t('搜索', 'Search')}" autocomplete="off" maxlength="150" ${!logged ? 'disabled' : ''}><kbd>Ctrl K</kbd></label>
   <span class="bar-gap"></span><button id="mini-speed" data-act="goto" data-page="transfers" hidden></button>
   ${button('upload-menu', t('上传', 'Upload'), 'upload', 'primary', !logged ? 'disabled' : '')}`;
  const search = $('#search');
  const jobs = ui.page === 'transfers';
  search.placeholder = jobs
    ? t('搜索传输任务', 'Search transfers')
    : t('搜索整个网盘', 'Search your drive');
  search.value = jobs ? ui.query : ui.page === 'search' ? ui.search : '';
  search.oninput = () => {
    if (ui.page === 'transfers') {
      ui.query = search.value;
      renderTransfers();
    }
  };
  search.onkeydown = (event) => {
    if (event.key === 'Enter' && ui.page !== 'transfers') {
      event.preventDefault();
      const query = search.value.trim();
      if (query) navigate({ page: 'search', parent: '0', search: query });
      else navigate(root());
    }
  };
  search.onsearch = () => {
    if (!search.value && ui.page === 'search') navigate(root());
  };
  updateNav();
  updateBadge();
}
function navigate(where, push = true) {
  dismiss();
  if (typeof where === 'string') where = { page: where, parent: '0', search: '' };
  if (!ui.config.active && where.page !== 'settings' && where.page !== 'welcome') {
    showWelcome();
    return;
  }
  if (push && JSON.stringify(current()) !== JSON.stringify(where)) {
    ui.stack.push(current());
    if (ui.stack.length > 100) ui.stack.shift();
    ui.forward = [];
  }
  resetFiles();
  Object.assign(ui, where);
  ui.loadingError = '';
  ui.loading = false;
  ui.order = ['recent', 'shares'].includes(ui.page)
    ? 'created'
    : ui.page === 'trash'
      ? 'deleted'
      : 'updated';
  ui.desc = true;
  chrome();
  if (isFilePage()) loadFiles();
  else if (ui.page === 'transfers') displayTransfers();
  else if (ui.page === 'settings') displaySettings();
  else showWelcome();
}
function historyMove(forward = false) {
  const source = forward ? ui.forward : ui.stack,
    target = forward ? ui.stack : ui.forward;
  if (!source.length) return;
  target.push(current());
  navigate(source.pop(), false);
}
function showWelcome(problem = '') {
  ui.page = 'welcome';
  chrome();
  $('#main').className = 'welcome';
  $('#main').innerHTML =
    `<section><img src="icon.svg" width="64" height="64" alt=""><h1>${t('登录夸克网盘', 'Sign in to Quark Drive')}</h1>
 <p>${t('在夸克官方页面登录后，自动返回 QuarkLauncher。', 'Sign in on the official Quark page. You’ll return to QuarkLauncher automatically.')}</p>
 ${problem ? `<p class="red">${h(problem)}</p>` : ''}
 ${button('login', t('打开网页登录', 'Open web sign-in'), 'globe', 'primary large')}
 ${ui.config.cliSession ? button('connect', t('使用本机 kuake 会话', 'Use local kuake session'), 'user', 'outline large', attr('id', 'cli')) : ''}
 ${ui.config.profiles.length ? button('account', t('管理账号', 'Manage accounts'), '', 'ghost') : ''}
 <div class="welcome-disclosure">
 <small>${t('本工具由维护者无偿提供，仅在没有适用的官方 Ubuntu 客户端时供临时替代使用。登录前请确认已满足平台授权要求。', 'Free unofficial alternative only when no suitable Ubuntu client is available. Check platform permissions before connecting.')}</small>
 <div class="row">${button('notice', t('使用声明与风险提示', 'Notice and risks'), 'info', 'ghost small')}${button('official', t('使用官方网页版', 'Official web app'), 'open', 'ghost small')}</div></div></section>`;
}
function signedIn(info, restore = false) {
  ui.config = info;
  ui.prefs = info.settings;
  applyTheme();
  ui.stack = [];
  ui.forward = [];
  ui.expanded.clear();
  ui.jobs = [];
  ui.revision = null;
  ui.clipboard = null;
  ui.tab = 'all';
  ui.kind = 'download';
  ui.stats = { speed: 0, history: [], limit: 0 };
  hide();
  navigate(restore && ui.page === 'transfers' ? 'transfers' : root(), false);
  poll(true);
  if (profile()?.source === 'memory')
    toast(
      t(
        '系统密钥环不可用，会话仅在本次运行期间保留。',
        'Keyring unavailable. This session will last until you quit.',
      ),
      true,
    );
}
async function connect(id) {
  if (pendingLogin) return;
  pendingLogin = true;
  const previous = ui.config.active;
  try {
    if (id === 'web') toast(t('请在夸克官方页面完成登录', 'Sign in on the official Quark page'));
    const info = await call(id === 'web' ? 'web-login' : 'connect', { id });
    signedIn(info, previous === info.active);
  } catch (e) {
    if (e === 'cancelled') return;
    if (!previous) {
      hide();
      showWelcome(e === 'login' ? '' : errorMessage(e));
    } else failure(e);
  } finally {
    pendingLogin = false;
  }
}
function forget(id) {
  const p = ui.config.profiles.find((i) => i.id === id);
  if (!p) return;
  confirm(
    t('移除本机账号', 'Remove account'),
    t(
      `移除 “${p.name}” 的本机登录记录？系统密钥环中的对应会话会被移除。已下载文件、队列、外部 kuake 会话和云端文件均会保留。`,
      `Remove “${p.name}” and its stored web session from this device? Downloads, queued jobs, external CLI sessions and cloud files will be kept.`,
    ),
    t('移除账号', 'Remove account'),
    async () => {
      ui.config = await call('forget', { id });
      if (!ui.config.active) {
        ui.stack = [];
        ui.forward = [];
        ui.jobs = [];
        ui.revision = null;
        resetFiles();
        showWelcome();
      } else {
        chrome();
        if (ui.page === 'settings') displaySettings();
      }
    },
    true,
  );
}
async function refresh() {
  if (isFilePage()) await loadFiles();
  else if (ui.page === 'transfers') await poll(true);
  if (ui.config.active && ui.page !== 'transfers') {
    const id = ui.config.active;
    const data = await call('profile');
    if (id === ui.config.active && data.total) {
      Object.assign(profile(), data);
      $('#user-area').innerHTML = accountBlock();
    }
  }
}
function actionMenu(el, uploadOnly = false) {
  const entries = uploadOnly
    ? ['files', 'directory']
    : ['mkdir', 'files', 'directory', null, 'saveShare'];
  menu(el, entries);
}
async function handle(el) {
  const cmd = el.dataset.act;
  const article = el.closest('article.file-row,article.tile');
  if (
    article &&
    cmd !== 'check' &&
    cmd !== 'folder' &&
    cmd !== 'preview' &&
    !ui.chosen.has(article.dataset.key)
  ) {
    const point = el.getBoundingClientRect();
    selectKey(article.dataset.key);
    if (cmd === 'more') {
      menu(point, contextOptions(chosen()[0]));
      return;
    }
  }
  if (isFilePage() && fileAction(cmd, el)) return;
  if (
    cmd.startsWith('job-') ||
    ['expand', 'downloads', 'uploads', 'tab', 'pause-all', 'resume-all', 'clear-all'].includes(cmd)
  )
    return transferAction(cmd, el);
  const id = el.dataset.id;
  switch (cmd) {
    case 'dismiss':
      hide();
      break;
    case 'goto':
      if (el.dataset.page === 'settings') ui.sub = 'general';
      navigate(el.dataset.page);
      break;
    case 'login':
      await connect('web');
      break;
    case 'connect':
      await connect(id);
      break;
    case 'forget':
      forget(id);
      break;
    case 'account':
      modal(
        t('账号管理', 'Accounts'),
        accountCards() +
          `<div class="row account-tail">${button('account-settings', t('账号与更新', 'Accounts & updates'), 'settings', 'ghost') + button('quit', t('退出应用', 'Quit QuarkLauncher'), 'exit', 'ghost')}</div>`,
      );
      break;
    case 'quit':
      await call('quit');
      break;
    case 'sidebar':
      ui.compact = !ui.compact;
      localStorage.setItem('compact', ui.compact ? '1' : '0');
      $('#shell').classList.toggle('compact', ui.compact);
      break;
    case 'new':
      actionMenu(el);
      break;
    case 'upload-menu':
      actionMenu(el, true);
      break;
    case 'back':
      historyMove();
      break;
    case 'forward':
      historyMove(true);
      break;
    case 'reload':
      await refresh();
      break;
    case 'folder':
    case 'open':
      navigate({ page: 'all', parent: id || chosen()[0]?.fid || '0', search: '' });
      break;
    case 'locate': {
      const item = await call('detail', { id: chosen()[0].fid });
      navigate({ page: 'all', parent: item.parent || '0', search: '' });
      break;
    }
    case 'files':
    case 'directory':
      dialogs.uploadGrant(await call('pick', { kind: cmd }));
      break;
    case 'saveShare':
      dialogs.saveShare();
      break;
    case 'mkdir':
      dialogs.rename(true);
      break;
    case 'rename':
      dialogs.rename();
      break;
    case 'share':
      dialogs.share();
      break;
    case 'link':
      await dialogs.copyLink();
      break;
    case 'detail':
      await dialogs.detail();
      break;
    case 'download':
      await dialogs.download();
      break;
    case 'from-preview':
      hide();
      selectKey(id);
      await dialogs.download();
      break;
    case 'preview':
      await dialogs.preview(id ? ui.visible.find((i) => keyOf(i) === id) : undefined);
      break;
    case 'copy':
    case 'move':
      dialogs.chooseFolder(cmd);
      break;
    case 'delete':
    case 'restore':
    case 'revoke':
      dialogs.destructive(cmd);
      break;
    case 'star':
    case 'unstar':
      await dialogs.star(cmd === 'star');
      refreshSelection();
      break;
    case 'open-default':
      await call('open-default');
      break;
    case 'settings-tab':
      ui.sub = el.dataset.tab;
      displaySettings();
      break;
    case 'download-settings':
      ui.sub = 'downloads';
      navigate('settings');
      break;
    case 'account-settings':
      hide();
      ui.sub = 'account';
      navigate('settings');
      break;
    case 'save-settings':
      await saveSettings();
      break;
    case 'destination':
      await chooseDestination();
      break;
    case 'shortcuts':
      shortcuts();
      break;
    case 'notice':
      await showNotice();
      break;
    case 'terms':
    case 'official':
      await call(cmd);
      break;
    case 'repo':
    case 'releases':
      await call('github', { releases: cmd === 'releases' });
      break;
    case 'check-update':
      await updateCheck(true);
      break;
  }
}
function enter(item) {
  if (!item) return;
  if (ui.page === 'trash') dialogs.destructive('restore');
  else if (ui.page === 'shares') dialogs.copyLink().catch(failure);
  else if (item.folder) navigate({ page: 'all', parent: item.fid, search: '' });
  else dialogs.preview(item).catch(failure);
}
let lastHit = { key: '', time: 0 };
document.addEventListener('click', (event) => {
  const el = event.target.closest('[data-act]');
  const pop = $('#pop');
  if (!pop.hidden) dismiss();
  if (el) {
    if (!el.disabled) handle(el).catch(failure);
    return;
  }
  const row = event.target.closest('.file-row,.tile');
  if (row) {
    const key = row.dataset.key,
      now = performance.now();
    if (!event.shiftKey && !event.ctrlKey && lastHit.key === key && now - lastHit.time < 390) {
      lastHit.key = '';
      enter(ui.visible.find((i) => keyOf(i) === key));
      return;
    }
    lastHit = { key, time: now };
    selectKey(key, event.ctrlKey || event.metaKey, event.shiftKey);
  } else if (event.target.closest('#viewport')) {
    ui.chosen.clear();
    refreshSelection();
  }
});
document.addEventListener('contextmenu', (e) => {
  if (e.target.closest('input,textarea,pre,video,audio')) return;
  e.preventDefault();
  const row = e.target.closest('.file-row,.tile');
  if (row) {
    const key = row.dataset.key;
    if (!ui.chosen.has(key)) selectKey(key);
    menu(e, contextOptions(chosen()[0]));
  } else if (e.target.closest('#viewport') && ui.page === 'all') actionMenu(e);
});
document.addEventListener('keydown', (e) => {
  const key = e.key.toLowerCase(),
    mod = e.ctrlKey || e.metaKey;
  if (!$('#pop').hidden) {
    if (key === 'escape') {
      dismiss();
      e.preventDefault();
      return;
    }
    if (['arrowup', 'arrowdown'].includes(key)) {
      const items = $$('#pop button');
      const at = items.indexOf(document.activeElement);
      items[(at + (key === 'arrowup' ? -1 : 1) + items.length) % items.length]?.focus();
      e.preventDefault();
      return;
    }
  }
  if ($('#dialog').open) return;
  if (mod && key === 'k') {
    e.preventDefault();
    $('#search')?.select();
    return;
  }
  if (mod && key === 'f' && $('#within')) {
    e.preventDefault();
    $('#within').focus();
    return;
  }
  if (e.target.closest('input,select,textarea,[contenteditable]')) {
    if (key === 'escape') e.target.blur();
    return;
  }
  if (mod && key === ',') {
    e.preventDefault();
    navigate('settings');
    return;
  }
  if (e.altKey && (key === 'arrowleft' || key === 'arrowright')) {
    e.preventDefault();
    historyMove(key === 'arrowright');
    return;
  }
  if (key === 'f5' || (mod && key === 'r')) {
    e.preventDefault();
    refresh().catch(failure);
    return;
  }
  if (!isFilePage()) return;
  if (key === 'escape') {
    ui.chosen.clear();
    refreshSelection();
    return;
  }
  if (mod && key === 'a') {
    e.preventDefault();
    ui.chosen = new Set(ui.visible.map(keyOf));
    refreshSelection();
    return;
  }
  if (key === 'backspace') {
    e.preventDefault();
    historyMove();
    return;
  }
  if (key === 'enter' && ui.chosen.size === 1 && !e.target.closest('button')) {
    e.preventDefault();
    enter(chosen()[0]);
    return;
  }
  if (notFile()) return;
  if (mod && key === 'v' && ui.clipboard && ui.page === 'all') {
    e.preventDefault();
    dialogs.chooseFolder(ui.clipboard.action, ui.clipboard.ids);
    return;
  }
  if (mod && e.shiftKey && key === 'n' && ui.page === 'all') {
    e.preventDefault();
    dialogs.rename(true);
    return;
  }
  if (!ui.chosen.size) return;
  if (key === 'f2' && ui.chosen.size === 1) {
    e.preventDefault();
    dialogs.rename();
    return;
  }
  if (key === 'delete') {
    e.preventDefault();
    dialogs.destructive('delete');
    return;
  }
  if (mod && key === 'd') {
    e.preventDefault();
    dialogs.download().catch(failure);
    return;
  }
  if (mod && (key === 'x' || key === 'c')) {
    e.preventDefault();
    ui.clipboard = { ids: chosenKeys(), action: key === 'x' ? 'move' : 'copy' };
    toast(t('进入目标文件夹后按 Ctrl V 确认', 'Press Ctrl V in the destination folder to confirm'));
  }
});
$('#dialog').addEventListener('cancel', (e) => {
  e.preventDefault();
  hide();
});
window.addEventListener('expired', () => {
  if (!ui.config?.active || $('#login-expired')) return;
  const banner = document.createElement('div');
  banner.id = 'login-expired';
  banner.innerHTML = `<span>${h(errorMessage('expired'))}</span>${button('login', t('重新登录', 'Sign in'), 'user', 'outline small')}`;
  $('#bar').append(banner);
});
window.addEventListener('transfers', (e) => {
  ui.kind = e.detail;
  ui.tab = 'all';
  navigate('transfers');
  poll(true);
});
window.addEventListener('configure', chrome);
window.addEventListener('uploaded', () => {
  if (ui.page === 'all' && !ui.chosen.size && !$('#dialog').open) loadFiles();
});
async function start() {
  ui.grid = localStorage.getItem('view') === 'grid';
  ui.compact = localStorage.getItem('compact') === '1';
  ui.config = await call('boot');
  ui.prefs = ui.config.settings;
  applyTheme();
  chrome();
  $('#main').innerHTML = spinner();
  await window.__TAURI__.event.listen('upload-request', (event) =>
    dialogs.uploadGrant(event.payload),
  );
  await window.__TAURI__.event.listen('navigate', (e) => navigate(e.payload));
  setInterval(() => poll(), 1100);
  if (ui.prefs.updates) updateCheck(false);
  if (ui.config.active) signedIn(ui.config);
  else await connect('startup');
}
start().catch((e) => {
  $('#main').innerHTML = empty(
    'warning',
    errorMessage(e),
    t('请重新打开 QuarkLauncher', 'Reopen QuarkLauncher'),
  );
  console.error('Startup failed', String(e).slice(0, 100));
});
