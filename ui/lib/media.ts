import { invoke } from '@tauri-apps/api/core';
import type { Video } from './types';

export const stamp = (seconds: number) => {
  const s = Math.max(0, Math.floor(seconds)), min = Math.floor(s / 60);
  return (min >= 60 ? Math.floor(min / 60) + ':' : '') + String(min % 60).padStart(min >= 60 ? 2 : 1, '0') + ':' + String(s % 60).padStart(2, '0');
};

export function description(clip: Video, vision: boolean) {
  const count = clip.frames.length;
  const frames = count && vision ? count + (count === 1 ? ' frame' : ' frames') : '';
  return [stamp(clip.duration), frames, clip.transcript ? frames ? 'speech' : 'speech only' : !frames ? 'needs vision' : 'no speech'].filter(Boolean).join(' · ');
}
export function transcriptLines(text: string) {
  return text.split('\n').filter(Boolean).map(line => {
    const match = /^\[(\d{1,2}):([0-5]\d)\]\s*(.+)$/.exec(line);
    if (!match) return { text:line, seconds:-1 };
    return { text:match[3], seconds:Number(match[1])*60 + Number(match[2]) };
  });
}

// Normalize Markdown links so the same output isn't shown once per mention.
// The native reader independently checks the active project and resolves links.
export function picturePath(raw: string): string | undefined {
  let path = raw.trim();
  if (path.length > 4096) return;
  try { path = decodeURIComponent(path); } catch { return; }
  path = path.replaceAll('\\', '/').replace(/^file:\/\/\/(?=[a-z]:\/)/i, '').replace(/^\/(?=[a-z]:\/)/i, '').replace(/^(\.\/)+/, '');
  if (!/\.(?:svg|png|jpe?g|gif|webp)$/i.test(path) || path.startsWith('/') || path.split('/').includes('..')) return;
  if (/[<>"|?*:\u0000-\u001f]/.test(path.replace(/^[a-z]:\//i,''))) return;
  return path;
}

export function projectPath(folder: string, path: string) {
  const full = /^[a-z]:[\\/]/i.test(path) ? path : folder.replace(/[\\/]+$/, '') + '/' + path;
  return full.replaceAll('/', '\\');
}

export async function pictureUrl(folder: string, path: string): Promise<string> {
  const body = await invoke<ArrayBuffer | number[]>('project_image', { folder, path });
  const bytes = new Uint8Array(body);
  if (!bytes.length) throw Error('This image is unavailable.');
  // The host rasterizes SVGs to PNG, so only passive image formats are exposed.
  const type = bytes[0] === 255 ? 'image/jpeg' : bytes[0] === 71 ? 'image/gif' : bytes[0] === 82 ? 'image/webp' : 'image/png';
  return URL.createObjectURL(new Blob([bytes], { type }));
}
