// Tooling only. Schema 9 catalog header + postcard Vec<Row> (crates/schema/src/compact.rs).
// The update fixture rewrites only the membership vector of the requested entry.
const fs = require("node:fs");
const path = require("node:path");
const zlib = require("node:zlib");

function decodeCatalog(data, drop) {
  const end = data.indexOf(10);
  // `topic_pages` names the rows without a book of their own: their books are `listed_books`.
  const {sources, shards, kinds, count, topic_pages = []} = JSON.parse(data.toString("utf8", 0, end));
  let pos = end + 1;
  function uint() {
    let n = 0;
    for (let shift = 0; shift <= 28; shift += 7) {
      const b = data.readUInt8(pos++);
      n += (b & 127) * 2 ** shift;
      if (b < 128) return n;
    }
    throw new Error("bad catalog integer");
  }
  function string() {
    const len = uint();
    const start = pos;
    pos += len;
    return data.toString("utf8", start, pos);
  }
  if (uint() !== count) throw new Error("bad catalog count");
  const entries = [];
  for (let i = 0; i < count; i++) {
    const id = string(), title = string(), parent = uint() ? string() : undefined;
    const kind = kinds[uint()], shard = shards[uint()];
    const start = pos;
    const books = Array.from({length: uint()}, () => sources[uint()].id);
    if (drop && id === drop.entryId) {
      if (!books.includes(drop.book)) throw new Error("missing membership for " + id);
      const remaining = books.filter(b => b !== drop.book);
      if (!remaining.length) remaining.push(sources.find(s => s.id !== drop.book).id);
      const replacement = [];
      for (let n of [remaining.length, ...remaining.map(b => sources.findIndex(s => s.id === b))]) {
        while (n >= 128) { replacement.push(128 | (n & 127)); n >>>= 7; }
        replacement.push(n);
      }
      return Buffer.concat([data.subarray(0, start), Buffer.from(replacement), data.subarray(pos)]);
    }
    if (topic_pages.includes(i)) entries.push({id, title, parent, kind, shard, source: "", listed_books: books});
    else entries.push({id, title, parent, kind, shard, source: books[0], books: books.length > 1 ? books : undefined});
  }
  if (drop || pos !== data.length) throw new Error("catalog fixture mismatch");
  return {sources, entries};
}

function readCatalog(dir) {
  const file = path.join(dir, "catalog.bin");
  if (fs.existsSync(file + ".gz")) return decodeCatalog(zlib.gunzipSync(fs.readFileSync(file + ".gz")));
  const legacy = path.join(dir, "catalog.json");
  return JSON.parse(fs.existsSync(legacy) ? fs.readFileSync(legacy, "utf8") : zlib.gunzipSync(fs.readFileSync(legacy + ".gz")).toString());
}
module.exports = {readCatalog, decodeCatalog};
