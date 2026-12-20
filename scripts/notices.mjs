// Collect the published license texts of the Linux dependency graph.
import fs from 'node:fs';
import path from 'node:path';
const graph = JSON.parse(fs.readFileSync(process.argv[2], 'utf8'));
const names = new Set(
  fs
    .readFileSync(process.argv[3], 'utf8')
    .split('\n')
    .map((s) => s.split(' ').slice(0, 2).join(' ')),
);
const lines = [
  'QuarkLauncher — third-party licenses',
  'Dependency names, versions, source links and license texts.',
  '',
];
for (const p of graph.packages.sort((a, b) => a.name.localeCompare(b.name))) {
  if (!p.source || !names.has(p.name + ' v' + p.version)) continue;
  const dir = path.dirname(p.manifest_path);
  const texts = fs
    .readdirSync(dir)
    .sort()
    .filter((file) => /^(license|licence|copyright|notice|copying|unlicense)/i.test(file))
    .filter((f) => fs.statSync(path.join(dir, f)).isFile())
    .map((f) => fs.readFileSync(path.join(dir, f), 'utf8'));
  if (!texts.length) {
    const name = p.name === 'dlopen2_derive' ? 'dlopen2' : p.name;
    texts.push(fs.readFileSync('packaging/licenses/' + name + '.txt', 'utf8'));
  }
  lines.push(
    '='.repeat(76),
    p.name + ' ' + p.version + ' · ' + (p.license || 'See license below'),
    'https://crates.io/crates/' + p.name + '/' + p.version,
    p.repository || '',
    '',
    ...texts,
  );
}
fs.writeFileSync(process.argv[4], lines.join('\n'));
