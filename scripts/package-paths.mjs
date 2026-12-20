// Rust keeps source paths in panic messages even when debug symbols are stripped.
import fs from 'node:fs';
import path from 'node:path';

const env = process.env;
const roots = new Map();
for (const [dir, label] of [
  [env.HOME, 'home'],
  [env.CARGO_HOME, 'cargo'],
  [env.RUSTUP_HOME, 'rustup'],
  [env.CARGO_TARGET_DIR, 'target'],
  [process.cwd(), 'source'],
]) {
  if (!dir) continue;
  const absolute = path.resolve(dir);
  if (absolute !== '/') roots.set(absolute, label);
  if (fs.existsSync(absolute)) {
    const real = fs.realpathSync(absolute);
    if (real !== '/') roots.set(real, label);
  }
}

const [, , mode, file] = process.argv;
if (mode === 'flags') {
  // Cargo separates encoded arguments with ASCII US. Paths may contain spaces.
  const sep = '\x1f';
  const flags = env.CARGO_ENCODED_RUSTFLAGS?.split(sep) ?? env.RUSTFLAGS?.split(' ') ?? [];
  // rustc uses the last matching prefix. Apply more specific directories last.
  for (const dir of [...roots.keys()].sort((a, b) => a.length - b.length)) {
    flags.push(`--remap-path-prefix=${dir}=/build/${roots.get(dir)}`);
  }
  process.stdout.write(flags.filter(Boolean).join(sep));
} else if (mode === 'check' && file) {
  // Native SDKs can embed literal paths which rustc cannot remap.
  const binary = fs.readFileSync(file);
  for (const [dir, label] of roots) {
    if (binary.includes(dir)) {
      console.error(
        `Refusing to package a binary containing a local ${label} path. Check SDK paths.`,
      );
      process.exit(1);
    }
  }
} else {
  throw new Error('Expected flags or check <binary>');
}
