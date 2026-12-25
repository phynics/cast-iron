// Draws the PNG app icons from web/icons/icon.svg and writes the new `?v=` hashes into index.html
// and the manifest. Draws the icon of the single HTML file from web/prepared/icon.svg. Dev-only: run it after a change of the drawing and commit what it writes.
//
//   node tests/e2e/render-icons.mjs
//
// Home screens need PNGs (docs/decisions/2026-12-25-app-icons-are-drawn-from-one-svg.md).
import { chromium } from "@playwright/test";
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import zlib from "node:zlib";

const web = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../web");
const icons = path.join(web, "icons");

// `any` keeps the round corners of the drawing. iOS and Android cut the corners themselves, so they
// get a full square, and Android may show only the middle 80% of a maskable icon.
const targets = [
  { file: "icon-192.png", size: 192, shape: "any" },
  { file: "icon-512.png", size: 512, shape: "any" },
  { file: "icon-maskable-512.png", size: 512, shape: "maskable" },
  { file: "apple-touch-icon.png", size: 180, shape: "square" },
];

/** RGBA pixels of the drawing. It is drawn at four times the size and averaged, because a browser
 * adds noise to gradients, which would double the size of the files. */
function draw(page, svg, { size, shape }) {
  return page.evaluate(async ({ svg, size, shape }) => {
    const scale = 4;
    const doc = new DOMParser().parseFromString(svg, "image/svg+xml");
    doc.documentElement.setAttribute("width", size * scale);
    doc.documentElement.setAttribute("height", size * scale);
    if (shape !== "any") for (const rect of doc.querySelectorAll("#tile rect")) rect.removeAttribute("rx");
    if (shape === "maskable") doc.querySelector("#art").setAttribute("transform", "translate(66 68) scale(.75)");
    const image = new Image();
    image.src = `data:image/svg+xml,${encodeURIComponent(new XMLSerializer().serializeToString(doc))}`;
    await image.decode();
    const wide = size * scale;
    const context = new OffscreenCanvas(wide, wide).getContext("2d");
    context.drawImage(image, 0, 0);
    const from = context.getImageData(0, 0, wide, wide).data;
    const to = [];
    for (let y = 0; y < size; y++) {
      for (let x = 0; x < size; x++) {
        const sum = [0, 0, 0, 0];
        for (let i = 0; i < scale * scale; i++) {
          const at = ((y * scale + Math.floor(i / scale)) * wide + x * scale + (i % scale)) * 4;
          const alpha = from[at + 3];
          for (let c = 0; c < 3; c++) sum[c] += from[at + c] * alpha;
          sum[3] += alpha;
        }
        for (let c = 0; c < 3; c++) to.push(sum[3] ? Math.round(sum[c] / sum[3]) : 0);
        to.push(Math.round(sum[3] / (scale * scale)));
      }
    }
    return to;
  }, { svg, size, shape });
}

function chunk(type, data) {
  const body = Buffer.concat([Buffer.from(type), data]);
  const out = Buffer.alloc(body.length + 8);
  out.writeUInt32BE(data.length, 0);
  body.copy(out, 4);
  out.writeUInt32BE(zlib.crc32(body), body.length + 4);
  return out;
}

/** A PNG without loss. Tries each row filter for the whole picture and keeps the smallest file. */
function encode(rgba, size) {
  const opaque = rgba.every((value, i) => i % 4 !== 3 || value === 255);
  const pixels = Buffer.from(opaque ? rgba.filter((_, i) => i % 4 !== 3) : rgba);
  const bpp = opaque ? 3 : 4;
  const stride = size * bpp;
  const at = (x, y) => (x < 0 || y < 0 ? 0 : pixels[y * stride + x]);
  const guesses = [
    () => 0,
    (a) => a,
    (_, b) => b,
    (a, b) => (a + b) >> 1,
    (a, b, c) => {
      const [pa, pb, pc] = [Math.abs(b - c), Math.abs(a - c), Math.abs(a + b - 2 * c)];
      return pa <= pb && pa <= pc ? a : pb <= pc ? b : c;
    },
  ];
  const packed = guesses.map((guess, filter) => {
    const raw = Buffer.alloc((stride + 1) * size);
    for (let y = 0; y < size; y++) {
      raw[y * (stride + 1)] = filter;
      for (let x = 0; x < stride; x++) {
        raw[y * (stride + 1) + 1 + x] = at(x, y) - guess(at(x - bpp, y), at(x, y - 1), at(x - bpp, y - 1));
      }
    }
    return zlib.deflateSync(raw, { level: 9, memLevel: 9 });
  });
  const smallest = packed.reduce((best, data) => (data.length < best.length ? data : best));
  const header = Buffer.alloc(13);
  header.writeUInt32BE(size, 0);
  header.writeUInt32BE(size, 4);
  header.set([8, opaque ? 2 : 6], 8);
  return Buffer.concat([
    Buffer.from("\x89PNG\r\n\x1a\n", "latin1"),
    chunk("IHDR", header),
    chunk("IDAT", smallest),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

const svg = fs.readFileSync(path.join(icons, "icon.svg"), "utf8");
const browser = await chromium.launch(process.env.CHROME ? { executablePath: process.env.CHROME } : {});
const page = await browser.newPage();
const written = [["icon.svg", Buffer.from(svg)]];
for (const target of targets) {
  const png = encode(await draw(page, svg, target), target.size);
  fs.writeFileSync(path.join(icons, target.file), png);
  written.push([target.file, png]);
}
const prepared = path.join(web, "prepared");
const egg = { size: 192, shape: "any" };
fs.writeFileSync(
  path.join(prepared, "icon-192.png"),
  encode(await draw(page, fs.readFileSync(path.join(prepared, "icon.svg"), "utf8"), egg), egg.size),
);
await browser.close();

for (const name of ["index.html", "manifest.webmanifest"]) {
  const file = path.join(web, name);
  let text = fs.readFileSync(file, "utf8");
  for (const [icon, bytes] of written) {
    const hash = createHash("sha256").update(bytes).digest("hex").slice(0, 8);
    text = text.replaceAll(new RegExp(`icons/${icon.replace(".", "\\.")}\\?v=[0-9a-f]*`, "g"), `icons/${icon}?v=${hash}`);
  }
  fs.writeFileSync(file, text);
}
for (const [icon, bytes] of written) console.log(`${icon}: ${bytes.length} bytes`);
