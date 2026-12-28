// Draws the still pictures from the same river map: the one for browsers without JavaScript, the one that links show,
// and the icon. Run it after changing river.js, from a folder where playwright (and a browser for it) is installed:
//     python3 -m http.server -d site 8000 &   then   node site/images.mjs http://localhost:8000/
import fs from "node:fs";
import { createRequire } from "node:module";
const need = createRequire(process.cwd() + "/");
const { chromium } = need("playwright");
let executablePath;
try { executablePath = await (need("@sparticuz/chromium").default ?? need("@sparticuz/chromium")).executablePath(); } catch { /* playwright's own browser */ }
const at = process.argv[2], out = new URL("static/img/", import.meta.url).pathname;
const browser = await chromium.launch({ executablePath, args: ["--no-sandbox"] });
const page = await browser.newPage({ viewport: { width: 1200, height: 630 } });
await page.goto(at + "static/"); // any page of that server will do
const draw = (w, h, x, y, k, type) => page.evaluate(async ([at, w, h, x, y, k, type]) => {
  const { confluence } = await import(at + "static/js/river.js");
  const canvas = new OffscreenCanvas(w, h), c = canvas.getContext("2d"), plate = confluence();
  if (type === "image/png") { c.fillStyle = "#f8f6f0"; c.fillRect(0, 0, w, h); }
  c.translate(x, y); c.scale(k, k);
  for (let i = 0; i < plate.bands; i++) plate.band(c, 0, i);
  plate.water(c, 0, 1);
  const blob = await canvas.convertToBlob({ type, quality: 0.86 });
  return [...new Uint8Array(await blob.arrayBuffer())];
}, [at, w, h, x, y, k, type]);
fs.writeFileSync(out + "confluence.webp", Buffer.from(await draw(1600, 1000, 0, 0, 1, "image/webp")));
const map = Buffer.from(await draw(2400, 1260, 40, -120, 1.44, "image/png")).toString("base64");
await page.setContent(`<style>
@font-face{font-family:N;src:url(${at}static/fonts/newsreader.woff2);font-weight:300 400}@font-face{font-family:A;src:url(${at}static/fonts/anek.woff2);font-weight:400 700}
@font-face{font-family:D;src:url(${at}static/fonts/tiro-devanagari.woff2)}
body{margin:0;width:1200px;height:630px;background:#f8f6f0 url(data:image/png;base64,${map}) 0 0/1200px 630px;color:#17201f;position:relative}
h1{font:300 138px/.92 N;letter-spacing:-.035em;margin:0;position:absolute;left:64px;top:206px}p{font:400 27px/1.4 A;position:absolute;left:68px;top:492px;margin:0;width:440px}
b{font:400 42px/1 N;position:absolute;left:66px;top:56px;letter-spacing:-.02em}b i{font:33px/1 D;color:#0a6a9a;letter-spacing:0;margin-left:6px}</style>
<b>Sangam <i>संगम</i></b><h1>Ask the<br>raw file.</h1><p>A small language for questions about big JSON, CSV, logs and source trees.</p>`);
await page.evaluate(() => document.fonts.ready); await page.waitForTimeout(400);
await page.screenshot({ path: out + "social.png" });
// One for each inner page, with its own words over another piece of the map.
fs.mkdirSync(out + "social", { recursive: true });
const pages = new URL("pages/", import.meta.url).pathname;
let turn = 0;
for (const file of fs.readdirSync(pages).filter((x) => x.endsWith(".html"))) {
  const card = fs.readFileSync(pages + file, "utf8").split("\n---\n")[0].match(/^card: (.*)$/m)?.[1];
  if (!card) continue;
  await page.evaluate(([card, x]) => {
    document.querySelector("h1").textContent = card;
    Object.assign(document.querySelector("h1").style, { fontSize: card.length > 22 ? "96px" : "112px", width: "640px", top: "auto", bottom: "168px", lineHeight: ".98" });
    Object.assign(document.querySelector("p").style, { top: "auto", bottom: "56px", width: "460px" });
    document.querySelector("p").textContent = "Sangam: ask big raw files, with nothing to load first.";
    document.body.style.backgroundRepeat = "no-repeat";
    document.body.style.backgroundPosition = `${x}px 0`;
  }, [card, 210 + (turn++ % 3) * 45]);
  await page.screenshot({ path: `${out}social/${file.replace(".html", ".jpg")}`, type: "jpeg", quality: 84 });
}
await page.setViewportSize({ width: 180, height: 180 });
await page.setContent(`<style>body{margin:0;background:#f8f6f0}img{width:180px;display:block}</style><img src="${at}static/img/mark.svg">`);
await page.waitForTimeout(300);
await page.screenshot({ path: out + "mark.png" });
await browser.close();
