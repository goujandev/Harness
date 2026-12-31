import { test } from 'node:test';
import assert from 'node:assert/strict';
import { projectLocations } from '../ui/lib/projects.ts';

test('project locations show only the containing folder and retain exact paths', () => {
  const paths = ['C:\\Users\\Me\\Desktop\\Notes', 'D:/Source/My Game/', 'F:\\Scratch', 'D:\\', '\\\\server\\share\\demo'];
  const labels = projectLocations(paths);
  assert.deepEqual([...labels.keys()], paths);
  assert.deepEqual([...labels.values()], ['Desktop', 'Source', 'F:\\', '', 'share']);
});

test('same-name projects include just enough context to tell the checkouts apart', () => {
  const labels = projectLocations(['D:\\Work\\client\\App', 'D:\\Personal\\Client\\app', 'D:\\Experiments\\App', 'C:\\Client\\Web']);
  assert.deepEqual([...labels.values()], ['Work\\client','Personal\\Client','Experiments','Client']);
  assert.deepEqual([...projectLocations(['C:\\Games\\Demo', 'D:\\Games\\Demo']).values()], ['C:\\Games','D:\\Games']);
});
