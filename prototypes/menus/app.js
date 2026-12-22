// The screens and what their buttons do. Nothing here touches a real game.
const $ = s => document.querySelector(s);
const S = {
  at: "title",        // title, load, lost, play, pause, dead, bed, box, hudedit
  win: "",            // page of the open window
  inGame: false, world: worlds[0], server: null, folded: false, query: "", peek: "", focus: "",
  pick: 1, pickServer: 1, preset: "balanced", tab: "camera", stats: "Achievements", statTab: "General", binding: "", address: "", editing: 0,
  chat: null, tabList: false, players: false, note: null, ask: null, demo: false, sel: "fps", undo: [], hot: 0, box: "inventory", cat: 0, find: "", lang: "English (US)", confirm: 0, percent: 0, xp: 27, idea: 0, back: false, bar: [0, 0], placed: false, limit: null, badCode: "", plug: "", lan: false, guides: [],
};
const V = {}, T = {}, trash = [], HP = {}, bound = {}, offs = new Set();
for (const [id, , , shown] of HUD) HP[id] = { x: 0, y: 0, scale: 1, on: shown };
for (const [, list] of KEYS) for (const [name, key] of list) bound[name] = key;

const LOOK = PACK.pages.flatMap(p => p.controls.map(c => ({ ...c, look: true, page: p.label, fraction: c.max <= 3 && c.kind === "slider" && !["distance", "shoulder", "exposure", "scale", "bobbing"].includes(c.id) })));
const GROUPS = { display: DISPLAY, sound: SOUND, chat: CHAT, general: GENERAL, controls: MOUSE };
const NEW = [...CUSTOM, ...RULES, toggle("n_build", "Villages, temples and mines", true, "Buildings the game places in the world"), toggle("n_chest", "Bonus chest", false, "A few supplies near where you start"), toggle("n_cheats", "Allow commands", false, "Lets you change game mode, time and more")];
const REST = [...Object.values(GROUPS).flat().flatMap(g => g.controls), ...SKIN, ...NEW, ...PLUGINS.flatMap(p => p[3])];
const ALL = new Map([...REST, ...LOOK].map(c => [c.id, c]));
// How you see is yours in every look. The rest belongs to the look you changed.
const YOURS = new Set(["fov", "bobbing", "distance", "shoulder", "hand", "hand_fov"]);
const art = () => LOOKS.find(l => l[0] === S.preset)[3] ?? S.preset;
const store = id => /^[cnr]_/.test(id) ? (S.win === "create" ? make.v : S.world.v ??= {}) : ALL.get(id).look && !YOURS.has(id) ? T[S.preset] ??= {} : V;
const made = id => { const c = ALL.get(id); return c.look && !YOURS.has(id) ? PACK.presets.find(p => p.id === (art() === "original" ? "balanced" : art())).values[id] ?? c.default : c.default; };
const base = id => (ALL.get(id).look && !YOURS.has(id) ? LOOKS.find(l => l[0] === S.preset)[4]?.[id] : undefined) ?? made(id);
const get = id => store(id)[id] ?? base(id);
const changedIn = id => Object.keys(T[id] ?? {}).length > 0;
const plain = m => JSON.stringify({ ...m, start: 0 }), begun = m => plain(m) !== m.start;
const draft = more => { const m = { ...fresh(), ...more }; m.start = plain(m); drafts.unshift(m); return m; };
const w = () => worlds.find(x => x.id === S.pick);
let make = null; // The world being made. Unfinished ones wait in the list.
const drafts = [];
const fresh = () => ({ name: "New world", mode: "Survival", level: "Normal", type: "default", seed: "", flat: "Classic flat", layers: FLATS["Classic flat"].map(l => [...l]), more: false, biome: "Plains", v: {} });

const PAGES = {
  worlds: ["Worlds", "worlds"], servers: ["Servers", "servers"], here: ["This world", "here"], progress: ["Progress", "progress"],
  look: ["Look", "look"], display: ["Display", "display"], controls: ["Controls", "controls"], sound: ["Sound", "sound"], hud: ["HUD", "hud"], plugins: ["Plugins", "plugins"], chat: ["Chat", "chat"], player: ["Player", "player"], packs: ["Resource packs", "packs"], general: ["General", "general"],
};
const SETTINGS = ["look", "display", "controls", "sound", "hud", "plugins", "chat", "player", "packs", "general"];

/* ---------- main menu ---------- */
const tint = i => ["#a8bdf0", "#a5d9b8", "#f0c9a0", "#d9b3e6"][i % 4];
const tile = s => `<span class="tile" style="--c:${tint(s.id - 1)}">${esc(s.name[0].toUpperCase())}</span>`;
const Title = () => `<main class="title">
  <div class="top">${button("Steve", on("open", "player"), { label: "Player, Steve" }).replace("<span>", `<img class="px head" src="tex/head.png" width="22" height="22" alt=""><span>`)}${button("Quit", on("ask", "quit"))}</div>
  <h1 class="name">Kestrel</h1>
  <div class="line wrap">
    ${worlds[0] ? `<button class="btn main" ${on("play", worlds[0].id)}>${icon("play", 20)}<span>Continue<small>${esc(worlds[0].name)}</small></span></button>` : button("Create a world", on("open", "create"), { main: true, glyph: "plus" })}
    ${button("Singleplayer", on("open", "worlds"))}${button("Multiplayer", on("open", "servers"))}${button("Settings", on("open", "look"))}
  </div>
  <div class="chips">${many(servers.filter(s => !s.off).slice(0, 3), s => `<button class="btn" ${on("join", s.id)} aria-label="Join ${esc(s.name)}">${tile(s)}<span>${esc(s.name)}<small>${s.now.toLocaleString()} playing</small></span></button>`)}</div>
</main>`;

/* ---------- the window ---------- */
function Window() {
  const page = S.win === "create" ? "worlds" : S.win;
  const entry = id => `<button aria-current="${page === id && !S.query}" ${on("open", id)} ${S.folded || innerWidth / Z() <= 760 ? `data-tip="${label(id)}"` : ""} aria-label="${label(id)}">${icon(PAGES[id][1])}<span>${label(id)}</span></button>`, label = id => id === "here" && S.server ? "Server" : PAGES[id][0];
  return `<div class="dim" data-k="dim" ${on("close")}></div><section class="win glass ${S.folded ? "folded" : ""} ${S.peek ? "peek" : ""}" data-k="win" role="dialog" aria-label="Kestrel">
    <header class="bar"><div class="line">${mark}<b>Kestrel</b><button class="ib" aria-label="${S.folded ? "Show" : "Hide"} page names" ${on("fold")}>${icon("side", 18)}</button></div>
      <label class="find">${icon("find", 16)}<input id="search" placeholder="Search everything" aria-label="Search everything" value="${esc(S.query)}" data-in="query" autocomplete="off" spellcheck="false"></label>
      <div class="line end" style="gap:4px"><button class="ib me" aria-label="Player, Steve" ${on("open", "player")}><img class="px head" src="tex/head.png" width="20" height="20" alt=""></button><button class="ib" aria-label="Close" ${on("close")}>${icon("cross", 18)}</button></div></header>
    <nav class="nav" aria-label="Pages">${many(S.inGame ? ["here", "progress"] : ["worlds", "servers"], entry)}<hr>${many(SETTINGS, entry)}<button class="foot" ${on("open", "player")} title="Steve"><img class="px head" src="tex/head.png" width="20" height="20" alt=""><span>Steve</span></button></nav>
    <div class="sheet" data-k="${S.query ? "found" : S.win}">${S.query ? Found() : VIEWS[S.win]()}${S.note ? Note() : ""}</div></section>`;
}
const Page = (title, body, side = "") => `<div class="page"><div class="top"><h1 class="grow">${title}</h1>${side}</div>${body}</div>`;

const FILLER = new Set("a an the my is are it its i to too in on of so and or for with me make makes want how do does can game minecraft please very more less turn change set".split(" "));
function Found() {
  // Match the start of words, and put exact words first.
  const words = S.query.toLowerCase().split(/[^\p{L}\p{N}'/]+/u).filter(x => x && !FILLER.has(x)), found = [];
  const hit = t => { const all = t.toLowerCase().split(/[^\p{L}\p{N}]+/u); const near = words.filter(x => all.some(y => y.startsWith(x))).length, same = words.filter(x => all.includes(x)).length; return near ? (words.length - near) * 10 + (words.length - same) + 1 : 0; };
  const add = (t, html, late = 0) => { const n = hit(t); if (n) found.push([n + late, html]); };
  const about = { look: "freezing freezes freeze stutter graphics shaders slow laggy lag performance fps faster preset", sound: "volume quiet quieter loud louder mute audio", hud: "arrange move resize keystrokes fps", player: "skin cape character", packs: "textures texture pack", controls: "keys keybinds bindings mouse", worlds: "singleplayer create new seed saves", servers: "multiplayer join address", progress: "achievements statistics stats", here: "seed lan difficulty rules", general: "language reset themes", display: "video graphics", plugins: "mods addons", chat: "messages" };
  const also = { fov: "fov zoom", scale: "render lag slow fps", max_fps: "cap framerate max fps lag", vsync: "vsync tearing fps lag", gui: "gui scale", s_master: "master", bright: "gamma dark darker brighter", calm: "animation accessibility", solid: "contrast accessibility transparency", view: "chunks lag slow fps", fullbright: "gamma night dark darker brighter bright", night: "dark", exposure: "dark darker bright brighter", blur: "motion", sensitivity: "speed dpi", shadows: "lag slow", particles: "lag slow" };
  for (const id of S.inGame ? [] : ["worlds"]) for (const x of worlds) add(x.name + " world", `<div class="row" data-k="w${x.id}"><span class="words"><span>${esc(x.name)}</span><small>World</small></span>${button("Play", on("play", x.id), { cls: "small" })}</div>`);
  if (!S.inGame) for (const s of servers) add(s.name + " server " + s.address, `<div class="row" data-k="s${s.id}"><span class="words"><span>${esc(s.name)}</span><small>Server</small></span>${button("Join", on("join", s.id), { cls: "small", off: s.off })}</div>`);
  for (const id of [...(S.inGame ? ["here", "progress"] : ["worlds", "servers"]), ...SETTINGS]) add(PAGES[id][0] + " " + (about[id] ?? ""), `<div class="row" data-k="p${id}"><span class="words"><span>${PAGES[id][0]}</span><small>Page</small></span>${button("Open", on("open", id), { cls: "small" })}</div>`);
  if (!S.inGame) add("create new world seed superflat amplified", `<div class="row" data-k="cw"><span class="words"><span>Create a world</span><small>Choose its type, seed and rules</small></span>${button("Create", on("open", "create"), { cls: "small" })}</div>`);
  for (const [id, n, t] of LOOKS) add(`${n} look preset ${t} ${id === "potato" ? "lag laggy slow freezing freezes freeze stutter performance fps faster" : ""}`, `<div class="row" data-k="q${id}"><span class="words"><span>${esc(n)}</span><small>${t}</small></span>${S.preset === id ? "<small>In use</small>" : button("Use", on("preset", id), { cls: "small", label: "Use " + n })}</div>`);
  for (const c of LOOK) add(`${c.label} look ${c.page} ${also[c.id] ?? ""}`, control(c, "Look, " + c.page));
  for (const [id, list] of Object.entries(GROUPS)) for (const c of list.flatMap(g => g.controls)) add(`${c.label} ${PAGES[id][0]} ${id === "sound" ? about.sound : ""} ${also[c.id] ?? ""}`, control(c, PAGES[id][0]));
  for (const c of SKIN) add(c.label + " player skin", control(c, "Player"));
  for (const [id, n] of HUD) add(n + " hud show", switchRow("h" + id, n, "HUD", HP[id].on && !offs.has(id), on("hudOn", id)));
  for (const [title, list] of KEYS) for (const [name] of list) add(`${name} key controls ${title}`, Key(name, "Controls, " + title));
  const list = found.filter(f => f[1]).sort((a, b) => a[0] - b[0]).filter((f, i, all) => f[0] < 10 || Math.floor(f[0] / 10) === Math.floor(all[0][0] / 10)).map(f => f[1]);
  return `<div class="page"><div class="top"><h1>${list.length ? `Results for “${esc(S.query)}”` : `Nothing matches “${esc(S.query)}”`}</h1></div>${list.length ? `<div class="rows">${list.slice(0, 40).join("")}</div>` : `<p style="margin-bottom:14px">These pages have the most settings.</p><div class="line wrap">${many(["look", "display", "sound", "controls"], id => button(PAGES[id][0], on("open", id)))}${button("Clear search", on("clear"))}</div>`}</div>`;
}

const Worlds = () => {
  const x = w();
  return `<div class="split"><div class="list">${button("Create a world", on("open", "create"), { main: !worlds.length, glyph: "plus" })}
    ${many(drafts.filter(begun), d => `<button class="item" ${on("resumeDraft", drafts.indexOf(d))}><img src="img/${TYPES.find(t => t[0] === d.type)[2]}.jpg" alt="" style="opacity:.55"><span class="grow"><b>${esc(d.name || "New world")}</b><small>Not created yet</small></span></button>`)}${many(worlds, x => `<button class="item" data-k="w${x.id}" aria-current="${x.id === S.pick}" ${on("pick", x.id)} data-twice='["play",${x.id}]'><img src="img/${x.image}.jpg" alt=""><span class="grow"><b>${esc(x.name)}</b><small>${x.when.split(",")[0]}</small></span></button>`)}${trash.length ? `<button class="btn small" style="margin-top:10px" aria-current="${S.pick === "gone"}" ${on("pick", "gone")}><span>Deleted worlds (${trash.length})</span></button>` : ""}</div>
    ${S.pick === "gone" ? `<div class="page"><div class="top"><h1>Deleted worlds</h1></div><p style="margin-bottom:12px">They stay in the Recycle Bin until you empty it.</p>${many(trash, t => `<div class="row" data-k="t${t.id}"><span class="words"><span>${esc(t.name)}</span><small>${t.mode}, ${t.size}</small></span>${button("Restore", on("restoreWorld", t.id), { cls: "small", label: "Restore " + t.name })}</div>`)}</div>`
    : !x ? trash.length ? `<div class="empty"><h1>${esc(trash.at(-1).name)} was deleted</h1><p>You can restore it here until the Recycle Bin is emptied.</p>${button("Restore", on("restoreWorld", trash.at(-1).id), { main: true, label: "Restore " + trash.at(-1).name })}</div>` : `<div class="empty"><h1>No worlds yet</h1><p>Create one to start playing.</p></div>` : `<div class="about"><div class="hero" style="background-image:url(img/${x.image}.jpg)"><input class="big" id="wname" aria-label="World name" title="Click to rename" value="${esc(x.name)}" data-in="wname" maxlength="32" spellcheck="false"></div>
    <div class="facts"><div class="line wrap">${button("Play", on("play", x.id), { main: true, glyph: "play" })}${button("Copy", on("copyWorld", x.id))}${button("Back up", on("say", `Backed up ${x.name} to the backups folder.`))}${button("Open folder", on("say", "This opens the world's folder."))}${button("Delete", on("dropWorld", x.id), { danger: true })}</div>
      <dl><div><dt>Mode</dt><dd>${x.mode}</dd></div><div><dt>Difficulty</dt><dd>${x.level}</dd></div><div><dt>Type</dt><dd>${x.type}</dd></div><div><dt>Commands</dt><dd>${x.cheats ? "Allowed" : "Off"}</dd></div><div><dt>Last played</dt><dd>${x.when}</dd></div><div><dt>Size</dt><dd>${x.size}</dd></div><div><dt>Seed</dt><dd>${esc(x.seed)}</dd></div></dl>
      <div class="line wrap">${button("New world like this", on("alike", x.id), { cls: "small" })}${button("Copy seed", on("say", `Copied seed ${x.seed}.`), { cls: "small" })}</div></div></div>`}</div>`;
};

function Create() {
  const m = make, type = TYPES.find(t => t[0] === m.type), hard = m.mode === "Hardcore", height = m.layers.reduce((n, l) => n + l[2], 0);
  const moved = c => get(c.id) !== c.default, rules = RULES.filter(moved), say = c => c.kind === "toggle" ? `${c.label.toLowerCase()} ${get(c.id) ? "on" : "off"}` : `${c.label.toLowerCase()} ${shown(c, get(c.id))}`;
  const extra = [...(m.type === "custom" ? CUSTOM.filter(moved) : []), ...rules, ...[ALL.get("n_build"), ALL.get("n_chest")].filter(c => moved(c) && !(c.id === "n_build" && m.type === "custom") && !(c.id === "n_chest" && hard))].map(say);
  const how = `${m.mode}, ${hard ? "Hard" : m.level}, ${m.type === "flat" ? `${esc(m.flat)}, ${height} ${height === 1 ? "block" : "blocks"} deep${m.biome === "Plains" ? "" : `, ${m.biome.toLowerCase()} biome`}` : type[1]}. ${m.seed ? `Seed ${esc(m.seed)}` : "Random seed"}.${get("n_cheats") && !hard ? " Commands allowed." : ""}${extra.length ? ` Changed: ${extra.slice(0, 3).join(", ")}${extra.length > 3 ? ` and ${extra.length - 3} more` : ""}.` : ""}`;

  const about = { default: "Oceans, forests, mountains and caves", flat: `${m.flat}, ${height} blocks deep`, large: "Long journeys between landscapes", amplified: "Best with a render distance of 12 or more", custom: "Your own terrain settings" }[m.type];
  return `<div class="page" style="padding:0"><div class="hero" style="min-height:clamp(150px,26vh,220px);background-image:url(img/${type[2]}.jpg)">
      <button class="ib" style="position:absolute;left:16px;top:14px;background:#0b0f1799" aria-label="Back to worlds" ${on("open", "worlds")}>${icon("back", 18)}</button>
      <input class="big" id="nname" aria-label="World name" value="${esc(m.name)}" data-in="nname" maxlength="32" spellcheck="false"><small>${about}</small></div>
    <div class="make"><h2>How you'll play</h2><div class="modes">${many(MODES, ([n, t]) => `<button class="card" aria-pressed="${m.mode === n}" ${on("make", "mode", n)}><span><b>${n}</b><small>${t}</small></span></button>`)}</div>
      ${hard ? "" : `<div class="row" style="margin-top:8px;border:0"><span class="words">Difficulty</span>${segments("Difficulty", ["Peaceful", "Easy", "Normal", "Hard"], m.level, n => on("make", "level", n))}</div>`}
      <h2 id="types">World type</h2><div class="types">${many(TYPES, ([id, n, i, t]) => `<button class="card" aria-pressed="${m.type === id}" ${on("make", "type", id)}><img src="img/${i}.jpg" alt=""><span><b>${n}</b><small>${t}</small></span></button>`)}</div>
      ${m.type === "flat" ? `<h2 id="layers">Layers</h2><div class="line wrap" style="gap:6px;margin-bottom:14px">${many(Object.keys(FLATS), n => `<button class="btn small" ${on("flat", n)} style="${n === m.flat ? "background:var(--chosen)" : ""}" aria-pressed="${n === m.flat}">${n}</button>`)}</div>
        <div class="flat"><div class="column" aria-hidden="true">${many(m.layers, l => `<i style="flex:${Math.sqrt(l[2])};background:${EARTH[l[0]] ?? "#9a8fb0"}"></i>`)}</div><div class="rows">${many(m.layers, (l, i) => `<div class="row" data-k="l${i}">${`<i style="width:18px;height:18px;border-radius:5px;background:${EARTH[l[0]] ?? "#9a8fb0"}"></i>`}<span class="words">${l[1]}</span><div class="count"><button class="ib" aria-label="Fewer ${l[1]} blocks" ${l[2] < 2 ? "disabled" : ""} ${on("layer", i, -1)}>−</button><input class="num" data-layer="${i}" value="${l[2]}" aria-label="${l[1]} thickness"><button class="ib" aria-label="More ${l[1]} blocks" ${height >= 256 ? "disabled" : ""} ${on("layer", i, 1)}>+</button></div><button class="ib" aria-label="Move ${l[1]} up" ${i ? "" : "disabled"} ${on("sinkLayer", i, -1)}>${icon("up", 16)}</button><button class="ib" aria-label="Move ${l[1]} down" ${i === m.layers.length - 1 ? "disabled" : ""} ${on("sinkLayer", i, 1)}>${icon("down", 16)}</button><button class="ib" aria-label="Remove ${l[1]}" ${m.layers.length < 2 ? "disabled" : ""} ${on("unlayer", i)}>${icon("cross", 16)}</button></div>`)}
        <div class="line wrap" style="padding-top:10px;gap:6px">${many(Object.keys(EARTH), k => button(k[0].toUpperCase() + k.slice(1), on("addLayer", k, k[0].toUpperCase() + k.slice(1)), { cls: "small", glyph: "plus", label: "Add " + k, off: height >= 256 }))}</div><div class="row"><span class="words">Biome</span>${segments("Biome", ["Plains", "Desert", "Snow", "Ocean"], m.biome, n => on("make", "biome", n))}</div><label class="lab">Preset code, to share or paste<input class="field code" data-code value="${esc(S.badCode || code(m))}" spellcheck="false" aria-label="Preset code">${S.badCode ? `<span class="warn">${S.codeWhy}</span>` : ""}</label></div></div>` : ""}
      ${m.type === "custom" ? `<h2 id="terrain">Terrain</h2><div class="rows">${many(CUSTOM, c => control(c))}</div>` : ""}
      <h2>Seed</h2><div class="line"><input class="field" id="seed" placeholder="Leave empty for a random world" aria-label="Seed" value="${esc(m.seed)}" data-in="seed" maxlength="32" spellcheck="false">${button("Shuffle", on("shuffle"), { glyph: "dice" })}</div>
      <h2>Extras</h2><div class="rows">${m.type === "custom" ? "" : control(ALL.get("n_build"))}${hard ? "" : control(ALL.get("n_chest")) + control(ALL.get("n_cheats"))}</div>
      <button class="btn small" style="margin-top:14px" aria-expanded="${m.more}" ${on("more")}>${icon(m.more ? "up" : "down", 16)}<span>Game rules${rules.length ? `, ${rules.length} changed` : ""}</span></button>${m.more ? `<div class="rows" style="margin-top:6px">${many(RULES, c => control(c))}</div>` : ""}</div></div>
    <footer class="sticky"><p>${how}</p>${begun(m) ? button("Discard", on("discard")) : ""}${button("Create world", on("create"), { main: true, off: !m.name.trim() })}</footer>`;
}

const bars = n => `<span class="bars" aria-hidden="true">${many([1, 2, 3, 4, 5], i => `<i style="height:${i * 20}%" class="${n < [600, 300, 150, 90, 45][i - 1] ? "on" : ""}"></i>`)}</span>`;
const Servers = () => Page("Servers", `
  <div class="line" style="margin-bottom:18px"><input class="field" id="address" placeholder="Join by address, such as play.example.net" aria-label="Server address" value="${esc(S.address)}" data-in="address" spellcheck="false">${button("Join", on("direct"), { main: true, off: !S.address.trim() })}${button("Save", on("saveServer"), { off: !S.address.trim() })}</div>
  ${many(servers, (s, i) => `<div data-k="s${s.id}"><div class="item">${tile(s)}<span class="grow"><b>${esc(s.name)}</b><small class="${s.off ? "warn" : ""}">${esc(s.off || s.note || s.address)}</small></span>${s.off ? "" : `<small style="text-align:right">${s.now.toLocaleString()} of ${s.max.toLocaleString()}</small><small class="line" style="width:96px;gap:7px;justify-content:flex-end">${bars(s.ping)}${s.ping} ms</small>`}${button("Edit", on("edit", s.id), { cls: "small", label: `Edit ${s.name}` })}${button(s.off ? "Try again" : "Join", on("join", s.id), { cls: "small join", label: `${s.off ? "Try again" : "Join"} ${s.name}` })}</div>
    ${S.editing === s.id ? `<div style="padding:8px 8px 18px 56px"><div class="line" style="margin-bottom:6px"><label class="lab">Name<input class="field" aria-label="Server name" value="${esc(s.name)}" data-in="sname" maxlength="32"></label><label class="lab">Address<input class="field" aria-label="Address" value="${esc(s.address)}" data-in="saddr" spellcheck="false"></label></div><div class="row"><span class="words">Server resource packs</span>${segments("Server resource packs", ["Ask", "Always", "Never"], s.packs, n => on("spacks", s.id, n))}</div><div class="line" style="padding-top:8px">${button("", on("move", s.id, -1), { glyph: "up", label: "Move up", cls: "small only", off: !i })}${button("", on("move", s.id, 1), { glyph: "down", label: "Move down", cls: "small only", off: i === servers.length - 1 })}<span class="grow"></span>${button("Remove", on("dropServer", s.id), { cls: "small", danger: true })}${button("Done", on("edit", 0), { cls: "small" })}</div></div>` : ""}</div>`)}
  <h2>On your network</h2><div class="item">${`<span class="tile" style="--c:#f0d98a">A</span>`}<span class="grow"><b>Alex's world</b><small>Open to your network, Survival</small></span>${button("Join", on("lanJoin"), { cls: "small join", label: "Join Alex's world" })}</div>`,
  button("Refresh", on("say", "Server list refreshed.")));

const Look = () => {
  const page = PACK.pages.find(p => p.id === S.tab), off = art() === "original", own = LOOKS.find(l => l[0] === S.preset && l[3]);
  return Page("Look", `<div class="looks">${many(LOOKS, ([id, n, t, from]) => `<button class="card" data-k="l${id}" aria-pressed="${S.preset === id}" ${on("preset", id)}><img src="img/look-${from ?? id}.jpg" alt=""><span><b>${esc(n)}</b><small>${changedIn(id) ? "With your changes" : t}</small></span></button>`)}</div>
    <div class="tabs"><div class="grow">${segments("Settings for this look", PACK.pages.map(p => p.label), page.label, n => on("tab", n))}</div>${changedIn(S.preset) ? button("Undo changes", on("restore"), { cls: "small" }) + (own ? button("Save", on("keepLook"), { cls: "small", main: true }) : "") + button("Save as new look", on("saveLook"), { cls: "small" }) : ""}</div>${own ? `<div class="row"><span class="words"><span>Name</span></span><input class="field" id="lname" style="width:240px;height:34px" data-in="lname" value="${esc(own[1])}" maxlength="24" aria-label="Look name">${button("Delete look", on("dropLook"), { cls: "small", danger: true })}</div>` : ""}
    ${off && S.tab !== "camera" ? `<p>Original leaves this to Minecraft. Choose another look to change it, or open Display for Minecraft's own settings.</p>` : `<div class="rows">${many(LOOK.filter(c => c.page === page.label && !(off && c.id === "smoothing")), c => control(c))}</div>`}`);
};

function Key(name, where = "") {
  const k = bound[name], twins = k ? Object.keys(bound).filter(n => n !== name && bound[n] === k) : [], usual = KEYS.flatMap(g => g[1]).find(x => x[0] === name)[1];
  const wait = S.binding === name;
  return `<div class="row" data-k="k${name}"><span class="words"><span>${name}</span>${wait ? `<small>Escape keeps ${k || "it empty"}. Delete leaves it empty.</small>` : twins.length ? `<small class="warn">Also ${twins.map(t => t.toLowerCase()).join(", ")}</small>` : where ? `<small>${where}</small>` : ""}</span><button class="undo ${k === usual ? "none" : ""}" ${k === usual ? "disabled" : ""} aria-label="Reset ${name}" ${on("unbind", name, usual)}>${icon("undo", 16)}</button><button class="key ${wait ? "wait" : ""} ${twins.length ? "twice" : ""} ${k ? "" : "unset"}" aria-label="${name}, ${k || "not set"}" ${on("bind", name)}>${wait ? "Press a key" : k || "Not set"}</button></div>`;
}
const Controls = () => Page("Controls", `${groups(MOUSE)}${many(KEYS, ([t, list]) => `<h2>${t}</h2><div class="keys">${many(list, ([n]) => Key(n))}</div>`)}`,
  Object.keys(bound).some(n => bound[n] !== KEYS.flatMap(g => g[1]).find(x => x[0] === n)[1]) ? button("Reset keys", on("resetKeys"), { cls: "small" }) : "");

const switchRow = (id, name, note, v, act, extra = "") => `<div class="row" data-k="${id}"><span class="words"><span>${esc(name)}</span>${note ? `<small>${esc(note)}</small>` : ""}</span>${extra}<button class="switch" role="switch" aria-checked="${v}" aria-label="${esc(name)}" ${act}><i></i></button></div>`;
const Hud = () => Page("HUD", `<p style="margin-bottom:14px">Choose what you see while playing. Arrange opens the HUD over the game so you can move and resize each part.</p><div class="rows">${many(HUD, ([id, n, t]) => switchRow(id, n, offs.has(id) ? "Its plugin is off" : t, HP[id].on && !offs.has(id), on("hudOn", id)))}</div>`, button("Arrange", on("arrange"), { main: true }));
const Plugins = () => Page("Plugins", `<div class="rows">${many(PLUGINS, ([id, n, t, more]) => `<div data-k="g${id}">${switchRow(id, n, t, !offs.has(id), on("plugin", id), button("Options", on("plug", id), { cls: "small", label: `${n} options`, off: offs.has(id) }))}${S.plug === id && !offs.has(id) ? `<div style="padding:0 0 10px 22px">${many(more, c => control(c))}</div>` : ""}</div>`)}</div><p style="margin-top:16px">Plugins can only read what they need. They can't play for you.</p>`, button("Open folder", on("say", "This opens the plugins folder.")));
const Chat = () => Page("Chat", `<div style="border-radius:10px;background:url(img/look-${art()}.jpg) center 70%/cover;padding:46px 14px 14px;margin-bottom:8px">${get("chat_show") === "Hidden" ? `<small>Chat is hidden</small>` : Log(get("chat_show") !== "All")}</div>${groups(CHAT)}`);
const Player = () => Page("Player", `<div class="mirror"><div><div class="body">${Figure(8, S.back)}</div><div style="margin-top:8px">${button(S.back ? "See the front" : "See the back", on("state", "back", !S.back), { cls: "small" })}</div></div><div class="rows">${many(SKIN, c => control(c))}</div></div>`);
const Packs = () => {
  const one = (p, i, list) => `<div class="pack" data-k="p${p.id}" ${p.on && !p.fixed ? `draggable="true" data-pack="${p.id}"` : ""}>${p.on && !p.fixed ? `<button class="ib" data-grip="${p.id}" data-tip="Drag, or use the up and down keys" aria-label="Move ${p.name} with the up and down keys">${icon("grip", 18)}</button>` : ""}${pic(p.icon, 36)}<span class="grow"><b>${esc(p.name)}</b><br><small class="${p.warn ? "warn" : ""}">${esc(p.note)}</small></span>${p.on ? `${p.fixed ? "" : `${button("Remove", on("pack", p.id), { cls: "small", label: "Stop using " + p.name })}`}` : button("Use", on("pack", p.id), { cls: "small", label: "Use " + p.name })}</div>`;
  const used = packs.filter(p => p.on).reverse(), rest = packs.filter(p => !p.on);
  return Page("Resource packs", `<div class="pair"><div><h2 style="margin-top:0">In use</h2><p style="margin-bottom:10px">The top pack wins when two change the same thing. Drag to reorder, or select a handle and press up or down.</p>${many(used, (p, i) => one(p, i, used))}</div><div><h2 style="margin-top:0">Not in use</h2><p style="margin-bottom:10px">Drop files into the folder to add more.</p>${rest.length ? many(rest, (p, i) => one(p, i, rest)) : "<small>Every pack is in use.</small>"}</div></div>`, button("Open folder", on("say", "This opens the resource packs folder.")));
};
const General = () => Page("General", `${groups(GENERAL)}<h2>Language</h2><div class="line wrap" style="gap:6px;margin-top:8px">${many(LANGUAGES, n => `<button class="btn small" aria-pressed="${n === S.lang}" style="${n === S.lang ? "background:var(--chosen)" : ""}" ${on("lang", n)}>${n}</button>`)}</div><h2>Start over</h2><div class="row"><span class="words"><span>Reset every setting</span><small>Your worlds, servers and packs stay.</small></span>${button("Reset", on("ask", "reset"), { cls: "small", danger: true })}</div>`);
const Here = () => S.server ? Page(esc(S.server.name), `<div class="rows"><div class="row"><span class="words"><span>${esc(S.server.address)}</span><small>${S.server.now} players, ${S.server.ping} ms</small></span>${button("Copy address", on("say", "Copied the address."), { cls: "small" })}</div><div class="row"><span class="words">Server resource packs</span>${segments("Server resource packs", ["Ask", "Always", "Never"], S.server.packs, n => on("spacks", S.server.id, n))}</div></div>`) : Page(esc(S.world.name), `<div class="rows">
  <div class="row"><span class="words"><span>Difficulty</span>${S.world.mode === "Hardcore" ? "<small>Hardcore worlds stay on Hard</small>" : ""}</span>${S.world.mode === "Hardcore" ? "<output>Hard</output>" : segments("Difficulty", ["Peaceful", "Easy", "Normal", "Hard"], S.world.level, n => on("level", n))}</div>
  <div class="row"><span class="words"><span>Seed</span></span><output style="user-select:text">${esc(S.world.seed)}</output>${button("Copy", on("say", "Copied the seed."), { cls: "small", label: "Copy seed" })}</div></div>
  <h2>Play together</h2><div class="rows">${switchRow("lan", "Open to your network", S.lan ? "Others can join at 192.168.1.20:52114 until you leave the world" : "People on the same network can join", S.lan, on("lan"))}${S.lan ? `<div class="row"><span class="words">Others play in</span>${segments("Others play in", ["Survival", "Creative", "Adventure"], S.lanMode ?? "Survival", n => on("state", "lanMode", n))}</div>` : ""}</div>
  <h2>Game rules</h2>${S.world.cheats ? `<div class="rows">${many(RULES, c => control(c))}</div>` : `<p>This world doesn't allow commands, so these can't change.</p><div class="rows">${many(RULES, c => `<div class="row" style="min-height:40px"><span class="words">${c.label}</span><output>${get(c.id) ? "On" : "Off"}</output></div>`)}</div>`}`);
const Progress = () => Page("Progress", S.stats === "Achievements" ? `<div class="line" style="margin-bottom:16px"><div class="meter grow"><i style="width:${ACHIEVEMENTS.filter(a => a[3]).length / ACHIEVEMENTS.length * 100}%"></i></div><small>${ACHIEVEMENTS.filter(a => a[3]).length} of ${ACHIEVEMENTS.length}</small></div><div class="ach">${many([...ACHIEVEMENTS].sort((a, b) => b[3] - a[3]), a => `<div class="${a[3] ? "" : "no"}">${pic(a[1])}<span><b>${a[0]}</b><small>${a[2]}</small></span></div>`)}</div>`
  : `${segments("Statistics", Object.keys(STATS), S.statTab, n => on("state", "statTab", n)).replace('class="seg"', 'class="seg" style="width:fit-content"')}<div class="rows" style="margin-top:8px">${many(STATS[S.statTab], ([a, b]) => `<div class="row"><span class="words">${a}</span><output>${b}</output></div>`)}</div>`, segments("Show", ["Achievements", "Statistics"], S.stats, n => on("state", "stats", n)));
const VIEWS = { worlds: Worlds, create: Create, servers: Servers, look: Look, controls: Controls, hud: Hud, plugins: Plugins, chat: Chat, player: Player, packs: Packs, general: General, here: Here, progress: Progress, display: () => Page("Display", groups(DISPLAY)), sound: () => Page("Sound", groups(SOUND)) };

/** The player's front, put together from the skin. */
function Figure(k, back, dressed) {
  const part = (sx, sy, w, h, x, y, grow = 0) => `<i style="position:absolute;left:${(x - grow / 2) * k}px;top:${(y - grow / 2) * k}px;width:${(w + grow) * k}px;height:${(h + grow) * k}px;background:url(tex/skin.png) ${-sx * k * (w + grow) / w}px ${-sy * k * (h + grow) / h}px/${64 * k * (w + grow) / w}px ${64 * k * (h + grow) / h}px;image-rendering:pixelated"></i>`;
  const s = id => get(id);
  const wear = (sheet, sx, sy, w, h, x, y, skip = 0, grow = .9) => `<i style="position:absolute;left:${(x - grow / 2) * k}px;top:${(y + skip - grow / 2) * k}px;width:${(w + grow) * k}px;height:${(h - skip + grow) * k}px;background:url(tex/armor_${sheet}.png) ${-sx * k * (w + grow) / w}px ${-(sy + skip) * k * (h + grow) / h}px/${64 * k * (w + grow) / w}px ${32 * k * (h + grow) / h}px;image-rendering:pixelated"></i>`;
  const metal = i => /^(iron|diamond)/.exec(inv.wear[i]?.id)?.[1], [hat, top, legs, feet] = [0, 1, 2, 3].map(metal);
  const armor = dressed ? (legs ? wear(legs + "_2", 4, 20, 4, 12, 4, 20, 0, .5) + wear(legs + "_2", 4, 20, 4, 12, 8, 20, 0, .5) : "") + (feet ? wear(feet + "_1", 4, 20, 4, 12, 4, 20, 6) + wear(feet + "_1", 4, 20, 4, 12, 8, 20, 6) : "") + (top ? wear(top + "_1", 20, 20, 8, 12, 4, 8) + wear(top + "_1", 44, 20, 4, 12, 0, 8) + wear(top + "_1", 44, 20, 4, 12, 12, 8) : "") + (hat ? wear(hat + "_1", 8, 8, 8, 8, 4, 0) : "") : "";
  if (back) return `<div role="img" aria-label="Your character from behind" style="position:relative;width:${16 * k}px;height:${32 * k}px">${part(24, 8, 8, 8, 4, 0)}${part(32, 20, 8, 12, 4, 8)}${part(44, 52, 4, 12, 0, 8)}${part(52, 20, 4, 12, 12, 8)}${part(28, 52, 4, 12, 4, 20)}${part(12, 20, 4, 12, 8, 20)}${s("sk_hat") ? part(56, 8, 8, 8, 4, 0, 1) : ""}${s("sk_cape") ? `<i style="position:absolute;left:${3 * k}px;top:${8 * k}px;width:${10 * k}px;height:${16 * k}px;background:linear-gradient(#a8434a,#7d2830);border-radius:2px;box-shadow:0 3px 8px #0006"></i>` : ""}</div>`;
  return `<div role="img" aria-label="Your character" style="position:relative;width:${16 * k}px;height:${32 * k}px">${s("sk_cape") ? `<i style="position:absolute;left:${3 * k}px;top:${8 * k}px;width:${10 * k}px;height:${17 * k}px;background:#8d2f36;border-radius:2px"></i>` : ""}
    ${part(8, 8, 8, 8, 4, 0)}${part(20, 20, 8, 12, 4, 8)}${part(44, 20, 4, 12, 0, 8)}${part(36, 52, 4, 12, 12, 8)}${part(4, 20, 4, 12, 4, 20)}${part(20, 52, 4, 12, 8, 20)}
    ${s("sk_hat") ? part(40, 8, 8, 8, 4, 0, 1) : ""}${s("sk_jacket") ? part(20, 36, 8, 12, 4, 8, .5) : ""}${s("sk_ra") ? part(44, 36, 4, 12, 0, 8, .5) : ""}${s("sk_la") ? part(52, 52, 4, 12, 12, 8, .5) : ""}${s("sk_rl") ? part(4, 36, 4, 12, 4, 20, .5) : ""}${s("sk_ll") ? part(4, 52, 4, 12, 8, 20, .5) : ""}${armor}</div>`;
}

/* ---------- playing ---------- */
const said = [["", "Steve joined the game"], ["Alex", "found diamonds near the river"], ["Steve", "on my way, bringing torches"], ["", "Alex has just earned the achievement [Diamonds!]"]];
const Log = short => `<div class="log" style="--chat:${get("chat_opacity") / 100};font-size:${13.5 * get("chat_scale") / 100}px;width:${get("chat_width") * 1.06}px">${many(short ? said.filter(l => !l[0]) : said, ([n, t], i) => `<span>${n ? `<b style="--n:${get("chat_colors") ? tint(i) : "#fff"}">${n}</b> ` : ""}${esc(t)}</span>`)}</div>`;
const pips = (full, max, a) => `<span class="line" style="gap:0">${many([...Array(10)], (_, i) => pic(`hud_${full >= i * 2 + 2 ? a : full > i * 2 ? a + "_half" : a + "_none"}`, 18))}</span>`;
const PIECES = {
  hotbar: () => `<div class="hot">${many(inv.hot, (x, i) => Slot("hot", i, i === S.hot ? "at" : ""))}</div>`,
  vitals: () => `<div class="vit"><div class="line"><span class="line" style="gap:0">${many([...Array(10)], (_, i) => pic(i < 7 ? "hud_armor" : "hud_armor_none", 18))}</span></div><div class="line">${pips(17, 20, "heart")}${pips(15, 20, "food")}</div><div class="lvl"><div class="meter"><i style="width:62%"></i></div><b>${S.xp}</b></div></div>`,
  chat: () => get("chat_show") === "Hidden" && S.at !== "hudedit" ? "" : Log(get("chat_show") !== "All"),
  board: () => `<div class="plate board"><h3>Bed fight</h3><div><span>Red</span><b>5</b></div><div><span>Blue</span><b>4</b></div><div><span>Green</span><b>Out</b></div><div><span>Defeats</span><b>12</b></div></div>`,
  boss: () => `<div class="boss">Ender dragon<div class="meter" style="margin-top:4px"><i style="width:71%"></i></div></div>`,
  effects: () => `<div class="eff"><div class="plate">${pic("sugar", 22)}<span>Speed II<br><small>1:24</small></span></div><div class="plate">${pic("magma_cream", 22)}<span>Fire resistance<br><small>6:02</small></span></div></div>`,
  fps: () => `<div class="${get("fps_style") === "Plate" ? "plate" : ""}" style="padding:4px 10px;font-weight:720;font-size:13px">352 <small>FPS</small></div>`,
  keys: () => `<div class="kb"><span></span><i class="down">W</i><span></span><i>A</i><i>S</i><i class="down">D</i>${get("keys_space") ? `<i class="sp">Space</i>` : ""}</div>`,
};
function Piece([id, name, , , [h, v, x, y]], edit) {
  const p = HP[id], here = p.on && !offs.has(id);
  if (!here && !edit || offs.has(id) || (!edit && (id === "boss" && !S.showAll || id === "vitals" && S.world.mode === "Creative" && !S.server || id === "board" && !S.server && !S.showAll))) return "";
  const cx = h === "center", cy = v === "middle";
  const css = `${cx ? "left:50%" : `${h}:${x}px`};${cy ? "top:50%" : `${v}:${y}px`};transform:translate(calc(${cx ? "-50%" : "0px"} + ${p.x}px),calc(${cy ? "-50%" : "0px"} + ${p.y}px)) scale(${p.scale});--ox:${cx ? "50%" : h};--oy:${cy ? "50%" : v}`;
  return `<div class="piece ${here ? "" : "gone"}" data-k="h${id}" style="${css}" ${edit ? `data-piece="${id}" tabindex="0" role="button" aria-label="${name}" aria-current="${S.sel === id}"` : ""}>${PIECES[id]()}</div>`;
}
const Hudlayer = edit => `<div class="${edit ? "edit" : ""}" data-k="hud" style="position:absolute;inset:0">${edit ? "" : `<div class="cross"></div>`}${many(HUD, h => Piece(h, edit))}</div>`;
function Arrange() {
  const h = HUD.find(x => x[0] === S.sel), p = HP[S.sel], moved = p.x || p.y || p.scale !== 1 || !p.on;
  return `<div class="veil"></div>${Hudlayer(true)}${many(S.guides, g => `<i class="guide" style="${g === "x" ? "left:50%;top:0;bottom:0;width:1px" : "top:50%;left:0;right:0;height:1px"}"></i>`)}
    <div class="tools glass ${S.moving ? "away" : ""}" style="left:${S.bar[0]}px;top:${S.bar[1]}px"><div class="line"><b class="grow">${h[1]}</b><label>X<input class="num" id="px" data-spot="x" aria-label="Distance from the left"></label><label>Y<input class="num" id="py" data-spot="y" aria-label="Distance from the top"></label><input type="range" min="0.5" max="2" step="0.05" value="${p.scale}" style="--at:${(p.scale - .5) / 1.5}" data-size aria-label="Size of ${h[1]}"><small style="min-width:38px">${Math.round(p.scale * 100)}%</small></div><div class="line" style="gap:6px"><small class="grow">Drag or use arrow keys. Shift moves 10.</small>${button(p.on ? "Hide" : "Show", on("hudOn", S.sel), { cls: "small" })}${button("Reset", on("hudReset"), { cls: "small", off: !moved })}${button("Reset all", on("hudClear"), { cls: "small" })}${button("", on("hudUndo"), { cls: "small only", glyph: "undo", label: "Undo", off: !S.undo.length })}${button("Done", on("arranged"), { cls: "small", main: true })}</div></div>`;
}
const Pause = () => `<div class="veil"></div><aside class="pause glass"><div class="line">${mark}<b>Kestrel</b></div><h1>Paused</h1><p>${S.server ? esc(S.server.name) : `${esc(S.world.name)}, ${S.world.mode}`}</p>
  ${button("Resume", on("resume"), { main: true })}${button("Settings", on("open", "look"))}${button(S.server ? "Server" : "This world", on("open", "here"))}${button("Progress", on("open", "progress"))}${button(S.server ? "Disconnect" : "Save and quit", on("leave"))}</aside>`;
const Dead = () => `<div class="veil red"></div><aside class="pause glass"><div class="line">${mark}<b>Kestrel</b></div><h1>You died</h1><p>Steve was blown up by a creeper.<br>Score 214</p>
  ${S.world.mode === "Hardcore" ? `<p>This was a Hardcore world, so there's no coming back.</p>${button("Leave world", on("leave"), { main: true })}${button("Delete world", on("ask", "hardcore"), { danger: true })}` : button("Respawn", on("resume"), { main: true }) + button("Leave world", on("leave"))}</aside>`;
const Loading = () => `<main class="load"><h1>${esc(S.server ? S.server.name : S.world.name)}</h1><div class="meter" role="progressbar" aria-valuenow="${S.percent}"><i style="width:${S.percent}%"></i></div><div class="line"><p class="grow">${S.server ? (S.percent < 40 ? "Connecting" : "Joining the world") : S.percent < 45 ? "Shaping the land" : "Preparing the area around you"}</p>${button("Cancel", on("leave"))}</div></main>`;
const Lost = () => `<main class="load"><h1>Disconnected</h1><p style="margin:14px 0 20px">${esc(S.why)}</p><div class="line">${button("Join again", on("join", S.server?.id ?? 1), { main: true })}${button("Servers", on("toServers"))}${button("Main menu", on("leave"))}</div></main>`;
const Tab = () => `<div class="tab glass"><div class="line"><b class="grow">${S.server ? esc(S.server.name) : esc(S.world.name)}</b><small>14 players</small></div><div class="names">${many(["Steve", "Alex", "Robin", "Mika", "Jo", "Sam", "Noor", "Eli", "Kit", "Ana", "Theo", "Wren", "Max", "Ines"], (n, i) => `<div><img class="px head" src="tex/head.png" width="18" height="18" alt=""><span class="grow">${n}</span>${bars(20 + i * 17)}</div>`)}</div></div>`;
const COMMANDS = [["/gamemode", "Change how you play", "survival, creative, adventure or spectator, then a player"], ["/time set", "Change the time of day", "day, night or a number"], ["/give", "Give someone items", "player, item, then how many"], ["/tp", "Move to a place or player", "a player, or x y z"], ["/weather", "Change the weather", "clear, rain or thunder"]];
const ideas = () => S.chat?.startsWith("/") ? COMMANDS.filter(c => c[0].startsWith(S.chat)) : [];
const Say = () => `<form data-form="say">${ideas().length ? `<div class="suggest glass">${many(ideas(), (c, i) => `<button type="button" tabindex="-1" aria-current="${i === S.idea}" ${on("fill", c[0] + " ")}><b>${c[0]}</b> <small>${c[1]}</small></button>`)}</div>` : COMMANDS.some(c => S.chat.startsWith(c[0] + " ")) ? `<div class="suggest glass" style="padding:9px 14px"><small>${COMMANDS.find(c => S.chat.startsWith(c[0] + " "))[2]}</small></div>` : ""}<input class="say glass" id="say" aria-label="Message" placeholder="Message everyone, or type / for commands" value="${esc(S.chat)}" data-in="chat" autocomplete="off"></form>`;

/* ---------- inventory ---------- */
const it = (id, n = 1, more = {}) => ({ id, n, ...more });
const pad = (list, n) => [...list, ...Array(n - list.length).fill(null)];
const inv = {
  hot: pad([it("diamond_sword", 1, { magic: "Sharpness III", wear: .8 }), it("bow_standby"), it("iron_pickaxe", 1, { wear: .45 }), it("diamond_axe"), it("torch_on", 47), it("planks_oak", 64), it("beef_cooked", 18), it("bucket_water"), it("ender_pearl", 6)], 9),
  bag: pad([it("cobblestone", 64), it("cobblestone", 31), it("log_oak", 12), it("coal", 40), it("iron_ingot", 23), it("gold_ingot", 9), it("diamond", 5), it("redstone_dust", 52), it("dye_powder_blue", 17), null, it("arrow", 64), it("bread", 8), it("string", 7), it("leather", 11), null, it("stick", 14), it("emerald", 22), it("book_normal", 3)], 27),
  wear: [it("iron_helmet", 1, { wear: .6 }), it("diamond_chestplate", 1, { magic: "Protection II", wear: .9 }), it("iron_leggings", 1, { wear: .5 }), it("diamond_boots")],
  craft: Array(4).fill(null), table: Array(9).fill(null), chest: pad([it("wheat", 40), it("seeds_wheat", 64), it("apple", 5), null, it("saddle"), it("name_tag"), null, it("bone", 21), it("gunpowder", 13), it("record_cat"), null, it("compass"), it("bucket_empty", 3)], 27),
  big: pad([it("stonebrick", 64), it("stonebrick", 64), it("glass", 48), it("bookshelf", 15), it("log_spruce", 64), it("brick", 32)], 54), furnace: [it("iron_ore", 14), it("coal", 9), it("iron_ingot", 5)], drop: pad([it("arrow", 32), it("snowball", 16)], 9), hopper: pad([it("cobblestone", 20)], 5),
  enchant: [it("diamond_sword", 1, { wear: 1 }), it("dye_powder_blue", 3)], anvil: [it("iron_pickaxe", 1, { wear: .2 }), it("iron_ingot", 3)], brew: [it("nether_wart", 2), it("potion_bottle_drinkable"), it("potion_bottle_drinkable"), null], beacon: [null], trade: [null, null], horse: [it("saddle"), it("diamond_horse_armor")],
};
let held = null;
const RECIPES = [["log_oak", 1, it("planks_oak", 4)], ["planks_oak", 2, it("stick", 4)], ["planks_oak", 4, it("crafting_table_front")], ["cobblestone", 8, it("furnace_front_off")], ["iron_ingot", 9, it("iron_block")], ["wheat", 3, it("bread")]];
function crafted(list) {
  const full = list.filter(Boolean);
  if (!full.length || full.some(x => x.id !== full[0].id)) return null;
  const r = RECIPES.find(r => r[0] === full[0].id && r[1] === full.length); return r && { ...r[2] };
}
const Slot = (bag, i, cls = "", ghost = "") => { const x = bag === "all" ? i : inv[bag][i];
  return `<div class="slot ${cls} ${x?.magic ? "glint" : ""}" tabindex="-1" data-slot="${bag}:${bag === "all" ? x.id : i}" ${x ? `role="img" aria-label="${esc(nameOf(x))}${x.n > 1 ? ", " + x.n : ""}"` : ""}>${x ? `${pic(x.id)}${x.n > 1 ? `<em>${x.n}</em>` : ""}${x.wear < 1 ? `<span class="wear"><i style="width:${x.wear * 100}%;${x.wear < .3 ? "background:#ff9d9d" : ""}"></i></span>` : ""}` : ghost ? `<img class="px ghost" src="tex/${ghost}.png" alt="">` : ""}</div>`; };
const Grid = (bag, n = 9) => `<div class="grid" style="--n:${n}">${many(inv[bag], (_, i) => Slot(bag, i))}</div>`;
const Result = (list, bag) => { const x = crafted(inv[list]); return `<div class="slot out" tabindex="-1" data-slot="make:${list}" ${x ? `role="img" aria-label="${itemName(x.id)}, ${x.n}"` : ""}>${x ? pic(x.id) + (x.n > 1 ? `<em>${x.n}</em>` : "") : ""}</div>`; };
const DEALS = [[["paper", 24], ["emerald", 1]], [["book_normal", 3], ["emerald", 1]], [["emerald", 10], ["compass", 1]], [["emerald", 7], ["glass", 5]]];
const count = id => [...inv.bag, ...inv.hot].reduce((n, x) => n + (x?.id === id ? x.n : 0), 0);
const fixed = () => inv.anvil[0] && { ...inv.anvil[0], wear: 1, name: S.named ?? inv.anvil[0].name };
const Fixed = () => { const x = fixed(); return `<div class="slot out" tabindex="-1" data-slot="fix:0" ${x ? `role="img" aria-label="Repaired ${esc(nameOf(x))}"` : ""}>${x ? pic(x.id) : ""}</div>`; };
const nameOf = x => x.name || itemName(x.id);
const CATS = [["Building blocks", "brick", id => BLOCKS.includes(id)], ["Decoration", "flower_rose", id => /flower|sapling|web|vine|painting|item_frame|sign|bed$|flower_pot|armorstand|torch_on|ladder|skull|banner/.test(id)], ["Redstone", "redstone_dust", id => /redstone|repeater|comparator|lever|door|hopper$|piston|dispenser|noteblock|tnt/.test(id)], ["Travel", "minecart_normal", id => /minecart|rail|boat|saddle|carrot_on|horse_armor|ender_pearl/.test(id)], ["Food", "apple", id => /apple|bread|beef|pork|chicken|fish_|cookie|melon$|cake|carrot$|potato|mutton|rabbit_(raw|cooked|stew)|stew|pie|rotten/.test(id)], ["Tools", "iron_axe", id => /axe|shovel|hoe|shears|flint_and|fishing_rod_un|compass|clock|lead|name_tag|bucket|map/.test(id)], ["Combat", "gold_sword", id => /sword|bow_st|arrow|helmet|chestplate|leggings|boots/.test(id)], ["Brewing", "potion_bottle_drinkable", id => /potion|blaze|nether_wart|ghast|magma|spider_eye|speckled|brewing|cauldron|rabbit_foot|golden/.test(id)], ["Materials", "stick", id => /ingot|nugget|diamond$|emerald$|coal|stick|string|feather|leather$|bone$|gunpowder|wheat|dye|paper|book|clay|quartz|flint$|slime|egg|prismarine|glowstone_dust|star|brick|hide|reeds|sugar/.test(id)], ["Everything", "book_normal", () => true]];
const BAG = `<div class="inv">`;
const Bag = title => `${BAG}<h2 style="margin-bottom:8px">${title ?? "Inventory"}</h2>${Grid("bag")}${Grid("hot")}</div>`;
const roman = ["Sharpness III", "Looting II", "Sharpness IV"];
const BOXES = {
  inventory: ["", () => `<div class="work" style="justify-content:space-between"><div class="stack">${many(["helmet", "chestplate", "leggings", "boots"], (n, i) => Slot("wear", i, "", "empty_" + n))}</div><div class="doll">${Figure(innerHeight / Z() < 620 ? 4 : 5, false, true)}</div><div><h2 style="margin-bottom:8px">Craft</h2><div class="line" style="gap:14px"><div class="grid" style="--n:2">${many(inv.craft, (_, i) => Slot("craft", i))}</div>${icon("next")}${Result("craft")}</div></div></div>${Bag()}`],
  creative: ["", () => { const c = CATS[S.cat], ids = [...BLOCKS, ...ITEMS].filter(id => S.find ? itemName(id).toLowerCase().includes(S.find.toLowerCase()) : c[2](id));
    return `<div class="line" style="align-items:flex-start;gap:14px"><div class="cats" role="group" aria-label="Categories">${many(CATS, (x, i) => `<button aria-label="${x[0]}" data-tip="${x[0]}" aria-pressed="${i === S.cat && !S.find}" ${on("cat", i)}>${pic(x[1])}</button>`)}</div><div><div class="line" style="margin-bottom:10px"><h2 class="grow">${S.find ? "Search" : c[0]}</h2><input class="field" style="width:220px;height:34px" placeholder="Search items" aria-label="Search items" value="${esc(S.find)}" data-in="find" id="find"></div><div class="goods">${ids.length ? `<div class="grid">${many(ids, id => Slot("all", it(id)))}</div>` : `<p>No items match.</p>`}</div><div class="inv">${Grid("hot")}<small style="display:block;margin-top:10px">Drop an item anywhere above to get rid of it.</small></div></div></div>`; }],
  crafting: ["Crafting table", () => `<div class="work"><div class="grid" style="--n:3">${many(inv.table, (_, i) => Slot("table", i))}</div>${icon("next", 24)}${Result("table")}</div>${Bag()}`],
  furnace: ["Furnace", () => `<div class="work"><div class="stack">${Slot("furnace", 0)}<span style="color:#ffb185;padding:5px">${icon("bolt", 20)}</span>${Slot("furnace", 1)}</div><div style="width:120px"><div class="meter"><i style="width:64%"></i></div><small style="display:block;margin-top:7px">14 left, 2 min 16 s</small></div>${Slot("furnace", 2, "out")}</div>${Bag()}`],
  chest: ["Chest", () => Grid("chest") + Bag()], double: ["Large chest", () => Grid("big") + Bag()],
  dispenser: ["Dispenser", () => `<div class="work"><div class="grid" style="--n:3">${many(inv.drop, (_, i) => Slot("drop", i))}</div></div>${Bag()}`], hopper: ["Hopper", () => `<div class="work" style="min-height:60px">${Grid("hopper", 5)}</div>${Bag()}`],
  enchant: ["Enchant", () => `<div class="work"><div class="stack" style="gap:8px">${Slot("enchant", 0, "out")}${Slot("enchant", 1)}</div><div class="grow" style="display:grid;gap:6px"><small>You have ${S.xp} levels</small>${inv.enchant[0]?.magic || !inv.enchant[0] ? `<p>${inv.enchant[0] ? "This item is enchanted. Put in another one." : "Put in an item to enchant."}</p>` : many([[1, 8, 0], [2, 19, 1], [3, 30, 2]], ([n, lvl, k]) => `<button class="offer" ${lvl > S.xp || (inv.enchant[1]?.n ?? 0) < n ? "disabled" : ""} ${on("enchant", roman[k], n)}><span class="grow"><b>${roman[k]}</b><br><small>${lvl > S.xp ? "You need level " + lvl : (inv.enchant[1]?.n ?? 0) < n ? `You need ${n} lapis lazuli` : "Possibly more"}</small></span>${pic("dye_powder_blue", 20)}<small>${n}</small><b style="color:#c4f29a">${n} ${n > 1 ? "levels" : "level"}</b></button>`)}</div></div>${Bag()}`],
  anvil: ["Repair and name", () => `<input class="field" id="named" value="${esc(S.named ?? (inv.anvil[0] ? nameOf(inv.anvil[0]) : ""))}" ${inv.anvil[0] ? "" : "disabled"} placeholder="Put in an item" data-in="named" aria-label="Item name" maxlength="30" style="margin-bottom:4px"><div class="work">${Slot("anvil", 0)}${icon("plus")}${Slot("anvil", 1)}${icon("next", 24)}${Fixed()}<span><b style="color:#c4f29a">${inv.anvil[0] ? "4 levels" : ""}</b><br><small>You have ${S.xp}</small></span></div>${Bag()}`],
  brewing: ["Brewing stand", () => `<div class="work"><div class="stack" style="gap:14px">${Slot("brew", 0)}<div class="line" style="gap:12px">${many([1, 2, 3], i => Slot("brew", i, "", i === 3 ? "potion_bottle_empty" : ""))}</div></div><div style="width:140px"><div class="meter"><i style="width:35%"></i></div><small style="display:block;margin-top:7px">Ready in 13 s</small></div></div>${Bag()}`],
  beacon: ["Beacon", () => `<div class="line" style="gap:8px;margin-bottom:8px">${many([["Speed", "sugar"], ["Haste", "gold_pickaxe"], ["Resistance", "iron_chestplate"], ["Jump boost", "rabbit_foot"], ["Strength", "blaze_powder"]], ([n, i]) => `<button class="offer" style="width:auto;flex-direction:column;gap:4px;font-size:12.5px;padding:8px 10px" aria-pressed="${(S.beam ?? "Speed") === n}" ${on("state", "beam", n)}>${pic(i, 28)}${n}</button>`)}</div><div class="line">${segments("Add", ["Make it stronger", "Regeneration"], S.beam2 ?? "Regeneration", n => on("state", "beam2", n))}<span class="grow"></span>${Slot("beacon", 0, "", "emerald")}${button("Start", on("beam"), { main: true, off: !/emerald|diamond$|ingot/.test(inv.beacon[0]?.id) })}</div>${inv.beacon[0] ? "" : `<small style="display:block;text-align:right;margin-top:6px">Put in an emerald, diamond, gold or iron ingot</small>`}${Bag()}`],
  trade: ["Librarian", () => `<div style="display:grid;gap:6px">${many(DEALS, ([a, b], i) => `<button class="offer" aria-pressed="${(S.deal ?? 0) === i}" ${on("state", "deal", i)} ${i === 3 ? "disabled" : ""}>${pic(a[0], 28)}<span class="grow">${a[1]} × ${itemName(a[0])}</span>${icon("next", 18)}<span class="grow" style="text-align:right">${b[1]} × ${itemName(b[0])}</span>${pic(b[0], 28)}</button>`)}<div class="line"><small class="grow">${(d => count(d[0]) < d[1] ? `You need ${d[1]} ${itemName(d[0]).toLowerCase()} and have ${count(d[0])}` : `You have ${count(d[0])} ${itemName(d[0]).toLowerCase()}`)(DEALS[S.deal ?? 0][0])}</small>${button("Trade", on("trade"), { main: true, cls: "small", off: count(DEALS[S.deal ?? 0][0][0]) < DEALS[S.deal ?? 0][0][1] })}</div></div>${Bag()}`],
  horse: ["Horse", () => `<div class="work" style="justify-content:flex-start"><div class="stack">${Slot("horse", 0, "", "saddle")}${Slot("horse", 1)}</div><div class="rows grow">${many([["Health", 80], ["Speed", 62], ["Jump", 45]], ([n, v]) => `<div class="row" style="min-height:34px"><span class="words">${n}</span><div class="meter" style="width:180px"><i style="width:${v}%"></i></div></div>`)}</div></div>${Bag()}`],
  sign: ["Sign", () => `<div class="board4">${many(["Harbor", "Ask Alex for", "the key", ""], (t, i) => `<input value="${t}" maxlength="15" id="line${i}" aria-label="Line ${i + 1}">`)}</div><div class="line" style="margin-top:14px;justify-content:flex-end">${button("Done", on("resume"), { main: true })}</div>`],
  book: ["", () => `<textarea class="paper" aria-label="Page 1">Day 12

The river bends west past the old birch. Diamonds two levels below the bridge. Bring torches.</textarea><div class="line" style="margin-top:12px"><button class="ib" aria-label="Page before" disabled>${icon("back", 18)}</button><small>Page 1 of 3</small><button class="ib" aria-label="Next page">${icon("next", 18)}</button><span class="grow"></span>${button("Sign", on("say", "Signing locks the book and adds your name."))}${button("Done", on("resume"), { main: true })}</div>`],
  command: ["Command block", () => `<div style="width:min(520px,80vw)"><input class="field" id="order" value="/tp @p 0 80 0" aria-label="Command" spellcheck="false" style="user-select:text"><p style="margin:12px 0">Last result: Teleported Steve to 0, 80, 0</p><p>@p is the nearest player, @a is everyone, @r is a random player and @e is every creature.</p><div class="line" style="margin-top:16px;justify-content:flex-end">${button("Cancel", on("resume"))}${button("Save", on("resume"), { main: true })}</div></div>`],
};
const Box = () => { const [title, body] = BOXES[S.box]; return `<div class="veil" data-out></div><section class="box glass" tabindex="-1" data-k="box${S.box}" role="dialog" aria-label="${title || S.box}">${title ? `<h2>${title}</h2>` : ""}${body()}</section>`; };

const ASKS = {
  quit: ["Quit Minecraft?", "", "Quit", () => say("The game would close here.")],
  reset: ["Reset every setting?", "Look, controls, sound, HUD and everything else go back to how they started. Your worlds, servers and packs stay.", "Reset", () => { for (const k in V) delete V[k]; for (const [, l] of KEYS) for (const [n, k] of l) bound[n] = k; for (const [id, , , o] of HUD) HP[id] = { x: 0, y: 0, scale: 1, on: o }; for (const l of LOOKS) if (!l[3]) delete T[l[0]]; offs.clear(); S.preset = "balanced"; S.lang = "English (US)"; say("Every setting is back to how it started."); }],
  hardcore: ["Delete this world?", "It moves to the Recycle Bin.", "Delete", () => leave()],
};
const Ask = () => { const [t, about, go] = ASKS[S.ask]; return `<div class="ask"><div role="alertdialog" aria-label="${t}"><h1>${t}</h1>${about ? `<p>${about}</p>` : ""}<div class="line">${button("Cancel", on("ask", ""))}<button class="btn ${S.ask === "quit" ? "main" : "bad"}" id="sure" ${on("sure")}>${go}</button></div></div></div>`; };
const Note = () => `<div class="note ${S.win ? "in" : !S.inGame ? "top" : ""}" data-k="note" role="status"><span>${esc(S.note.text)}</span>${S.note.undo ? button("Undo", on("noteUndo"), { cls: "small" }) : `<button class="ib" aria-label="Dismiss" ${on("noteOff")}>${icon("cross", 16)}</button>`}</div>`;

/* ---------- demo switcher, not part of the design ---------- */
const JUMPS = { "Before playing": [["Main menu", "title"], ["Worlds", "w:worlds"], ["Create a world", "w:create"], ["Servers", "w:servers"], ["Loading", "load"], ["Disconnected", "lost"], ["First start, no worlds", "none"]], Settings: SETTINGS.map(p => [PAGES[p][0], "w:" + p]),
  Playing: [["Game with HUD", "play"], ["On a server", "server"], ["Pause", "pause"], ["This world", "g:here"], ["Progress", "g:progress"], ["Chat", "chat"], ["Player list", "tab"], ["Arrange the HUD", "hudedit"], ["Died", "dead"], ["Died in Hardcore", "dead1"], ["Sleeping", "bed"]],
  Items: Object.keys(BOXES).map(k => [{ inventory: "Inventory", creative: "Creative inventory", book: "Book" }[k] || BOXES[k][0], "b:" + k]) };
const Demo = () => `<div class="demo"><button ${on("demo")} aria-expanded="${S.demo}">Demo</button>${S.demo ? `<div>${many(Object.entries(JUMPS), ([t, l]) => `<b>${t}</b>${many(l, ([n, to]) => `<button ${on("jump", to)}>${n}</button>`)}`)}</div>` : ""}</div>`;

/* ---------- doing things ---------- */
let noteTimer, loader;
function say(text, undo) { S.note = { text, undo }; clearTimeout(noteTimer); noteTimer = setTimeout(() => { S.note = null; draw(); }, undo ? 9000 : 4500); }
function leave() { clearInterval(loader); Object.assign(S, { at: "title", win: "", inGame: false, server: null, chat: null, players: false, lan: false, query: "" }); }
function enter(then) {
  clearInterval(loader); Object.assign(S, { at: "load", win: "", percent: 0, query: "" });
  loader = setInterval(() => { S.percent += 7; if (S.percent >= 100) { clearInterval(loader); then(); } draw(); }, 110);
}
const inside = () => Object.assign(S, { at: "play", inGame: true, win: "" });
const DO = {
  open(p) { if (p === "create") { for (let i = drafts.length; i--;) if (!begun(drafts[i])) drafts.splice(i, 1); make = draft(); } if (!S.win) S.from2 = document.activeElement?.dataset?.do; S.note = null; if (p === "worlds" && !w() && !trash.length) S.pick = worlds[0]?.id; if (p !== S.win) S.focus = ".nav [aria-current=true]"; Object.assign(S, { win: p, query: "", binding: "", editing: 0 }); if (p === "create") S.focus = "#nname"; },
  close() { S.query = ""; S.win = ""; S.binding = ""; S.focus = S.from2 ? `[data-do="${CSS.escape(S.from2)}"]` : ""; }, clear() { S.query = ""; S.focus = "#search"; }, fold() { S.folded = !S.folded; },
  set(id, v) { S.limit = null; store(id)[id] = v; }, reset(id) { delete store(id)[id]; S.focus = `[data-k="${id}"] :is(input[type=range], .switch, .seg button)`; }, state(k, v) { S[k] = v; }, tab(n) { S.tab = PACK.pages.find(p => p.label === n).id; },
  preset(id) { S.preset = id; },
  restore() { const id = S.preset, old = T[id]; T[id] = {}; S.focus = lastRow; const own = LOOKS.find(l => l[0] === id); say(own[4] ? `Back to the saved ${own[1]}.` : `${own[1]} is back to how it came.`, () => { T[id] = old; }); },
  saveLook() { const id = "own" + Date.now(), from = art(), n = LOOKS.find(l => l[0] === S.preset)[1]; let name = n.startsWith("My ") ? n + " 2" : "My " + n.toLowerCase(); LOOKS.push([id, name, "Based on " + n, from, { ...LOOKS.find(l => l[0] === S.preset)[4], ...T[S.preset] }]); T[S.preset] = {}; S.preset = id; S.focus = "#lname"; },
  keepLook() { const l = LOOKS.find(l => l[0] === S.preset); l[4] = { ...l[4], ...T[l[0]] }; T[l[0]] = {}; S.focus = lastRow; say(`Saved ${l[1]}.`); },
  dropLook() { const i = LOOKS.findIndex(l => l[0] === S.preset), [l] = LOOKS.splice(i, 1); S.preset = l[3]; say(`Deleted ${l[1]}.`, () => { LOOKS.splice(i, 0, l); S.preset = l[0]; }); },
  pick(id) { S.pick = id; }, play(id) { S.world = worlds.find(x => x.id === id); S.server = null; enter(inside); },
  join(id) { S.server = servers.find(s => s.id === id); const s = S.server; enter(() => { if (s.off) { S.at = "lost"; S.why = "The server didn't answer. It may be offline, or the address may have changed."; } else inside(); }); },
  direct() { S.server = { id: servers[0].id, name: S.address.trim(), address: S.address.trim(), now: 3, max: 20, ping: 40, packs: "Ask" }; enter(inside); },
  lanJoin() { S.server = { id: 1, name: "Alex's world", address: "192.168.1.31:51120", now: 2, max: 8, ping: 2, packs: "Ask" }; enter(inside); },
  saveServer() { const a = S.address.trim(), id = Math.max(0, ...servers.map(s => s.id)) + 1; servers.push({ id, name: a.split(/[.:]/).at(a.split(".").length > 2 ? 1 : 0).replace(/^./, c => c.toUpperCase()), address: a, note: "", now: 0, max: 20, ping: 80, packs: "Ask" }); S.address = ""; S.editing = id; },
  edit(id) { S.editing = S.editing === id ? 0 : id; }, spacks(id, v) { (servers.find(s => s.id === id) ?? S.server).packs = v; },
  move(id, by) { const i = servers.findIndex(s => s.id === id); servers.splice(i + by, 0, ...servers.splice(i, 1)); },
  dropServer(id) { const i = servers.findIndex(s => s.id === id), [s] = servers.splice(i, 1); S.editing = 0; say(`Removed ${s.name}.`, () => servers.splice(i, 0, s)); },
  copyWorld(id) { const x = worlds.find(x => x.id === id), n = { ...x, id: Date.now(), name: (x.name + " copy").slice(0, 32) }; worlds.splice(worlds.indexOf(x) + 1, 0, n); S.pick = n.id; say(`Made ${n.name}.`); },
  dropWorld(id) { const i = worlds.findIndex(x => x.id === id), [x] = worlds.splice(i, 1); x.was = i; trash.push(x); S.pick = 0; },
  restoreWorld(id) { const [x] = trash.splice(trash.findIndex(x => x.id === id), 1); worlds.splice(x.was, 0, x); S.pick = x.id; },
  alike(id) { const x = worlds.find(x => x.id === id); DO.open("create"); drafts.shift(); let n = 2; while (worlds.some(w => w.name === `${x.name} ${n}`)) n++; make = draft({ name: `${x.name.slice(0, 28)} ${n}`, mode: x.mode, level: x.level, seed: x.seed, type: TYPES.find(t => t[1] === x.type)?.[0] ?? "default", v: { ...x.v, n_cheats: x.cheats } }); },
  resumeDraft(i) { const m = drafts[i]; DO.open("create"); drafts.splice(drafts.indexOf(make), 1); make = m; },
  discard() { const m = make, i = drafts.indexOf(m); DO.open("worlds"); drafts.splice(i, 1); say(`Discarded ${m.name || "the new world"}.`, () => drafts.splice(i, 0, m)); },
  sinkLayer(i, by) { make.layers.splice(i + by, 0, ...make.layers.splice(i, 1)); make.flat = "Your own layers"; const k = i + by, edge = k + by < 0 || k + by >= make.layers.length; S.focus = `[data-do='["sinkLayer",${k},${edge ? -by : by}]']`; },
  make(k, v) { make[k] = v; if (k === "type" && (v === "flat" || v === "custom")) S.show = innerHeight / Z() > 600 ? "#types" : v === "flat" ? "#layers" : "#terrain"; }, more() { make.more = !make.more; }, shuffle() { make.seed = String(Math.floor((Math.random() - .5) * 2 ** 40)); },
  flat(n) { make.flat = n; make.layers = FLATS[n].map(l => [...l]); }, layer(i, by) { make.layers[i][2] += by; make.flat = "Your own layers"; }, unlayer(i) { make.layers.splice(i, 1); make.flat = "Your own layers"; }, addLayer(k, n) { make.layers.unshift([k, n, 1]); make.flat = "Your own layers"; },
  create() { const t = TYPES.find(t => t[0] === make.type); const n = { id: Date.now(), name: make.name.trim(), mode: make.mode, level: make.mode === "Hardcore" ? "Hard" : make.level, when: "Just now", size: "2 MB", seed: make.seed || String(Math.floor(Math.random() * 2 ** 40)), type: t[1], image: t[2], cheats: make.mode !== "Hardcore" && get("n_cheats"), v: make.v }; drafts.splice(drafts.indexOf(make), 1); worlds.unshift(n); S.pick = n.id; DO.play(n.id); },
  bind(n) { if (S.bound) { S.bound = false; return; } S.binding = n; }, unbind(n, k) { bound[n] = k; S.focus = `[data-k="k${n}"] .key`; }, resetKeys() { const old = { ...bound }; for (const [, l] of KEYS) for (const [n, k] of l) bound[n] = k; say("Keys are back to how they started.", () => Object.assign(bound, old)); },
  hudOn(id) { if (offs.has(id)) { offs.delete(id); HP[id].on = true; } else { S.undo.push(JSON.stringify(HP)); HP[id].on = !HP[id].on; } }, plugin(id) { offs.has(id) ? offs.delete(id) : offs.add(id); }, plug(id) { S.plug = S.plug === id ? "" : id; },
  arrange() { S.from = [S.at, S.win]; S.at = "hudedit"; S.win = ""; S.undo = []; S.redo = []; if (!HP[S.sel].on || offs.has(S.sel)) S.sel = HUD.find(h => HP[h[0]].on && !offs.has(h[0]))?.[0] ?? "hotbar"; S.focus = `[data-piece=${S.sel}]`; }, hudClear() { S.undo.push(JSON.stringify(HP)); for (const [id, , , o] of HUD) HP[id] = { x: 0, y: 0, scale: 1, on: o }; }, arranged() { [S.at, S.win] = S.from ?? ["play", ""]; S.from = null; }, hudReset() { S.undo.push(JSON.stringify(HP)); HP[S.sel] = { x: 0, y: 0, scale: 1, on: true }; }, hudUndo() { const now = JSON.stringify(HP); let old; do old = S.undo.pop(); while (old === now); if (old) { (S.redo ??= []).push(now); Object.assign(HP, JSON.parse(old)); } },
  hudRedo() { const next = S.redo?.pop(); if (next) { S.undo.push(JSON.stringify(HP)); Object.assign(HP, JSON.parse(next)); } },
  pack(id) { const p = packs.find(p => p.id === id); p.on = !p.on; packs.splice(packs.indexOf(p), 1); packs.push(p); }, packMove(id, by) { const used = packs.filter(p => p.on), i = used.findIndex(p => p.id === id), a = packs.indexOf(used[i]), b = packs.indexOf(used[i + by]); [packs[a], packs[b]] = [packs[b], packs[a]]; },
  lang(n) { S.lang = n; }, level(n) { S.world.level = n; }, lan() { S.lan = !S.lan; }, resume() { S.at = "play"; S.win = ""; if (held) give(held, ["bag", "hot"]); held = null; }, leave, toServers() { leave(); S.win = "servers"; },
  say(t) { say(t); }, noteUndo() { S.note.undo(); S.note = null; }, noteOff() { S.note = null; }, ask(k) { S.ask = k; if (k) S.focus = "#sure"; }, sure() { const go = ASKS[S.ask][3]; S.ask = null; go(); },
  fill(t) { S.chat = t; S.idea = 0; S.focus = "#say"; }, cat(i) { S.cat = i; S.find = ""; }, enchant(name, n) { const x = inv.enchant[0]; if (!x) return say("Put an item in first."); x.magic = name; inv.enchant[1].n -= n; if (!inv.enchant[1].n) inv.enchant[1] = null; S.xp -= n; say(`Your ${itemName(x.id).toLowerCase()} now has ${name}.`); },
  beam() { inv.beacon[0] = null; say(`The beacon now gives ${(S.beam ?? "Speed").toLowerCase()}.`); },
  trade() { const [[id, n], [got, m]] = DEALS[S.deal ?? 0]; let left = n; for (const b of ["bag", "hot"]) inv[b].forEach((x, i) => { if (x?.id === id && left) { const k = Math.min(left, x.n); x.n -= k; left -= k; if (!x.n) inv[b][i] = null; } }); give(it(got, m), ["bag", "hot"]); },
  demo() { S.demo = !S.demo; },
  jump(to) {
    clearInterval(loader); S.demo = false; S.xp = 27; Object.assign(S, { server: null, world: worlds[0] ?? S.world, win: "", query: "", chat: null, players: false, note: null, showAll: false, ask: null }); held = null;
    const [kind, id] = to.split(":"), game = () => { S.inGame = true; S.at = "play"; };
    if (kind === "w") { leave(); DO.open(id); } else if (kind === "g") { game(); S.at = "pause"; S.server = null; S.win = id; } else if (kind === "b") { game(); S.at = "box"; S.box = id; if (id === "creative") S.cat = 0; openBox(); }
    else if (to === "title") leave(); else if (to === "none") { leave(); if (worlds.length) { const old = worlds.splice(0); servers.length && say("Worlds hidden for this demo.", () => worlds.push(...old)); } }
    else if (to === "load") { leave(); DO.play(worlds[0].id); } else if (to === "lost") { leave(); S.server = servers[0]; S.at = "lost"; S.why = "You were idle for too long."; }
    else if (to === "server") { game(); S.server = servers[0]; S.showAll = true; } else if (to === "chat") { game(); S.chat = ""; S.focus = "#say"; } else if (to === "tab") { game(); S.players = true; }
    else if (to === "dead1") { game(); S.at = "dead"; S.server = null; S.world = worlds.find(x => x.mode === "Hardcore") ?? S.world; } else if (to === "hudedit") { game(); DO.arrange(); }
    else { game(); S.at = to; if (to === "dead") { S.server = null; S.world = worlds.find(x => x.mode !== "Hardcore") ?? S.world; } }
  },
};

/* ---------- drawing ---------- */
let skyNow = "";
function sky() {
  const playing = S.inGame && S.at !== "load", hover = !S.inGame && S.win === "worlds" ? w()?.image : !S.inGame && S.win === "create" ? TYPES.find(t => t[0] === make.type)[2] : null;
  const src = playing && !S.server && S.win !== "look" && /^flat/.test(S.world.image) ? S.world.image : playing || (S.win === "look") ? "look-" + art() : S.at === "load" && !S.server ? S.world.image : S.at === "load" || S.at === "lost" ? "cliffs" : hover ?? worlds[0]?.image ?? "forest";
  const box = $("#sky");
  if (src !== skyNow) { skyNow = src; const i = new Image(); i.src = `img/${src}.jpg`; i.alt = ""; box.append(i); setTimeout(() => { while (box.children.length > 1 && box.lastChild === i) box.firstChild.remove(); }, 650); }
  const near = d => get(d) - made(d);
  const shows = playing || S.win === "look", f = shows && art() !== "original" ? `brightness(${2 ** (near("exposure") * .5) * (1 + near("sunlight") * .25 + near("fullbright") * .3)}) contrast(${1 + near("contrast")}) saturate(${1 + near("saturation")}) sepia(${Math.max(0, near("warmth")) * .4}) hue-rotate(${Math.min(0, near("warmth")) * -14}deg)` : "";
  for (const i of box.children) { i.style.filter = f; i.style.transform = shows ? `scale(${Math.max(1, 1.4 * Math.tan(.611) / Math.tan(get("fov") * Math.PI / 360))})` : ""; }
}
function draw() {
  // Menus grow with the window, unless a size is chosen in Display.
  const size = { Small: .9, Normal: 1, Large: 1.25 }[get("gui")] ?? Math.max(1, Math.min(2, innerWidth / 1500, innerHeight / 860)), z = size * (get("menu_size") === "Large" ? 1.15 : 1), wide = innerWidth / z, high = innerHeight / z;
  document.body.style.zoom = z;
  document.body.className = [get("calm") && "calm", get("solid") && "solid", wide <= 1100 && "w1100", wide <= 940 && "w940", wide <= 760 && "w760", high <= 600 && "h600", S.chat !== null && "talking"].filter(Boolean).join(" ");
  sky();
  const html = [S.at === "title" && !S.win ? Title() : "", S.at === "play" && !S.win ? Hudlayer(false) : "", S.at === "hudedit" ? Arrange() : "", S.at === "load" ? Loading() : "", S.at === "lost" && !S.win ? Lost() : "",
    S.at === "pause" && !S.win ? Pause() : "", S.at === "dead" ? Dead() : "", S.at === "bed" ? `<div class="veil" style="background:#05070db0"></div><div style="position:absolute;left:50%;top:38%;translate:-50% 0;text-align:center;display:grid;gap:14px;justify-items:center"><h1 style="font-size:34px">Sleeping</h1>${button("Get up", on("resume"))}</div>` : "",
    S.at === "box" ? Box() : "", S.at === "play" && S.chat !== null ? Say() : "", S.at === "play" && S.players ? Tab() : "", S.win ? Window() : "", S.note && !S.win ? Note() : "", S.ask ? Ask() : "", Demo()].map((x, i) => `<div data-k="z${i}">${x}</div>`).join("");
  const next = document.createElement("div"); next.id = "app"; next.innerHTML = html; morph($("#app"), next);
  const box = $(".box"); if (box) { box.style.removeProperty("--s"); for (let s = 46; s > 24 && box.scrollHeight > box.clientHeight + 1; s -= 2) box.style.setProperty("--s", s + "px"); if (!box.querySelector('.slot[tabindex="0"]')) box.querySelector(".slot")?.setAttribute("tabindex", "0"); }
  settle();
  if (S.at === "hudedit") { const r = $(`[data-piece=${S.sel}]`)?.getBoundingClientRect(); if (!S.moving) park(); for (const [id, n] of [["#px", r?.left], ["#py", r?.top]]) if (r && document.activeElement !== $(id)) $(id).value = Math.round(n / Z()); }
  if (S.show) { $(S.show)?.scrollIntoView({ behavior: get("calm") ? "auto" : "smooth", block: "start" }); S.show = ""; }
  if (S.focus) { const f = $(S.focus); f?.focus(); if (f && f.type !== "range" && f.setSelectionRange) f.setSelectionRange(S.focus === "#say" ? f.value.length : 0, f.value.length); S.focus = ""; }
  carry();
}
const Z = () => +document.body.style.zoom || 1;
const FLATID = { stone: "stone", dirt: "dirt", grass: "grass", bedrock: "bedrock", water: "water", sand: "sand", sandstone: "sandstone", snow: "snow_layer" }, BIOMES = { Plains: 1, Desert: 2, Snow: 12, Ocean: 0 };
const code = m => `3;${[...m.layers].reverse().map(l => (l[2] > 1 ? l[2] + "*" : "") + "minecraft:" + (l[3] ?? (l[1] === "Cobblestone" ? "cobblestone" : FLATID[l[0]]))).join(",")};${BIOMES[m.biome]}`;
function decode(t) { const [, list, biome] = t.trim().split(";"), out = []; for (const part of (list ?? "").split(",")) { const [, n, id] = part.match(/^(?:(\d+)\*)?(?:minecraft:)?(\w+)$/) ?? [], k = id === "cobblestone" ? "stone" : Object.keys(FLATID).find(k => FLATID[k] === id); if (!id) return `Can't read “${esc(part || t)}”. Write layers from the bottom up, like 3;minecraft:bedrock,2*minecraft:dirt;1`; const count = Math.max(1, +(n ?? 1)); out.unshift(k ? [k, id === "cobblestone" ? "Cobblestone" : k[0].toUpperCase() + k.slice(1), count] : ["other", id.replaceAll("_", " ").replace(/^./, c => c.toUpperCase()), count, id]); } const deep = out.reduce((n, l) => n + l[2], 0); return deep <= 256 ? [out, Object.keys(BIOMES).find(b => BIOMES[b] === +biome) ?? "Plains"] : `That's ${deep} blocks deep. The most is 256.`; }
const openBox = () => { S.focus = { sign: "#line0", command: "#order", creative: "#find" }[S.box] ?? ".box"; };
/** Keep every HUD part on screen, also after the window gets smaller. */
const nudge = {};
function settle() {
  for (const p of document.querySelectorAll(".piece")) { const id = p.dataset.k.slice(1), r = p.getBoundingClientRect(), z = Z(), m = 4;
    const x = Math.max(m - r.left, Math.min(0, innerWidth - m - r.right)), y = Math.max(m - r.top, Math.min(0, innerHeight - m - r.bottom));
    nudge[id] = [x / z, y / z]; if (x || y) p.style.translate = `${x / z}px ${y / z}px`; }
}
const fold = id => { const [x, y] = nudge[id] ?? [0, 0]; HP[id].x += x; HP[id].y += y; nudge[id] = [0, 0]; };
/** Put the tools where they cover the least, and never over the part being arranged. */
function park() {
  const bar = $(".tools"), z = Z(), w = bar.offsetWidth, h = bar.offsetHeight, W = innerWidth / z, H = innerHeight / z;
  const rects = [...document.querySelectorAll("[data-piece]")].map(p => [p.dataset.piece === S.sel ? 50 : 1, p.getBoundingClientRect()]);
  const cost = (x, y) => rects.reduce((n, [k, r]) => n + k * Math.max(0, Math.min(x + w + 8, r.right / z) - Math.max(x - 8, r.left / z)) * Math.max(0, Math.min(y + h + 8, r.bottom / z) - Math.max(y - 8, r.top / z)), 0);
  if (S.placed && cost(...S.bar) === 0) return;
  let best = 1e12; for (let y = 8; y <= H - h - 8; y += 14) for (const x of [(W - w) / 2, 8, W - w - 8]) { const c = cost(x, y) + Math.abs(y - H * .3) * .02 + (x === (W - w) / 2 ? 0 : 6); if (c < best) { best = c; S.bar = [x, y]; } }
  S.placed = true; bar.style.left = S.bar[0] + "px"; bar.style.top = S.bar[1] + "px";
}
let mouse = [0, 0], over = null, downOn = null;
function carry() {
  let h = $("#held"), t = $("#tip");
  if (held) { h ??= Object.assign(document.body.appendChild(document.createElement("div")), { id: "held" }); h.innerHTML = pic(held.id, 40) + (held.n > 1 ? `<em>${held.n}</em>` : ""); h.style.left = mouse[0] / Z() + "px"; h.style.top = mouse[1] / Z() + "px"; } else h?.remove();
  const x = !held && over && S.at === "box" && seen(over);
  const tip = !x && over === null && hoverTip;
  if (x || tip) { t ??= Object.assign(document.body.appendChild(document.createElement("div")), { id: "tip" }); t.innerHTML = tip ? `<b>${tip}</b>` : `<b>${esc(nameOf(x))}</b>${x.magic ? `<span class="magic">${x.magic}</span>` : ""}${x.wear < 1 ? `<div><small>${Math.round(x.wear * 100)}% left</small></div>` : ""}`; t.style.left = Math.min(mouse[0] / Z() + 16, innerWidth / Z() - t.offsetWidth - 8) + "px"; t.style.top = Math.max(8, mouse[1] / Z() - 40) + "px"; } else t?.remove();
}
const seen = key => { const [b, i] = key.split(":"); return b === "all" ? it(i) : b === "make" ? crafted(inv[i]) : b === "fix" ? fixed() : inv[b]?.[i]; };
const most = x => /sword|axe|bow|shovel|hoe|helmet|chest|legg|boots|bucket_|potion|saddle|record|armor/.test(x.id) ? 1 : 64;
function give(x, bags) { // Put an item where it fits, joining stacks first.
  for (const pass of [0, 1]) for (const b of bags) for (let i = 0; i < inv[b].length && x.n; i++) { const y = inv[b][i];
    if (!pass && y && y.id === x.id && !y.magic && y.n < most(y)) { const n = Math.min(x.n, most(y) - y.n); y.n += n; x.n -= n; } else if (pass && !y) { inv[b][i] = { ...x }; x.n = 0; } }
  return x.n ? x : null;
}
function slotClick(key, right, shift) {
  const [b, i] = key.split(":");
  if (b === "all") { held = held ? (held.id === i && !right && held.n < 64 ? { ...held, n: held.n + 1 } : null) : it(i, shift ? most({ id: i }) : 1); return; }
  if (b === "make") { const x = crafted(inv[i]); if (!x || held && (held.id !== x.id || held.n + x.n > most(x))) return; inv[i].forEach((y, k) => { if (y && !--y.n) inv[i][k] = null; }); if (shift && !held) give(x, ["bag", "hot"]); else held = held ? { ...held, n: held.n + x.n } : x; return; }
  if (b === "fix") { const x = fixed(); if (x && !held && S.xp >= 4) { held = x; inv.anvil = [null, null]; S.xp -= 4; S.named = undefined; } return; }
  const x = inv[b][i];
  if (shift && x && !held) { const other = { inventory: [], crafting: [], chest: ["chest"], double: ["big"], dispenser: ["drop"], hopper: ["hopper"], creative: [] }[S.box] ?? []; inv[b][i] = null; const to = b === "bag" ? (other.length ? other : ["hot"]) : b === "hot" ? (other.length ? other : S.box === "creative" ? [] : ["bag"]) : ["hot", "bag"]; inv[b][i] = give(x, to); return; }
  if (!held) { if (!x) return; if (right && x.n > 1) { held = { ...x, n: Math.ceil(x.n / 2) }; x.n -= held.n; } else { held = x; inv[b][i] = null; } return; }
  if (b === "wear" && !held.id.includes(["helmet", "chestplate", "leggings", "boots"][i])) return;
  if (x && x.id === held.id && most(x) > 1) { const n = Math.min(right ? 1 : held.n, 64 - x.n); x.n += n; held.n -= n; if (!held.n) held = null; }
  else if (right && !x) { inv[b][i] = { ...held, n: 1 }; if (!--held.n) held = null; } else { inv[b][i] = held; held = x; }
}

document.addEventListener("click", e => {
  const b = e.target.closest("[data-do]"); if (!b || b.disabled) return;
  if (S.demo && !e.target.closest(".demo")) S.demo = false;
  const [name, ...a] = JSON.parse(b.dataset.do); DO[name](...a); draw();
  if (document.activeElement === document.body) home();
});
let escaping = false;
const home = () => (S.win ? $(".nav [aria-current=true]") : $(".tools .btn.main") ?? $(".box") ?? $("#app .btn.main"))?.focus();
document.addEventListener("dblclick", e => { const b = e.target.closest("[data-twice]"); if (b) { const [n, a] = JSON.parse(b.dataset.twice); DO[n](a); draw(); } });
document.addEventListener("contextmenu", e => { if (S.at === "box") e.preventDefault(); });
document.addEventListener("pointerdown", e => {
  const s = e.target.closest("[data-slot]"), p = e.target.closest("[data-piece]");
  S.bound = false;
  if (S.binding && !e.button && !e.target.closest(".key.wait")) { S.binding = ""; draw(); }
  else if (S.binding) { S.bound = !e.button; bound[S.binding] = ["Left click", "Middle click", "Right click"][e.button] ?? "Mouse " + (e.button + 1); S.binding = ""; e.preventDefault(); return draw(); }
  downOn = s?.dataset.slot;
  if (s && S.at === "box") { slotClick(s.dataset.slot, e.button === 2, e.shiftKey); return draw(); }
  if (e.target.closest("[data-out]") && held) { held = null; return draw(); }
  if (p) { S.sel = p.dataset.piece; fold(S.sel); const h = HP[S.sel], from = [e.clientX, e.clientY, h.x, h.y], box = p.getBoundingClientRect(), z = Z(), before = JSON.stringify(HP); let moved = false; p.setPointerCapture(e.pointerId);
    p.onpointermove = m => { let dx = m.clientX - from[0], dy = m.clientY - from[1]; if (!moved && Math.hypot(dx, dy) < 3) return; moved = S.moving = true; S.guides = [];
      dx = Math.max(-box.left + 4, Math.min(innerWidth - box.right - 4, dx)); dy = Math.max(-box.top + 4, Math.min(innerHeight - box.bottom - 4, dy));
      const cx = innerWidth / 2 - (box.left + box.right) / 2, cy = innerHeight / 2 - (box.top + box.bottom) / 2; if (Math.abs(dx - cx) < 8) { dx = cx; S.guides.push("x"); } if (Math.abs(dy - cy) < 8) { dy = cy; S.guides.push("y"); }
      h.x = from[2] + dx / z; h.y = from[3] + dy / z; draw(); };
    p.onpointerup = () => { p.onpointermove = p.onpointerup = null; if (moved) S.undo.push(before); S.moving = false; S.guides = []; draw(); }; draw(); }
  const r = e.target.closest("[data-slide]"); if (r && ALL.get(r.dataset.slide)?.look) { S.peek = r.dataset.slide; draw(); }
});
addEventListener("keyup", () => { S.sizing = false; });
addEventListener("pointerup", e => { S.sizing = false; const s = e.target.closest?.("[data-slot]")?.dataset.slot; if (S.at === "box" && held && downOn && s && s !== downOn) { slotClick(s, false, false); draw(); } downOn = null; if (S.peek) { S.peek = ""; draw(); } });
document.addEventListener("pointermove", e => { mouse = [e.clientX, e.clientY]; over = e.target.closest?.("[data-slot]")?.dataset.slot ?? null; hoverTip = e.target.closest?.("[data-tip]")?.dataset.tip; carry(); });
let hoverTip;
document.addEventListener("input", e => {
  const t = e.target, v = t.value;
  if (t.dataset.slide) store(t.dataset.slide)[t.dataset.slide] = +v;
  else if ("size" in t.dataset) { if (!S.sizing) { S.undo.push(JSON.stringify(HP)); S.sizing = true; } HP[S.sel].scale = +v; }
  else switch (t.dataset.in) {
    case "query": S.query = v; break; case "address": S.address = v; break; case "nname": make.name = v; break; case "seed": make.seed = v; break; case "find": S.find = v; break; case "chat": S.chat = v; S.idea = 0; break; case "lname": if (v.trim()) LOOKS.find(l => l[0] === S.preset)[1] = v; break; case "named": S.named = v; break;
    case "wname": if (v.trim()) w().name = v; break; case "sname": if (v.trim()) servers.find(s => s.id === S.editing).name = v; break; case "saddr": servers.find(s => s.id === S.editing).address = v; break; default: return;
  }
  draw();
});
document.addEventListener("change", e => {
  const t = e.target, n = parseFloat(t.value.replace(",", ".")); if (escaping) return;
  if (t.dataset.num) { const c = ALL.get(t.dataset.num), part = COUNT[c.id] || c.fraction ? 100 : 1; S.limit = n / part > c.max + 1e-9 ? { id: c.id, text: `The most is ${shown({ ...c, top: "" }, c.max)}` } : n / part < c.min - 1e-9 ? { id: c.id, text: `The least is ${shown({ ...c, zero: "" }, c.min)}` } : c.step >= 1 && part === 1 && n % 1 ? { id: c.id, text: "Whole numbers only" } : null; if (!isNaN(n)) store(c.id)[c.id] = Math.max(c.min, Math.min(c.max, c.step >= 1 ? Math.round(n / part) : +(n / part).toFixed(3))); t.value = shown(c, get(c.id)); }
  else if (t.dataset.layer) { const l = make.layers[t.dataset.layer], rest = make.layers.reduce((a, b) => a + b[2], 0) - l[2]; if (n >= 1) { l[2] = Math.min(256 - rest, Math.round(n)); make.flat = "Your own layers"; } t.value = l[2]; }
  else if ("code" in t.dataset) { const d = decode(t.value); if (Array.isArray(d)) { [make.layers, make.biome] = d; make.flat = "Your own layers"; S.badCode = ""; } else { S.badCode = t.value; S.codeWhy = d; } }
  else if (t.dataset.spot && !isNaN(n)) { const k = t.dataset.spot, r = $(`[data-piece=${S.sel}]`).getBoundingClientRect(); S.undo.push(JSON.stringify(HP)); fold(S.sel); HP[S.sel][k] += n - Math.round((k === "x" ? r.left : r.top) / Z()); draw(); fold(S.sel); draw(); t.value = Math.round($(`[data-piece=${S.sel}]`).getBoundingClientRect()[k === "x" ? "left" : "top"] / Z()); return; }
  else return;
  draw();
});
let lastRow = "", was = "";
document.addEventListener("focusin", e => { const t = e.target; was = t.value; const row = t.closest?.(".sheet .row[data-k]"); if (row) lastRow = `[data-k="${CSS.escape(row.dataset.k)}"] :is(input[type=range], .switch, .seg button, .key)`; if (t.classList.contains("num")) t.select(); if (t.dataset?.piece && t.dataset.piece !== S.sel) { S.sel = t.dataset.piece; draw(); } });
let lifted;
const spotFor = e => { const col = e.target.closest?.(".pair > div:first-child"); return col && [...col.querySelectorAll("[data-pack]")].map(p => [Math.abs(e.clientY - (p.getBoundingClientRect().top + p.getBoundingClientRect().bottom) / 2), p]).sort((a, b) => a[0] - b[0])[0]?.[1]; };
document.addEventListener("dragstart", e => { lifted = e.target.dataset?.pack; });
document.addEventListener("dragover", e => { const p = spotFor(e); document.querySelectorAll(".onto").forEach(x => x !== p && x.classList.remove("onto")); if (p && lifted) { e.preventDefault(); p.classList.add("onto"); } });
document.addEventListener("drop", e => { const p = spotFor(e); if (p && lifted && p.dataset.pack !== lifted) { const at = id => packs.findIndex(x => x.id === +id), from = at(lifted), to = at(p.dataset.pack); packs.splice(to, 0, ...packs.splice(from, 1)); } lifted = null; draw(); });
addEventListener("resize", () => draw());
document.addEventListener("submit", e => { e.preventDefault(); if (S.chat.trim()) said.push(S.chat[0] === "/" ? ["", "Commands don't run in this demo"] : ["Steve", S.chat]); if (said.length > 6) said.shift(); S.chat = null; draw(); });
const keyName = e => ({ " ": "Space", Shift: (e.location === 2 ? "Right" : "Left") + " Shift", Control: (e.location === 2 ? "Right" : "Left") + " Ctrl", Alt: (e.location === 2 ? "Right" : "Left") + " Alt" })[e.key] ?? (e.key.length === 1 ? e.key.toUpperCase() : e.key);
document.addEventListener("keydown", e => {
  if (S.binding) { e.preventDefault(); if (e.key === "Delete" || e.key === "Backspace") bound[S.binding] = ""; else if (e.key !== "Escape") bound[S.binding] = keyName(e); S.binding = ""; return draw(); }
  const typing = /INPUT|TEXTAREA/.test(e.target.tagName) && e.target.type !== "range";
  if (e.target.classList?.contains("num") && (e.key === "Enter" || e.key === "ArrowUp" || e.key === "ArrowDown")) { e.preventDefault(); const by = e.key === "Enter" ? 0 : (e.key === "ArrowUp" ? 1 : -1) * (e.shiftKey ? 10 : 1); if (by) e.target.value = (parseFloat(e.target.value) || 0) + by; e.target.dispatchEvent(new Event("change", { bubbles: true })); e.target.select(); return; }
  if (e.target.type === "range" && e.shiftKey && /^Arrow/.test(e.key)) { e.preventDefault(); const by = /Up|Right/.test(e.key) ? 1 : -1; for (let i = 0; i < 10; i++) by > 0 ? e.target.stepUp() : e.target.stepDown(); e.target.dispatchEvent(new Event("input", { bubbles: true })); return; }
  if (e.target.id === "search" && (e.key === "ArrowDown" || e.key === "Enter")) { e.preventDefault(); $(".sheet .row :is(input:not(.num), button:not(:disabled))")?.focus(); return; }
  if (e.target.id === "say" && e.key === "Tab" && !ideas().length) { e.preventDefault(); return; }
  if (e.target.id === "find" && e.key === "ArrowDown" || e.target.classList?.contains("box") && /^Arrow/.test(e.key)) { e.preventDefault(); $(".goods .slot, .box .slot")?.focus(); return; }
  if (e.target.dataset?.grip && /^Arrow(Up|Down)$/.test(e.key)) { e.preventDefault(); const used = packs.filter(p => p.on), i = used.findIndex(p => p.id === +e.target.dataset.grip) + (e.key === "ArrowUp" ? 1 : -1); if (i > 0 && i < used.length) { DO.packMove(+e.target.dataset.grip, e.key === "ArrowUp" ? 1 : -1); S.focus = `[data-grip="${e.target.dataset.grip}"]`; } return draw(); }
  if (e.target.id === "say" && ideas().length) { const n = ideas().length; if (e.key === "Tab") { e.preventDefault(); DO.fill(ideas()[S.idea ?? 0][0] + " "); return draw(); } if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); S.idea = ((S.idea ?? 0) + (e.key === "ArrowDown" ? 1 : n - 1)) % n; return draw(); } }
  if (S.at === "hudedit" && e.ctrlKey && /^[zy]$/i.test(e.key)) { e.preventDefault(); e.shiftKey || /y/i.test(e.key) ? DO.hudRedo() : DO.hudUndo(); return draw(); }
  if (S.at === "box" && /^[1-9]$/.test(e.key) && over && (!typing || e.target.id === "find")) { e.preventDefault(); const [b, i] = over.split(":"); if (b === "all") inv.hot[e.key - 1] = it(i, most({ id: i })); else if (inv[b] && b !== "wear") [inv[b][i], inv.hot[e.key - 1]] = [inv.hot[e.key - 1], inv[b][i]]; return draw(); }
  if (e.target.dataset?.slot) {
    const key = e.target.dataset.slot;
    if (e.key === "Enter" || e.key === " ") { e.preventDefault(); slotClick(key, e.key === " ", e.shiftKey); const r = e.target.getBoundingClientRect(); mouse = [r.right - 6, r.bottom - 6]; draw(); $(`[data-slot="${key}"]`)?.focus(); return; }
    if (/^Arrow/.test(e.key)) { e.preventDefault(); const c = r => [(r.left + r.right) / 2, (r.top + r.bottom) / 2], [x, y] = c(e.target.getBoundingClientRect()), v = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key]; let best, far = 1e9;
      for (const s of document.querySelectorAll(".box .slot")) { const [a, b] = c(s.getBoundingClientRect()), along = (a - x) * v[0] + (b - y) * v[1], off = Math.abs((a - x) * v[1] + (b - y) * v[0]); if (along > 4 && along + off * 3 < far) { far = along + off * 3; best = s; } }
      best?.focus(); if (best) { const r = best.getBoundingClientRect(); mouse = [r.right - 6, r.bottom - 6]; over = best.dataset.slot; carry(); } return; }
  }
  if (e.key === "Enter" && typing) { const t = e.target.dataset.in; if (t === "nname" && make.name.trim()) DO.create(); else if (t === "address" && S.address.trim()) DO.direct(); else if (t === "wname") e.target.blur(); else if (t === "lname") { S.focus = ".looks [aria-pressed=true]"; } else if (t === "sname" || t === "saddr") S.editing = 0; else return; e.preventDefault(); return draw(); }
  if (S.win && e.ctrlKey && /^[fk]$/i.test(e.key)) { e.preventDefault(); $("#search").focus(); $("#search").select(); return; }
  if (e.key === "Escape" && (e.target.classList?.contains("num") || (typing && S.win && !["query", "nname", "seed"].includes(e.target.dataset.in)))) { e.preventDefault(); const t = e.target; escaping = true;
    if (t.dataset.num) t.value = shown(ALL.get(t.dataset.num), get(t.dataset.num)); else if (t.dataset.layer) t.value = make.layers[t.dataset.layer][2]; else if (t.dataset.in) { t.value = was; t.dispatchEvent(new Event("input", { bubbles: true })); } S.badCode = "";
    const next = t.parentElement.querySelector("input[type=range]"); next ? next.focus() : t.blur(); escaping = false; draw(); if (document.activeElement === document.body) home(); return; }
  if (e.key === "Escape") { e.preventDefault(); setTimeout(() => { if (document.activeElement === document.body) home(); });
    if (S.ask) S.ask = null; else if (S.demo) S.demo = false; else if (S.win && S.query) { S.query = ""; S.focus = "#search"; } else if (S.win === "create") S.win = "worlds"; else if (S.win) DO.close(); else if (S.at === "hudedit") DO.arranged(); else if (S.at === "box" || S.at === "pause" || S.at === "bed") DO.resume(); else if (S.chat !== null) S.chat = null; else if (S.at === "play") S.at = "pause"; else return; return draw(); }
  if (S.at === "hudedit" && e.target.dataset.piece) { const id = e.target.dataset.piece, by = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key]; S.sel = id; if (by) { S.undo.push(JSON.stringify(HP)); fold(id); const n = e.shiftKey ? 10 : 1; HP[id].x += by[0] * n; HP[id].y += by[1] * n; e.preventDefault(); } if (by || e.key === "Enter" || e.key === " ") return draw(); }
  if (typing || S.win) { if (!typing && e.code === "ShiftRight" && S.inGame) { DO.close(); draw(); } return; }
  if (S.at === "box") { if (e.key.toLowerCase() === "e") DO.resume(); else return; return draw(); }
  if (S.at === "play" && S.chat === null) {
    const k = e.key.toLowerCase();
    if (e.code === "ShiftRight") DO.open("look"); else if (k === "e") { S.at = "box"; S.box = S.world.mode === "Creative" && !S.server ? "creative" : "inventory"; openBox(); } else if (k === "t") { S.chat = ""; S.focus = "#say"; } else if (k === "/") { S.chat = "/"; S.focus = "#say"; } else if (e.key === "Tab") S.players = true; else if (/^[1-9]$/.test(k)) S.hot = k - 1; else return;
    e.preventDefault(); draw();
  }
});
addEventListener("keyup", e => { if (e.key === "Tab" && S.players) { S.players = false; draw(); } });
addEventListener("wheel", e => { if (S.at === "play") { S.hot = (S.hot + (e.deltaY > 0 ? 1 : 8)) % 9; draw(); } });
draw();
