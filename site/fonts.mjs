// Cuts the site's fonts down to what it uses. Run once, or when a script or weight is added; the results are kept
// in static/fonts. Needs: npm i subset-font @fontsource-variable/newsreader @fontsource-variable/anek-latin
// @fontsource/commit-mono @fontsource/tiro-devanagari-hindi @fontsource/tiro-telugu, in the folder it is run from.
import fs from "node:fs";
import { createRequire } from "node:module";
const subset = createRequire(process.cwd() + "/")("subset-font");
const out = new URL("static/fonts/", import.meta.url).pathname;
const latin = Array.from({ length: 95 }, (_, i) => String.fromCharCode(32 + i)).join("") + "\u00a0©·×–—‘’“”…→←↓↑↗≤≥°éü";
const jobs = [
  ["@fontsource-variable/newsreader/files/newsreader-latin-opsz-normal", "newsreader", latin, { opsz: 72, wght: { min: 300, max: 400 } }],
  ["@fontsource-variable/newsreader/files/newsreader-latin-opsz-italic", "newsreader-italic", latin, { opsz: 30, wght: 400 }],
  ["@fontsource-variable/anek-latin/files/anek-latin-latin-wght-normal", "anek", latin, { wght: { min: 400, max: 700 } }],
  ["@fontsource/commit-mono/files/commit-mono-latin-400-normal", "commit-mono", latin],
  ["@fontsource/tiro-devanagari-hindi/files/tiro-devanagari-hindi-devanagari-400-normal", "tiro-devanagari", "संगम"],
  ["@fontsource/tiro-telugu/files/tiro-telugu-telugu-400-normal", "tiro-telugu", "సంగమం"],
];
for (const [from, to, text, variationAxes] of jobs) {
  const font = await subset(fs.readFileSync(`node_modules/${from}.woff2`), text, { targetFormat: "woff2", variationAxes });
  fs.writeFileSync(`${out}${to}.woff2`, font);
  const pack = from.split("/files/")[0];
  fs.copyFileSync(`node_modules/${pack}/LICENSE`, `${out}${pack.split("/")[1]}.LICENSE.txt`);
  console.log(to, font.length);
}
