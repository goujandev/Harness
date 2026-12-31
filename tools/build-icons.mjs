// Render the native vector mark at each shell DPI. ICO entries are PNGs.
import { execFileSync } from 'node:child_process';
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { join, resolve } from 'node:path';

const root = resolve(import.meta.dirname, '..'), out = join(root, 'target', 'alloy-icons');
const assets = join(root, 'src-tauri', 'icons');
mkdirSync(out, {recursive:true});
const render = (file, sizes) => execFileSync(process.execPath, [
  join(root, 'node_modules', '@tauri-apps','cli','tauri.js'), 'icon', join(assets,file), '-o', out,
  ...sizes.flatMap(n => ['-p', String(n)])
], {windowsHide:true, cwd:root});
const sizes = [16,20,24,32,40,48,64,96,128,256];
render('source.svg', [...sizes.slice(2),512]);
render('small.svg',sizes.slice(0,2));
const file = size => size+'x'+size+'.png';
for (const n of [32,128,512]) writeFileSync(join(assets,file(n)),readFileSync(join(out,file(n))));
const directory = Buffer.alloc(6 + sizes.length*16);
directory.writeUInt16LE(1,2);
directory.writeUInt16LE(sizes.length,4);
let offset = directory.length;
const icons = sizes.map((n, i) => {
  const pos = 6 + 16*i;
  const bytes = readFileSync(join(out,file(n)));
  directory[pos] = directory[pos+1] = n === 256 ? 0 : n;
  directory.writeUInt16LE(1,pos+4); directory.writeUInt16LE(32,pos+6);
  directory.writeUInt32LE(bytes.length,pos+8); directory.writeUInt32LE(offset,pos+12);
  offset += bytes.length;
  return bytes;
});
writeFileSync(join(assets,'icon.ico'), Buffer.concat([directory,...icons]));
console.log('Alloy desktop and installer icons ready.');
