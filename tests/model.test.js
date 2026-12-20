import test from 'node:test';
import assert from 'node:assert/strict';
import {
  category,
  combined,
  escapeHtml,
  eta,
  filtered,
  formatSize,
  groups,
  inputShare,
  matchesStatus,
  ratio,
  selection,
  visibleRange,
} from '../web/model.js';

test('virtual list reaches entries well past the old limit', () => {
  const rows = Array.from({ length: 5500 }, (_, n) => ({ name: 'a' + n, updated: n }));
  const { start, end, height } = visibleRange(rows.length, 5489 * 57, 630, 57);
  assert.equal(height, 313500);
  assert.equal(end, 5500);
  assert.ok(start > 5400 && end - start < 24);
  const tiles = visibleRange(5500, 1096 * 156, 600, 156, 5);
  assert.equal(tiles.end, 5500);
  assert.equal(tiles.start % 5, 0);
});
test('filtering and natural order preserve source order and folder precedence', () => {
  const src = [{ name: 'Record10.MP4' }, { name: 'record2.mp4' }, { name: 'rec', folder: true }];
  const rows = filtered(src, ' REC ', 'all', 'name', false);
  assert.equal(rows[0], src[2]);
  assert.equal(rows[1], src[1]);
  assert.equal(filtered(src, '', 'video').length, 2);
  assert.equal(category({ name: 'example.7z.001' }), 'archive');
  assert.equal(category({ name: 'report.pdf', folder: true }), 'folder');
});
test('ordinary, shift and control clicks select exactly the expected rows', () => {
  const rows = ['a', 'b', 'c', 'd'];
  const prior = new Set(['a']);
  assert.deepEqual([...selection(rows, prior, 'a', 'a', true, false)], []);
  assert.deepEqual([...selection(rows, prior, 'd', 'b', false, true)], ['b', 'c', 'd']);
  assert.deepEqual([...selection(rows, prior, 'd', 'b', true, true)], rows);
  assert.deepEqual([...selection(rows, prior, 'b', 'd', false, true)], ['b', 'c', 'd']);
  assert.deepEqual([...prior], ['a']);
});
test('group totals do not count collapsed children twice', () => {
  const jobs = [
    { id: 'one', status: 'done', group: 'album', title: 'Album', got: 3, size: 3 },
    { id: 'two', status: 'running', got: 3, size: 6, group: 'album', speed: 12, lanes: 2 },
    { id: 'three', status: 'failed', got: 0, size: 2 },
  ];
  const closed = groups(jobs, new Set());
  const open = groups(jobs, new Set(['album']));
  assert.equal(closed.length, 2);
  assert.equal(open.length, 4);
  assert.equal(open[0].status, 'running');
  assert.equal(open[0].got, 6);
  assert.equal(open[0].size, 9);
  assert.equal(open[0].count, 1);
  assert.equal(open[0].speed, 12);
  assert.equal(combined(jobs).size, 11);
  assert.equal(combined(jobs).failed, 1);
  assert.equal(matchesStatus({ status: 'skipped' }, 'done'), true);
  assert.equal(matchesStatus({ status: 'paused' }, 'active'), false);
});
test('escapes filenames and attribute delimiters', () => {
  assert.equal(escapeHtml('<img onerror="x">&\''), '&lt;img onerror=&quot;x&quot;&gt;&amp;&#39;');
  assert.equal(escapeHtml(null), '');
});
test('parses Quark links and rejects look-alike domains', () => {
  assert.deepEqual(inputShare('分享 https://pan.quark.cn/s/abcd1 提取码：a1Z9'), {
    link: 'https://pan.quark.cn/s/abcd1',
    code: 'a1Z9',
  });
  assert.deepEqual(inputShare('https://pan.quark.cn/s/test?pwd=0Abc'), {
    link: 'https://pan.quark.cn/s/test',
    code: '0Abc',
  });
  assert.equal(inputShare('https://pan.quark.cn.example.com/s/123').link, '');
});
test('speed and ETA use consistent decimal units and bound progress', () => {
  assert.equal(formatSize(41640000, true), '41.64 MB');
  assert.equal(formatSize(0), '0 B');
  assert.equal(ratio(1, 0), 0);
  assert.equal(ratio(12, 10), 1);
  assert.equal(eta(Infinity), '—');
  assert.equal(eta(3662), '1小时1分');
  assert.equal(eta(61, true), '1m 1s');
});

test('completed legacy files merge once and never receive folder commands', () => {
  const current = {
    id: 'part',
    group: 'import',
    name: 'part.bin',
    title: 'Album',
    path: '/Album/sub/part.bin',
    folderPath: '/Album',
    status: 'running',
    got: 15,
    size: 30,
  };
  const prior = {
    id: 'import',
    external: true,
    status: 'done',
    total: 5,
    count: 5,
    size: 70,
    got: 70,
  };
  for (const rows of [
    [current, prior],
    [prior, current],
  ]) {
    const result = groups(rows, new Set(['import']));
    assert.equal(result.length, 2);
    assert.equal(result[0].size, 100);
    assert.equal(result[0].got, 85);
    assert.equal(result[0].count, 5);
    assert.equal(result[0].total, 6);
    assert.equal(result[0].path, '/Album');
    assert.deepEqual(result[0].children, [current]);
  }
  assert.equal(groups([prior], new Set()).length, 1);
  assert.equal(groups([current, { ...prior, status: 'external' }], new Set()).length, 2);
});
