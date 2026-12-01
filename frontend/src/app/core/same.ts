/** `now`, each part of it that holds the same values as `before`'s being `before`'s own (plain
 * data, as the backend sends it): what did not change keeps its identity, and the views that
 * follow it are not drawn again. */
export function kept<T>(before: unknown, now: T): T {
  if (Object.is(before, now)) return before as T;
  if (typeof now !== 'object' || now === null || typeof before !== 'object' || before === null) {
    return now;
  }
  if (Array.isArray(now)) {
    if (!Array.isArray(before)) return now;
    const items = now.map((item, i) => kept(before[i], item));
    if (items.length === before.length && items.every((item, i) => item === before[i])) {
      return before as T;
    }
    return (items.every((item, i) => item === now[i]) ? now : items) as T;
  }
  if (Array.isArray(before)) return now;
  const was = before as Record<string, unknown>;
  const fields = Object.entries(now).map(([key, value]) => [key, kept(was[key], value)] as const);
  if (
    fields.length === Object.keys(was).length &&
    fields.every(([key, value]) => value === was[key])
  ) {
    return before as T;
  }
  const sent = now as Record<string, unknown>;
  return (
    fields.every(([key, value]) => value === sent[key]) ? now : Object.fromEntries(fields)
  ) as T;
}

/** Whether `a` and `b` hold the same items, one by one: what a list of plain values computed
 * again from a new state is compared by, its views drawn again only when one changed. */
export function sameItems<T>(a: readonly T[], b: readonly T[]): boolean {
  return a.length === b.length && a.every((item, i) => Object.is(item, b[i]));
}
