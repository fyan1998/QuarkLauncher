import {
  $,
  $$,
  h,
  ui,
  icon,
  button,
  tool,
  call,
  t,
  en,
  modal,
  toast,
  attr,
  field,
  profile,
  errorMessage,
} from './ui.js';
import { formatSize } from './model.js';

const theme = matchMedia('(prefers-color-scheme: dark)');
export function applyTheme() {
  document.documentElement.dataset.theme =
    ui.prefs.theme === 'system' ? (theme.matches ? 'dark' : 'light') : ui.prefs.theme;
  document.documentElement.lang = en() ? 'en' : 'zh-CN';
  document.title = t(
    'QuarkLauncher · 非官方夸克网盘客户端',
    'QuarkLauncher · Unofficial Quark Drive client',
  );
}
theme.addEventListener('change', applyTheme);
const title = (key, name, desc = '') =>
  `<div class="setting-title">${icon(key, 20)}<div><h2>${h(name)}</h2>${desc ? `<p>${h(desc)}</p>` : ''}</div></div>`;
const group = (name, description, control) =>
  `<div class="setting-line"><div><b>${h(name)}</b>${description ? `<p>${h(description)}</p>` : ''}</div>${control}</div>`;
const toggle = (key, name, help = '') =>
  group(
    name,
    help,
    `<label class="toggle"><input type="checkbox" name="${key}" aria-label="${h(name)}" ${ui.prefs[key] ? 'checked' : ''}><i></i></label>`,
  );
const options = (key, list) =>
  `<select name="${key}" aria-label="${h(key)}">${list.map(([v, n]) => `<option value="${v}" ${ui.prefs[key] === v ? 'selected' : ''}>${h(n)}</option>`).join('')}</select>`;
const noticeRow = () =>
  group(
    t('使用声明与风险提示', 'Notice and risks'),
    t(
      '无偿提供，仅在缺少适用的官方 Ubuntu 客户端时作为替代。请先核对平台授权要求。',
      'Free of charge, only when a suitable official Ubuntu client is unavailable. Check platform permissions.',
    ),
    button('notice', t('阅读声明', 'Read notice'), 'info', 'outline small'),
  );
export async function showNotice() {
  const text = await call('notice', { lang: ui.prefs.lang });
  const [heading, ...parts] = text.split('\n---\n')[0].trim().split(/\n\n+/);
  const body = parts
    .map((part) => (part.startsWith('## ') ? `<h3>${h(part.slice(3))}</h3>` : `<p>${h(part)}</p>`))
    .join('');
  const refs =
    button('terms', t('夸克网盘服务协议', 'Quark Drive terms'), 'open', 'outline small') +
    button('official', t('官方网页版', 'Official web app'), 'open', 'ghost small');
  modal(
    heading.replace(/^# /, ''),
    `<article tabindex="0">${body}</article><div class="row">${refs}</div>`,
    { size: 'usage-notice', focus: 'article' },
  );
}
function general() {
  return `<section class="settings-panel">${title('settings', t('外观与语言', 'Appearance & language'))}
 ${group(
   t('主题', 'Theme'),
   '',
   options('theme', [
     ['system', t('跟随系统', 'System')],
     ['light', t('浅色', 'Light')],
     ['dark', t('深色', 'Dark')],
   ]),
 )}
 ${group(
   t('显示语言', 'Language'),
   '',
   options('lang', [
     ['zh', '简体中文'],
     ['en', 'English'],
   ]),
 )}</section>
 <section class="settings-panel">${title('panel', t('桌面行为', 'Desktop'))}
 ${toggle('tray', t('关闭窗口时留在托盘', 'Keep running in the tray'), t('下载会继续。使用托盘菜单或重新打开应用可返回窗口。', 'Transfers continue until you quit from the tray or the app menu.'))}
 ${toggle('autostart', t('登录系统后自动启动', 'Launch at login'), t('自动恢复上次未暂停的任务。', 'Resume jobs that were active at the last exit.'))}
 ${toggle('notify', t('传输完成时通知', 'Notify when transfers finish'), t('通知中仅显示数量，不显示文件名。', 'Notifications include counts only.'))}</section>
 <section class="settings-panel">${title('keyboard', t('快捷键', 'Keyboard'))}
 ${group(t('键盘操作', 'Keyboard shortcuts'), t('支持多选、快捷搜索和文件操作。', 'Navigate, search and manage files.'), button('shortcuts', t('查看快捷键', 'View shortcuts'), 'keyboard', 'outline small'))}</section>
 <section class="settings-panel">${noticeRow()}</section>`;
}
function downloads() {
  const modes = [
    ['auto', t('智能', 'Adaptive'), t('动态调整并发', 'Tune at runtime')],
    ['fast', t('极速', 'Fast'), t('优先吞吐量', 'High throughput')],
    ['balanced', t('均衡', 'Balanced'), t('减少连接数', 'Fewer connections')],
    ['limited', t('限速', 'Limited'), t('限制下载速度', 'Set a speed cap')],
    ['manual', t('自定义', 'Manual'), t('手动指定参数', 'Choose settings')],
  ];
  const number = (label, key, min, max, suffix = '') =>
    `<label class="numeric"><span>${h(label)}</span><div><input type="number" min="${min}" max="${max}" value="${ui.prefs[key]}" name="${key}" required><small>${suffix || `${min} – ${max}`}</small></div></label>`;
  return `<section class="settings-panel">${title('all', t('下载目录', 'Download folder'))}
 <div class="row dest">${icon('all', 19)}<span id="dest-path" class="truncate" title="${h(ui.prefs.folder)}">${h(ui.prefs.folder)}</span>${button('destination', t('更改', 'Change'), '', 'outline small')}</div>
 <small id="free">${t('可用空间', 'Free space')} ${formatSize(ui.config.space, true)}</small></section>
 <section class="settings-panel">${title('speed', t('下载策略', 'Download strategy'), t('智能模式使用真实传输速度判断是否增加连接。遇到限流时，所有模式都会退让。', 'Adaptive mode compares actual throughput. All modes back off when Quark is busy.'))}
 <div class="modes">${modes.map(([key, label, hint]) => `<label><input type="radio" name="mode" value="${key}" ${ui.prefs.mode === key ? 'checked' : ''}><span><b>${label}</b><small>${hint}</small></span></label>`).join('')}</div>
 <div class="parameters">
 ${number(t('同时传输文件数', 'Parallel files'), 'files', 1, 16)}
 ${number(t('单文件最大连接数', 'Lanes per file'), 'lanes', 1, 32)}
 ${number(t('总连接上限', 'Total connections'), 'ceiling', 1, 32)}
 <label class="numeric"><span>${t('分段大小', 'Block size')}</span>${options(
   'block',
   [1, 2, 4, 8, 16, 32].map((n) => [n, n + ' MiB']),
 )}</label>
 ${number(t('下载限速', 'Download speed cap'), 'speedLimit', 64, 1024000, 'KiB/s')}
 </div><p id="mode-help" class="muted"></p>
 </section>
 <section class="settings-panel">${title('restore', t('断点与文件保护', 'Resume and file protection'))}
 <p>${t('自动保存已写入的分段。重启后继续未暂停的任务，跳过本地同名文件。分段大小只影响新任务。', 'Committed ranges survive restarts. Paused tasks remain paused. Existing files are kept. Block size applies to new tasks.')}</p></section>`;
}
export function shortcuts() {
  const rows = [
    ['Ctrl K', t('搜索整个网盘', 'Search drive')],
    ['Ctrl F', t('筛选当前列表', 'Filter list')],
    ['Ctrl A', t('全选', 'Select all')],
    ['Ctrl Shift N', t('新建文件夹', 'New folder')],
    ['Ctrl D', t('下载所选文件', 'Download selected')],
    ['Ctrl C / X / V', t('复制、剪切、粘贴到当前目录', 'Copy, cut, paste to this folder')],
    ['F2', t('重命名', 'Rename')],
    ['Delete', t('移到回收站（需确认）', 'Move to trash (confirm)')],
    ['F5', t('刷新', 'Refresh')],
    ['Enter', t('打开或预览', 'Open or preview')],
    ['Alt ← / →', t('后退或前进', 'Back or forward')],
    ['Ctrl ,', t('设置', 'Settings')],
    ['Esc', t('关闭弹窗或清除选择', 'Close popup or clear selection')],
  ];
  modal(
    t('键盘快捷键', 'Keyboard shortcuts'),
    `<div class="shortcuts">${rows.map(([key, label]) => `<div><span>${label}</span><kbd>${key}</kbd></div>`).join('')}</div>`,
  );
}
export function accountCards() {
  const users = ui.config.profiles;
  return `<div class="accounts">${users
    .map(
      (
        p,
      ) => `<div class="account-row"><div class="avatar">${h([...p.name][0] || 'Q')}</div><div class="identity">
 <b>${h(p.name)}</b><small>${p.source === 'keyring' ? t('系统密钥环', 'System keyring') : p.source === 'cli' ? t('本机 kuake 会话', 'Local kuake session') : t('仅本次使用', 'Session only')}</small></div>
 ${p.id === ui.config.active ? `<span class="mini-label">${t('当前账号', 'Current')}</span>` : button('connect', p.saved ? t('切换', 'Switch') : t('登录', 'Sign in'), '', 'outline small', attr('id', p.saved ? p.id : 'web'))}
 ${tool('forget', p.id === ui.config.active ? t('退出登录', 'Sign out') : t('移除账号', 'Remove account'), 'exit', 'red-hover', attr('id', p.id))}</div>`,
    )
    .join('')}
 <div class="row account-tools">${button('login', t('网页登录', 'Web sign-in'), 'add', 'primary small')}
 ${ui.config.cliSession ? button('connect', t('使用已有 kuake 会话', 'Use existing kuake session'), 'user', 'outline small', attr('id', 'cli')) : ''}</div></div>`;
}
function account() {
  return `<section class="settings-panel">${title('user', t('账号管理', 'Accounts'), t('每个账号的星标和传输队列独立保存。切换时会先保存当前进度。', 'Each account has its own favorites and transfer queue. Switching saves current progress.'))}
 ${accountCards()}</section>
 <section class="settings-panel">${title('globe', t('关于与更新', 'About & updates'))}
 ${group(`QuarkLauncher v${ui.config.version}`, t('非官方夸克网盘客户端 · MIT 许可', 'Unofficial Quark Drive client · MIT'), button('repo', 'GitHub', 'open', 'outline small'))}
 ${noticeRow()}
 ${group(`kuake CLI ${ui.config.cliVersion} · AGPL-3.0`, ui.config.cli ? t('上传和兼容取链时，会将当前会话传给内置的 kuake 子进程。', 'Uploads and fallback link requests pass your session to the bundled kuake process.') : t('内置组件缺失或校验失败，请重新安装 QuarkLauncher。', 'The bundled helper is missing or invalid. Reinstall QuarkLauncher.'), `<span class="mini-label" id="kuake-status">${ui.config.cli ? t('已内置', 'Bundled') : t('不可用', 'Unavailable')}</span>`)}
 ${toggle('updates', t('启动时检查新版本', 'Check for updates at launch'), t('通过已登录的 GitHub CLI 查询正式版本，不会自动安装。', 'Check published releases through your signed-in GitHub CLI. No automatic installation.'))}
 ${group(t('版本检查', 'Release status'), ui.config.repository, button('check-update', t('检查更新', 'Check now'), 'refresh', 'outline small'))}
 <div id="update-result" hidden></div></section>`;
}
let draftFolder = '';
export function displaySettings() {
  const main = $('#main');
  main.className = 'settings-page';
  const tabs = [
    ['general', t('通用', 'General')],
    ['downloads', t('传输设置', 'Transfers')],
    ['account', t('账号与更新', 'Accounts & updates')],
  ];
  const content =
    ui.sub === 'general' ? general() : ui.sub === 'downloads' ? downloads() : account();
  draftFolder = ui.prefs.folder;
  main.innerHTML = `<div class="heading"><h1>${t('设置', 'Settings')}</h1>${button('save-settings', t('保存更改', 'Save changes'), 'check', 'primary')}</div>
 <div class="settings-tabs">${tabs.map(([key, label]) => button('settings-tab', label, '', key === ui.sub ? 'active' : '', attr('tab', key))).join('')}</div>
 <form id="settings-form">${content}</form>`;
  const form = $('#settings-form');
  form.onsubmit = (e) => e.preventDefault();
  if (ui.sub === 'downloads') {
    const change = () => {
      const mode = form.elements.mode.value;
      const preset = ['balanced', 'fast'].includes(mode);
      const slots = { fast: [8, 16], balanced: [4, 4] }[mode] || [ui.prefs.files, ui.prefs.lanes];
      ['files', 'lanes'].forEach((key, i) => {
        const input = form.elements[key];
        if (preset || input.disabled) input.value = slots[i];
        input.disabled = preset;
      });
      form.elements.speedLimit.closest('label').hidden = mode !== 'limited';
      form.elements.speedLimit.disabled = mode !== 'limited';
      $('#mode-help').textContent = preset
        ? t(
            `当前预设最多 ${mode === 'fast' ? 32 : 12} 路连接，也受总连接上限约束。`,
            `Up to ${mode === 'fast' ? 32 : 12} connections, subject to the total limit.`,
          )
        : mode === 'limited'
          ? t(
              '限速对所有下载合计生效。每秒 1024 KiB 约为 1 MiB。',
              'The speed limit applies across all downloads. 1024 KiB/s equals 1 MiB/s.',
            )
          : t(
              '总连接数由正在传输的文件共享。',
              'All active files share the total connection limit.',
            );
    };
    form.onchange = (e) => {
      if (e.target.name === 'mode') change();
    };
    change();
  }
}
export async function chooseDestination() {
  const data = await call('destination');
  draftFolder = data.folder;
  if (!$('#dest-path')) return;
  $('#dest-path').title = data.folder;
  $('#dest-path').textContent = data.folder;
  $('#free').textContent = t('可用空间', 'Free space') + ' ' + formatSize(data.space, true);
}
export async function saveSettings() {
  const form = $('#settings-form');
  if (!form.reportValidity()) return;
  const settings = { ...ui.prefs, folder: draftFolder };
  for (const el of form.querySelectorAll('[name]')) {
    if (el.disabled || (el.type === 'radio' && !el.checked)) continue;
    settings[el.name] =
      el.type === 'checkbox'
        ? el.checked
        : typeof settings[el.name] === 'number'
          ? Number(el.value)
          : el.value;
  }
  const info = await call('settings', { settings });
  ui.config = info;
  ui.prefs = info.settings;
  applyTheme();
  window.dispatchEvent(new Event('configure'));
  displaySettings();
  toast(t('设置已保存', 'Settings saved'));
}
export async function updateCheck(manual) {
  const box = $('#update-result');
  if (box) box.hidden = false;
  if (box) box.textContent = t('正在检查…', 'Checking…');
  try {
    const data = await call('updates');
    const message = data.available
      ? t(`发现新版本 v${data.version}`, `Version ${data.version} available`)
      : data.version
        ? t('正在使用最新版本', 'You are up to date')
        : t('仓库暂无正式版本', 'No stable releases published yet.');
    if (manual && box)
      box.innerHTML =
        h(message) +
        (data.available
          ? button('releases', t('查看版本', 'View releases'), 'open', 'outline small')
          : '');
    else if (data.available) toast(message);
  } catch (e) {
    if (manual && box) box.textContent = errorMessage(e);
  }
}
