/** Read the real release without executing Setup or writing to the user's install location. */
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import SevenZip from '7z-wasm';

const root = path.resolve(import.meta.dirname, '..');
const release = path.join(root, 'target', 'release');
const version = fs.readFileSync(path.join(root, 'Cargo.toml'), 'utf8').match(/^version\s*=\s*"([^"]+)"/m)[1];
const name = `Alloy_${version}_x64-setup.exe`;
const installer = path.join(release, 'bundle', 'nsis', name);
const raw = fs.readFileSync(installer);
// Windows chooses a different icon for the taskbar, Start and high-DPI Explorer.
// Check both executables against the exact released mark, including small variants.
const ico = fs.readFileSync(path.join(root, 'src-tauri', 'icons', 'icon.ico'));
const sizes = [16,20,24,32,40,48,64,96,128,256];
assert.equal(ico.readUInt16LE(4), sizes.length);
function checkIcons(executable, label) {
  sizes.forEach((size,i) => {
    const header = 6 + 16*i;
    const length = ico.readUInt32LE(header+8), offset = ico.readUInt32LE(header+12);
    assert.equal(ico[header] || 256, size);
    assert.equal(ico[header+1] || 256, size);
    assert.ok(length > 0 && offset+length <= ico.length);
    assert.ok(executable.includes(ico.subarray(offset,offset+length)), label + ' has the wrong ' + size + 'px icon');
  });
}
checkIcons(raw, 'Installer');
const digest = data => createHash('sha256').update(data).digest('hex');
const zip = await SevenZip({ print() {}, printErr(msg) { console.error(msg); } });
const disk = zip.FS;
disk.writeFile('setup.exe', raw);
assert.equal(zip.callMain(['x', '-y', '-bsp0', '-opayload', 'setup.exe']), 0);
const contents = dir => disk.readdir(dir).filter(file => !['.', '..'].includes(file)).sort();
assert.deepEqual(contents('payload'), ['$PLUGINSDIR', 'alloy.exe', 'resources']);
assert.deepEqual(contents('payload/resources'), ['THIRD-PARTY-NOTICES.txt', 'dictation', 'media']);
const assets = path.join(root, 'src-tauri', 'resources');
const dictation = [
  'ggml-base.en-q8_0.bin', 'ggml-silero-v6.2.0.bin', 'whisper-avx2.exe', 'whisper-x64.exe',
  'LICENSE-Apache-2.0.txt', 'LICENSE-Silero.txt', 'LICENSE-whisper.cpp.txt', 'LICENSE-Whisper.txt',
  'NOTICE.txt', 'SHA256SUMS.txt',
].sort();
assert.deepEqual(fs.readdirSync(path.join(assets, 'dictation')).sort(), dictation);
assert.deepEqual(contents('payload/resources/dictation'), dictation);
const media = ['LICENSE.txt','NOTICE.txt','SHA256SUMS.txt','build-media.ps1','ffmpeg-9.1.tar.xz','ffmpeg.exe','ffprobe.exe'].sort();
assert.deepEqual(fs.readdirSync(path.join(assets, 'media')).sort(), media);
assert.deepEqual(contents('payload/resources/media'), media);
const files = [...media.map(s => 'resources/media/' + s), 'alloy.exe', 'resources/THIRD-PARTY-NOTICES.txt', ...dictation.map(s => 'resources/dictation/' + s)];
const testId = process.argv[2];
if (testId !== undefined) assert.match(testId, /^[0-9a-f]{32}$/);
let size = 0;
for (const file of files) {
  const built = path.join(file === 'alloy.exe' ? release : path.join(root, 'src-tauri'), file);
  const bytes = disk.readFile('payload/' + file);
  const expected = fs.readFileSync(built);
  if (file === 'alloy.exe') {
    // Tauri sets its three-byte installer marker while bundling, then restores the plain executable.
    const marker = 'BUNDLE_TYPE_VAR_';
    const offset = expected.indexOf(marker + 'UNK');
    assert.ok(offset >= 0 && expected.lastIndexOf(marker + 'UNK') === offset, 'Missing Tauri bundle type');
    expected.write('NSS', offset + marker.length, 'ascii');
  }
  assert.equal(digest(bytes), digest(expected), 'Installer mismatch for ' + file);
  if (file === 'alloy.exe') {
    checkIcons(Buffer.from(bytes), 'Alloy');
    console.log('Verified all ten icon resolutions in the installer and packaged app.');
    console.log('Packaged Alloy SHA-256', digest(bytes));
    if (testId) fs.writeFileSync(path.join(root, 'target', 'setup-check-' + testId, file), bytes, { flag: 'wx' });
  }
  size += bytes.byteLength;
}
console.log(`NSIS contains all ${files.length} release files (${size} bytes), identical to the build.`);

// Only run the verified helpers, under a fresh directory in target.
const local = fs.mkdtempSync(path.join(root, 'target', 'packaged-voice-'));
const model = 'ggml-base.en-q8_0.bin', vad = 'ggml-silero-v6.2.0.bin', helper = 'whisper-x64.exe';
for (const file of [helper, model, vad])
  fs.writeFileSync(path.join(local, file), disk.readFile('payload/resources/dictation/' + file), { flag: 'wx' });
const speech = fs.readFileSync(path.join(root, 'src-tauri', 'tests', 'fixtures', 'dictation.wav'));
const engines = ['ffprobe.exe','ffmpeg.exe'];
for (const file of engines)
  fs.writeFileSync(path.join(local, file), disk.readFile('payload/resources/media/' + file), { flag: 'wx' });
try {
  const clip = path.join(root,'src-tauri','tests','fixtures','recording.mp4');
  const opts = {cwd:local, windowsHide:true, timeout:30000};
  const input = ['-v','error','-protocol_whitelist','file','-i',clip];
  const probe = JSON.parse(execFileSync(path.join(local,engines[0]),[...input,'-show_entries','stream=codec_type,width,height:format=duration','-of','json'],opts));
  assert.ok(probe.streams.some(s=>s.codec_type==='video' && s.width===640 && s.height===360));
  assert.ok(probe.streams.some(s=>s.codec_type==='audio'));
  const ffmpeg = args => execFileSync(path.join(local,engines[1]),['-nostdin',...input,...args],opts);
  const one = ffmpeg(['-map','0:v:0','-frames:v','1','-c:v','mjpeg','-f','image2pipe','pipe:1']);
  assert.ok(one.length>500 && one[0]===255 && one[1]===216);
  const audio = ffmpeg(['-map','0:a:0','-t','5','-ac','1','-ar','16000','-c:a','pcm_s16le','-f','s16le','pipe:1']);
  assert.ok(audio.length>=150000 && audio.some(v=>v>0));
  console.log('The extracted FFmpeg helpers identified, sampled and decoded the MP4 fixture offline.');
  const text = execFileSync(path.join(local, helper), [
    '-m', model, '-l', 'en', '-t', '4', '-ng', '-np', '-nt', '-sns', '--vad', '-vm', vad,
    '-vspd','120','-vp','140','-vsd','300','-otxt','-of','-','-f','-',
  ], { cwd:local, windowsHide:true, input:speech, timeout:90000, encoding:'utf8' });
  assert.match(text, /ask\s+not\s+what\s+your\s+country/i);
  assert.match(text, /what\s+you\s+can\s+do\s+for\s+your\s+country/i);
  console.log('The extracted x64 engine and both models transcribed the speech fixture offline.');
} finally {
  for (const file of [helper, model, vad,...engines]) fs.unlinkSync(path.join(local, file));
  fs.rmdirSync(local);
}
const line = digest(raw) + '  ' + name;
fs.writeFileSync(installer + '.sha256', line + '\n');
console.log('SHA-256', line);
