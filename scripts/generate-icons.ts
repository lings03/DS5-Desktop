// Renders the app icon into every bitmap the PWA and the Tauri bundle use.
//
//   bun run icons
//
// public/pwa-icon.svg is the icon from 32 px up; public/pwa-icon-small.svg is
// the simplified version used below 32 px (tray, title bar, small Explorer
// views), where the signal arcs and buttons would only be noise. Edit those
// two files, then run this script and commit what it writes.

import sharp from "sharp";
import { readFileSync, writeFileSync } from "node:fs";
import path from "node:path";

const root = path.resolve(import.meta.dir, "..");
const fullSvg = readFileSync(path.join(root, "public/pwa-icon.svg"));
const smallSvg = readFileSync(path.join(root, "public/pwa-icon-small.svg"));
const SVG_SIZE = 1024;
const SMALL_BELOW = 32;

const cache = new Map<number, Promise<Buffer>>();

function render(size: number): Promise<Buffer> {
  let png = cache.get(size);
  if (!png) {
    // Rasterise straight at the target size (density 72 = the SVG's own size)
    // rather than scaling a large bitmap down: edges stay crisper.
    png = sharp(size < SMALL_BELOW ? smallSvg : fullSvg, { density: (72 * size) / SVG_SIZE })
      .resize(size, size)
      .png({ compressionLevel: 9 })
      .toBuffer();
    cache.set(size, png);
  }
  return png;
}

// ICO with PNG-compressed entries (Windows Vista and later).
async function ico(sizes: number[]): Promise<Buffer> {
  const images = await Promise.all(sizes.map(render));
  const header = Buffer.alloc(6);
  header.writeUInt16LE(1, 2); // type: icon
  header.writeUInt16LE(sizes.length, 4);
  const directory = Buffer.alloc(16 * sizes.length);
  let offset = header.length + directory.length;
  sizes.forEach((size, i) => {
    const entry = i * 16;
    directory.writeUInt8(size >= 256 ? 0 : size, entry); // 0 means 256
    directory.writeUInt8(size >= 256 ? 0 : size, entry + 1);
    directory.writeUInt16LE(1, entry + 4); // colour planes
    directory.writeUInt16LE(32, entry + 6); // bits per pixel
    directory.writeUInt32LE(images[i].length, entry + 8);
    directory.writeUInt32LE(offset, entry + 12);
    offset += images[i].length;
  });
  return Buffer.concat([header, directory, ...images]);
}

// ICNS with PNG entries.
async function icns(entries: [type: string, size: number][]): Promise<Buffer> {
  const chunks = await Promise.all(
    entries.map(async ([type, size]) => {
      const png = await render(size);
      const head = Buffer.alloc(8);
      head.write(type, 0, "latin1");
      head.writeUInt32BE(png.length + 8, 4);
      return Buffer.concat([head, png]);
    }),
  );
  const head = Buffer.alloc(8);
  head.write("icns", 0, "latin1");
  head.writeUInt32BE(8 + chunks.reduce((sum, chunk) => sum + chunk.length, 0), 4);
  return Buffer.concat([head, ...chunks]);
}

const pngs: Record<string, number> = {
  "public/pwa-192x192.png": 192,
  "public/pwa-512x512.png": 512,
  "src-tauri/icons/32x32.png": 32,
  "src-tauri/icons/64x64.png": 64,
  "src-tauri/icons/128x128.png": 128,
  "src-tauri/icons/128x128@2x.png": 256,
  "src-tauri/icons/icon.png": 512,
  "src-tauri/icons/Square30x30Logo.png": 30,
  "src-tauri/icons/Square44x44Logo.png": 44,
  "src-tauri/icons/Square71x71Logo.png": 71,
  "src-tauri/icons/Square89x89Logo.png": 89,
  "src-tauri/icons/Square107x107Logo.png": 107,
  "src-tauri/icons/Square142x142Logo.png": 142,
  "src-tauri/icons/Square150x150Logo.png": 150,
  "src-tauri/icons/Square284x284Logo.png": 284,
  "src-tauri/icons/Square310x310Logo.png": 310,
  "src-tauri/icons/StoreLogo.png": 50,
};

for (const [file, size] of Object.entries(pngs)) {
  writeFileSync(path.join(root, file), await render(size));
}

// The executable, the installer and the tray all take their icon from here.
// 16/20/24 px come from the small artwork; 20 and 40 px cover 125 % scaling.
writeFileSync(path.join(root, "src-tauri/icons/icon.ico"), await ico([16, 20, 24, 32, 40, 48, 64, 256]));

writeFileSync(
  path.join(root, "src-tauri/icons/icon.icns"),
  await icns([
    ["icp4", 16],
    ["icp5", 32],
    ["icp6", 64],
    ["ic07", 128],
    ["ic08", 256],
    ["ic09", 512],
    ["ic10", 1024],
    ["ic11", 32],
    ["ic12", 64],
    ["ic13", 256],
    ["ic14", 512],
  ]),
);

console.log(`Wrote ${Object.keys(pngs).length} PNGs, icon.ico and icon.icns.`);
