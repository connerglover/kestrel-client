// The places. In the game these come from the spot where the player stopped, so none of this terrain is part of the design.
const random = seed => () => { seed = seed + 0x6D2B79F5 | 0; let t = Math.imul(seed ^ seed >>> 15, 1 | seed); t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t; return ((t ^ t >>> 14) >>> 0) / 4294967296; };
const noise = seed => { const r = random(seed), g = Array.from({ length: 4096 }, r), at = (x, z) => g[((x & 63) << 6) | (z & 63)], s = t => t * t * (3 - 2 * t), mix = (a, b, t) => a + (b - a) * t;
  const one = (x, z) => { const X = Math.floor(x), Z = Math.floor(z), u = s(x - X), v = s(z - Z); return mix(mix(at(X, Z), at(X + 1, Z), u), mix(at(X, Z + 1), at(X + 1, Z + 1), u), v); };
  return (x, z) => one(x, z) * .6 + one(x * 2.1 + 9, z * 2.1 + 5) * .27 + one(x * 4.3, z * 4.3 + 7) * .13; };
const N = 144, C = N / 2, smooth = (a, b, t) => { t = Math.min(1, Math.max(0, (t - a) / (b - a))); return t * t * (3 - 2 * t); };
const spruce = (land, x, z, tall, snow) => { const y = land.top(x, z) + 1; for (let i = 0; i < tall; i++) land.set(x, y + i, z, "log");
  for (let i = 2, wide = 0; i <= tall; i++) { const from = y + tall + 1 - i + 1; const r = Math.min(3, [0, 1, 1, 2, 1, 2, 3, 2, 3, 2, 3, 3][i - 1] ?? 3);
    for (let a = -r; a <= r; a++) for (let b = -r; b <= r; b++) if (Math.abs(a) + Math.abs(b) <= r + (r > 1 ? 1 : 0) && !land.get(x + a, from, z + b)) land.set(x + a, from, z + b, "leaves"); }
  land.set(x, y + tall, z, "leaves"); land.set(x, y + tall + 1, z, snow ? "snow" : "leaves"); };
const grow = (h, cover) => { const land = new Land(N, 64); for (let z = 0; z < N; z++) for (let x = 0; x < N; x++) { const y = Math.round(h(x, z)); for (let i = Math.max(0, y - 4); i <= y; i++) land.set(x, i, z, cover(x, i, z, y)); } return land; };

function pines() {
  const f = noise(11), g = noise(5);
  const lake = (x, z) => Math.hypot((x - 74) / 31, (z - 104) / 25) + (g(x / 9, z / 9) - .5) * .28;
  const hill = (x, z) => { const far = Math.hypot(x - C, z - 80); let y = 15 + f(x / 15, z / 15) * 3 - 1.2 + smooth(30, 72, far) * (2 + f(x / 21 + 3, z / 21) * 19);
    const flat = 1 - smooth(9, 17, Math.hypot(x - 67, z - 68)); y += (15 - y) * flat; const wet = lake(x, z); return wet < 1.12 ? Math.min(y, 9 + smooth(.55, 1.12, wet) * 6) : y; };
  const land = grow(hill, (x, i, z, y) => i < y - 2 ? "stone" : y < 14 ? "gravel" : y > 41 ? "stone" : y === 14 && lake(x, z) < 1.14 ? "sand" : i === y ? "grass" : "dirt");
  for (let z = 0; z < N; z++) for (let x = 0; x < N; x++) if (lake(x, z) < 1.12) for (let y = 13; y > 5 && !land.get(x, y, z); y--) land.set(x, y, z, "water");
  // A cabin with light in the windows.
  const [a, b, y] = [55, 57, 16];
  land.fill(a, y - 1, b, a + 8, y - 1, b + 6, "cobblestone"); land.fill(a, y, b, a + 8, y + 3, b + 6, "planks_spruce"); land.fill(a + 1, y, b + 1, a + 7, y + 3, b + 5, null);
  for (const [x, z] of [[a, b], [a + 8, b], [a, b + 6], [a + 8, b + 6]]) land.fill(x, y, z, x, y + 3, z, "log");
  land.fill(a + 2, y + 1, b + 6, a + 3, y + 2, b + 6, "glass"); land.fill(a + 6, y + 1, b + 6, a + 6, y + 2, b + 6, "glass"); land.fill(a + 8, y + 1, b + 2, a + 8, y + 2, b + 4, "glass"); land.fill(a + 4, y, b + 6, a + 4, y + 1, b + 6, null);
  for (let i = 0; i < 5; i++) land.fill(a - 1, y + 4 + i, b - 1 + i, a + 9, y + 4 + i, b + 7 - i, i === 4 ? "log" : "cobblestone"); for (let i = 1; i < 4; i++) land.fill(a, y + 3 + i, b + i, a + 8, y + 3 + i, b + 6 - i, "planks_spruce");
  land.fill(a + 7, y + 4, b + 1, a + 7, y + 10, b + 1, "cobblestone"); land.set(a + 4, y + 3, b + 3, "glowstone"); land.set(a + 1, y, b + 1, "bookshelf"); land.set(a + 1, y + 1, b + 1, "bookshelf");
  land.set(a + 3, y, b + 8, "torch"); land.set(a + 6, y, b + 8, "torch");
  // Path, dock and posts with torches.
  for (let z = b + 7; z < 84; z++) { const x = Math.round(a + 4 + smooth(b + 9, 78, z) * 13); for (const w of [0, 1]) { const t = land.top(x + w, z); if (t >= 14) land.set(x + w, t, z, "gravel"); } }
  land.fill(71, 14, 80, 73, 14, 96, "planks_spruce"); for (const z of [84, 90, 96]) for (const x of [70, 74]) { land.fill(x, 8, z, x, 15, z, "log"); land.set(x, 16, z, "torch"); }
  for (const [x, z] of [[76, 70], [66, 75], [80, 62]]) { const t = land.top(x, z) + 1; land.fill(x, t, z, x, t + 1, z, "log"); land.set(x, t + 2, z, "torch"); }
  const r = random(4);
  for (let i = 0; i < 900; i++) { const x = 5 + r() * 134 | 0, z = 5 + r() * 134 | 0, t = land.top(x, z); const open = Math.abs(x - 74) < 9 + (76 - z) * .5; if (land.get(x, t, z) !== ID.grass || Math.hypot(x - 69, z - 73) < 24 || (open && z < 76 && z > 26) || (x < 66 && z > 66 && z < 118)) continue; spruce(land, x, z, 7 + r() * 6 | 0); }
  for (const [x, z, t] of [[86, 70, 9], [89, 63, 12], [85, 56, 11], [49, 62, 11], [48, 55, 13], [68, 48, 10], [91, 72, 11]]) spruce(land, x, z, t);
  for (let i = 0; i < 5200; i++) { const x = r() * N | 0, z = r() * N | 0, t = land.top(x, z); if (land.get(x, t, z) === ID.grass && !land.get(x, t + 1, z) && Math.hypot(x - 71, z - 79) > 4.5) land.set(x, t + 1, z, r() < .55 ? "tallgrass" : r() < .7 ? "fern" : r() < .5 ? "flower_rose" : "flower_dandelion"); }
  return { land, spot: [72.5, 75.6], air: "flies" };
}
function dunes() {
  const f = noise(31), land = grow((x, z) => 14 + f(x / 24, z / 24) * 9 + Math.abs(Math.sin(x * .07 + z * .11 + f(x / 30, z / 30) * 5)) * 5 * smooth(8, 40, Math.hypot(x - C, z - 74)) + smooth(45, 72, Math.hypot(x - C, z - C)) * 12, (x, i, z, y) => i < y - 2 ? "sandstone" : "sand");
  const [a, b] = [58, 48], y = 18;
  for (let i = 0; i < 12; i++) land.fill(a - 12 + i, y + i - 3, b - 12 + i, a + 12 - i, y + i - 3, b + 12 - i, i % 4 === 3 ? "sandstone_smooth" : "sandstone");
  land.fill(a - 1, y, b + 5, a + 1, y + 3, b + 12, null); land.fill(a - 1, y + 2, b + 6, a + 1, y + 2, b + 6, "glowstone");
  for (const s of [-1, 1]) { const x = a + s * 9; land.fill(x - 1, y - 4, b + 13, x + 1, y + 9, b + 15, "sandstone"); land.fill(x, y + 5, b + 15, x, y + 6, b + 15, "sandstone_carved"); land.fill(x - 1, y + 10, b + 13, x + 1, y + 10, b + 15, "sandstone_smooth"); land.set(x, y + 11, b + 14, "glowstone"); }
  const r = random(9);
  for (let i = 0; i < 260; i++) { const x = 4 + r() * 136 | 0, z = 4 + r() * 136 | 0, t = land.top(x, z); if (land.get(x, t, z) !== ID.sand || Math.hypot(x - C, z - 76) < 5) continue; if (r() < .45) land.fill(x, t + 1, z, x, t + 1 + r() * 3 | 0, z, "cactus"); else land.set(x, t + 1, z, "deadbush"); }
  return { land, spot: [72.5, 75.5], air: "dust" };
}
function frost() {
  const f = noise(77), land = grow((x, z) => { const far = Math.hypot(x - C, z - 66); return 15 + smooth(22, 62, far) * (4 + f(x / 18, z / 18) * 16) + (f(x / 11, z / 11) - .5) * 3 * smooth(16, 26, far); }, (x, i, z, y) => i < y - 2 ? "stone" : i === y ? "snowed" : "dirt");
  const r = random(21);
  for (let z = 44; z < 90; z++) for (let x = 50; x < 95; x++) { const d = Math.hypot(x - C, z - 66), t = land.top(x, z); if (d < 17 && t < 17) land.set(x, t, z, d > 15.4 ? "stonebrick_carved" : r() < .16 ? "snow" : r() < .3 ? "stonebrick_mossy" : r() < .3 ? "cobblestone" : "stonebrick"); }
  // The gate.
  for (const x of [64, 80]) { land.fill(x - 1, 15, 51, x + 1, 27, 53, "stonebrick"); land.fill(x, 28, 52, x, 29, 52, "stonebrick"); land.set(x, 30, 52, "glowstone"); land.set(x, 23, 53, "lamp"); land.set(x, 19, 53, "lamp"); }
  for (let x = 65; x < 80; x++) { const rise = Math.round(Math.sqrt(1 - ((x - 72) / 9) ** 2) * 6); land.fill(x, 21 + rise, 51, x, 25 + (rise >> 1), 53, "stonebrick"); land.set(x, 26 + (rise >> 1), 52, "snow"); if (x % 3 === 0) land.set(x, 20 + rise, 52, "glowstone"); }
  const hut = (x, z, w, d) => { const y = 16; land.fill(x, 15, z, x + w, 15, z + d, "cobblestone"); land.fill(x, y, z, x + w, y + 3, z + d, "planks_oak"); land.fill(x + 1, y, z + 1, x + w - 1, y + 3, z + d - 1, null); for (const a of [x, x + w]) for (const b of [z, z + d]) land.fill(a, y, b, a, y + 3, b, "oak");
    for (let i = 0; i <= d / 2 + 1; i++) land.fill(x - 1, y + 4 + i, z - 1 + i, x + w + 1, y + 4 + i, z + d + 1 - i, i ? "snow" : "planks_spruce"); land.set(x + (w >> 1), y + 3, z + (d >> 1), "glowstone");
    for (const a of [x, x + w]) land.fill(a, y + 1, z + 2, a, y + 2, z + d - 2, "glass"); land.fill(x + 2, y + 1, z + d, x + w - 2, y + 2, z + d, "glass"); land.set(x + (w >> 1), y, z + d + 1, "lantern"); };
  hut(52, 60, 6, 6); hut(85, 58, 6, 6); hut(54, 74, 5, 5); hut(86, 72, 6, 5); hut(56, 48, 6, 5);
  for (const [x, z] of [[65, 62], [79, 62], [65, 72], [80, 72]]) { const t = land.top(x, z) + 1; land.fill(x, t, z, x, t + 2, z, "log"); land.set(x, t + 3, z, "lamp"); land.set(x, t + 4, z, "snow"); }
  for (let i = 0; i < 700; i++) { const x = 5 + r() * 134 | 0, z = 5 + r() * 134 | 0; if (Math.hypot(x - C, z - 68) < 25 || (z < 60 && Math.abs(x - C) < 7 + (60 - z) * .5)) continue; spruce(land, x, z, 7 + r() * 7 | 0, true); }
  return { land, spot: [72.5, 74.5], air: "snow" };
}
function mine() {
  const f = noise(3), g = noise(8), land = new Land(N, 64), r = random(2);
  const room = (x, y, z) => { const e = Math.hypot((x - 70) / 23, (y - 22) / 12, (z - 70) / 25) + (f(x / 7, z / 7 + y / 9) - .5) * .5; const tunnel = Math.hypot((x - 84 - z * .12) / 6, (y - 20) / 5) + (g(x / 6, z / 6) - .5) * .4; return e < 1 || (tunnel < 1 && z < 84); };
  for (let y = 0; y < 44; y++) for (let z = 30; z < 112; z++) for (let x = 30; x < 114; x++) { const low = 13 + g(x / 8, z / 8) * 4; if (y > low && room(x, y, z)) continue; const v = r(); land.set(x, y, z, v < .012 ? "diamond_ore" : v < .03 ? "gold_ore" : v < .06 ? "iron_ore" : v < .1 ? "coal_ore" : v < .16 ? "cobblestone" : v < .19 ? "gravel" : "stone"); }
  const pool = (x, z) => Math.hypot((x - 60) / 11, (z - 66) / 9) + (f(x / 5, z / 5) - .5) * .5;
  for (let z = 50; z < 84; z++) for (let x = 44; x < 78; x++) if (pool(x, z) < 1) { land.fill(x, 13, z, x, 19, z, null); land.fill(x, 11, z, x, 14, z, "lava"); }
  for (const x of [61, 62, 63]) for (let y = 14; y < 34; y++) land.set(x, y, 58, "lava");
  for (const z of [52, 60]) { const l = 66, w = 82, t = 16; for (const x of [l, w]) { land.fill(x, 12, z, x, t + 8, z, "oak"); } land.fill(l - 1, t + 8, z, w + 1, t + 8, z, "planks_oak"); land.set(l + 1, t + 7, z, "lamp"); land.set(w - 1, t + 7, z, "lamp"); }
  land.fill(67, 16, 48, 82, 23, 82, null); land.fill(66, 12, 48, 82, 15, 84, "stone"); land.fill(71, 16, 48, 76, 16, 84, "planks_oak"); for (let z = 48; z < 85; z += 6) land.fill(70, 16, z, 77, 16, z, "oak");
  for (const [x, z] of [[70, 72], [77, 66], [70, 60], [77, 78]]) land.set(x, 17, z, "torch"); for (const [x, y, z] of [[79, 16, 68], [80, 16, 68], [80, 17, 68], [81, 16, 70], [69, 16, 65], [80, 16, 63]]) land.set(x, y, z, "diamond_ore"); land.set(79, 16, 62, "gold_ore"); land.set(80, 16, 69, "iron_ore");
  return { land, spot: [73.5, 74.5], y: 17, air: "embers" };
}

const LIGHT = {
  day: { sun: [.35, .75, .55], color: 0xfff0d8, power: 3.1, up: 0xa9cdf5, down: 0x9a8660, fill: 1.5, top: 0x2f6fc8, edge: 0xb9d6ef, far: 105, stars: 0 },
  evening: { sun: [-.66, .42, .62], color: 0xffb574, power: 4.6, up: 0xa3b0e6, down: 0x8a6a58, fill: 2.3, top: 0x27407c, edge: 0xeea985, far: 82, stars: .25 },
  night: { sun: [.55, .62, .5], color: 0x9fb9ff, power: 1.1, up: 0x40589a, down: 0x1c2338, fill: 1.7, top: 0x060a1c, edge: 0x1c2b55, far: 85, stars: 1 },
  cave: { sun: [.3, .9, .3], color: 0, power: 0, up: 0x4a4e63, down: 0x3a2417, fill: 5, top: 0x0b0a0d, edge: 0x140d0b, far: 62, stars: 0, closed: true },
};
const PLACES = [
  { make: pines, light: "evening", name: "Hollow Pines", when: "You left 2 hours ago", facts: "Survival, day 42, evening by the lake", card: "Day 42", lamp: [0xffb070, 5, [-2, 2, 3]] },
  { make: frost, light: "night", name: "Frostgate", server: true, when: "You left yesterday", facts: "1,204 playing, 18 ms", card: "1,204 playing", lamp: [0xffb36b, 42, [2.5, 2.6, 3]] },
  { make: mine, light: "cave", name: "Cobalt Mine", when: "You left on Sunday", facts: "Survival, day 118, deep below the hills", card: "Day 118", lamp: [0xffb884, 15, [-3, 2.4, 3.4]] },
  { make: dunes, light: "day", name: "Amber Dunes", when: "You left last week", facts: "Creative, day 7, noon", card: "Day 7", lamp: [0xffffff, 0, [0, 3, 3]] },
];
