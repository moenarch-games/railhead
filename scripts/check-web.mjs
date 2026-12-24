// Opens web/dist (or a URL) in headless Chromium, starts a game, and writes pictures of it.
//
//   node scripts/check-web.mjs PLAYWRIGHT_DIRECTORY OUTPUT_DIRECTORY [URL]
//
// With target/shots/game.json, which the client's --screenshot writes, it then goes on with that
// game and builds in it, a bridge too.
//
// Fails if the page reports an error or never draws. Chromium has no WebGPU here, so this looks at
// the WebGL 2 page, drawn on the CPU.
import { createServer } from "node:http";
import { mkdir, readFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { extname, join, resolve } from "node:path";

const [playwright, output, given] = process.argv.slice(2);
if (!output) throw new Error("usage: check-web.mjs PLAYWRIGHT_DIRECTORY OUTPUT_DIRECTORY [URL]");
const { chromium } = createRequire(join(resolve(playwright), "x.js"))("playwright-core");
await mkdir(output, { recursive: true });

const types = {
  ".html": "text/html", ".js": "text/javascript", ".wasm": "application/wasm",
  ".ttf": "font/ttf", ".ktx2": "image/ktx2",
};
const root = resolve(import.meta.dirname, "../web/dist");
const server = createServer(async (request, response) => {
  const path = new URL(request.url, "http://x").pathname.replace(/\/$/, "/index.html");
  try {
    const body = await readFile(join(root, path));
    response.writeHead(200, { "content-type": types[extname(path)] ?? "application/octet-stream" });
    response.end(body);
  } catch {
    response.writeHead(404).end();
  }
});
if (!given) await new Promise((done) => server.listen(0, "127.0.0.1", done));
const url = given ?? `http://127.0.0.1:${server.address().port}/`;

const browser = await chromium.launch({
  args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"],
});
try {
  const page = await browser.newPage({ viewport: { width: 1280, height: 720 } });
  const problems = [];
  page.on("pageerror", (error) => {
    if (!String(error).includes("Using exceptions for control flow")) problems.push(String(error));
  });
  page.on("console", (message) => console.log(`console ${message.type()}: ${message.text()}`));
  page.on("response", (response) => {
    if (response.status() >= 400) problems.push(`${response.status()} ${response.url()}`);
  });
  const begun = Date.now();
  await page.goto(url);
  await page.waitForSelector("body[data-ready]", { timeout: 90_000 });
  console.log(`ready after ${Date.now() - begun} ms`);
  // Frames take long on the CPU, and input counts in the frame after it: wait for frames, not time.
  const frames = (count) => page.evaluate((count) => new Promise((done) => {
    const next = () => count-- > 0 ? requestAnimationFrame(next) : done();
    next();
  }), count);
  const picture = async (name) => {
    await frames(3);
    console.log(`${name} after ${Date.now() - begun} ms`);
    await page.screenshot({ path: join(output, `${name}.png`), timeout: 90_000 });
  };
  await picture("title");
  const click = async (x, y) => {
    await page.mouse.move(x, y);
    await frames(2);
    await page.mouse.down();
    await frames(2);
    await page.mouse.up();
    await frames(3);
  };
  const press = async (key) => {
    await page.keyboard.press(key, { delay: 50 });
    await frames(3);
  };
  await click(640, 461);
  await picture("play");
  const shots = join(root, "../../target/shots");
  const save = await readFile(join(shots, "game.json"), "utf8").catch(() => null);
  if (save) {
    await page.goto("about:blank");
    await page.goto(url);
    await page.evaluate((text) => localStorage.setItem("railhead/game.json", text), save);
    await page.reload();
    await page.waitForSelector("body[data-ready]", { timeout: 90_000 });
    await frames(3);
    await click(640, 395);
    await picture("resumed");
    // A station in the open, then the first train in the list.
    await press("KeyB");
    await click(560, 300);
    await picture("built");
    // Track across the river, where --screenshot found a place for it. The money left shows that
    // it was built: the save the page writes holds the command.
    const crossing = await readFile(join(shots, "bridge.json"), "utf8").then(JSON.parse, () => null);
    if (crossing) {
      await press("Escape");
      await press("KeyT");
      await click(...crossing[0]);
      await page.mouse.move(...crossing[1]);
      await picture("bridge-planned");
      await click(...crossing[1]);
      await picture("bridge-built");
      const laid = () => page.evaluate(() =>
        JSON.parse(localStorage.getItem("railhead/game.json")).commands
          .filter(([, command]) => command.LayTrack).length);
      const before = JSON.parse(save).commands.filter(([, command]) => command.LayTrack).length;
      await press("Digit1");
      const until = Date.now() + 60_000;
      while ((await laid()) <= before && Date.now() < until) await page.waitForTimeout(1_000);
      if ((await laid()) <= before) problems.push("the bridge was not built");
    }
    await press("Escape");
    await press("Digit1");
    await click(1100, 118);
    await frames(12);
    await picture("train");
  }
  const failure = await page.textContent("#failure");
  if (failure) problems.push(failure);
  const renderer = await page.evaluate(() => document.querySelector("canvas")?.dataset.renderer);
  console.log(`renderer: ${renderer ?? "webgpu"}`);
  if (problems.length > 0) throw new Error(problems.join("\n"));
} finally {
  await browser.close();
  server.close();
}
