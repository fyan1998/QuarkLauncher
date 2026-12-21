import { escapeHtml as h, clamp, inputShare, formatSize } from './model.js';
import { icon } from './icons.js';

export const $ = (s) => document.querySelector(s);
export const $$ = (s) => [...document.querySelectorAll(s)];
export const ui = {
  page: 'all',
  parent: '0',
  crumbs: [],
  items: [],
  visible: [],
  chosen: new Set(),
  anchor: '',
  config: null,
  prefs: { lang: 'zh', theme: 'system' },
  user: null,
  loaded: false,
  loading: false,
  filter: 'all',
  order: 'updated',
  desc: true,
  query: '',
  search: '',
  compact: false,
  grid: false,
  focus: '',
  recentPage: 1,
  more: false,
  revision: null,
  jobs: [],
  rows: [],
  expanded: new Set(),
  stats: { speed: 0, history: [], limit: 0 },
  kind: 'download',
  tab: 'all',
  sub: 'general',
  stack: [],
  forward: [],
  loadingError: '',
  clipboard: null,
  operation: '',
  dirtyProfile: false,
};
export const en = () => ui.prefs.lang === 'en';
export const t = (cn, english) => (en() ? english : cn);
export const count = (n) => t(`${n} 项`, `${n} ${n === 1 ? 'item' : 'items'}`);
export const profile = () => ui.config?.profiles.find((x) => x.id === ui.config.active);
export const pages = () => ({
  all: t('全部文件', 'All files'),
  recent: t('最近添加', 'Recently added'),
  favorites: t('星标收藏', 'Starred'),
  transfers: t('传输中心', 'Transfers'),
  shares: t('我的分享', 'My shares'),
  trash: t('回收站', 'Trash'),
  search: t('搜索结果', 'Search results'),
  settings: t('设置', 'Settings'),
  welcome: t('登录', 'Sign in'),
});
export const categories = () => ({
  all: t('全部', 'All'),
  folder: t('文件夹', 'Folders'),
  image: t('图片', 'Images'),
  video: t('视频', 'Videos'),
  audio: t('音频', 'Audio'),
  document: t('文档', 'Documents'),
  archive: t('压缩包', 'Archives'),
  other: t('其他', 'Other'),
});
export const actions = () => ({
  mkdir: t('新建文件夹', 'New folder'),
  saveShare: t('转存分享', 'Save shared files'),
  files: t('上传文件', 'Upload files'),
  directory: t('上传文件夹', 'Upload folder'),
  download: t('下载', 'Download'),
  share: t('分享', 'Share'),
  delete: t('移到回收站', 'Move to trash'),
  rename: t('重命名', 'Rename'),
  copy: t('复制到', 'Copy to'),
  move: t('移动到', 'Move to'),
  star: t('添加星标', 'Add star'),
  unstar: t('取消星标', 'Remove star'),
  detail: t('详细信息', 'Details'),
  restore: t('还原', 'Restore'),
  revoke: t('取消分享', 'Revoke share'),
  link: t('复制链接', 'Copy link'),
  preview: t('预览', 'Preview'),
  open: t('打开', 'Open'),
  locate: t('打开所在目录', 'Show in folder'),
  pause: t('暂停', 'Pause'),
  resume: t('继续', 'Resume'),
  retry: t('重试', 'Retry'),
  priority: t('优先传输', 'Prioritize'),
  remove: t('移除任务', 'Remove task'),
  clear: t('清除记录', 'Clear history'),
  takeover: t('接管任务', 'Import'),
  more: t('更多操作', 'More actions'),
  reload: t('刷新', 'Refresh'),
  settings: t('设置', 'Settings'),
});
export const symbols = {
  mkdir: 'folderAdd',
  saveShare: 'cloudadd',
  files: 'upload',
  directory: 'all',
  delete: 'trash',
  unstar: 'star',
  detail: 'info',
  revoke: 'close',
  preview: 'play',
  open: 'all',
  locate: 'all',
  resume: 'play',
  retry: 'refresh',
  remove: 'trash',
  clear: 'close',
  takeover: 'transfers',
  reload: 'refresh',
};
export function button(key, label = '', glyph = '', cls = '', args = '', title = '') {
  const hint = title || label;
  return `<button type="button" class="${cls}" data-act="${key}" ${hint ? `title="${h(hint)}" aria-label="${h(hint)}"` : ''} ${args}>${glyph ? icon(glyph) : ''}${label ? `<span>${h(label)}</span>` : ''}</button>`;
}
export const action = (key, cls = '', args = '', title = '') =>
  button(key, actions()[key], symbols[key] || key, cls, args, title);
export const tool = (key, title, glyph = key, cls = '', args = '') =>
  button(key, '', glyph, `tool ${cls}`, args, title);
export const busy = () => '<span class="spinner"></span>';
export const spinner = () =>
  `<div class="empty">${busy()}<span>${t('正在加载…', 'Loading…')}</span></div>`;
export function empty(glyph, title, subtitle = '', foot = '') {
  return `<div class="empty"><div class="empty-icon">${icon(glyph, 33)}</div><strong>${h(title)}</strong>${subtitle ? `<span>${h(subtitle)}</span>` : ''}${foot}</div>`;
}
export const attr = (key, val) => `data-${key}="${h(val)}"`;
export const checked = (yes, mixed = false) =>
  `<span class="check ${yes ? 'yes' : mixed ? 'part' : ''}" role="checkbox" aria-checked="${mixed ? 'mixed' : !!yes}">${yes ? icon('check', 13) : mixed ? icon('minus', 13) : ''}</span>`;
export const call = (cmd, args = {}) =>
  window.__TAURI__.core.invoke('rpc', { cmd, args: { ...args, account: ui.config?.active || '' } });
let timer;
export function toast(msg, problem = false) {
  if (!msg) return;
  const n = $('#notice');
  n.innerHTML = icon(problem ? 'warning' : 'check', 19) + `<span>${h(msg)}</span>`;
  n.className = problem ? 'negative' : '';
  n.hidden = false;
  clearTimeout(timer);
  timer = setTimeout(
    () => {
      n.hidden = true;
    },
    problem ? 6200 : 3200,
  );
}
export function errorMessage(error) {
  const key = String(error);
  const errors = {
    login: ['请先登录夸克网盘', 'Sign in to Quark first.'],
    expired: [
      '登录已过期，请重新登录。队列和断点会保留。',
      'Session expired. Sign in again to resume.',
    ],
    'login-open': ['请在登录窗口完成验证', 'Finish signing in in the new window.'],
    'account-changed': ['账号已切换，请刷新页面', 'Account changed. Refresh the view.'],
    'invalid-response': [
      '夸克返回了无法读取的内容，请刷新',
      'Unexpected response. Refresh and try again.',
    ],
    network: ['网络连接中断，请稍后重试', 'Connection lost. Try again later.'],
    'refresh-url': [
      '链接失效，请重试以获取新地址',
      'The download link expired. Retry for a new link.',
    ],
    busy: ['夸克服务繁忙，稍后再试', 'Quark is busy. Try again later.'],
    timeout: ['请求超时，请重试', 'Request timed out. Try again.'],
    cloud: [
      '夸克未能完成操作，请刷新后重试',
      'Quark could not complete this action. Refresh and retry.',
    ],
    uncertain: [
      '操作结果待确认，请刷新查看后再决定是否重试。',
      'Result unknown. Refresh before trying again.',
    ],
    selection: ['请选择要操作的项目', 'Select items first.'],
    'invalid-id': ['无效的文件标识，请刷新', 'Invalid file ID. Refresh the view.'],
    'invalid-name': [
      '文件名不能为空，不能含有斜杠或控制字符。',
      'Use a valid name without slashes or control characters.',
    ],
    'share-protection': [
      '分享可能已创建，但网盘未确认提取码。请立即在「我的分享」中核对，必要时取消分享。',
      'The share may exist without a confirmed passcode. Review My shares now and revoke it if needed.',
    ],
    'invalid-share': [
      '请输入有效的夸克分享链接和 4 位字母或数字提取码（如有）。',
      'Enter a Quark share link and, if needed, a four-character alphanumeric code.',
    ],
    'self-move': ['目标不能是原文件夹或其子目录', 'Choose a destination outside this folder.'],
    'no-space': [
      '磁盘空间不足，请清理空间或更换下载目录',
      'Not enough disk space. Choose another folder or free up space.',
    ],
    'need-cli': [
      '内置 kuake CLI 不可用，请重新安装 QuarkLauncher 后重试',
      'The bundled kuake CLI is unavailable. Reinstall QuarkLauncher and retry.',
    ],
    'need-gh': ['检查更新需要 GitHub CLI', 'Install GitHub CLI to check for updates.'],
    'github-auth': [
      '请先运行 gh auth login 并确认有仓库访问权限',
      'Sign in with gh auth login and verify repository access.',
    ],
    'queue-in-use': [
      '另一个实例正在保存队列，稍后再试',
      'Another instance is saving this queue. Try again shortly.',
    ],
    keyring: ['请解锁系统密钥环或重新网页登录', 'Unlock the system keyring or sign in again.'],
    cli: [
      '内置 kuake 未完成操作，请检查登录状态和文件权限',
      'The bundled kuake operation failed. Check sign-in and file permissions.',
    ],
    folder: ['无法访问该目录，请检查权限', 'Check the folder permissions.'],
    disk: [
      '写入磁盘失败，请检查可用空间和权限',
      'Could not write the file. Check space and permissions.',
    ],
    autostart: ['无法修改登录启动项', 'Could not update the startup entry.'],
    state: ['无法保存或读取本地状态', 'Could not read or save local data.'],
    'invalid-settings': ['参数超出范围，请检查下载设置', 'Check your transfer settings.'],
    symlink: ['为保护本地文件，已跳过符号链接', 'Symbolic links are excluded for safety.'],
    conflict: ['目标已存在，已保留原文件', 'A file already exists. It was left intact.'],
    'unsafe-url': [
      '下载地址不在可信的夸克 HTTPS 域名内',
      'The server URL is outside the allowed Quark HTTPS domains.',
    ],
    'preview-type': [
      '此格式暂不支持预览，可下载到本机查看。',
      'Download this file to view it on your computer.',
    ],
    'preview-size': ['图片超过 32 MB，请下载后查看。', 'Download images over 32 MiB to view them.'],
    player: [
      '当前系统不支持该媒体格式，或播放连接中断。',
      'The system lacks a codec or playback was interrupted.',
    ],
    range: [
      '服务器未正确返回指定范围，已停止写入。',
      'The server sent a different range. Download stopped.',
    ],
    checksum: [
      '文件校验未通过，已保留临时文件。请移除任务后重新下载。',
      'Checksum mismatch. Remove the task and download again.',
    ],
    'invalid-part': [
      '临时文件与断点不一致，请检查文件后重新添加任务。',
      'Checkpoint mismatch. Inspect the partial file before re-adding the job.',
    ],
    changed: ['源文件已变化，请重新添加任务', 'The file changed. Add the job again.'],
    'pause-first': [
      '请先暂停任务，等待写入完成',
      'Pause the job and wait for the disk writes to finish.',
    ],
    'scan-busy': ['正在整理上一次选择的文件，请稍候', 'Previous selection is still being scanned.'],
    'external-busy': [
      '请先停止旧下载，再等待 10 秒接管。原缓存会保留。',
      'Stop the old client and wait 10 seconds before importing.',
    ],
    'external-reserved': [
      '旧任务正在使用此路径，请在传输中心接管或更换下载目录。',
      'This folder belongs to an external download. Import it or change the destination.',
    ],
    'external-ambiguous': [
      '无法唯一匹配云端文件夹，请检查原目录',
      'Could not uniquely match the original cloud folder.',
    ],
    'sparse-part': [
      '旧分段文件仍在使用，无法安全接管',
      'An external sparse partial file cannot be safely imported.',
    ],
    grant: ['文件授权已过期，请重新选择', 'Select your files again.'],
    missing: ['找不到源文件，请刷新目录', 'Source file missing. Refresh the folder.'],
    refresh: ['文件可能已变化，请刷新', 'This file may have changed. Refresh the view.'],
    access: ['当前窗口没有操作权限', 'This window cannot access local commands.'],
    pagination: ['文件列表分页异常，请稍后刷新', 'Unexpected page results. Try refreshing.'],
  };
  if (key.startsWith('cloud:'))
    return t(
      `夸克返回错误 ${key.slice(6)}，请刷新后重试。`,
      `Quark error ${key.slice(6)}. Refresh and try again.`,
    );
  return (
    errors[key]?.[en() ? 1 : 0] ||
    t('操作未完成，请重试', 'Could not complete the action. Try again.')
  );
}
export function failure(error) {
  if (String(error) === 'cancelled') return;
  if (String(error) === 'expired') window.dispatchEvent(new Event('expired'));
  toast(errorMessage(error), true);
}
export function reportAdded(result) {
  const parts = [];
  if (result.added) parts.push(t(`已添加 ${result.added} 个任务`, `${result.added} tasks added`));
  if (result.duplicates)
    parts.push(t(`跳过 ${result.duplicates} 个重复项`, `${result.duplicates} duplicates skipped`));
  if (result.skipped)
    parts.push(
      t(`跳过 ${result.skipped} 个不支持的项目`, `${result.skipped} unsupported items skipped`),
    );
  if (!parts.length) parts.push(t('已处理空文件夹', 'Empty folders processed'));
  toast(parts.join(t('，', ', ')));
}
export function dismiss() {
  const pop = $('#pop');
  pop.hidden = true;
  pop.replaceChildren();
}
export function menu(anchor, choices, context = '') {
  const pop = $('#pop');
  dismiss();
  pop.dataset.context = context;
  pop.innerHTML = choices
    .map((option) => {
      if (!option) return '<hr>';
      const [key, label, glyph, cls = '', args = ''] = Array.isArray(option)
        ? option
        : [option, actions()[option], symbols[option] || option];
      return button(key, label, glyph, 'option ' + cls, args);
    })
    .join('');
  pop.hidden = false;
  const point = anchor?.getBoundingClientRect ? anchor.getBoundingClientRect() : anchor;
  const x = point?.left ?? point?.clientX ?? 12;
  const y = point?.bottom ?? point?.clientY ?? 12;
  pop.style.left = clamp(x, 8, innerWidth - pop.offsetWidth - 10) + 'px';
  pop.style.top = clamp(y + 5, 8, innerHeight - pop.offsetHeight - 10) + 'px';
  pop.querySelector('button')?.focus({ preventScroll: true });
}
let closeHandler = null;
export function hide() {
  const d = $('#dialog');
  if (d.open) d.close();
  d.replaceChildren();
  closeHandler?.();
  closeHandler = null;
}
export function modal(title, body, options = {}) {
  const d = $('#dialog');
  const {
    ok = t('确定', 'Confirm'),
    cancel = t('取消', 'Cancel'),
    danger = false,
    size = '',
    onSubmit,
    onClose,
    focus,
  } = options;
  dismiss();
  hide();
  d.className = size;
  d.innerHTML = `<form><header><h2>${h(title)}</h2>${tool('dismiss', t('关闭', 'Close'), 'close')}</header>
  <div class="modal-body">${body}</div><div class="form-error" role="alert" hidden></div>
  ${onSubmit ? `<footer><button type="button" data-act="dismiss" class="outline">${h(cancel)}</button><button class="${danger ? 'danger' : 'primary'}" type="submit">${h(ok)}</button></footer>` : ''}</form>`;
  closeHandler = onClose || null;
  const form = d.querySelector('form');
  form.onsubmit = async (event) => {
    event.preventDefault();
    if (!onSubmit || form.dataset.pending) return;
    const submit = form.querySelector('[type=submit]');
    const error = form.querySelector('.form-error');
    const data = new FormData(form);
    submit.disabled = true;
    error.hidden = true;
    form.dataset.pending = 'yes';
    try {
      const result = await onSubmit(data, form);
      if (form.isConnected && result !== false) hide();
    } catch (e) {
      if (form.isConnected) {
        error.textContent = errorMessage(e);
        error.hidden = false;
        if (e === 'expired') failure(e);
      } else failure(e);
    } finally {
      submit.disabled = false;
      delete form.dataset.pending;
    }
  };
  d.showModal();
  (focus
    ? d.querySelector(focus)
    : d.querySelector('input:not([type=hidden]),footer .outline')
  )?.focus();
  return form;
}
export function field(label, name, value = '', more = '') {
  return `<label class="field"><span>${h(label)}</span><input name="${h(name)}" value="${h(value)}" autocomplete="off" ${more}></label>`;
}
export function confirm(title, text, ok, onSubmit, danger = false) {
  modal(title, `<p class="message">${h(text)}</p>`, { ok, danger, onSubmit });
}
export function commonBar(label, detail) {
  return `<div class="heading"><div><h1>${h(label)}</h1>${detail ? `<span class="description">${h(detail)}</span>` : ''}</div>`;
}
export { h, icon, inputShare, formatSize };
