/** Compares by `name`: case and accent insensitive, numbers in natural order ("User 2" before "User 10"). */
export function byName(a: { name: string }, b: { name: string }): number {
  return a.name.localeCompare(b.name, undefined, { sensitivity: 'base', numeric: true })
}
