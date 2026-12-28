// Lazy loader for `pinyin-pro` (~302 KB) so cold startup never parses the
// full Chinese character dictionary until a user actually enters a search query.

type PinyinFn = (
  text: string,
  options?: { toneType?: "none" | "symbol" | "num"; type?: "string" | "array"; pattern?: "pinyin" | "initial" | "final" | "num" | "first" | "finalHead" | "finalBody" | "finalTail" },
) => string;

let cachedPinyin: PinyinFn | null = null;
let loadPromise: Promise<PinyinFn | null> | null = null;
const readyListeners = new Set<() => void>();

function notifyReady(): void {
  for (const listener of readyListeners) {
    try {
      listener();
    } catch {
      // Keep other subscribers unaffected.
    }
  }
}

/** Eagerly load `pinyin-pro` (also used by deterministic unit tests). */
export function preloadPinyin(): Promise<PinyinFn | null> {
  if (cachedPinyin) return Promise.resolve(cachedPinyin);
  loadPromise ??= import("pinyin-pro")
    .then((mod) => {
      cachedPinyin = mod.pinyin as unknown as PinyinFn;
      notifyReady();
      return cachedPinyin;
    })
    .catch(() => null);
  return loadPromise;
}

/** Subscribe to be notified once `pinyin-pro` finishes lazy loading. */
export function onPinyinReady(listener: () => void): () => void {
  if (cachedPinyin) return () => {};
  readyListeners.add(listener);
  return () => {
    readyListeners.delete(listener);
  };
}

/**
 * Synchronous pinyin conversion helper.
 * Returns `null` while the chunk is still loading on first search (triggering
 * an async load in the background so reactive filters refresh immediately).
 */
export function toPinyinSync(text: string, mode: "full" | "first"): string | null {
  if (!text) return null;
  if (!cachedPinyin) {
    void preloadPinyin();
    return null;
  }
  try {
    return mode === "first"
      ? cachedPinyin(text, { pattern: "first", toneType: "none", type: "string" })
      : cachedPinyin(text, { toneType: "none", type: "string" });
  } catch {
    return null;
  }
}
