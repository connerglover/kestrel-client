const $ = s => document.querySelector(s), ui = $("#ui"), body = document.body;
const S = { at: 0, page: null, calm: matchMedia("(prefers-reduced-motion: reduce)").matches, time: "left", bird: true, busy: true, playing: false, want: null, skins: [], tried: 0, worn: 0, typed: "", told: "Type a name to try on that player's skin." };
const renderer = new T3.WebGLRenderer({ canvas: $("#view"), antialias: true, powerPreference: "high-performance" });
renderer.shadowMap.enabled = true; renderer.shadowMap.type = T3.PCFSoftShadowMap; renderer.toneMapping = T3.ACESFilmicToneMapping; renderer.toneMappingExposure = 1.2;
const scene = new T3.Scene(), cam = new T3.PerspectiveCamera(42, 1, .05, 400), fog = scene.fog = new T3.Fog(0, 20, 100);
const sun = new T3.DirectionalLight(0xffffff, 3), fill = new T3.HemisphereLight(0xffffff, 0x888888, 1), lamp = new T3.PointLight(0xffffff, 0, 14, 1.8);
sun.castShadow = true; sun.shadow.mapSize.set(2048, 2048); Object.assign(sun.shadow.camera, { left: -44, right: 44, top: 44, bottom: -44, near: 1, far: 190 }); sun.shadow.normalBias = .06; sun.shadow.bias = -.0004; scene.add(sun, sun.target, fill, lamp, cam);
const dome = new T3.Mesh(new T3.SphereGeometry(300, 32, 20), new T3.ShaderMaterial({ side: T3.BackSide, depthWrite: false, fog: false, uniforms: { top: { value: new T3.Color() }, edge: { value: new T3.Color() }, sun: { value: V(0, 1, 0) }, glow: { value: new T3.Color() }, stars: { value: 0 }, veil: { value: 0 }, mist: { value: new T3.Color() }, shut: { value: 0 } },
  vertexShader: "varying vec3 d; void main() { d = position; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.); }",
  fragmentShader: `varying vec3 d; uniform vec3 top, edge, sun, glow, mist; uniform float stars, veil, shut; float hash(vec3 p) { return fract(sin(dot(p, vec3(127.1, 311.7, 74.7))) * 43758.5); }
  void main() { vec3 n = normalize(d); float up = max(n.y, 0.); vec3 c = mix(edge, top, pow(smoothstep(0., .75, up), .62)); float toward = max(dot(n, sun), 0.); c += glow * (pow(toward, 7.) * .22 + pow(toward, 60.) * .35) * (1. - shut);
  vec3 side = normalize(cross(vec3(0., 1., 0.), sun)), over = cross(sun, side); vec2 q = vec2(dot(n, side), dot(n, over)); if (dot(n, sun) > 0. && max(abs(q.x), abs(q.y)) < .055 && shut < .5) c = glow * 2.6 + .25;
  vec3 cell = floor(n * 150.); if (hash(cell) > .9986 && n.y > .04) c += stars * (.35 + .65 * hash(cell + 3.)) * smoothstep(.04, .3, n.y); c = mix(c, mist, veil); gl_FragColor = vec4(c, 1.); \n#include <tonemapping_fragment>\n#include <colorspace_fragment>\n }` }));
dome.renderOrder = -1; dome.frustumCulled = false; scene.add(dome);
// Flat, blocky clouds to fly through.
const clouds = new T3.Mesh((() => { const f = noise(50), p = [], n = [], i = []; for (let z = -22; z < 22; z++) for (let x = -22; x < 22; x++) { const full = (a, b) => f(a / 3.4 + 40, b / 2.6 + 40) > .585; if (!full(x, z)) continue; FACES.forEach(({ d, c }) => { if (!d[1] && full(x + d[0], z + d[2])) return; const s = p.length / 3; for (const q of c) { p.push((x + q[0]) * 9, q[1] * 3, (z + q[2]) * 9); n.push(...d); } i.push(s, s + 1, s + 2, s, s + 2, s + 3); }); }
  const g = new T3.BufferGeometry(); g.setAttribute("position", new T3.Float32BufferAttribute(p, 3)); g.setAttribute("normal", new T3.Float32BufferAttribute(n, 3)); g.setIndex(i); return g; })(), new T3.MeshLambertMaterial({ color: 0xffffff, transparent: true, opacity: .78, side: T3.DoubleSide })); clouds.position.set(C, 62, C); scene.add(clouds);
const drift = (() => { const g = new T3.BufferGeometry(), r = random(1), p = []; for (let i = 0; i < 520; i++) p.push(r() * 30, r() * 16, r() * 30); g.setAttribute("position", new T3.Float32BufferAttribute(p, 3)); const m = new T3.Points(g, new T3.PointsMaterial({ size: .06, transparent: true, depthWrite: false })); m.frustumCulled = false; m.seeds = p.slice(); return m; })(); scene.add(drift);
const DRIFT = { flies: [0xffe08a, .09, 60, .9], snow: [0xffffff, .085, 520, .9], dust: [0xf0d3a0, .05, 240, .5], embers: [0xff8a3a, .07, 110, .95] };
const player = new Player(), bird = new Bird(); scene.add(player.root, bird.root);
const hand = new T3.Group(); cam.add(hand); hand.visible = false;

const build = p => { const { land, spot, air, y = land.top(spot[0] | 0, spot[1] | 0) + 1 } = p.make(); Object.assign(p, { air, foot: V(spot[0], y, spot[1]), group: land.mesh() }); p.group.visible = false; scene.add(p.group); };
const env = p => { if (LIGHT[p.light].closed || S.time === "left") return LIGHT[p.light]; if (S.time !== "clock") return LIGHT[S.time]; const h = new Date().getHours(); return LIGHT[h >= 8 && h < 17 ? "day" : h >= 6 && h < 20 ? "evening" : "night"]; };
let light = LIGHT.evening, veil = 0;
const dress = p => { const e = light = env(p), u = dome.material.uniforms; sun.position.copy(p.foot).addScaledVector(V(...e.sun).normalize(), 95); sun.target.position.copy(p.foot); sun.color.set(e.color); sun.intensity = e.power; fill.color.set(e.up); fill.groundColor.set(e.down); fill.intensity = e.fill; u.top.value.set(e.top); u.edge.value.set(e.edge); u.sun.value.set(...e.sun).normalize(); u.glow.value.set(e.color); u.stars.value = e.stars; u.shut.value = e.closed ? 1 : 0; shared.sky.value.set(e.edge).lerp(new T3.Color(e.top), .35); clouds.visible = !e.closed; clouds.material.color.set(e.up).lerp(new T3.Color(e.color), .5);
  const [c, power, at] = p.lamp; lamp.color.set(c); lamp.intensity = power; lamp.position.copy(p.foot).add(V(...at)); const [tone, size, count, seen] = DRIFT[p.air]; drift.material.color.set(tone); drift.material.size = size; drift.material.opacity = seen; drift.geometry.setDrawRange(0, count); drift.position.copy(p.foot).add(V(-15, -1, -15)); };
const show = i => { PLACES.forEach((p, k) => { if (p.group) p.group.visible = k === i; }); const p = PLACES[i]; S.at = i; player.root.position.copy(p.foot); player.root.rotation.y = 0; dress(p); };

// Where the camera stands, as steps from the player's feet.
const POSES = {
  home: [[-1.5, 1.75, 6.9], [-1.1, 1.22, 0], 42], you: [[-.75, 1.55, 3.5], [-.95, 1.22, 0], 40], above: [[-9, 11.5, 19], [-7, 1, 0], 44], settings: [[-4.2, 2.6, 7.6], [-2.6, 1.7, 0], 44],
  up: [[-3, 24, 26], [0, 27, -10], 58], down: [[4, 30, 34], [0, 7, -8], 56], tunnelUp: [[3, 5.4, 5], [10, 5, -26], 58], tunnelDown: [[9, 3.6, 9], [0, 2.2, -4], 52],
  side: [[-3.6, 2.3, 1.2], [0, 1.6, .2], 48], behind: [[-.9, 2.15, -2.5], [0, 1.7, 3], 56], eyes: [[0, 1.62, .1], [0, 1.52, 12], 70],
};
const pose = (n, p = PLACES[S.at]) => { const wide = innerWidth / innerHeight, [a, b, f] = POSES[n], from = V(...a).add(p.foot), to = V(...b).add(p.foot); return { p: from, l: to, f: n === "eyes" ? f : f * (wide < 1.5 ? 1.15 : 1) }; };
let now = null, trip = null;
const EASE = { both: t => t < .5 ? 4 * t ** 3 : 1 - (2 - 2 * t) ** 3 / 2, in: t => t * t, out: t => 1 - (1 - t) ** 3 };
const go = (list, time, ease = "both", each) => { trip?.done(); return new Promise(done => { const all = [now, ...list]; trip = { t: 0, time: S.calm ? .001 : time, ease: EASE[ease], p: new T3.CatmullRomCurve3(all.map(a => a.p.clone()), false, "centripetal"), l: new T3.CatmullRomCurve3(all.map(a => a.l.clone()), false, "centripetal"), f: [now.f, all.at(-1).f], each, done }; }); };
const fade = async change => { $("#fade").style.opacity = 1; await rest(300); change(); await rest(60); $("#fade").style.opacity = 0; };
// The arm needs the shoulder, so the bird moves over.
const greet = () => { player.wave = 1.7; if (bird.mode === "perch") { bird.mode = "hover"; bird.time = 2.5; } };
// A quick turn, with the new skin on by the time you face forward again.
let spin = 0;
const wear = i => { const k = S.skins[i], put = () => { player.dress(k.image, k.slim); draw(); }; S.tried = i; if (S.calm) put(); else { spin = 1; setTimeout(put, 260); Sound.air({ long: .5, loud: .3, from: 400, to: 1800 }); } Sound.arrive(); draw(); };
const own = () => { if (S.tried !== S.worn) { S.told = ""; wear(S.worn); } };
const keep = (name, image) => { const k = modern(image); if (!k) return false; const at = S.skins.findIndex((s, i) => i && s.name.toLowerCase() === name.toLowerCase()); if (at > 0) S.skins.splice(at, 1); if (at > 0 && at <= S.worn) S.worn = at === S.worn ? 1 : S.worn; S.skins.splice(1, 0, { name, ...k }); if (S.worn && at < 0) S.worn++; wear(1); return true; };
// shortcut: a web page can't ask Mojang, so the preview asks minotar.net. Kestrel itself asks Mojang.
const find = async name => { S.typed = name; if (!/^\w{2,16}$/.test(name)) { S.told = "Names have 2 to 16 letters, numbers or underscores."; Sound.back(); draw(); return; }
  S.told = `Looking for ${name}.`; draw(); let told; try { const r = await fetch("https://minotar.net/skin/" + name, { signal: AbortSignal.timeout(9000) }); if (!r.ok) throw r.status; const file = await r.blob(), image = await createImageBitmap(file); told = file.size === 2425 /* Its Steve for names nobody has. */ ? `No skin was found for ${name}.` : keep(name, image) ? `This is ${name}'s skin.` : "That skin has a size Kestrel can't use."; } catch (e) { told = e === 404 ? `There is no player called ${name}.` : "The skin couldn't be loaded. Check your connection and try again."; Sound.back(); } S.told = told; draw(); };
const rest = ms => new Promise(r => setTimeout(r, ms));

async function travel(i) {
  if (S.playing || !PLACES[i].group) return; S.want = i; if (S.busy || i === S.at) { draw(); return; }
  S.busy = true; S.page = null; own(); const p = PLACES[S.at], q = PLACES[i]; S.shown = i; body.classList.add("flying"); body.classList.remove("open"); draw();
  if (S.calm) await fade(() => { show(i); now = pose("home"); });
  else { Sound.fly(2.5); Sound.call(); bird.mode = "lead";
    const dark = LIGHT[p.light].closed || LIGHT[q.light].closed, mist = dome.material.uniforms.mist.value; mist.set(dark ? 0x1a1719 : light === LIGHT.night || env(q) === LIGHT.night ? 0x8b9cc4 : 0xf1e6e0);
    await go([pose(LIGHT[p.light].closed ? "tunnelUp" : "up")], 1.15, "in", t => { veil = smooth(.4, 1, t); }); veil = 1; show(i);
    now = pose(LIGHT[q.light].closed ? "tunnelDown" : "down"); bird.at.copy(now.p).add(V(0, -.6, -3)); await rest(60);
    await go([pose("home")], 1.65, "out", t => { veil = 1 - smooth(0, .5, t); if (t > .72) bird.mode = "land"; }); veil = 0; }
  Sound.place(q.air); Sound.arrive(); body.classList.remove("flying"); S.busy = false; draw(); ui.querySelector(".go")?.focus({ preventScroll: true }); if (S.want !== S.at) travel(S.want);
}
async function open(page) { if (S.busy || S.playing) return; if (page !== "you") own(); S.page = page; body.classList.toggle("open", !!page); draw(); (page ? ui.querySelector(".panel button") : ui.querySelector(".go"))?.focus({ preventScroll: true }); if (page) Sound.press(); else Sound.back(); if (page === "you") greet();
  Sound.air({ long: .8, loud: .14, from: 250, to: 700 }); await go([pose({ you: "you", places: LIGHT[PLACES[S.at].light].closed ? "settings" : "above", settings: "settings" }[page] ?? "home")], 1.05); }
async function play() { if (S.busy || S.playing) return; S.busy = true; S.playing = true; S.page = null; body.classList.add("playing"); body.classList.remove("open"); draw(); Sound.press();
  if (S.calm) await fade(() => { now = pose("eyes"); player.root.visible = false; hand.visible = true; });
  else { Sound.dive(); bird.mode = "hover"; await go([pose("side"), pose("behind"), pose("eyes")], 2.15, "both", t => { if (t > .955) { player.root.visible = false; hand.visible = true; } }); player.root.visible = false; hand.visible = true; }
  S.busy = false; S.inside = true; draw(); ui.querySelector(".said button")?.focus({ preventScroll: true }); }
async function leave() { if (S.busy || !S.inside) return; S.busy = true; S.inside = false; draw(); hand.visible = false; player.root.visible = true;
  if (S.calm) await fade(() => { now = pose("home"); }); else { Sound.rise(); await go([pose("behind"), pose("side"), pose("home")], 1.9); }
  bird.mode = "land"; S.playing = false; S.busy = false; body.classList.remove("playing"); Sound.arrive(); draw(); ui.querySelector(".go")?.focus({ preventScroll: true }); }

const MARK = '<svg viewBox="0 0 26 26" fill="currentColor" aria-hidden="true"><path d="M1 6c6 0 9 2 12 6 3-4 6-6 12-6-3 6-6 9-9.500 10L13 24l-2.500-8C7 15 4 12 1 6Z"/></svg>';
const PLAY = '<svg viewBox="0 0 20 20" fill="currentColor" aria-hidden="true"><path d="M5 2.500v15l12.500-7.500Z"/></svg>';
const safe = s => String(s).replace(/[&<>"]/g, c => `&#${c.charCodeAt(0)};`);
const toggle = (act, name, on, note = "") => `<button class="row" role="switch" aria-checked="${on}" data-do="${act}"><span>${name}${note && `<small>${note}</small>`}</span><i class="switch"></i></button>`;
const seg = (act, all, on) => `<div class="seg">${all.map(([v, n]) => `<button data-do="${act}" data-v="${v}" aria-pressed="${v === on}">${n}</button>`).join("")}</div>`;
const card = (p, i, at) => `<button class="card" data-do="travel" data-v="${i}" data-step="${i}" aria-current="${i === at}" aria-label="Fly to ${p.name}"><div class="pic" style="background-image:url(${p.pic ?? ""})"></div><b>${p.name}</b><small>${p.card}</small></button>`;
const PAGES = {
  you: () => `<div class="bar"><h2>Your skin</h2><button class="btn" data-do="close">Back</button></div><form class="find"><input id="who" value="${safe(S.typed)}" placeholder="Minecraft username" aria-label="Minecraft username" maxlength="16" autocomplete="off" spellcheck="false"><button class="btn main">Find</button></form><p role="status" class="told">${safe(S.told)}</p><div class="skins">${S.skins.map((k, i) => `<button class="skin" data-do="try" data-v="${i}" data-step="${i}" aria-pressed="${i === S.tried}"><img src="${k.pic}" alt=""><span>${safe(k.name)}</span></button>`).join("")}</div><div class="bar foot">${S.tried === S.worn ? `<p>${S.worn ? "You wear this skin now. Others see it too." : "This is the skin you wear."}</p><label class="btn">Use a file<input class="hide" type="file" accept="image/png" id="file"></label>` : `<p>Only you see this so far.</p><button class="btn" data-do="undo">Go back</button><button class="btn main" data-do="wear">Wear it</button>`}</div>`,
  places: () => `<div class="bar"><h2>${S.kind === "server" ? "Servers" : "Worlds"}</h2><button class="btn main" data-do="none">${S.kind === "server" ? "Add a server" : "New world"}</button><button class="btn" data-do="close">Back</button></div>${PLACES.map((p, i) => !!p.server === (S.kind === "server") ? `<button class="row" data-do="travel" data-v="${i}"><div class="pic" style="background-image:url(${p.pic ?? ""})"></div><span>${p.name}<small>${p.facts}</small></span></button>` : "").join("")}<p style="margin-top:12px">Choosing one flies you there. Renaming, backups and the rest stay in the page you have now.</p>`,
  settings: () => `<div class="bar"><h2>Main menu</h2><button class="btn" data-do="close">Back</button></div><p>All other settings stay as they are. These are new.</p><div style="margin-top:14px">Time of day</div>${seg("time", [["left", "As I left it"], ["clock", "My clock"], ["day", "Day"], ["evening", "Evening"], ["night", "Night"]], S.time)}${toggle("sound", "Menu sounds", Sound.on, "Clicks, wind and what the place sounds like")}<div class="row"><span>Volume</span><input type="range" id="volume" aria-label="Volume" min="0" max="100" value="${Sound.level * 100}"></div>${toggle("bird", "Kestrel", S.bird, "Sits on your shoulder and leads the way")}${toggle("calm", "Less motion", S.calm, "Fades instead of flying")}`,
};
function draw() {
  const at = S.shown ?? S.at, p = PLACES[at], names = [...p.name].map((c, i) => `<span style="animation-delay:${i * 22}ms">${c}</span>`).join("");
  const parts = {
    head: `<header><div class="mark">${MARK}Kestrel</div><button class="top" data-do="settings">Settings</button><button class="top" data-do="you"><canvas width="8" height="8" class="face"></canvas>${safe(DATA.name)}</button><button class="top" data-do="none">Quit</button></header>`,
    where: `<section class="where"><div class="when">${p.when}</div><h1 aria-label="${p.name}">${names}</h1><div class="facts">${p.facts}</div><button class="go" data-do="play">${PLAY}${p.server ? "Join" : "Continue"}</button></section>`,
    places: `<section class="places"><nav class="more glass"><button data-do="worlds" data-step="0">Singleplayer</button><button data-do="servers" data-step="1">Multiplayer</button><button data-do="none" data-step="2">New world</button></nav><div class="strip">${PLACES.map((q, i) => card(q, i, at)).join("")}</div></section>`,
    page: S.page ? `<section class="panel glass">${PAGES[S.page]()}</section>` : "",
    game: S.inside ? `<div class="hud"><i class="cross"></i><div class="slots">${"<i></i>".repeat(9)}</div><div class="said glass"><b>You are back in ${p.name}, exactly where you stood.</b><p>In Kestrel the real game takes over here.</p><button class="btn main" data-do="leave">Save and quit to title</button></div></div>` : "",
  };
  // Only what changed is replaced, so a name doesn't appear twice and the focus stays.
  for (const [k, html] of Object.entries(parts)) { let el = ui.querySelector(`[data-part=${k}]`); if (!el) { el = document.createElement("div"); el.dataset.part = k; ui.append(el); } if (el.was !== html) { const f = el.contains(document.activeElement) ? document.activeElement : null; const scroll = el.querySelector(".panel")?.scrollTop; el.was = html; el.innerHTML = html; if (f) el.querySelector(f.id ? "#" + f.id : `[data-do="${f.dataset.do}"]${f.dataset.v ? `[data-v="${f.dataset.v}"]` : ""}`)?.focus({ preventScroll: true }); if (scroll) { el.querySelector(".panel").scrollTop = scroll; } } }
  const x = ui.querySelector(".face").getContext("2d"); if (player.texture.image) { x.drawImage(player.texture.image, 8, 8, 8, 8, 0, 0, 8, 8); x.drawImage(player.texture.image, 40, 8, 8, 8, 0, 0, 8, 8); }
  const slot = ui.querySelector(".slots i"); if (slot) slot.style.backgroundImage = `url(${DATA.sword})`;
}
const ACT = { play, try: v => { S.told = ""; wear(+v); }, undo: () => { S.told = ""; wear(S.worn); }, wear: () => { S.worn = S.tried; S.told = ""; Sound.press(); greet(); draw(); }, leave, close: () => open(null), you: () => open("you"), settings: () => open("settings"), worlds: () => { S.kind = "world"; open("places"); }, servers: () => { S.kind = "server"; open("places"); }, travel: v => { Sound.press(); if (+v === S.at && S.page) open(null); else travel(+v); }, none: () => Sound.press(),
  time: v => { S.time = v; Sound.toggle(true); dress(PLACES[S.at]); draw(); }, sound: () => { Sound.set(!Sound.on); Sound.toggle(true); draw(); }, bird: () => { S.bird = !S.bird; bird.root.visible = S.bird; Sound.toggle(S.bird); draw(); }, calm: () => { S.calm = !S.calm; Sound.toggle(S.calm); draw(); } };
addEventListener("pointerdown", () => Sound.start(), true); addEventListener("keydown", () => Sound.start(), true);
ui.addEventListener("click", e => { const b = e.target.closest("[data-do]"); if (!b) return; ACT[b.dataset.do](b.dataset.v); });
ui.addEventListener("submit", e => { e.preventDefault(); find(ui.querySelector("#who").value.trim()); });
ui.addEventListener("pointerover", e => { const b = e.target.closest("button,label"); if (b && !b.contains(e.relatedTarget)) Sound.hover(+(b.dataset.step ?? 1)); });
ui.addEventListener("input", e => { if (e.target.id === "volume") Sound.set(true, e.target.value / 100); if (e.target.id === "who") S.typed = e.target.value; });
ui.addEventListener("change", async e => { if (e.target.id !== "file" || !e.target.files[0]) return; const i = await load(URL.createObjectURL(e.target.files[0])).catch(() => null); S.told = i && keep(e.target.files[0].name.replace(/\.png$/i, "").slice(0, 16) || "File", i) ? "" : "That file isn't a skin. Skins are 64 by 64 pixels."; draw(); });
addEventListener("keydown", e => { if (e.target.type === "range" || (e.target.id === "who" && e.key !== "Escape")) return; if (e.key === "Escape") { if (S.inside) leave(); else if (S.page) open(null); } else if (!S.page && !S.playing && (e.key === "ArrowRight" || e.key === "ArrowLeft")) { e.preventDefault(); const n = PLACES.length, to = ((S.want ?? S.at) + (e.key === "ArrowRight" ? 1 : n - 1)) % n; Sound.hover(to); travel(to); } });
const mouse = [0, 0], ease = [0, 0], ray = new T3.Raycaster(); addEventListener("pointermove", e => { mouse[0] = e.clientX / innerWidth * 2 - 1; mouse[1] = e.clientY / innerHeight * 2 - 1; });
const hit = () => { ray.setFromCamera(new T3.Vector2(mouse[0], -mouse[1]), cam); return S.bird && ray.intersectObject(bird.root).length ? "bird" : ray.intersectObject(player.root).length ? "you" : null; };
$("#view").addEventListener("click", () => { if (S.busy || S.playing) return; const h = hit(); if (h === "bird") { Sound.call(); if (bird.mode === "perch") { bird.mode = "hover"; bird.time = 0; } } else if (h === "you") { if (S.page === "you") { greet(); Sound.arrive(); } else open("you"); } });

const size = () => { renderer.setPixelRatio(Math.min(devicePixelRatio, 1.5)); renderer.setSize(innerWidth, innerHeight, false); cam.aspect = innerWidth / innerHeight; if (now && !S.busy) now = pose(S.inside ? "eyes" : { you: "you", places: "above", settings: "settings" }[S.page] ?? "home"); }; addEventListener("resize", size);
const tag = $("#tag"); let last = performance.now(), clock = 0;
function tick(t) {
  const dt = Math.min(.05, (t - last) / 1000); last = t; clock += dt; shared.clock.value = clock; const p = PLACES[S.at]; if (spin > 0) { spin = Math.max(0, spin - dt * 1.7); player.root.rotation.y = EASE.both(1 - spin) * Math.PI * 2; }
  if (trip) { trip.t += dt / trip.time; const u = Math.min(1, trip.t), e = trip.ease(u), a = trip; now = { p: a.p.getPoint(e), l: a.l.getPoint(e), f: a.f[0] + (a.f[1] - a.f[0]) * e }; a.each?.(u); if (u === 1) { trip = null; a.done(); } }
  for (const i of [0, 1]) ease[i] += (mouse[i] - ease[i]) * Math.min(1, dt * 3.5);
  const sway = S.calm || S.playing ? 0 : 1, side = V().subVectors(now.l, now.p).cross(V(0, 1, 0)).normalize(); cam.position.copy(now.p).addScaledVector(side, sway * (ease[0] * .22 + Math.sin(clock * .23) * .06)); cam.position.y += sway * (-ease[1] * .12 + Math.sin(clock * .31) * .035); cam.fov = now.f; cam.updateProjectionMatrix(); cam.lookAt(now.l); if (S.inside) { cam.rotateY(-ease[0] * .25); cam.rotateX(-ease[1] * .15); }
  // The head follows the mouse, as if it were on a pane a little in front of the camera.
  const eye = V(0, 1.62, 0).add(p.foot), aim = V(mouse[0], -mouse[1], .5).unproject(cam).sub(cam.position).normalize().multiplyScalar(cam.position.distanceTo(eye) * .55).add(cam.position).sub(eye);
  const look = S.playing ? [0, 0] : [Math.max(-1, Math.min(1, Math.atan2(aim.x, aim.z))), Math.max(-.5, Math.min(.6, -Math.atan2(aim.y, Math.hypot(aim.x, aim.z))))]; player.step(clock, dt, look);
  const perch = V(.37, 1.62, 0).add(p.foot); let to = perch;
  if (bird.mode === "lead") { cam.updateMatrixWorld(); to = V(.5 + Math.sin(clock * 2) * .35, -.3 + Math.sin(clock * 2.6) * .18, -3.4).applyMatrix4(cam.matrixWorld); }
  else if (bird.mode === "hover") { to = V(1.5 + Math.sin(clock * .8) * .25, 2.5 + Math.sin(clock * 1.3) * .1, -.4).add(p.foot); if (bird.time > 5 && !S.playing) bird.mode = "land"; }
  else if (bird.mode === "land") { if (bird.at.distanceTo(perch) < .12) { bird.mode = "perch"; bird.time = 0; bird.wait = 9 + Math.random() * 12; } } else if (bird.time > bird.wait && !S.calm && !S.busy) { bird.mode = "hover"; bird.time = 0; }
  bird.step(clock, dt, to, look);
  const kind = p.air, g = drift.geometry.attributes.position, s = drift.seeds, wrap = (v, n) => ((v % n) + n) % n; for (let i = 0; i < DRIFT[kind][2]; i++) { const [x, y, z] = [s[i * 3], s[i * 3 + 1], s[i * 3 + 2]], w = clock; if (kind === "snow") g.setXYZ(i, wrap(x + w * .35 + Math.sin(w + i) * .3, 30), wrap(y - w * (.9 + (i % 7) * .09), 16), wrap(z + Math.cos(w * .7 + i) * .3, 30)); else if (kind === "embers") g.setXYZ(i, wrap(x + Math.sin(w * .8 + i) * .5, 30), wrap(y + w * (.4 + (i % 5) * .1), 16), z); else if (kind === "dust") g.setXYZ(i, wrap(x + w * (1.6 + (i % 5) * .3), 30), wrap(y + Math.sin(w + i) * .3, 5), z); else g.setXYZ(i, x + Math.sin(w * .5 + i) * 1.2, 1 + (y % 3) + Math.sin(w * .8 + i * 2) * .5, z + Math.cos(w * .4 + i) * 1.2); } g.needsUpdate = true;
  dome.position.copy(cam.position); clouds.position.x = C + wrap(clock * .6, 18); const u = dome.material.uniforms; u.veil.value = veil; fog.color.copy(u.edge.value).lerp(u.mist.value, veil); fog.far = light.far + (3 - light.far) * Math.sqrt(veil); fog.near = Math.max(.1, light.far * .3 * (1 - veil) ** 3);
  shared.warm.value.setRGB(1.9, 1.05, .5).multiplyScalar(light === LIGHT.day ? .45 : 1 + Math.sin(clock * 11) * .015 + Math.sin(clock * 7.3) * .015);
  if (hand.visible) { hand.position.set(.52, -.5 + Math.sin(clock * 1.7) * .008, -.75); }
  const over = !S.busy && !S.playing && document.elementFromPoint?.((mouse[0] + 1) / 2 * innerWidth, (mouse[1] + 1) / 2 * innerHeight) === renderer.domElement ? hit() : null; renderer.domElement.style.cursor = over ? "pointer" : ""; if (over !== S.over) { S.over = over; if (over) { Sound.hover(over === "bird" ? 5 : 3); tag.textContent = over === "bird" ? "Kestrel" : DATA.name; } tag.style.opacity = over ? 1 : 0; }
  if (over) { const q = V(0, 2.25, 0).add(p.foot); if (over === "bird") q.copy(bird.at).add(V(0, .42, 0)); q.project(cam); tag.style.transform = `translate(${(q.x + 1) / 2 * innerWidth}px, ${(1 - q.y) / 2 * innerHeight}px) translate(-50%, -100%)`; }
  renderer.render(scene, cam); if (!Kestrel.held) requestAnimationFrame(tick);
}
const Kestrel = window.Kestrel = { S, PLACES, travel, open, play, leave, bird, player, step: dt => { Kestrel.held = true; tick(last + dt * 1000); } };
const thumb = i => { const keep = S.at, was = now, birdSeen = bird.root.visible; show(i); now = pose("home"); renderer.setPixelRatio(1); renderer.setSize(336, 210, false); cam.aspect = 1.6; cam.fov = 46; cam.updateProjectionMatrix(); cam.position.copy(now.p).add(LIGHT[PLACES[i].light].closed ? V(0, 0, 0) : V(-1.5, 1.2, 2)); cam.lookAt(now.l.clone().add(V(0, 1, 0))); player.root.visible = bird.root.visible = drift.visible = false; const e = light; fog.color.set(e.edge); fog.near = e.far * .3; fog.far = e.far; dome.position.copy(cam.position); renderer.render(scene, cam); PLACES[i].pic = renderer.domElement.toDataURL("image/jpeg", .85); player.root.visible = drift.visible = true; bird.root.visible = birdSeen; show(keep); now = was; size(); };
(async () => {
  const [tiles, sword, ...skins] = await Promise.all([DATA.sheet, DATA.sword, ...DATA.skins.map(s => s[1])].map(load)); S.skins = skins.map((s, i) => ({ name: DATA.skins[i][0], ...modern(s) })); sheet.image.data.set(pixels(tiles)); sheet.needsUpdate = true;
  player.hold = player.hold.bind(player); player.dress(S.skins[0].image, S.skins[0].slim); const item = extrude(sword); player.hold(item);
  // The sword you see while playing.
  const held = item.clone(); held.position.set(0, 0, 0); held.rotation.set(-1.95, .55, .42, "YXZ"); hand.add(held); hand.scale.setScalar(.036);
  build(PLACES[0]); show(0); size(); now = pose("down"); thumb(0); draw(); body.classList.add("flying"); bird.mode = "lead"; bird.at.copy(now.p); requestAnimationFrame(t => { last = t; tick(t); });
  $("#fade").style.opacity = 0; veil = 1; dome.material.uniforms.mist.value.set(0xf1e6e0);
  await go([pose("home")], 2.3, "out", t => { veil = 1 - smooth(0, .5, t); if (t > .72) bird.mode = "land"; }); body.classList.remove("flying"); Sound.kind ??= PLACES[0].air; S.busy = false; draw();
  for (let i = 1; i < PLACES.length; i++) { await rest(250); while (S.busy) await rest(100); build(PLACES[i]); if (!S.busy) thumb(i); draw(); } Kestrel.ready = true;
})();
