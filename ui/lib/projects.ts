/**
 * Show the containing folder once. Same-named checkouts get enough of the
 * parent path to tell them apart. Never abbreviate the path used for actions.
 */
export function projectLocations(folders: string[]) {
  const paths = folders.map(path => ({ path, parts: path.split(/[\\/]+/).filter(Boolean) }));
  const counts = new Map<string, number>();
  for (const { parts } of paths) {
    let key = '';
    for (let i = parts.length - 1; i >= 0; i--) {
      key = parts[i].toLowerCase() + '\\' + key;
      counts.set(key, (counts.get(key) ?? 0) + 1);
    }
  }
  const labels = new Map<string, string>();
  for (const { path, parts } of paths) {
    const name = parts.pop() ?? '';
    let start = parts.length, key = name.toLowerCase() + '\\';
    while (start && (start === parts.length || (counts.get(key) ?? 0) > 1)) {
      key = parts[--start].toLowerCase() + '\\' + key;
    }
    const label = parts.slice(start).join('\\');
    labels.set(path, /^[a-z]:$/i.test(label) ? label + '\\' : label);
  }
  return labels;
}
