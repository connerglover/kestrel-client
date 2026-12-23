// Clickable preview of stages 1 to 8. Sample data only. Nothing here reaches a real file.
Object.assign(PATHS, {
  home: ["M4 11 12 4l8 7v8.5h-5.500V14h-5v5.500H4Z"], files: ["M3.500 6h6l2 2.500h9V19h-17Z"], sources: ["M4 6.500q0-2.500 8-2.500t8 2.500-8 2.500-8-2.500M4 6.500v11q0 2.500 8 2.500t8-2.500v-11M4 12q0 2.500 8 2.500t8-2.500"],
  min: ["M6.500 12h11"], max: ["M7.500 7.500h9v9h-9z"], eye: PATHS.look, drop: ["M12 4v11M7.500 11l4.500 4.500 4.500-4.500M5 20h14"], alert: ["M12 4 21 19.500H3ZM12 10v4.500M12 17h.01"],
});
const S = { stage: 1, place: "launcher", page: "home", tab: "General", light: false, calm: false, dlg: null, menu: false, toast: "", crash: false, damaged: false, safe: false, f: {}, now: 0, open: 0 };
const ACC = ["#a9c8ee", "#ffb185", "#e6e9ee", "#a5d9b8", "#d3b8f0", "#f0d98a"];
let P = [
  { name: "Default", game: "FOV 90, 12 chunks, 9 own keys", look: "Balanced, changed", hud: "Arranged by you", theme: "Kestrel", on: ["FPS counter", "Keystrokes", "Clicks per second", "Armor", "Zoom"], who: "The one signed in", saves: [["Before the update to profiles", "Today, 14:02", "18 KB"], ["Made by you", "Sunday, 21:40", "17 KB"]] },
  { name: "Bed Wars", game: "FOV 100, 8 chunks, 12 own keys", look: "Competitive", hud: "Arranged by you", theme: "Kestrel", on: ["FPS counter", "Ping", "Clicks per second", "Sprint lock"], who: "Robin", saves: [["Made by you", "Yesterday, 19:12", "16 KB"]] },
  { name: "Cinematic", game: "FOV 70, 24 chunks", look: "Cinematic", hud: "Kestrel's own", theme: "Classic", on: [], who: "Robin", saves: [] },
];
const FRESH = structuredClone(P);
const cur = () => P[S.now], seen = () => P[S.open] ?? cur();
const say = t => { S.toast = t; };
const words = (a, b = "", c = "") => `<span class="words"><b>${esc(a)}</b>${b ? `<small class="${c}">${esc(b)}</small>` : ""}</span>`;
const row = (a, b, end = "", cls = "", c = "") => `<div class="row ${cls}">${words(a, b, c)}${end}</div>`;
const sw = (id, def, label) => { const v = S.f[id] ?? def; return `<button class="switch" role="switch" aria-checked="${v}" aria-label="${esc(label ?? id)}" ${on("set", id, !v)}><i></i></button>`; };
const seg = (id, list, def = list[0]) => segments(id, list, S.f[id] ?? def, n => on("set", id, n));
const slide = (id, def, min, max, unit = "") => `<span class="tag">${S.f[id] ?? def}${unit}</span><input type="range" aria-label="${id}" min="${min}" max="${max}" value="${S.f[id] ?? def}" data-in="${id}">`;
const tick = (id, a, b = "", def = true, off) => { const v = !off && (S.f[id] ?? def); return `<button class="row slim check" role="checkbox" aria-checked="${v}" ${off ? "disabled" : ""} ${on("set", id, !v)}><span class="tick">${icon("check", 14)}</span>${words(a, b)}</button>`; };
const top = (name, end = "", back) => `<div class="top">${back ? `<button class="ib" aria-label="Back" ${on(...back)}>${icon("back")}</button>` : ""}<h1>${esc(name)}</h1>${end}</div>`;
const empty = (glyph, a, b, end = "") => `<div class="empty">${icon(glyph, 34)}<b>${esc(a)}</b><p>${esc(b)}</p>${end}</div>`;
const tell = (a, b, end = "", c = "--warn") => `<div class="tell" style="--c:var(${c})">${icon("alert")}${words(a, b)}${end}</div>`;
const page = (html, cls = "") => `<div class="page ${cls}"><div class="in">${html}</div></div>`;
const go = (name, tab) => on("go", name, tab);

const A = {
  stage(n) { S.stage = n; A.jump(0); },
  jump(i) { Object.assign(S, { place: "launcher", dlg: null, menu: false, toast: "", crash: false, damaged: false, step: 0, sub: "", err: false, blank: false, busy: 0, at: i, f: {}, now: 0, open: 0, safe: false, folded: false, files: undefined }); P = structuredClone(FRESH); JUMPS[S.stage][i][1](); },
  go(name, tab) { S.place = "launcher"; S.page = name; if (tab) S.tab = tab; S.sub = ""; S.dlg = null; S.menu = false; S.blank = false; if (name === "profile") S.open = S.now; },
  set(id, v) { S.f[id] = v; }, put(k, v) { S[k] = v; }, dlg(name, ...a) { S.dlg = name ? [name, ...a] : null; S.err = false; S.menu = false; if (name === "duplicate") S.f.name = seen().name + " 2"; if (name === "rename") S.f.name = seen().name; if (name === "new") S.f.name = ""; },
  toast(t) { S.dlg = null; S.menu = false; say(t); }, quiet() { S.toast = ""; }, tone(v) { S.light = v === "Light"; },
  use(i) { S.now = i; S.dlg = null; if (S.place === "launcher") S.open = i; S.menu = false; say(S.place === "launcher" ? "" : `${P[i].name} is in use. ${P[i].who === "The one signed in" ? "" : "It plays as " + P[i].who + " after a restart."}`); },
  see(i) { S.open = i; S.page = "profile"; S.dlg = null; },
  play(safe) { S.menu = false; S.crash = false; S.safe = !!safe; S.place = "game"; S.sub = "pause"; S.toast = ""; },
  named(kind) {
    const n = (S.f.name ?? "").trim();
    if (!n) { S.err = "Enter a name."; return; }
    if (P.some((p, i) => p.name.toLowerCase() === n.toLowerCase() && !(kind === "rename" && i === S.open))) { S.err = "Another profile already has this name."; return; }
    if (kind === "rename") seen().name = n; else { const c = structuredClone(kind === "new" && S.f.from === "Kestrel's defaults" ? { ...P[0], game: "FOV 70, 12 chunks", look: "Original", hud: "Kestrel's own", on: ["FPS counter", "Keystrokes"] } : seen()); c.name = n; c.saves = []; P.push(c); S.now = S.open = P.length - 1; }
    S.dlg = null; S.page = "profile"; say(kind === "rename" ? "" : `${n} is ready and in use.`);
  },
  backup() { seen().saves.unshift(["Made by you", "Just now", "17 KB"]); say(`${seen().name} is backed up.`); },
  restore(i) { const p = seen(), s = p.saves[i]; S.dlg = null; if ((S.f.how ?? "Replace") === "Replace") { p.saves.unshift(["Before a restore", "Just now", "17 KB"]); say(`${p.name} is back to ${s[1]}. How it was before is in its backups.`); } else { const c = structuredClone(p); c.name += " restored"; c.saves = []; P.push(c); say(`${c.name} was added.`); } },
  drop() { const p = P.splice(S.open, 1)[0]; S.now = S.open = 0; S.dlg = null; S.page = "home"; say(`${p.name} is deleted. Its last backup stays in Files.`); },
  unsave(i) { seen().saves.splice(i, 1); S.dlg = null; },
};

const NAV = [["home", "Home", "home"], ["plugins", "Plugins", "plugins"], ["sources", "Sources", "sources"], ["files", "Files", "files"], ["settings", "Settings", "general"]];
function side() {
  const p = cur();
  return `<div class="side">${many(NAV, ([id, n, g]) => `<button class="nav" aria-current="${S.page === id}" ${go(id)}>${icon(g, 18)}${n}</button>`)}
  <div class="prof"><button class="head" title="Open this profile" ${on("see", S.now)}><span>${esc(p.name)}</span>${icon("next", 16)}</button>${many(p.on.slice(0, 6), n => `<p>${n}</p>`) || "<p>No plugins on</p>"}</div>
  <div class="dock"><button class="who" ${go("settings", "Accounts")}><i class="face" style="font-style:normal">R</i><span>Robin</span></button>${P.slice(0, 5).map((q, i) => `<button class="dot" aria-label="Use ${esc(q.name)}" title="${esc(q.name)}" aria-pressed="${i === S.now}" style="--c:${ACC[i % 6]}" ${on("use", i)}><i></i></button>`).join("")}</div></div>`;
}
const Home = () => `<div class="home">
  ${S.damaged ? `<div class="crash glass">${words("One file could not be read", "The Bed Wars profile's HUD was damaged, so it shows Kestrel's own. The damaged file was set aside, and nothing was overwritten.")}<div class="line" style="margin-top:14px">${button("See its backups", on("see", 1), { main: 1 })}${button("Show the file", on("toast", "This opens the folder with the damaged file."))}<span class="grow"></span>${button("Dismiss", on("put", "damaged", false))}</div></div>` : ""}
  ${S.crash ? `<div class="crash glass" role="alert">${words("Minecraft closed unexpectedly", "It ran for 14 minutes with the Default profile. Your world was last saved 40 seconds before that.")}
    <p class="small" style="margin:10px 0 14px">Turned on since it last closed normally: Reach display and Item physics.</p>
    <div class="line">${button("Start without plugins", on("play", true), { main: 1 })}${button("Play again", on("play"))}${button("Open log", on("toast", "This opens the log in your text editor."))}<span class="grow"></span>${button("Dismiss", on("put", "crash", false))}</div></div>` : ""}
  <h1>Kestrel</h1>
  <div class="line" style="position:relative"><div class="play"><button ${on("play")}>${icon("play")}Play</button><button aria-label="Other ways to start" aria-expanded="${S.menu}" ${on("put", "menu", !S.menu)}>${icon("up")}</button></div>
    ${S.menu ? `<div class="menu glass" style="left:0;bottom:64px"><button ${on("play")}>${words("Play", "With the " + cur().name + " profile")}</button><button ${on("play", true)}>${words("Start without plugins", "For this game only. Your choices stay as they are")}</button></div>` : ""}
    <span class="chip glass">Minecraft 1.8.9</span></div>
  <div class="line">${many([["Summit", "summit.example", "#a8bdf0"], ["Meadow", "meadow.example", "#a5d9b8"]], ([a, b, c]) => `<button class="chip glass" ${on("play")}><i class="face" style="background:${c};color:#10151f;font-style:normal">${a[0]}</i>${words(a, b)}</button>`)}</div></div>`;

const Profile = () => {
  const p = seen(), here = S.open === S.now;
  return page(`${top(p.name, (here ? '<span class="tag">In use</span>' : button("Use this profile", on("use", S.open), { main: 1 })) + button("Rename", on("dlg", "rename")) + button("Duplicate", on("dlg", "duplicate")))}
  <p class="note">Everything below belongs to this profile and changes when you switch.</p>
  ${row("Game settings", p.game, button("Copy from", on("dlg", "copy", "game settings")))}
  ${row("Look", p.look, button("Copy from", on("dlg", "copy", "look")))}
  ${row("HUD and menus", p.hud, (p.hud === "Kestrel's own" ? "" : button("Reset", on("dlg", "hud"))) + button("Copy from", on("dlg", "copy", "HUD")))}
  ${row("Theme", p.theme, button("Change", go("settings", "Theme")))}
  ${row("Plugins", p.on.length ? p.on.length + " on" : "None on", button("Change", go("plugins")))}
  ${row("Account", p.who === "The one signed in" ? "Plays as whoever is signed in" : "Always plays as " + p.who, `<span class="line">${segments("Account", ["The one signed in", "Robin", "Alex"], p.who, n => on("who", n))}</span>`)}
  <h2>Backups</h2>
  ${p.saves.map((s, i) => row(s[0], `${s[1]}, ${s[2]}`, button("Restore", on("dlg", "restore", i)) + button("Delete", on("dlg", "unsave", i)), "")).join("") || empty("drop", "No backups yet", "A backup keeps this profile's settings, look, HUD, theme and plugin choices. Worlds and sign-ins are never part of it.", button("Back up now", on("backup"), { main: 1 }))}
  ${p.saves.length ? `<div class="line" style="margin-top:12px">${button("Back up now", on("backup"), { main: 1 })}${button("Open backups folder", on("toast", "This opens the folder."))}</div>` : ""}
  <h2>Profile</h2>${row("Share", "Save a file with the parts you choose", button("Share", on("dlg", "share")))}${row("Delete this profile", P.length < 2 ? "Kestrel needs at least one profile" : "Worlds, screenshots and packs stay", button("Delete", on("dlg", "delete"), { off: P.length < 2 }))}`);
};
A.who = n => { seen().who = n; };
const Profiles = () => `${P.map((p, i) => `<div class="row"><button class="dot" tabindex="-1" aria-hidden="true" style="--c:${ACC[i % 6]}"><i></i></button>${words(p.name, `${p.look}, ${p.theme} theme, ${p.on.length || "no"} plugins on`)}${i === S.now ? '<span class="tag">In use</span>' : button("Use", on("use", i))}${button("Open", on("see", i))}</div>`).join("")}<div class="line" style="margin-top:12px">${button("New profile", on("dlg", "new"), { main: 1 })}${button("Add from a file", on("dlg", "shared"))}</div>`;

const ask = (title, body, end, big) => `<div class="dialog ${big ? "big" : ""}" role="dialog" aria-label="${esc(title)}"><h3>${esc(title)}</h3>${body}<div class="line end">${end}</div></div>`;
const no = (n = "Cancel") => button(n, on("dlg", ""));
const nameField = `<input class="field" aria-label="Name" maxlength="40" data-in="name" placeholder="Name" value="VALUE">`;
const field = () => nameField.replace("VALUE", esc(S.f.name ?? "")) + (S.err ? `<p class="bad" style="margin:8px 0 0;color:var(--bad)">${S.err}</p>` : "");
const D = {
  rename: () => ask("Rename profile", `<div style="height:14px"></div>${field()}`, no() + button("Rename", on("named", "rename"), { main: 1 })),
  duplicate: () => ask(`Duplicate ${seen().name}`, `<p>The copy starts with the same settings, look, HUD, theme, plugins and account. Changes to one don't reach the other.</p>${field()}`, no() + button("Duplicate", on("named", "duplicate"), { main: 1 })),
  new: () => ask("New profile", `<div style="height:14px"></div>${field()}<div class="prop" style="margin-top:12px">Start from ${seg("from", ["This profile", "Kestrel's defaults"])}</div>`, no() + button("Create", on("named", "new"), { main: 1 })),
  delete: () => ask(`Delete ${seen().name}?`, `<p>Its settings, look, HUD and plugin choices are removed. Worlds, screenshots and packs stay.</p>${tick("keepLast", "Keep a last backup", "You can restore it from Files")}`, no() + button("Delete", on("drop"), { danger: 1 })),
  restore: i => ask("Restore this backup?", `<p>${esc(seen().saves[i][0])}, ${seen().saves[i][1]}. These parts are different now:</p>${row("Game settings", "FOV 90 becomes 82", "", "slim")}${row("Plugins", "Zoom turns off", "", "slim")}<div class="prop" style="margin-top:10px">Put it ${seg("how", ["Replace", "Add as a new profile"])}</div><p>${(S.f.how ?? "Replace") === "Replace" ? "How the profile is now is backed up first." : "This profile stays as it is."}</p>`, no() + button("Restore", on("restore", i), { main: 1 })),
  badsave: () => ask("This backup can't be used", "<p>The file is damaged, so nothing was changed. Your profile is as it was.</p>", button("Show the file", on("toast", "This opens the folder.")) + button("OK", on("dlg", ""), { main: 1 })),
  unsave: i => ask("Delete this backup?", `<p>${seen().saves[i][0]}, ${seen().saves[i][1]}. This can't be undone.</p>`, no() + button("Delete", on("unsave", i), { danger: 1 })),
  copy: what => ask(`Copy ${what} from`, `<div style="height:8px"></div>${P.map((p, i) => i === S.open ? "" : `<button class="row slim open" ${on("toast", `The ${what} from ${p.name} is in place. The old one was backed up.`)}>${words(p.name, what === "look" ? p.look : what === "HUD" ? p.hud : p.game)}</button>`).join("")}`, no()),
  hud: () => ask("Go back to Kestrel's HUD?", "<p>Your arrangement is backed up first, so you can restore it.</p>", no() + button("Go back", on("toast", "The HUD is Kestrel's own again."), { main: 1 })),
};

/* The game's own window */
const GN = [["profile", "Profile", "player"], ["look", "Look", "look"], ["speed", "Speed", "bolt"], ["hudp", "HUD and menus", "hud"], ["plug", "Plugins", "plugins"], ["shots", "Screenshots", "files"], ["notes", "Notes", "chat"], ["stats", "PvP stats", "progress"], ["access", "Accessibility", "eye"]];
const gwin = html => `<div class="gwin"><div class="gbar">${mark}<b class="grow">Kestrel</b><button class="ib" aria-label="Close" ${on("put", "sub", "pause")}>${icon("cross")}</button></div><div class="gnav">${many(GN, ([id, n, g]) => `<button class="nav" aria-current="${S.sub === id}" ${on("put", "sub", id)}>${icon(g, 18)}${n}</button>`)}</div><div class="gsheet">${page(html)}</div></div>`;
const G = {
  pause: () => `<div class="pause"><h1>Paused</h1>${S.safe ? `<div class="tell glass" style="margin:0">${words("Plugins are off for this game", "Play again from the launcher to use them")}</div>` : ""}${button("Resume", on("put", "sub", "hud"), { main: 1, glyph: "play" })}${button("Settings", on("put", "sub", "look"), { glyph: "general" })}${button(`Profile, ${cur().name}`, on("put", "sub", "profile"), { glyph: "player" })}${button("Save and quit", go("home"), { glyph: "back" })}</div>`,
  profile: () => gwin(`${top("Profile")}<p class="note">Switching changes your settings, look, HUD, theme and plugins right away. An account changes when you start the game again.</p>${P.map((p, i) => row(p.name, `${p.look}, ${p.on.length || "no"} plugins on${p.who === "The one signed in" ? "" : ", plays as " + p.who}`, i === S.now ? '<span class="tag">In use</span>' : button("Use", on("use", i)))).join("")}<div class="line" style="margin-top:12px">${button("Back up this profile", on("backup"), { main: 1 })}</div><p class="note">Duplicate, rename, restore and delete are in the launcher.</p>`),
};
const Game = () => `<div class="k game ${S.sub === "hud" || S.sub === "profiler" || S.sub === "chat" ? "" : "dim"} ${S.calm ? "calm" : ""}" style="--accent:${ACC[S.now % 6]};background-image:var(--valley)">${(G[S.sub] ?? G.pause)()}${toast()}</div>`;
const toast = () => S.toast ? `<div class="toast glass" role="status"><span>${esc(S.toast)}</span><button class="ib" aria-label="Dismiss" ${on("quiet")}>${icon("cross", 16)}</button></div>` : "";

const TABS = ["General", "Accounts", "Profiles", "Accessibility", "Theme", "Updates", "Privacy", "About"];
const T = {
  General: () => `${row("Appearance", "Color of the launcher, for this profile", segments("Appearance", ["Dark", "Light"], S.light ? "Light" : "Dark", n => on("tone", n)))}${row("When the game starts", "What the launcher window does", seg("after", ["Hide", "Stay", "Close"]))}${row("Back up profiles by itself", "Once a day, when something changed. The newest ten are kept", sw("autosave", true))}${row("After a crash", "Offer to start without plugins", sw("offer", true))}<h2>Game builds</h2>${row("Minecraft 1.8.9", "The original game with Kestrel added", '<span class="tag">In use</span>')}`,
  Profiles,
};
const Settings = () => page(`${top("Settings")}<div style="margin:12px auto 8px">${segments("Section", TABS, S.tab, n => on("put", "tab", n))}</div>${T[S.tab]()}`);
const V = { home: Home, profile: Profile, settings: Settings, sources: () => page(`${top("Sources")}<p class="note">This page stays as it is today.</p>${row("Robin's plugins", "Small helpers for practice", '<span class="tag">4 plugins</span>')}`) };

const JUMPS = { 1: [
  ["Home", () => A.go("home")], ["Ways to start", () => { A.go("home"); S.menu = true; }], ["After a crash", () => { A.go("home"); S.crash = true; }], ["Damaged file", () => { A.go("home"); S.damaged = true; }], ["After the update", () => { A.go("home"); say("Your settings are now part of the Default profile. A copy of the old files is in its backups."); }],
  ["Profile", () => A.go("profile")], ["No backups", () => A.see(2)], ["All profiles", () => A.go("settings", "Profiles")], ["New", () => { A.go("settings", "Profiles"); A.dlg("new"); }], ["Duplicate", () => { A.go("profile"); A.dlg("duplicate"); }], ["Name taken", () => { A.go("profile"); A.dlg("rename"); S.f.name = P[(S.open + 1) % P.length].name; A.named("rename"); }], ["Restore", () => { A.see(P.findIndex(p => p.saves.length)); A.dlg("restore", 0); }], ["Damaged backup", () => { A.go("profile"); A.dlg("badsave"); }], ["Delete", () => { A.go("profile"); A.dlg("delete"); }],
  ["Paused without plugins", () => A.play(true)], ["Profile in the game", () => { A.play(); S.sub = "profile"; }]] };
const NAMES = ["Profiles and recovery", "Setup and files", "PvP plugins", "Speed", "Themes and editor", "Plugin tools", "Accessibility and accounts", "Shipping"];

function draw() {
  const guide = `<div class="tabs">${NAMES.map((n, i) => `<button aria-pressed="${S.stage === i + 1}" ${on("stage", i + 1)}>${i + 1}. ${n}</button>`).join("")}</div><div class="jumps">${JUMPS[S.stage].map(([n], i) => `<button aria-pressed="${S.at === i}" ${on("jump", i)}>${n}</button>`).join("")}</div>`;
  const where = S.page === "home" ? cur().name : S.page === "profile" ? seen().name : NAV.find(n => n[0] === S.page)?.[1] ?? "Kestrel";
  const app = S.place === "game" ? Game() : `<div class="k ${S.light ? "light" : ""} ${S.calm ? "calm" : ""} ${S.folded ? "folded" : ""}" style="--accent:${ACC[S.now % 6]}">
    <div class="bar"><div class="lead">${mark}<b>Kestrel</b>${S.place === "launcher" ? `<button class="ib" aria-label="Toggle sidebar" ${on("put", "folded", !S.folded)}>${icon("side", 18)}</button>` : ""}</div>${S.place === "launcher" ? `<span class="where">${icon("find", 14)}${esc(where)}</span>` : ""}<span class="grow"></span>${many(["min", "max", "cross"], n => `<span class="ib" aria-hidden="true">${icon(n, 18)}</span>`)}</div>
    ${S.place === "launcher" ? `<div class="body">${side()}<div class="sheet">${V[S.page]()}</div></div>` : W[S.place]()}
    ${S.dlg ? `<div class="shade">${D[S.dlg[0]](...S.dlg.slice(1))}</div>` : ""}${toast()}</div>`;
  for (const [id, html] of [["guide", guide], ["app", app]]) { const next = document.createElement("div"); next.id = id; next.innerHTML = html; morph(document.getElementById(id), next); }
}
document.addEventListener("click", e => { const b = e.target.closest("[data-do]"); if (!b || b.disabled) { if (e.target.classList?.contains("shade")) { A.dlg(""); draw(); } return; } const [name, ...a] = JSON.parse(b.dataset.do); if (name !== "toast" && name !== "jump" && !b.closest("#guide")) S.toast = ""; A[name](...a); draw(); });
document.addEventListener("input", e => { const id = e.target.dataset.in; if (id) { S.f[id] = e.target.type === "range" ? +e.target.value : e.target.value; if (id === "name") S.err = false; draw(); } });
document.addEventListener("keydown", e => { if (e.key === "Escape") { if (S.dlg) A.dlg(""); else if (S.menu) S.menu = false; else if (S.place === "game") S.sub = S.sub === "pause" ? "hud" : "pause"; else return; draw(); } if (e.key === "Enter" && e.target.dataset?.in === "name") { document.querySelector(".dialog .btn.main")?.click(); } });
