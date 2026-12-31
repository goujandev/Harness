// Recreate the offline desktop test clip without a webcam, microphone or user recording.
// Uses the same speech fixture as the dictation suite. Nothing is sent to the speakers.
import { chromium } from 'playwright-core';
import { execFileSync } from 'node:child_process';
import fs from 'node:fs/promises';
import path from 'node:path';

const root = path.resolve(import.meta.dirname, '..');
const demo = path.join(root, 'src-tauri', 'tests', 'fixtures');
const media = path.join(root, 'src-tauri', 'resources','media');
const webm = path.join(root, 'target', 'demo.webm');
const bytes = async p => (await fs.readFile(p)).toString('base64');
const browser = await chromium.launch({ channel:'chrome', headless:true });
try {
  const page = await browser.newPage();
  const base64 = await page.evaluate(async ({ voice, mark }) => {
    const logo = new Image();
    logo.src = 'data:image/png;base64,' + mark;
    await logo.decode();
    const ac = new AudioContext();
    await ac.resume();
    const audio = ac.createBufferSource();
    audio.buffer = await ac.decodeAudioData(Uint8Array.from(atob(voice), c => c.charCodeAt(0)).buffer);
    const dest = ac.createMediaStreamDestination();
    audio.connect(dest);
    const canvas = document.createElement('canvas');
    canvas.width = 640; canvas.height = 360;
    const c = canvas.getContext('2d');
    const draw = t => {
      const hue = 162 + 74 * t;
      const grad = c.createRadialGradient(320,125,0,320,125,380);
      grad.addColorStop(0, 'hsl(' + hue + ',37%,24%)');
      grad.addColorStop(.8,'#0e141b');
      grad.addColorStop(1,'#0b1014');
      c.fillStyle = grad; c.fillRect(0,0,640,360);
      c.fillStyle = 'rgba(255,255,255,.16)';
      for (let y=12;y<360;y+=16) for (let x=16;x<640;x+=16) {
        if(Math.hypot(x-320,y-165)>156) c.fillRect(x,y,1,1);
      }
      c.drawImage(logo,256,80,128,128);
      c.fillStyle = '#e3ecef'; c.textAlign='center'; c.font='600 25px Arial'; c.fillText('A L L O Y',320,243);
      c.fillStyle = '#314048'; c.fillRect(202,284,236,3);
      c.fillStyle = 'hsl(' + hue + ',82%,76%)'; c.fillRect(202,284,236*t,3);
    };
    const stream = canvas.captureStream(12);
    stream.addTrack(dest.stream.getAudioTracks()[0]);
    const rec = new MediaRecorder(stream,{mimeType:'video/webm;codecs=vp8,opus',videoBitsPerSecond:340000,audioBitsPerSecond:56000});
    const pieces = [];
    rec.ondataavailable = e => pieces.push(e.data);
    const done = new Promise((resolve,reject) => {
      rec.onstop = () => resolve(new Blob(pieces));
      rec.onerror = e => reject(e.error);
    });
    const start = ac.currentTime;
    rec.start();
    draw(0);
    const interval = setInterval(()=>draw(Math.min(1,(ac.currentTime-start)/audio.buffer.duration)),80);
    audio.onended = () => { clearInterval(interval); draw(1); setTimeout(()=>rec.stop(),200); };
    audio.start(start+.12);
    const file = await done;
    await ac.close();
    const fileReader = new FileReader();
    return new Promise(resolve => {
      fileReader.onload = () => resolve(fileReader.result.split(',')[1]);
      fileReader.readAsDataURL(file);
    });
  }, {voice:await bytes(path.join(demo,'dictation.wav')),mark:await bytes(path.join(root,'src-tauri','icons','128x128.png'))});
  await fs.mkdir(path.dirname(webm),{recursive:true});
  await fs.writeFile(webm,Buffer.from(base64,'base64'));
} finally {
  await browser.close();
}
execFileSync(path.join(media,'ffmpeg.exe'),['-nostdin','-v','error','-threads','4','-i',webm,'-map','0:v:0','-map','0:a:0',
  '-vf','fps=20,format=nv12','-c:v','h264_mf','-b:v','300k','-c:a','aac','-ac','1','-b:a','64k','-movflags','+faststart','-f','mp4','-n',
  path.join(demo,'recording.mp4')], {stdio:'inherit',windowsHide:true});
