import test from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const script = fileURLToPath(new URL('../scripts/package-paths.mjs', import.meta.url));
const home = '/home/sample user';

function run(args, extraEnv = {}) {
  const result = spawnSync(process.execPath, [script, ...args], {
    encoding: 'utf8',
    env: { HOME: home, CARGO_HOME: home + '/cargo', ...extraEnv },
  });
  assert.ifError(result.error);
  return result;
}

test('remaps nested roots without splitting paths or dropping compiler flags', () => {
  const flags = run(['flags'], { RUSTFLAGS: '-C opt-level=s' });
  assert.equal(flags.status, 0);
  const args = flags.stdout.split('\x1f');
  assert.deepEqual(args.slice(0, 2), ['-C', 'opt-level=s']);
  const parent = args.indexOf(`--remap-path-prefix=${home}=/build/home`);
  assert.ok(parent >= 2);
  assert.ok(args.indexOf(`--remap-path-prefix=${home}/cargo=/build/cargo`) > parent);
  const encoded = run(['flags'], {
    RUSTFLAGS: '-C opt-level=0',
    CARGO_ENCODED_RUSTFLAGS: '-C\x1flink-arg=with spaces',
  });
  assert.deepEqual(encoded.stdout.split('\x1f').slice(0, 3), [
    '-C',
    'link-arg=with spaces',
    args[2],
  ]);
});

test('blocks literal SDK and source paths in a binary without logging the private path', (t) => {
  const dir = mkdtempSync(join(tmpdir(), 'package-check-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const file = join(dir, 'sample');
  for (const prefix of [home, process.cwd()]) {
    writeFileSync(file, `ELF\0${prefix}/sdk/lib\0`);
    const result = run(['check', file]);
    assert.equal(result.status, 1);
    assert.match(result.stderr, /Refusing to package/);
    assert.ok(!result.stderr.includes(prefix));
  }
  writeFileSync(file, 'ELF\0/build/source/src-tauri/src/main.rs\0/usr/lib\0');
  assert.equal(run(['check', file]).status, 0);
});
