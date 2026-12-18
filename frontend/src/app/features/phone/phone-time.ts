/** 127.2 -> "2:07": whole seconds, for figures read from afar, where tenths only flicker. */
export function formatWhole(seconds: number): string {
  const s = Math.max(0, Math.floor(seconds));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
}

/** The time left as the decks show it, rounded up so that it never reads zero before the end. */
export function formatLeft(seconds: number): string {
  return `−${formatWhole(Math.ceil(seconds))}`;
}
