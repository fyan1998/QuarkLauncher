import {
  $,
  $$,
  ui,
  t,
  attr,
  icon,
  h,
  button,
  action,
  actions,
  count,
  field,
  modal,
  hide,
  confirm,
  call,
  toast,
  errorMessage,
  failure,
  reportAdded,
  inputShare,
  busy,
} from './ui.js';
import { category, formatSize, dateLabel } from './model.js';
import { chosen, chosenKeys, loadFiles } from './files.js';
import { fileIcon } from './icons.js';

const updated = (message) => {
  toast(message || t('操作成功', 'Done'));
  ui.dirtyProfile = true;
  loadFiles();
};
const slot = () => (ui.page === 'all' ? ui.parent : '0');
const slotName = () =>
  ui.page === 'all' && ui.crumbs.length ? ui.crumbs.at(-1).name : t('全部文件', 'All files');
function validName(name) {
  if (!name?.trim() || /[/\\\u0000-\u001F]/.test(name) || ['.', '..'].includes(name))
    throw 'invalid-name';
  return name;
}
export function rename(create = false) {
  const item = chosen()[0];
  const value = create ? t('新建文件夹', 'New folder') : item?.name;
  if (!value) return;
  const form = modal(
    create ? actions().mkdir : actions().rename,
    field(t('名称', 'Name'), 'name', value, 'required maxlength="255"'),
    {
      ok: create ? t('创建', 'Create') : t('保存', 'Save'),
      onSubmit: async (data) => {
        const name = validName(data.get('name'));
        if (!create && value === name) return;
        await call(create ? 'mkdir' : 'rename', {
          ids: create ? [] : [item.fid],
          name,
          dest: slot(),
        });
        updated(create ? t('文件夹已创建', 'Folder created') : t('已重命名', 'Renamed'));
      },
    },
  );
  const input = form.elements.name;
  const dot = !create && !item.folder ? value.lastIndexOf('.') : -1;
  input.setSelectionRange(0, dot > 0 ? dot : value.length);
}
function describe(items) {
  return items.length === 1 ? `“${items[0].name}”` : count(items.length);
}
export function destructive(cmd) {
  const items = chosen(),
    ids = chosenKeys();
  if (!ids.length) return;
  const subject = describe(items);
  const detail =
    cmd === 'delete'
      ? t(
          `将 ${subject} 移到夸克网盘回收站？可在保留期内还原。本地已下载的文件不受影响。`,
          `Move ${subject} to Quark Trash? You can restore it during the retention period. Local files are unaffected.`,
        )
      : cmd === 'restore'
        ? t(`将 ${subject} 还原到原来的位置？`, `Restore ${subject} to the original location?`)
        : t(
            `取消 ${subject} 的分享？原有链接将立即失效。`,
            `Revoke the link for ${subject}? Others will lose access.`,
          );
  confirm(
    actions()[cmd],
    detail,
    actions()[cmd],
    async () => {
      await call(cmd, { ids, confirm: true });
      updated(
        cmd === 'delete'
          ? t('已移到回收站', 'Moved to trash')
          : cmd === 'restore'
            ? t('已还原', 'Restored')
            : t('已取消分享', 'Share revoked'),
      );
    },
    cmd !== 'restore',
  );
}
export async function star(enabled) {
  const ids = chosenKeys();
  if (!ids.length) return;
  await call('star', { ids, enabled });
  if (ui.page === 'favorites') {
    loadFiles();
    return;
  }
  for (const row of ui.items) if (ui.chosen.has(row.fid)) row.starred = enabled;
  toast(
    enabled ? t('已添加到本机星标', 'Starred on this device') : t('已取消星标', 'Star removed'),
  );
}
export function chooseFolder(cmd, ids = chosenKeys(), extra = null) {
  let target = '',
    seq = 0;
  const selected = new Set(ids);
  const form = modal(
    actions()[cmd],
    `${extra || ''}<div class="form-label">${t('选择目标文件夹', 'Choose destination')}</div><div id="folder-picker"><div id="pick-nav"></div><div id="pick-list"></div></div>`,
    {
      size: 'picker-dialog',
      ok:
        cmd === 'saveShare'
          ? t('转存到这里', 'Save here')
          : cmd === 'copy'
            ? t('复制到这里', 'Copy here')
            : t('移动到这里', 'Move here'),
      onSubmit: async (data) => {
        if (!target) throw 'selection';
        if (cmd === 'saveShare') {
          const parsed = inputShare(data.get('link'));
          if (!parsed.link) throw 'invalid-share';
          await call('save-share', {
            link: parsed.link,
            code: data.get('code').trim() || parsed.code,
            dest: target,
          });
          updated(t('已转存到网盘', 'Saved to your drive'));
        } else {
          await call(cmd, { ids, dest: target });
          ui.clipboard = null;
          updated(cmd === 'copy' ? t('已完成复制', 'Copied') : t('已完成移动', 'Moved'));
        }
      },
    },
  );
  const nav = form.querySelector('#pick-nav'),
    list = form.querySelector('#pick-list'),
    submit = form.querySelector('[type=submit]');
  const load = async (id) => {
    const n = ++seq;
    target = '';
    submit.disabled = true;
    list.innerHTML = busy();
    try {
      const { items, crumbs } = await call('list', { id });
      if (n !== seq || !form.isConnected) return;
      target = id;
      const path = [{ fid: '0', name: t('全部文件', 'All files') }, ...crumbs];
      nav.innerHTML = path
        .map(
          (c, k) =>
            `${k ? icon('right', 14) : ''}<button type="button" data-pick="${h(c.fid)}">${h(c.name)}</button>`,
        )
        .join('');
      nav.scrollLeft = nav.scrollWidth;
      const rows = items.filter((i) => i.folder);
      list.innerHTML =
        rows
          .map(
            (i) =>
              `<button type="button" data-pick="${h(i.fid)}" ${selected.has(i.fid) ? 'disabled' : ''}>${fileIcon(i, 28)}<span class="truncate">${h(i.name)}</span>${icon('right', 16)}</button>`,
          )
          .join('') || `<span class="muted">${t('没有子文件夹', 'No subfolders')}</span>`;
      list.scrollTop = 0;
      submit.disabled = selected.has(id);
    } catch (e) {
      list.textContent = errorMessage(e);
      if (id !== '0')
        nav.innerHTML = `<button type="button" data-pick="0">${t('返回根目录', 'Back to root')}</button>`;
    }
  };
  form.addEventListener('click', (e) => {
    const el = e.target.closest('[data-pick]');
    if (el) load(el.dataset.pick);
  });
  if (cmd === 'saveShare')
    form.elements.link.addEventListener('input', (e) => {
      const { code } = inputShare(e.target.value);
      if (code) form.elements.code.value = code;
    });
  load(cmd === 'saveShare' ? slot() : '0');
}
export function saveShare() {
  chooseFolder(
    'saveShare',
    [],
    field(
      t('夸克分享链接', 'Quark share link'),
      'link',
      '',
      'required placeholder="https://pan.quark.cn/s/…"',
    ) +
      field(
        t('提取码（可选）', 'Passcode (optional)'),
        'code',
        '',
        'maxlength="4" pattern="[a-zA-Z0-9]{4}"',
      ),
  );
}
function showLink(data) {
  const text = data.url + (data.code ? t(` 提取码 ${data.code}`, ` Passcode ${data.code}`) : '');
  modal(
    t('分享链接', 'Share link'),
    `<div class="share-result">${icon('link', 32)}<p>${h(data.url)}</p>${data.code ? `<strong>${t('提取码', 'Passcode')} ${h(data.code)}</strong>` : ''}</div>`,
    {
      ok: t('复制链接', 'Copy link'),
      cancel: t('关闭', 'Close'),
      onSubmit: async () => {
        await call('clipboard', { text });
        toast(t('分享信息已复制', 'Link copied'));
      },
    },
  );
}
export function share() {
  const items = chosen(),
    ids = chosenKeys();
  if (!ids.length) return;
  const code = t('4 位字母或数字，留空则无需提取码', '4 letters or digits, blank for no code');
  modal(
    t('创建分享链接', 'Create share link'),
    field(
      t('分享标题', 'Title'),
      'name',
      items.length === 1 ? items[0].name : t(`${items.length} 个文件`, `${items.length} items`),
      'required maxlength="255"',
    ) +
      `<label class="field"><span>${t('有效期', 'Expires')}</span><select name="days">${[1, 7, 30, 0].map((n) => `<option value="${n}" ${n === 7 ? 'selected' : ''}>${n ? t(`${n} 天`, n === 1 ? '1 day' : `${n} days`) : t('永久有效', 'Never')}</option>`).join('')}</select></label>` +
      field(
        t('提取码（可选）', 'Passcode (optional)'),
        'code',
        '',
        `placeholder="${code}" maxlength="4" pattern="[a-zA-Z0-9]{4}"`,
      ) +
      `<p class="muted">${t('请确认有权分享所选文件。获得链接和提取码的人可以访问。', 'Only share items you have permission to distribute. Anyone with the link and passcode can access them.')}</p>`,
    {
      ok: t('创建链接', 'Create link'),
      onSubmit: async (data) => {
        showLink(
          await call('share', {
            ids,
            name: validName(data.get('name')),
            days: Number(data.get('days')),
            code: data.get('code'),
          }),
        );
      },
    },
  );
}
export async function copyLink() {
  const [id] = chosenKeys();
  if (!id) return;
  const result = await call('share-url', { id });
  showLink(result);
}
export function uploadGrant(grant) {
  const dest = slot();
  const body = `<div class="pick-summary">${grant.names.map((n) => `<div>${icon('file', 16)}<span class="truncate">${h(n)}</span></div>`).join('')}${grant.count > grant.names.length ? `<span>${t(`共 ${grant.count} 项`, `${grant.count} items`)}</span>` : ''}</div><p class="message">${t('上传到', 'Upload to')} <b>${h(slotName())}</b></p><p class="muted">${t('已有同名文件将跳过。拖入的文件夹会保留目录结构。', 'Existing files are skipped. Folder structure is preserved.')}</p>`;
  modal(t('确认上传', 'Upload to Quark'), body, {
    ok: t('开始上传', 'Upload'),
    onSubmit: async () => {
      const out = await call('upload', { dest, id: grant.token });
      reportAdded(out);
      window.dispatchEvent(new CustomEvent('transfers', { detail: 'upload' }));
    },
  });
}
export async function download() {
  const ids = chosenKeys();
  if (!ids.length) return;
  if (ui.operation) {
    toast(t('正在整理上次选择的文件', 'Previous selection is still being scanned'));
    return;
  }
  ui.operation = 'download';
  toast(
    t('正在检查目录、重复文件和磁盘空间…', 'Checking folders, duplicates and available space…'),
  );
  try {
    const out = await call('download', { ids });
    reportAdded(out);
    window.dispatchEvent(new CustomEvent('transfers', { detail: 'download' }));
  } finally {
    ui.operation = '';
  }
}
export async function detail() {
  const [item] = chosen();
  if (!item) return;
  const dialog = modal(actions().detail, `<div class="preview-load">${busy()}</div>`);
  try {
    const data = await call('detail', { id: item.fid });
    if (!dialog.isConnected) return;
    const values = [
      [t('名称', 'Name'), data.name],
      [
        t('类型', 'Type'),
        data.folder ? t('文件夹', 'Folder') : data.mime || data.name.split('.').pop(),
      ],
      [
        t('大小', 'Size'),
        data.folder ? (data.children ? count(data.children) : '—') : formatSize(data.size, true),
      ],
      [t('所在位置', 'Location'), data.path?.slice(0, -data.name.length) || '—'],
      [t('添加时间', 'Added'), dateLabel(data.created)],
      [t('修改时间', 'Modified'), dateLabel(data.updated)],
    ];
    dialog.querySelector('.modal-body').innerHTML =
      `<div class="details-logo">${fileIcon(data, 62)}</div><dl>${values.map(([k, v]) => `<dt>${h(k)}</dt><dd>${h(v)}</dd>`).join('')}</dl>`;
  } catch (e) {
    if (dialog.isConnected) {
      hide();
      failure(e);
    }
  }
}
export async function preview(item = chosen()[0]) {
  if (!item || item.folder) return;
  const id = item.fid;
  const form = modal(
    item.name,
    `<div id="preview-load">${busy()}</div><div class="preview-actions"><span class="muted">${formatSize(item.size, true)}</span>${button('from-preview', actions().download, 'download', 'primary', attr('id', id))}</div>`,
    {
      size: 'preview',
      onClose: () => {
        call('close-preview').catch(() => {});
      },
    },
  );
  const box = form.querySelector('#preview-load');
  try {
    const data = await call('preview', { id });
    if (!form.isConnected) return;
    if (data.kind === 'text')
      box.innerHTML = `<pre>${h(data.body)}${data.trimmed ? '\n…' : ''}</pre>`;
    else if (data.kind === 'image') box.innerHTML = `<img src="${h(data.src)}" alt="">`;
    else {
      const media = document.createElement(data.kind === 'audio' ? 'audio' : 'video');
      media.controls = true;
      media.autoplay = true;
      media.preload = 'auto';
      media.playsInline = true;
      media.onerror = () => {
        box.textContent = errorMessage('player');
      };
      media.src = data.src;
      box.replaceChildren(media);
    }
  } catch (e) {
    box.textContent = errorMessage(e);
  }
}
