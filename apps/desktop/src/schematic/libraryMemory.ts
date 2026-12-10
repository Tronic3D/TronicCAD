// What the library panel remembers for this user: collapsed groups, favourite
// and recently used parts. Kept in the browser storage of the app; if that is
// unavailable, the panel simply starts fresh.

export interface RememberedPart {
  id: string;
  name: string;
}

export const COLLAPSED_KEY = "troniccad.library.collapsed";
/** Designator groups start closed; these were opened. */
export const OPEN_KEY = "troniccad.library.open";
export const FAVORITES_KEY = "troniccad.library.favorites";
export const RECENT_KEY = "troniccad.library.recent";
/** How many recently used parts are listed. */
export const RECENT_LIMIT = 8;

function read<T>(key: string, valid: (value: unknown) => value is T): T[] {
  try {
    const parsed: unknown = JSON.parse(window.localStorage.getItem(key) ?? "[]");
    return Array.isArray(parsed) ? parsed.filter(valid) : [];
  } catch {
    return [];
  }
}

function write(key: string, value: unknown[]) {
  try {
    window.localStorage.setItem(key, JSON.stringify(value));
  } catch {
    // Not remembered this time; nothing else depends on it.
  }
}

const isText = (value: unknown): value is string => typeof value === "string";
const isPart = (value: unknown): value is RememberedPart =>
  typeof value === "object" && value !== null && isText((value as RememberedPart).id) && isText((value as RememberedPart).name);

export function readCollapsed(): Set<string> {
  return new Set(read(COLLAPSED_KEY, isText));
}

export function writeCollapsed(groups: Set<string>) {
  write(COLLAPSED_KEY, [...groups]);
}

export function readOpen(): Set<string> {
  return new Set(read(OPEN_KEY, isText));
}

export function writeOpen(groups: Set<string>) {
  write(OPEN_KEY, [...groups]);
}

export function readParts(key: typeof FAVORITES_KEY | typeof RECENT_KEY): RememberedPart[] {
  return read(key, isPart);
}

/** The favourites with `part` added, or removed if it was one. */
export function toggleFavorite(favorites: RememberedPart[], part: RememberedPart): RememberedPart[] {
  const next = favorites.some((entry) => entry.id === part.id)
    ? favorites.filter((entry) => entry.id !== part.id)
    : [...favorites, part];
  write(FAVORITES_KEY, next);
  return next;
}

/** The recently used parts with `part` first, each once, at most RECENT_LIMIT. */
export function rememberRecent(recent: RememberedPart[], part: RememberedPart): RememberedPart[] {
  const next = [part, ...recent.filter((entry) => entry.id !== part.id)].slice(0, RECENT_LIMIT);
  write(RECENT_KEY, next);
  return next;
}
