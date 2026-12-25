// The library of the single HTML file (`cargo xtask single-file`), read from the page. This file is
// part of the build only with the feature `single-file`. Rust owns every decision.

/** The bytes of a file that the page holds as base64 in a data block, or null. */
export function embeddedBytes(path) {
  const block = document.getElementById(path);
  if (!block) return null;
  const text = block.textContent;
  // Safari 18.2, Chrome 140, Firefox 133.
  if (Uint8Array.fromBase64) return Uint8Array.fromBase64(text);
  const decoded = atob(text);
  const bytes = new Uint8Array(decoded.length);
  for (let at = 0; at < decoded.length; at += 1) bytes[at] = decoded.charCodeAt(at);
  return bytes;
}

/**
 * Answers `match` and `keys` like the Cache that holds an installed library, so that the readers
 * of the app do not know the difference. A page from disk has no usable Cache API.
 */
export function embeddedCache() {
  return {
    async match(url) {
      const bytes = embeddedBytes(url);
      return bytes ? new Response(bytes) : undefined;
    },
    async keys() {
      const blocks = document.querySelectorAll("script[data-embedded]");
      return Array.from(blocks, (block) => new Request(block.id));
    },
  };
}
