// The player in their own skin, what they hold, and the kestrel.
const box = (w, h, d, uv, material, grow = 0) => {
  const p = [], n = [], t = [], i = [];
  FACES.forEach(({ d: normal, c }, f) => { const s = p.length / 3, [u, v, a, b] = uv(f);
    c.forEach((q, k) => { p.push((q[0] - .5) * (w + grow), (q[1] - .5) * (h + grow), (q[2] - .5) * (d + grow)); n.push(...normal); t.push(u + UV[k][0] * a, 1 - (v + (1 - UV[k][1]) * b)); }); i.push(s, s + 1, s + 2, s, s + 2, s + 3); });
  const g = new T3.BufferGeometry(); g.setAttribute("position", new T3.Float32BufferAttribute(p, 3)); g.setAttribute("normal", new T3.Float32BufferAttribute(n, 3)); g.setAttribute("uv", new T3.Float32BufferAttribute(t, 2)); g.setIndex(i);
  const m = new T3.Mesh(g, material); m.castShadow = true; m.receiveShadow = true; return m;
};
const unfold = (u, v, w, h, d) => f => [[u + d + w, v + d, d, h], [u, v + d, d, h], [u + d, v, w, d], [u + d + w, v, w, d], [u + d, v + d, w, h], [u + 2 * d + w, v + d, w, h]][f].map(n => n / 64);

// Skins from before 1.8 have one arm and one leg. The other side is a mirror of it, as in the game.
const modern = image => {
  if (image.width !== 64 || (image.height !== 64 && image.height !== 32)) return null;
  const c = document.createElement("canvas"); c.width = c.height = 64; const x = c.getContext("2d", { willReadFrequently: true }); x.drawImage(image, 0, 0);
  if (image.height === 32) {
    for (const [from, u, v] of [[0, 16, 48], [40, 32, 48]]) for (const [a, b, w, h, to = a] of [[4, 0, 4, 4], [8, 0, 4, 4], [0, 4, 4, 12, 8], [4, 4, 4, 12], [8, 4, 4, 12, 0], [12, 4, 4, 12]]) { x.save(); x.translate(u + to + w, v + b); x.scale(-1, 1); x.drawImage(image, from + a, 16 + b, w, h, 0, 0, w, h); x.restore(); }
    const hat = x.getImageData(32, 0, 32, 16).data; if (hat.every((n, i) => i % 4 < 3 || n > 127)) x.clearRect(32, 0, 32, 16);
  }
  const slim = x.getImageData(54, 20, 1, 1).data[3] === 0, a = slim ? 3 : 4, p = document.createElement("canvas"); p.width = 16; p.height = 32; const y = p.getContext("2d");
  for (const [u, v, w, h, X, Y] of [[8, 8, 8, 8, 4, 0], [20, 20, 8, 12, 4, 8], [44, 20, a, 12, 4 - a, 8], [36, 52, a, 12, 12, 8], [4, 20, 4, 12, 4, 20], [20, 52, 4, 12, 8, 20], [40, 8, 8, 8, 4, 0], [20, 36, 8, 12, 4, 8], [44, 36, a, 12, 4 - a, 8], [52, 52, a, 12, 12, 8], [4, 36, 4, 12, 4, 20], [4, 52, 4, 12, 8, 20]]) y.drawImage(c, u, v, w, h, X, Y, w, h);
  return { image: c, slim, pic: p.toDataURL() };
};

class Player {
  constructor() { this.root = new T3.Group(); this.root.scale.setScalar(.9375 / 16); this.texture = new T3.Texture(); Object.assign(this.texture, { magFilter: T3.NearestFilter, minFilter: T3.NearestFilter, colorSpace: T3.SRGBColorSpace, generateMipmaps: false });
    this.skin = new T3.MeshLambertMaterial({ map: this.texture, alphaTest: .5 }); this.look = [0, 0]; this.wave = 0; }
  dress(image, slim) {
    this.texture.image = image; this.texture.needsUpdate = true; this.root.clear();
    const a = slim ? 3 : 4, limb = (name, at, size, inner, outer, off) => { const g = new T3.Group(); g.position.set(...at); const [w, h, d] = size;
      const one = box(w, h, d, unfold(...inner, w, h, d), this.skin); one.position.set(...off); const two = box(w, h, d, unfold(...outer, w, h, d), this.skin, .5); two.position.set(...off); g.add(one, two); this.root.add(g); this[name] = g; };
    limb("body", [0, 24, 0], [8, 12, 4], [16, 16], [16, 32], [0, -6, 0]);
    limb("head", [0, 24, 0], [8, 8, 8], [0, 0], [32, 0], [0, 4, 0]);
    limb("right", [-5, 22, 0], [a, 12, 4], [40, 16], [40, 32], [a / 2 - 3, -4, 0].map((v, i) => i ? v : -(a - 2) / 2 + (a === 3 ? .5 : 0)));
    limb("left", [5, 22, 0], [a, 12, 4], [32, 48], [48, 48], [(a - 2) / 2 - (a === 3 ? .5 : 0), -4, 0]);
    limb("legR", [-2, 12, 0], [4, 12, 4], [0, 16], [0, 32], [0, -6, 0]);
    limb("legL", [2, 12, 0], [4, 12, 4], [16, 48], [0, 48], [0, -6, 0]);
    if (this.item) this.hold(this.item);
  }
  hold(item) { this.item = item; item.position.set(-1, -9.5, 1); item.rotation.set(-.5, 0, 0); this.right.add(item); }
  step(t, dt, target) {
    if (!this.head) return;
    this.look[0] += (target[0] - this.look[0]) * Math.min(1, dt * 6); this.look[1] += (target[1] - this.look[1]) * Math.min(1, dt * 6);
    this.head.rotation.set(this.look[1], this.look[0], 0, "YXZ"); this.body.rotation.y = this.look[0] * .12;
    const breathe = Math.sin(t * 1.7) * .035; this.right.rotation.set(-.22 + breathe * .4, 0, -.05 - Math.abs(breathe)); this.left.rotation.set(breathe * .5, 0, .05 + Math.abs(breathe));
    if (this.wave > 0) { this.wave -= dt; const up = smooth(0, .3, this.wave) * smooth(0, .3, 1.7 - this.wave); this.left.rotation.z += up * (2.6 + Math.sin(t * 13) * .25); this.left.rotation.x -= up * .25; }
  }
}
const extrude = image => {
  const d = pixels(image), w = image.width, p = [], c = [], n = [], i = [], color = new T3.Color(), solid = (x, y) => x >= 0 && y >= 0 && x < w && y < w && d[(y * w + x) * 4 + 3] > 99;
  for (let y = 0; y < w; y++) for (let x = 0; x < w; x++) { if (!solid(x, y)) continue; const o = (y * w + x) * 4; color.setRGB(d[o] / 255, d[o + 1] / 255, d[o + 2] / 255, T3.SRGBColorSpace);
    for (const { d: q, c: corner } of FACES) { if (!q[2] && solid(x + q[0], y - q[1])) continue; const s = p.length / 3; for (const e of corner) { p.push(x + e[0] - 2.5, w - y - 1 + e[1] - 2.5, e[2] - .5); n.push(...q); c.push(color.r, color.g, color.b); } i.push(s, s + 1, s + 2, s, s + 2, s + 3); } }
  const g = new T3.BufferGeometry(); g.setAttribute("position", new T3.Float32BufferAttribute(p, 3)); g.setAttribute("normal", new T3.Float32BufferAttribute(n, 3)); g.setAttribute("color", new T3.Float32BufferAttribute(c, 3)); g.setIndex(i);
  // The handle of a tool runs from the lower left, so it is turned until that points along the arm's reach.
  const mesh = new T3.Mesh(g, new T3.MeshLambertMaterial({ vertexColors: true })); mesh.castShadow = true; mesh.rotation.set(0, -Math.PI / 2, 0); mesh.scale.setScalar(.85); const holder = new T3.Group(); holder.add(mesh); const turn = new T3.Group(); turn.rotation.x = Math.PI / 4 - .1; turn.add(holder); const out = new T3.Group(); out.add(turn); return out;
};

class Bird {
  constructor() {
    this.root = new T3.Group(); this.root.scale.setScalar(1 / 26); this.at = V(0, 0, 0); this.old = V(0, 0, 0); this.mode = "perch"; this.time = 0; this.fold = 1; this.wait = 7;
    const r = random(6), paint = (color, spot, chance = .16, bars) => { const c = document.createElement("canvas"); c.width = c.height = 8; const x = c.getContext("2d"); for (let v = 0; v < 8; v++) for (let u = 0; u < 8; u++) { x.fillStyle = bars && v >= bars[0] && v < bars[1] ? spot : r() < chance ? spot : color; x.globalAlpha = 1; x.fillRect(u, v, 1, 1); x.fillStyle = "#000"; x.globalAlpha = r() * .13; x.fillRect(u, v, 1, 1); }
      const t = new T3.CanvasTexture(c); Object.assign(t, { magFilter: T3.NearestFilter, colorSpace: T3.SRGBColorSpace }); return new T3.MeshLambertMaterial({ map: t, fog: false, emissive: 0xffffff, emissiveMap: t, emissiveIntensity: .2 }); };
    const plain = () => [0, 0, 1, 1], put = (to, size, at, m) => { const b = box(...size, plain, m); b.position.set(...at); to.add(b); return b; };
    const back = paint("#b9643a", "#3a2a26"), breast = paint("#ecd0a4", "#6b4a36", .13), slate = paint("#8792a5", "#707b8f"), dark = paint("#2b2c33", "#3a3b44"), pale = paint("#f0e2c8", "#e4d2b2"), yellow = paint("#f2be3f", "#d9a22e"), tail = paint("#8d98aa", "#24252c", 0, [5, 7]), wing = paint("#b9643a", "#33272a", .22), tip = paint("#33323a", "#4a4650");
    const body = this.body = new T3.Group(); this.root.add(body);
    put(body, [4.4, 4.6, 7], [0, 0, 0], back); put(body, [4, 2.6, 6.6], [0, -1.3, .5], breast);
    const head = this.head = new T3.Group(); head.position.set(0, 2.2, 3.4); body.add(head);
    put(head, [3.6, 3.4, 3.6], [0, 1.3, .4], slate); put(head, [3, 1.2, 3.2], [0, -.2, .7], pale); for (const s of [-1, 1]) { put(head, [.3, .95, .95], [s * 1.8, 1.7, 1.1], dark); put(head, [.3, 1.7, .6], [s * 1.7, .3, 1.5], dark); }
    put(head, [1.1, .6, .5], [0, 1.3, 2.4], yellow); put(head, [.9, 1, .8], [0, .8, 2.8], dark);
    const t = this.tail = new T3.Group(); t.position.set(0, -.3, -3.2); body.add(t); this.fan = [-1, 0, 1].map(s => put(t, [1.6, .5, 6.4], [s * .9, 0, -3], tail));
    this.wings = [-1, 1].map(s => { const g = new T3.Group(); g.position.set(s * 2, 1.3, 1.6); body.add(g); put(g, [6, .6, 5], [s * 3, 0, -1.4], wing); const o = new T3.Group(); o.position.set(s * 6, 0, 0); g.add(o); put(o, [5.5, .45, 4], [s * 2.6, 0, -1.6], wing); put(o, [3.4, .4, 2.6], [s * 6.4, 0, -2], tip); return { g, o, s }; });
    this.feet = [-1, 1].map(s => put(body, [.7, 2.2, .7], [s * 1.1, -3.4, .6], yellow));
  }
  step(t, dt, spot, look) {
    this.time += dt; this.old.copy(this.at);
    const air = this.mode !== "perch", rate = this.mode === "lead" ? 30 : 5;
    this.at.lerp(spot, air ? 1 - Math.exp(-dt * rate) : 1);
    this.root.position.copy(this.at); this.fold += ((air ? 0 : 1) - this.fold) * Math.min(1, dt * 9);
    // Short glides between bursts, as kestrels fly.
    const burst = this.mode === "lead" ? smooth(-.5, .1, Math.sin(t * 2.7)) : 1, flap = Math.sin(t * (this.mode === "hover" ? 26 : 19)) * (.15 + .6 * burst);
    for (const { g, o, s } of this.wings) { g.rotation.set(0, s * 1.38 * this.fold, s * ((1 - this.fold) * (flap + .12) - this.fold * .5), "YXZ"); o.rotation.set(0, s * 1.35 * this.fold * .25, s * (1 - this.fold) * (flap * .7 - .05)); o.scale.x = 1 - this.fold * .55; }
    this.fan.forEach((f, i) => { f.rotation.y = (i - 1) * -.28 * (1 - this.fold) * (this.mode === "hover" ? 1.3 : .5); });
    this.feet.forEach(f => { f.visible = !air; });
    const want = this.mode === "hover" ? -.55 : air ? .05 : -.5; this.body.rotation.x += (want - this.body.rotation.x) * Math.min(1, dt * 6);
    this.head.rotation.set(-this.body.rotation.x + (air ? 0 : look[1] * .5), air ? 0 : Math.round(look[0] * 3) / 3 + Math.sin(Math.floor(t * .7) * 9) * .45, air ? 0 : Math.sin(Math.floor(t * .5) * 5) * .14);
    if (air) { const to = V().subVectors(this.at, this.old); if (this.mode === "lead" ? to.lengthSq() > 1e-6 : false) { const a = Math.atan2(to.x, to.z); let d = a - this.root.rotation.y; d = Math.atan2(Math.sin(d), Math.cos(d)); this.root.rotation.y += d * Math.min(1, dt * 7); this.root.rotation.z = -d * .8; this.root.rotation.x = -Math.atan2(to.y, Math.hypot(to.x, to.z)) * .7; } else { this.root.rotation.x *= .9; this.root.rotation.z *= .9; } } else { this.root.rotation.set(0, .5, 0); }
  }
}
