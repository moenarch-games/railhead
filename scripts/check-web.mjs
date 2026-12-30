// Opens web/dist (or a URL) in headless Chromium, starts a game, and writes pictures of it.
//
//   node scripts/check-web.mjs PLAYWRIGHT_DIRECTORY OUTPUT_DIRECTORY [URL] [--half 1|2]
//
// With target/shots/game.json, which the client's --screenshot writes, it then goes on with that
// game and builds in it: a tunnel, a line over another one, a bridge, track with a second one beside
// it, and a signal.
//
// `--half` makes only the first half, up to the bridge, or only the second, which goes on with
// target/shots/half.json, where the bridge stands: CI makes them side by side.
//
// Fails if the page reports an error or never draws. Chromium has no WebGPU here, so this looks at
// the WebGL 2 page, drawn on the CPU.
import { createServer } from "node:http";
import { mkdir, readFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { extname, join, resolve } from "node:path";
import { parseArgs } from "node:util";

const { values, positionals } = parseArgs({ options: { half: { type: "string" } }, allowPositionals: true });
const [playwright, output, given] = positionals;
const { half } = values;
if (!output || !["1", "2", undefined].includes(half)) {
  throw new Error("usage: check-web.mjs PLAYWRIGHT_DIRECTORY OUTPUT_DIRECTORY [URL] [--half 1|2]");
}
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
  await page.addInitScript(() => {
    const next = window.requestAnimationFrame.bind(window);
    // While `held` is a list, what wants to draw waits in it.
    window.requestAnimationFrame = (draw) => next((time) => {
      if (window.held) window.held.push(draw);
      else draw(time);
    });
  });
  const begun = Date.now();
  await page.goto(url);
  await page.waitForSelector("body[data-ready]", { timeout: 90_000 });
  console.log(`ready after ${Date.now() - begun} ms`);
  // Frames take seconds on the CPU, and the game takes all input up to a frame in that frame: wait
  // for one frame after each input, not for time. What is built is counted in the end, so an input
  // that got lost fails the check.
  const frames = (count) => page.evaluate((count) => new Promise((done) => {
    const next = () => count-- > 0 ? requestAnimationFrame(next) : done();
    next();
  }), count);
  const picture = async (name) => {
    await frames(2);
    console.log(`${name} after ${Date.now() - begun} ms`);
    // A page that goes on drawing on the CPU leaves no time for the picture, so it is held still.
    await page.evaluate(() => { window.held = []; });
    const bytes = await page.screenshot({ path: join(output, `${name}.png`), timeout: 180_000 });
    await page.evaluate(() => {
      const waiting = window.held;
      window.held = null;
      waiting.forEach((draw) => requestAnimationFrame(draw));
    });
    return bytes;
  };
  await picture("title");
  const click = async (x, y) => {
    await page.mouse.move(x, y);
    await frames(1);
    await page.mouse.down();
    await frames(1);
    await page.mouse.up();
    await frames(1);
  };
  const press = async (key) => {
    await page.keyboard.press(key, { delay: 50 });
    await frames(1);
  };
  if (half !== "2") {
    await click(640, 461);
    // The charters, the first of which is taken.
    await page.mouse.move(640, 600);
    // The whole map in sight: a picture of names over an empty sky takes 300 kB, with land 850.
    const map = await picture("charters");
    if (map.length < 550_000) throw new Error(`no land behind the charters: ${map.length} bytes`);
    await click(306, 668);
    await picture("play");
    // What it asks, by a click on the goal at the top.
    await click(400, 33);
    await picture("charter");
  }
  const shots = join(root, "../../target/shots");
  const begins = half === "2" ? "half.json" : "game.json";
  const save = await readFile(join(shots, begins), "utf8").catch(() => null);
  if (half && !save) throw new Error(`no ${begins} in ${shots}`);
  if (save) {
    // The same holds for leaving it.
    await page.evaluate(() => { window.held = []; });
    await page.goto("about:blank");
    await page.goto(url);
    await page.evaluate((text) => localStorage.setItem("railhead/game.json", text), save);
    await page.reload();
    await page.waitForSelector("body[data-ready]", { timeout: 90_000 });
    await frames(3);
    await click(640, 395);
    await picture("resumed");
    // What --screenshot found places for. The save, which the menu writes, shows what was built.
    const places = JSON.parse(await readFile(join(shots, "clicks.json"), "utf8"));
    const count = (text, kind) =>
      JSON.parse(text).commands.filter(([, command]) => command[kind]).length;
    const build = async (key, name, kind, clicks) => {
      if (!clicks) return problems.push(`--screenshot found no place for the ${name}`);
      await press("Escape");
      await press(key);
      for (const at of clicks.slice(0, -1)) await click(...at);
      await page.mouse.move(...clicks.at(-1));
      await picture(`${name}-planned`);
      await click(...clicks.at(-1));
      await picture(`${name}-built`);
      expected[kind] = (expected[kind] ?? count(save, kind)) + 1;
    };
    const expected = {};
    if (half !== "2") {
      // Through the hills by the player's word; pressed twice more, the choice is back where it began.
      await press("KeyT");
      await press("KeyU");
      await build("KeyT", "tunnel", "LayTrack", places.tunnel);
      await press("KeyU");
      await press("KeyU");
      await press("Escape");
      await build("KeyT", "over", "LayTrack", places.over);
      await press("Escape");
      await build("KeyT", "bridge", "LayTrack", places.bridge);
      await press("Escape");
    }
    if (half !== "1") {
      await build("KeyT", "track", "LayTrack", places.track);
      await press("Escape");
      // The second track beside a part of the line, as the places were found.
      await press("KeyN");
      await press("KeyO");
      await build("KeyN", "second", "LaySecond", places.second && [places.second]);
      await build("KeyF", "signal", "PlaceSignal", places.signal && [places.signal]);
      await press("Escape");
      await press("KeyV");
      await picture("traffic");
      await press("KeyV");
      if (places.survey) {
        await press("KeyP");
        for (const at of places.survey) await click(...at);
        // The surveyor works while the picture goes on.
        await frames(60);
        await picture("survey");
        await press("Escape");
        await press("Escape");
      } else {
        problems.push("--screenshot found no two places for the surveyor");
      }
    }
    // The menu, and back to the game.
    await click(1227, 33);
    await click(640, 392);
    const saved = await page.evaluate(() => localStorage.getItem("railhead/game.json"));
    for (const [kind, wanted] of Object.entries(expected)) {
      if (count(saved, kind) !== wanted) problems.push(`${kind}: ${count(saved, kind)}, not ${wanted}`);
    }
    if (half !== "1") {
      await press("Escape");
      await press("Digit1");
      await click(1100, 118);
      await frames(12);
      await picture("train");
    }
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
