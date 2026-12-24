// Blocks: a small grid, its light and its mesh.
const T3 = THREE, V = (x, y, z) => new T3.Vector3(x, y, z);
const tile = n => { const i = DATA.tiles.indexOf(n); if (i < 0) throw Error("No tile " + n); return i; };
const KIND = [null], ID = {};
const kind = (name, side, more = {}) => { ID[name] = KIND.length; KIND.push({ ...more, side: tile(side), top: tile(more.top ?? side), low: tile(more.low ?? more.top ?? side), solid: !more.clear && !more.shape, front: more.front ? tile(more.front) : null }); };
for (const n of ["stone", "dirt", "sand", "gravel", "planks_spruce", "planks_oak", "cobblestone", "cobblestone_mossy", "sandstone_carved", "sandstone_smooth", "coal_ore", "iron_ore", "gold_ore", "diamond_ore", "snow", "stonebrick", "stonebrick_mossy", "stonebrick_carved", "bookshelf"]) kind(n, n);
kind("grass", "grass_side", { top: "grass_top", low: "dirt" });
kind("snowed", "grass_side_snowed", { top: "snow", low: "dirt" });
kind("log", "log_spruce", { top: "log_spruce_top" });
kind("oak", "log_oak", { top: "log_oak_top" });
kind("sandstone", "sandstone_normal", { top: "sandstone_top" });
kind("leaves", "leaves_spruce", { clear: true, dim: 1 });
kind("glass", "glass", { clear: true, alone: true });
kind("ice", "ice", {});
kind("cactus", "cactus_side", { top: "cactus_top", clear: true });
kind("glowstone", "glowstone", { glow: 15 });
kind("lamp", "redstone_lamp_on", { glow: 15 });
kind("lantern", "pumpkin_side", { top: "pumpkin_top", front: "pumpkin_face_on", glow: 14 });
kind("torch", "torch_on", { shape: "torch", glow: 14 });
kind("water", "water_still", { liquid: true, clear: true, alone: true, dim: 1 });
kind("lava", "lava_still", { clear: true, alone: true, glow: 15 });
for (const n of ["tallgrass", "fern", "flower_rose", "flower_dandelion", "deadbush"]) kind(n, n, { shape: "cross" });

const FACES = [
  { d: [1, 0, 0], c: [[1, 0, 1], [1, 0, 0], [1, 1, 0], [1, 1, 1]] }, { d: [-1, 0, 0], c: [[0, 0, 0], [0, 0, 1], [0, 1, 1], [0, 1, 0]] },
  { d: [0, 1, 0], c: [[0, 1, 1], [1, 1, 1], [1, 1, 0], [0, 1, 0]] }, { d: [0, -1, 0], c: [[0, 0, 0], [1, 0, 0], [1, 0, 1], [0, 0, 1]] },
  { d: [0, 0, 1], c: [[0, 0, 1], [1, 0, 1], [1, 1, 1], [0, 1, 1]] }, { d: [0, 0, -1], c: [[1, 0, 0], [0, 0, 0], [0, 1, 0], [1, 1, 0]] },
];
const UV = [[0, 0], [1, 0], [1, 1], [0, 1]];

class Land {
  constructor(size, high) { this.n = size; this.h = high; this.cells = new Uint8Array(size * size * high); }
  at(x, y, z) { return (y * this.n + z) * this.n + x; }
  has(x, y, z) { return x >= 0 && z >= 0 && y >= 0 && x < this.n && z < this.n && y < this.h; }
  get(x, y, z) { return this.has(x, y, z) ? this.cells[this.at(x, y, z)] : y < 0 || y < this.h ? 1 : 0; }
  set(x, y, z, name) { if (this.has(x, y, z)) this.cells[this.at(x, y, z)] = name ? ID[name] : 0; }
  fill(x0, y0, z0, x1, y1, z1, name) { for (let y = y0; y <= y1; y++) for (let z = z0; z <= z1; z++) for (let x = x0; x <= x1; x++) this.set(x, y, z, name); }
  top(x, z) { for (let y = this.h - 1; y > 0; y--) { const k = KIND[this.get(x, y, z)]; if (k?.solid) return y; } return 0; }
  light() {
    const { n, h, cells } = this, glow = new Uint8Array(cells.length), sky = new Uint8Array(cells.length);
    const flood = (map, queue) => {
      for (let i = 0; i < queue.length; i++) {
        const at = queue[i], x = at % n, z = ((at / n) | 0) % n, y = (at / (n * n)) | 0, now = map[at];
        if (now < 2) continue;
        for (const { d } of FACES) {
          const X = x + d[0], Y = y + d[1], Z = z + d[2];
          if (!this.has(X, Y, Z)) continue;
          const to = this.at(X, Y, Z), k = KIND[cells[to]];
          const next = now - 1 - (k?.dim ?? 0);
          if (k?.solid || map[to] >= next) continue;
          map[to] = next; queue.push(to);
        }
      }
    };
    const lit = [], open = [];
    for (let i = 0; i < cells.length; i++) { const k = KIND[cells[i]]; if (k?.glow) { glow[i] = k.glow; lit.push(i); } }
    for (let z = 0; z < n; z++) for (let x = 0; x < n; x++) for (let y = h - 1; y >= 0; y--) {
      const i = this.at(x, y, z), k = KIND[cells[i]]; if (k?.solid || k?.dim) break; sky[i] = 15; open.push(i);
    }
    this.lit = lit.slice(); flood(glow, lit); flood(sky, open);
    this.glow = glow; this.sky = sky;
  }
  mesh() {
    this.light();
    const make = () => ({ p: [], n: [], c: [], t: [], l: [], i: [] }), out = { ground: make(), plants: make(), water: make() };
    const lamp = (x, y, z) => this.has(x, y, z) ? this.at(x, y, z) : -1;
    const quad = (m, points, normal, layer, ao, light, uv = UV) => {
      const s = m.p.length / 3;
      points.forEach((p, i) => { m.p.push(...p); m.n.push(...normal); m.c.push(ao[i], ao[i], ao[i]); m.t.push(uv[i][0], uv[i][1], layer); m.l.push(light[i][0], light[i][1]); });
      m.i.push(...(ao[0] + ao[2] >= ao[1] + ao[3] ? [s, s + 1, s + 2, s, s + 2, s + 3] : [s + 1, s + 2, s + 3, s + 1, s + 3, s]));
    };
    for (let y = 0; y < this.h; y++) for (let z = 0; z < this.n; z++) for (let x = 0; x < this.n; x++) {
      const id = this.cells[this.at(x, y, z)]; if (!id) continue;
      const k = KIND[id], own = this.at(x, y, z);
      if (k.shape === "cross") {
        const l = Array(4).fill([this.glow[own] / 15, this.sky[own] / 15]), a = .15, b = .85;
        for (const [p, q] of [[[a, a], [b, b]], [[b, b], [a, a]], [[a, b], [b, a]], [[b, a], [a, b]]])
          quad(out.plants, [[x + p[0], y, z + p[1]], [x + q[0], y, z + q[1]], [x + q[0], y + 1, z + q[1]], [x + p[0], y + 1, z + p[1]]], [0, 1, 0], k.side, [.75, .75, 1, 1], l);
        continue;
      }
      FACES.forEach(({ d, c }, f) => {
        if (k.shape === "torch") {
          const at = c.map(([a, b, e]) => [x + 7 / 16 + a / 8, y + b * 10 / 16, z + 7 / 16 + e / 8]);
          const uv = f === 2 || f === 3 ? [[7, 8], [9, 8], [9, 10], [7, 10]] : [[7, 0], [9, 0], [9, 10], [7, 10]];
          quad(out.plants, at, d, k.side, [1, 1, 1, 1], Array(4).fill([1.6, 1]), uv.map(u => u.map(v => v / 16)));
          return;
        }
        const X = x + d[0], Y = y + d[1], Z = z + d[2], next = KIND[this.get(X, Y, Z)];
        if (next?.solid || (k.alone && next === k)) return;
        const axes = [0, 1, 2].filter(a => !d[a]), ao = [], light = [];
        for (const corner of c) {
          const step = a => { const s = [0, 0, 0]; s[a] = corner[a] * 2 - 1; return s; };
          const [u, v] = axes.map(step), cells = [[X, Y, Z], [X + u[0], Y + u[1], Z + u[2]], [X + v[0], Y + v[1], Z + v[2]], [X + u[0] + v[0], Y + u[1] + v[1], Z + u[2] + v[2]]];
          const full = cells.map(q => KIND[this.get(...q)]?.solid ? 1 : 0);
          ao.push([1, .8, .62, .45][full[1] && full[2] ? 3 : full[1] + full[2] + full[3]]);
          let g = 0, s = 0, count = 0;
          cells.forEach((q, i) => { const at = lamp(...q); if (full[i] || at < 0) return; g += this.glow[at]; s += this.sky[at]; count++; });
          light.push(count ? [g / count / 15, s / count / 15] : [0, 1]);
        }
        const up = k.liquid && !KIND[this.get(x, y + 1, z)]?.liquid ? .875 : 1;
        const layer = f === 2 ? k.top : f === 3 ? k.low : f === 4 && k.front != null ? k.front : k.side;
        const m = k.liquid ? out.water : out.ground;
        quad(m, c.map(([a, b, e]) => [x + a, y + b * up, z + e]), d, layer, k.glow ? [1, 1, 1, 1] : ao, k.glow ? Array(4).fill([1.7, 1]) : light);
      });
    }
    const group = new T3.Group();
    for (const [name, m] of Object.entries(out)) {
      if (!m.i.length) continue;
      const g = new T3.BufferGeometry();
      for (const [key, list, size] of [["position", m.p, 3], ["normal", m.n, 3], ["color", m.c, 3], ["spot", m.t, 3], ["lit", m.l, 2]]) g.setAttribute(key, new T3.Float32BufferAttribute(list, size));
      g.setIndex(m.i);
      const mesh = new T3.Mesh(g, name === "water" ? water : ground);
      mesh.castShadow = name === "ground"; mesh.receiveShadow = true; mesh.renderOrder = name === "water" ? 2 : 0;
      group.add(mesh);
    }
    const spots = this.lit.filter(i => KIND[this.cells[i]].shape || KIND[this.cells[i]].solid);
    const dots = new T3.BufferGeometry();
    dots.setAttribute("position", new T3.Float32BufferAttribute(spots.flatMap(i => [i % this.n + .5, ((i / (this.n * this.n)) | 0) + .55, ((i / this.n) | 0) % this.n + .5]), 3));
    group.add(new T3.Points(dots, halo));
    return group;
  }
}

const sheet = new T3.DataArrayTexture(new Uint8Array(DATA.tiles.length * 1024), 16, 16, DATA.tiles.length);
Object.assign(sheet, { format: T3.RGBAFormat, colorSpace: T3.SRGBColorSpace, magFilter: T3.NearestFilter, minFilter: T3.LinearMipmapLinearFilter, wrapS: T3.RepeatWrapping, wrapT: T3.RepeatWrapping, generateMipmaps: true, anisotropy: 8 });
const load = src => new Promise((ok, no) => { const i = new Image(); i.onload = () => ok(i); i.onerror = no; i.src = src; });
const pixels = image => { const c = document.createElement("canvas"); c.width = image.width; c.height = image.height; const x = c.getContext("2d", { willReadFrequently: true }); x.drawImage(image, 0, 0); return x.getImageData(0, 0, c.width, c.height).data; };
const shared = { sheet: { value: sheet }, clock: { value: 0 }, sky: { value: new T3.Color() }, warm: { value: new T3.Color(1.9, 1.05, .5) } };
const patch = (material, body) => { material.onBeforeCompile = s => {
  Object.assign(s.uniforms, shared);
  s.vertexShader = s.vertexShader.replace("#include <common>", "#include <common>\nattribute vec3 spot; attribute vec2 lit; varying vec3 vSpot; varying vec2 vLit; varying vec3 vAt;").replace("#include <begin_vertex>", "#include <begin_vertex>\nvSpot = spot; vLit = lit; vAt = position;");
  s.fragmentShader = s.fragmentShader.replace("#include <common>", "#include <common>\nprecision highp sampler2DArray; uniform sampler2DArray sheet; uniform float clock; uniform vec3 sky, warm; varying vec3 vSpot; varying vec2 vLit; varying vec3 vAt;")
    .replace("#include <lights_fragment_begin>", "#include <lights_fragment_begin>\nirradiance *= .06 + .94 * vLit.y * vLit.y;")
    .replace("#include <emissivemap_fragment>", "float glow = vLit.x; totalEmissiveRadiance += diffuseColor.rgb * warm * (glow > 1.2 ? glow * .75 : glow * glow * .85);");
  body(s);
}; return material; };
const ground = patch(new T3.MeshLambertMaterial({ vertexColors: true }), s => {
  s.fragmentShader = s.fragmentShader.replace("#include <map_fragment>", "vec4 pick = texture(sheet, vSpot); if (pick.a < .4) discard; diffuseColor.rgb *= pick.rgb;");
});
const water = patch(new T3.MeshPhongMaterial({ transparent: true, shininess: 90, specular: 0x9a8878 }), s => {
  s.fragmentShader = s.fragmentShader.replace("#include <map_fragment>", "vec2 px = floor(vAt.xz * 16.) / 16.; diffuseColor.rgb *= texture(sheet, vec3(px * .5 + clock * .03, vSpot.z)).rgb * vec3(.55, 1.5, .8); diffuseColor.a = .74;")
    .replace("#include <normal_fragment_maps>", "vec2 bend = px + vec2(sin(px.y * .37 + clock * .3), cos(px.x * .29 - clock * .2)) * 1.7; float calm = 14. / (14. + length(vViewPosition)); vec3 wave = normalize(vec3((sin(dot(bend, vec2(1.1, 2.3)) + clock * 1.3) + sin(dot(bend, vec2(-2.9, 4.1)) - clock * 1.9)) * .055 * calm, 1., (cos(dot(bend, vec2(-.7, 1.9)) + clock) + sin(dot(bend, vec2(3.7, 5.3)) + clock * 2.2)) * .055 * calm)); if (vAt.y > floor(vAt.y) + .5) normal = normalize((viewMatrix * vec4(wave, 0.)).xyz);")
    .replace("#include <opaque_fragment>", "float edge = pow(1. - clamp(dot(normal, normalize(vViewPosition)), 0., 1.), 4.); outgoingLight = mix(outgoingLight, sky, edge * .85); diffuseColor.a = mix(diffuseColor.a, 1., edge);\n#include <opaque_fragment>");
});
const soft = (() => { const c = document.createElement("canvas"); c.width = c.height = 64; const x = c.getContext("2d"), g = x.createRadialGradient(32, 32, 0, 32, 32, 32); g.addColorStop(0, "#fff"); g.addColorStop(.25, "#ffffff55"); g.addColorStop(1, "#fff0"); x.fillStyle = g; x.fillRect(0, 0, 64, 64); return new T3.CanvasTexture(c); })();
const halo = new T3.PointsMaterial({ map: soft, size: 3.4, color: 0xff9a45, transparent: true, opacity: .34, blending: T3.AdditiveBlending, depthWrite: false });
