// Draws the game where there is no WebGPU: render-engine's Three.js package mirrors the Rust world
// (crates/railhead-client/src/gpu/webgl.rs) and a canvas over it takes the UI items.
let lane;

export async function start(canvas) {
  const [three, engine, world] = await Promise.all([
    import("./three/build/three.module.js"),
    import("./packages/three-lighting/dist/index.js"),
    import("./packages/three-lighting/dist/world-mirror.js"),
    document.fonts.load('600 18px "Barlow Semi Condensed"'),
  ]);
  const renderer = new three.WebGLRenderer({ canvas, powerPreference: "high-performance" });
  if (!renderer.extensions.has("EXT_color_buffer_float")) {
    throw new Error("the game needs WebGL 2 with floating-point render targets");
  }
  const mirror = new world.WorldMirror();
  const scene = new three.Scene();
  scene.add(mirror.root);
  const hud = document.createElement("canvas");
  hud.style.pointerEvents = "none";
  hud.setAttribute("aria-hidden", "true");
  canvas.after(hud);
  canvas.dataset.renderer = "webgl2";
  lane = {
    engine, world, renderer, mirror, scene,
    luts: await engine.loadToneMappingLuts(),
    // Field, shape and near limit come with each frame; the whole map is in sight from far up.
    camera: new three.PerspectiveCamera(50, 1, 1, 20_000),
    hud: hud.getContext("2d"),
  };
}

export function draw(commands, data, sceneJson, items, width, height) {
  const { engine, world, renderer, mirror, scene, camera, hud } = lane;
  if (renderer.domElement.width !== width || renderer.domElement.height !== height) {
    renderer.setSize(width, height, false);
    hud.canvas.width = width;
    hud.canvas.height = height;
  }
  mirror.apply({ commands, data });
  const frame = JSON.parse(sceneJson);
  lane.lighting ??= new engine.Lighting(lane.luts, world.sceneLightingOptions(frame));
  world.sceneCamera(camera, frame, width / height);
  world.applyScene(lane.lighting, frame);
  lane.lighting.debandDither = true;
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
