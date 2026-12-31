// Collect the packaged dependency attributions without relying on network access.
import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
const root = path.resolve(import.meta.dirname,'..');
const read = file => fs.readFileSync(file, 'utf8').replaceAll('\r\n', '\n').trim().replace(/[ \t]+$/gm, '');
const notices = new Map();
const add = (name, body) => { if (!notices.has(body)) notices.set(body, new Set()); notices.get(body).add(name); };
const ui = ['@lucide/svelte','@fontsource-variable/geist','svelte','marked','highlight.js','@tauri-apps/api'];
const headings = /^(licen[cs]e|copying|copyright|notice)\b/i;
function collect(folder, label) {
  for (const file of fs.readdirSync(folder).filter(n => headings.test(n)).sort()) {
    const absolute = path.join(folder,file);
    if (!fs.statSync(absolute).isFile()) continue;
    add(label, read(absolute));
  }
}
for (const name of ui) {
  const folder = path.join(root,'node_modules',name);
  collect(folder,name + ' ' + JSON.parse(read(path.join(folder,'package.json'))).version);
}
// icons-static-svg declares MIT and the attribution in its README, without a LICENSE file.
const lobe = path.join(root,'node_modules','@lobehub','icons-static-svg');
if (JSON.parse(read(path.join(lobe, 'package.json'))).license !== 'MIT') throw Error('Review icon license');
add('@lobehub/icons-static-svg ' + JSON.parse(read(path.join(lobe,'package.json'))).version,
  read(path.join(root,'node_modules','@tauri-apps','api','LICENSE-MIT')).replace(/^Copyright.*$/m,'Copyright (c) 2023 LobeHub'));
const cargo = JSON.parse(execFileSync('cargo',['metadata','--locked','--offline','--format-version','1','--filter-platform','x86_64-pc-windows-msvc'], {
  cwd:root, maxBuffer:64*1024*1024, encoding:'utf8', windowsHide:true,
}));
const lookup = new Map(cargo.resolve.nodes.map(n => [n.id,n]));
const reachable = new Set();
function walk(id) {
  if (reachable.has(id)) return;
  reachable.add(id);
  for (const d of lookup.get(id).deps) if (d.dep_kinds.some(k => k.kind === null)) walk(d.pkg);
}
walk(cargo.packages.find(p => p.name === 'alloy').id);
const packages = cargo.packages.filter(p => p.source && reachable.has(p.id)).sort((a,b) => a.id.localeCompare(b.id,'en'));
const inventory = [];
for (const p of packages) {
  const name = p.name + ' ' + p.version;
  inventory.push(name + '   ' + (p.license || 'See included license text'));
  const folder = path.dirname(p.manifest_path);
  collect(folder,name);
  if (p.license_file) add(name,read(p.license_file));
  if (p.name === 'libgit2-sys') collect(path.join(folder, 'libgit2'), 'libgit2');
}
const out = ['Alloy – third-party notices',
  'Provider names and logos belong to their respective owners.\nThe resources/dictation directory contains the separate offline speech engine and model notices. See resources/media for the FFmpeg license, source archive and build instructions.',
  'Rust dependency inventory\n\n' + inventory.join('\n')];
for (const [body, users] of notices) out.push('-'.repeat(72) + '\n' + [...users].join(', ') + '\n\n' + body);
const file = out.join('\n\n')+'\n';
if (/C:\\Users\\/i.test(file)) throw Error('Unexpected local path in notice');
fs.writeFileSync(path.join(root,'src-tauri','resources','THIRD-PARTY-NOTICES.txt'), file);
console.log(notices.size, 'license texts and notices collected');
