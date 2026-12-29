// Draws the game where there is no WebGPU: render-engine's Three.js package mirrors the Rust world
// (crates/railhead-client/src/gpu/webgl.rs), its emitters move the smoke, and a canvas over it takes
// the UI items.
let lane;

export async function start(canvas) {
  const [three, engine, world, particles] = await Promise.all([
    import("./three/build/three.module.js"),
    import("./packages/three-lighting/dist/index.js"),
    import("./packages/three-lighting/dist/world-mirror.js"),
    import("./packages/three-lighting/dist/particles.js"),
    document.fonts.load('600 18px "Barlow Semi Condensed"'),
  ]);
  const renderer = new three.WebGLRenderer({ canvas, powerPreference: "high-performance" });
  if (!renderer.extensions.has("EXT_color_buffer_float")) {
    throw new Error("the game needs WebGL 2 with floating-point render targets");
  }
  const mirror = new world.WorldMirror({ renderer });
  const scene = new three.Scene();
  scene.add(mirror.root);
  const hud = document.createElement("canvas");
  hud.style.pointerEvents = "none";
  hud.setAttribute("aria-hidden", "true");
  canvas.after(hud);
  canvas.dataset.renderer = "webgl2";
  lane = {
    three, engine, world, particles, renderer, mirror, scene,
    luts: await engine.loadToneMappingLuts(),
    // Field, shape and near limit come with each frame.
    camera: new three.PerspectiveCamera(),
    hud: hud.getContext("2d"),
    emitters: [],
  };
  // Whether the processor draws, which takes seconds for all there is to see: the game then shows less.
  const info = renderer.extensions.get("WEBGL_debug_renderer_info");
  const card = info ? renderer.getContext().getParameter(info.UNMASKED_RENDERER_WEBGL) : "";
  return /swiftshader|llvmpipe|softpipe|basic render/i.test(card);
}

// Every effect is cut out by the same `side` by `side` picture of RGBA texels.
export function addEmitter(description, side, picture) {
  const { three, particles, scene, emitters } = lane;
  if (!lane.puff) {
    lane.puff = new three.DataTexture(picture.slice(), side, side);
    lane.puff.colorSpace = three.SRGBColorSpace;
    lane.puff.minFilter = three.LinearMipmapLinearFilter;
    lane.puff.magFilter = three.LinearFilter;
    lane.puff.generateMipmaps = true;
    lane.puff.needsUpdate = true;
  }
  const texture = { texture: lane.puff, mapping: "modulate", flipbook: null };
  const emitter = new particles.ParticleEmitter({ ...JSON.parse(description), texture });
  scene.add(emitter);
  return emitters.push(emitter) - 1;
}

export function burst(emitter, count, place) {
  lane.emitters[emitter].burst(count, new lane.three.Matrix4().fromArray(place));
}

export function step(seconds) {
  for (const emitter of lane.emitters) emitter.step(seconds);
}

export function draw(commands, data, items, width, height) {
  const { engine, world, renderer, mirror, scene, camera, hud } = lane;
  if (renderer.domElement.width !== width || renderer.domElement.height !== height) {
    renderer.setSize(width, height, false);
    hud.canvas.width = width;
    hud.canvas.height = height;
  }
  mirror.apply({ commands, data });
  const isFirst = !lane.lighting;
  lane.lighting ??= new engine.Lighting(lane.luts, world.sceneLightingOptions(mirror.scene));
  world.sceneCamera(camera, mirror.scene, width / height);
  mirror.prepare(lane.lighting, camera, height);
  // The first frame compiles the particles' shaders; later ones leave out what has no particles.
  for (const emitter of lane.emitters) emitter.visible = isFirst || emitter.aliveCount > 0;
  lane.lighting.render(renderer, scene, camera, null, width, height);
  paint(hud, items);
}

const srgb = (value) =>
  Math.round(255 * (value <= 0.0031308 ? 12.92 * value : 1.055 * value ** (1 / 2.4) - 0.055));

// Ten floats an item: a glyph's code point or 0 for a rectangle, place, extent, corner radius and
// linear colour with straight alpha.
function paint(ctx, items) {
  ctx.clearRect(0, 0, ctx.canvas.width, ctx.canvas.height);
  let color = "";
  let size = 0;
  for (let i = 0; i < items.length; i += 10) {
    const [tag, x, y, w, h, radius, r, g, b, a] = items.subarray(i, i + 10);
    const wanted = `rgb(${srgb(r)} ${srgb(g)} ${srgb(b)} / ${a})`;
    if (wanted !== color) ctx.fillStyle = color = wanted;
    if (tag > 0) {
      if (size !== w) ctx.font = `600 ${(size = w)}px "Barlow Semi Condensed"`;
      ctx.fillText(String.fromCodePoint(tag), x, y);
    } else {
      ctx.beginPath();
      ctx.roundRect(x, y, w, h, radius);
      ctx.fill();
    }
  }
}
