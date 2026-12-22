// Drawing helpers and the pieces that every screen shares.
const esc = s => String(s).replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const on = (...a) => `data-do="${esc(JSON.stringify(a))}"`;
const many = (list, f) => list.map(f).join("");

/** Change the page to match new markup, keeping focus, scrolling and movement. */
function morph(a, b) {
  for (const { name, value } of [...b.attributes]) if (a.getAttribute(name) !== value) a.setAttribute(name, value);
  for (const { name } of [...a.attributes]) if (!b.hasAttribute(name)) a.removeAttribute(name);
  if (a.dataset.num && document.activeElement === a) return;
  if (a.tagName === "INPUT") { if (a.value !== b.getAttribute("value") && b.hasAttribute("value")) a.value = b.getAttribute("value"); return; }
  if (a.tagName === "TEXTAREA") { if (document.activeElement !== a) a.value = b.value; return; }
  const keyed = new Map([...a.children].filter(c => c.dataset.k).map(c => [c.dataset.k, c]));
  let at = a.firstChild;
  for (const next of [...b.childNodes]) {
    let old = next.nodeType === 1 && next.dataset.k ? keyed.get(next.dataset.k) : at;
    if (old && next.nodeType === 1 && !next.dataset.k && old.nodeType === 1 && old.dataset.k) old = null;
    if (old && old.nodeType === next.nodeType && old.nodeName === next.nodeName && old.id === next.id) {
      if (old !== at) a.insertBefore(old, at); else at = at.nextSibling;
      if (next.nodeType === 1) morph(old, next); else if (old.data !== next.data) old.data = next.data;
    } else a.insertBefore(next, at);
  }
  while (at) { const gone = at; at = at.nextSibling; gone.remove(); }
}

const PATHS = {
  play: ["M8 5.5v13l10.5-6.5Z", 1], plus: ["M12 6v12M6 12h12"], cross: ["m7 7 10 10M17 7 7 17"], find: ["M10.5 4.5a6 6 0 1 1 0 12 6 6 0 0 1 0-12M15 15l4.5 4.5"],
  side: ["M5 5h14q1.5 0 1.5 1.5v11q0 1.5-1.5 1.5H5q-1.5 0-1.5-1.5v-11Q3.500 5 5 5M9.5 5v14"],
  worlds: ["M3.500 17.500 9 8l3.500 6 2-3 6 6.500ZM16.500 5.500a1.800 1.800 0 1 1 0 3.600 1.800 1.800 0 0 1 0-3.600"],
  servers: ["M5 5h14v5.500H5ZM5 13.500h14V19H5ZM8 7.750h.01M8 16.250h.01"],
  here: ["M12 20.500s6.500-6 6.500-10.500a6.500 6.500 0 0 0-13 0c0 4.500 6.500 10.500 6.500 10.500M12 7.700a2.300 2.300 0 1 1 0 4.600 2.300 2.300 0 0 1 0-4.600"],
  progress: ["M7 4.500h10v4.500a5 5 0 0 1-10 0ZM7 6H4v1.500a3 3 0 0 0 3 3M17 6h3v1.500a3 3 0 0 1-3 3M12 14v3.500M8.500 19.500h7"],
  look: ["M3 12s3.500-6 9-6 9 6 9 6-3.500 6-9 6-9-6-9-6M12 9.300a2.700 2.700 0 1 1 0 5.400 2.700 2.700 0 0 1 0-5.400"],
  display: ["M4 5.500h16v10.500H4ZM9 19.500h6M12 16v3.500"], controls: ["M3.500 7.500h17v9h-17ZM7 10.500h.01M10.300 10.500h.01M13.600 10.500h.01M17 10.500h.01M8.500 13.500h7"],
  sound: ["M5 10v4h3l4 3.500v-11L8 10ZM15.500 9.500a3.500 3.500 0 0 1 0 5M17.800 7a7 7 0 0 1 0 10"], hud: ["M4 5h16v14H4ZM7 8h4M14.500 8H17M9 16h6"],
  plugins: ["m12 3 8 4.500v9L12 21l-8-4.500v-9ZM4 7.500l8 4.500 8-4.500M12 12v9"], chat: ["M4.500 5.500h15v10.500H11L7 19.500V16H4.500Z"],
  player: ["M12 4.500a3.500 3.500 0 1 1 0 7 3.500 3.500 0 0 1 0-7M5.500 19.500a6.500 6 0 0 1 13 0"], packs: ["M4.500 8 12 4.500 19.500 8 12 11.500ZM4.500 12l7.500 3.500 7.500-3.500M4.500 16l7.500 3.500 7.500-3.500"],
  general: ["M4 7h9m5 0h2M4 17h2m5 0h9M13 7a2.500 2.500 0 1 0 5 0 2.500 2.500 0 1 0-5 0M6 17a2.500 2.500 0 1 0 5 0 2.500 2.500 0 1 0-5 0"],
  grip: ["M9 6h.1M15 6h.1M9 12h.1M15 12h.1M9 18h.1M15 18h.1"], dice: ["M5 5h14v14H5ZM9 9h.1M15 9h.1M12 12h.1M9 15h.1M15 15h.1"], up: ["m7 14 5-5 5 5"], down: ["m7 10 5 5 5-5"], back: ["m14 6-6 6 6 6"], check: ["m6 12.500 4 4 8-9"],
  undo: ["M9 7 5 11l4 4M5 11h9a4.500 4.500 0 0 1 0 9h-3"], next: ["m10 6 6 6-6 6"], bolt: ["M13 3.500 6 13.500h5l-1 7 7-10h-5Z"], locked: ["M7 11h10v8H7ZM9 11V8.500a3 3 0 0 1 6 0V11"],
};
const icon = (name, size = 20) => `<svg class="icon${PATHS[name][1] ? " solid" : ""}" width="${size}" height="${size}" viewBox="0 0 24 24" aria-hidden="true"><path d="${PATHS[name][0]}"/></svg>`;
const mark = `<svg class="mark" width="22" height="20" viewBox="0 0 44 40" aria-hidden="true"><path d="M1 3 27 9 40 16 43 22 33 20 27 24 22 37 9 23 21 26 12 17 24 20ZM25 13 30 17 34 16Z"/></svg>`;
const pic = (id, size = 32) => `<img class="px" src="tex/${id}.png" width="${size}" height="${size}" alt="" draggable="false">`;
const button = (name, act, { main, glyph, off, label, cls = "", danger } = {}) =>
  `<button class="btn ${main ? "main" : ""} ${danger ? "danger" : ""} ${cls}" ${act} ${off ? "disabled" : ""} ${label ? `aria-label="${esc(label)}"` : ""}>${glyph ? icon(glyph, 18) : ""}${name ? `<span>${esc(name)}</span>` : ""}</button>`;
const segments = (label, list, now, act) =>
  `<div class="seg" role="group" aria-label="${esc(label)}">${many(list, n => `<button aria-pressed="${n === now}" ${act(n)}>${esc(n)}</button>`)}</div>`;

/** One setting. Every page and the search show it the same way. */
const COUNT = { scale: v => Math.round(v * 100) + "%", bobbing: v => Math.round(v * 100) + "%" };
function shown(c, v) {
  if (c.zero && v === c.min) return c.zero;
  if (c.top && v === c.max) return c.top;
  if (COUNT[c.id]) return COUNT[c.id](v);
  if (c.fraction) return Math.round(v * 100) + "%";
  return (Number.isInteger(c.step) ? v : +v.toFixed(2)) + (c.unit ?? UNITS[c.id] ?? "");
}
function control(c, where = "") {
  if (c.when && get(c.when.id) !== c.when.equals) return "";
  const v = get(c.id), changed = v !== base(c.id), name = esc(c.label);
  const undo = `<button class="undo ${changed ? "" : "none"}" ${changed ? "" : "disabled"} aria-label="Reset ${name}" title="Reset" ${on("reset", c.id)}>${icon("undo", 16)}</button>`;
  const words = `<span class="words"><span>${name}</span>${where ? `<small>${esc(where)}</small>` : S.limit?.id === c.id ? `<small class="warn">${S.limit.text}</small>` : c.note ? `<small>${esc(c.note)}</small>` : ""}</span>`;
  const cls = `row ${S.peek === c.id ? "live" : ""}`;
  if (c.kind === "toggle") return `<div class="${cls}" data-k="${c.id}">${words}${undo}<button class="switch" role="switch" aria-checked="${v}" aria-label="${name}" ${on("set", c.id, !v)}><i></i></button></div>`;
  if (c.kind === "choice") return `<div class="${cls}" data-k="${c.id}">${words}${undo}${segments(c.label, c.choices, v, n => on("set", c.id, n))}</div>`;
  const at = (v - c.min) / (c.max - c.min);
  return `<div class="${cls}" data-k="${c.id}">${words}${undo}<input class="num" data-num="${c.id}" value="${esc(shown(c, v))}" aria-label="${name}, exact value" title="Click to type a value" autocomplete="off"><input type="range" aria-label="${name}" aria-valuetext="${esc(shown(c, v))}" min="${c.min}" max="${c.max}" step="${Math.abs((v - c.min) / c.step - Math.round((v - c.min) / c.step)) < 1e-6 ? c.step : c.step >= 1 ? 1 : .001}" value="${v}" style="--at:${at}" data-slide="${c.id}"></div>`;
}
const groups = list => many(list, g => `${g.title ? `<h2>${esc(g.title)}</h2>` : ""}<div class="rows">${many(g.controls, c => control(c))}</div>`);
