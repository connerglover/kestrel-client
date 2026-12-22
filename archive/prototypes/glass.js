// Interactive sample of the default Kestrel theme. Local data only.
(async () => {
  'use strict'
  const $ = id => document.getElementById(id), root = document.documentElement
  const svg = d => `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${d}"/></svg>`
  const safe = t => t.replace(/[&<>"]/g, c => `&#${c.charCodeAt(0)};`)
  const art = {
    home:'M4 11 12 4l8 7v8.500H14.500V14h-5v5.500H4Z', plugins:'m12 3 8 4.500v9L12 21l-8-4.500v-9ZM4 7.500l8 4.500 8-4.500M12 12v9',
    settings:'M4 7h9m5 0h2M4 17h2m5 0h9M13 7a2.500 2.500 0 1 0 5 0 2.500 2.500 0 1 0-5 0M6 17a2.500 2.500 0 1 0 5 0 2.500 2.500 0 1 0-5 0',
    back:'M14 6l-6 6 6 6', world:'M12 3.500a8.500 8.500 0 1 1 0 17 8.500 8.500 0 0 1 0-17M3.500 12h17M12 3.500c5 5 5 12 0 17-5-5-5-12 0-17', people:'M9 5a3.500 3.500 0 1 1 0 7 3.500 3.500 0 0 1 0-7M3 20c0-7 12-7 12 0M16 5.500c3.500 .5 3.500 6 0 6.500M18 15c2 .8 3 2.500 3 5',
    leave:'M10 4H5v16h5M14 8l4 4-4 4M18 12H9', play:'M8 5.500v13l10.500-6.500Z'
  }
  const defaults = {profile:0, tone:'dark', calm:matchMedia('(prefers-reduced-motion:reduce)').matches, after:'hide', folded:false,
    profiles:[
      {name:'Competitive', accent:'#a9c8ee', on:'#0d1a2b', dark:['#262d3b','#2c313c'], light:['#dbe3f1','#e9ebf0'], plugins:{fps:true, keys:true, coords:false, ping:true}},
      {name:'Bed Wars', accent:'#ffb185', on:'#33130a', dark:['#3a2b27','#383030'], light:['#f4e0d6','#f1ebe7'], plugins:{fps:true, keys:false, coords:true, ping:true}},
      {name:'Minimal', accent:'#e6e9ee', on:'#15181d', dark:['#28292c','#303134'], light:['#e6e7ea','#efeff1'], plugins:{fps:true, keys:false, coords:false, ping:false}}]}
  let s = structuredClone(defaults)
  try { s = {...s, ...JSON.parse(localStorage.getItem('kestrel-glass-2') || '{}')} } catch {}
  const save = () => { try { localStorage.setItem('kestrel-glass-2', JSON.stringify(s)) } catch {} }
  const profile = () => s.profiles[s.profile]
  const pages = {home:'Home', plugins:'Plugins', settings:'Settings'}
  const plugins = {fps:['FPS counter','Frames drawn each second'], keys:['Keystrokes','Movement keys as you press them'], coords:['Coordinates','Your position in the world'], ping:['Ping','Delay to the current server']}
  const servers = [['Summit','summit.example','#a8bdf0'],['Meadow','meadow.example','#a5d9b8']], worlds = [['Valley','Survival, played today'],['Redstone lab','Creative, played Friday']]
  let mode = 'launcher', view = 'main', page = 'home', selected = null

  const curve = Array.from({length:33}, (_, i) => { const t = i / 32; return i === 32 ? '1' : (1 - Math.exp(-7.6 * t) * Math.cos(6 * t)).toFixed(4) })
  root.style.setProperty('--spring', `linear(${curve.join(',')})`)

  // Geometry
  const pos = {x:null, y:null, full:false}
  const fixed = () => pos.full || innerWidth < 1000 || innerHeight < 680
  function place() {
    const vw = innerWidth, vh = innerHeight, gap = pos.full ? 0 : 24
    const w = fixed() ? vw - gap : Math.min(1260, vw - 110), h = fixed() ? vh - gap : Math.min(790, vh - 80)
    const x = fixed() || pos.x === null ? (vw - w) / 2 : Math.max(120 - w, Math.min(vw - 120, pos.x))
    const y = fixed() || pos.y === null ? (vh - h) / 2 : Math.max(0, Math.min(vh - 40, pos.y))
    for (const [k, v] of [['--wx', x], ['--wy', y], ['--ww', w], ['--wh', h]]) root.style.setProperty(k, v + 'px')
    root.style.setProperty('--r', pos.full ? '0px' : '10px'); fit(); wake(900)
  }
  function fit() {
    const win = $('win'), slot = $('slot'); let x = 0, y = 0
    for (let n = slot; n && n !== document.body; n = n.offsetParent) { x += n.offsetLeft; y += n.offsetTop }
    const r = mode === 'launcher' ? [x, y, slot.offsetWidth, slot.offsetHeight, 7] : [0, 0, innerWidth, innerHeight, 0]
    ;['--sx','--sy','--sw','--sh','--sr'].forEach((k, i) => { const v = r[i] + 'px'; if (root.style.getPropertyValue(k) !== v) root.style.setProperty(k, v) })
  }

  // Sidebar
  function paintSide() {
    $('nav').innerHTML = '<i></i>' + Object.entries(pages).map(([id, name]) => `<button data-page="${id}">${svg(art[id])}${name}</button>`).join('')
    $('track').innerHTML = s.profiles.map(p => `<section class="space"><h2>${safe(p.name)}</h2>${Object.entries(plugins).filter(([id]) => p.plugins[id]).map(([, v]) => `<p>${v[0]}</p>`).join('') || '<p>No plugins on</p>'}</section>`).join('')
    $('dots').innerHTML = s.profiles.map((p, n) => `<button data-profile="${n}" aria-label="${safe(p.name)}" title="${safe(p.name)}" style="--c:${p.accent}"><i></i></button>`).join('')
    mark()
  }
  function mark() {
    const p = profile(); root.style.setProperty('--accent', p.accent); root.style.setProperty('--on-accent', p.on)
    $('nav').firstChild.style.translate = `0 ${Object.keys(pages).indexOf(page) * 38}px`
    for (const b of $('nav').querySelectorAll('button')) b.dataset.page === page ? b.setAttribute('aria-current', 'page') : b.removeAttribute('aria-current')
    $('track').style.translate = `${-100 * s.profile}% 0`
    ;[...$('track').children].forEach((el, n) => { el.classList.toggle('here', n === s.profile); el.inert = n !== s.profile })
    ;[...$('dots').children].forEach((el, n) => el.setAttribute('aria-pressed', n === s.profile))
    $('where').textContent = page === 'home' ? p.name : pages[page]; wake(900)
  }
  function useProfile(n) { s.profile = (n + s.profiles.length) % s.profiles.length; save(); hud(); open(page) }
  function fold(v) { s.folded = v; save(); $('win').classList.toggle('folded', v); $('side').inert = v; $('fold').setAttribute('aria-expanded', !v); wake(900) }

  // Pages
  function open(next) {
    page = next; const home = next === 'home'
    $('stage').classList.toggle('paper', !home); $('home').classList.toggle('off', !home); $('home').inert = !home; $('page').hidden = home; mark()
    if (home) return
    const sw = (attr, on) => `<input type="checkbox" class="sw" ${attr} ${on ? 'checked' : ''}>`
    const pick = (key, options) => `<select data-set="${key}">${options.map(([v, n]) => `<option value="${v}" ${s[key] === v ? 'selected' : ''}>${n}</option>`).join('')}</select>`
    $('page').innerHTML = next === 'plugins'
      ? `<div><h1>Plugins</h1><p class="note">For the ${safe(profile().name)} profile</p><div class="rows">${Object.entries(plugins).map(([id, [name, note]]) => `<label><span><b>${name}</b><small>${note}</small></span>${sw(`data-plugin="${id}"`, profile().plugins[id])}</label>`).join('')}</div></div>`
      : `<div><h1>Settings</h1><div class="rows"><label><span><b>Appearance</b><small>Color of the launcher and game menus</small></span>${pick('tone', [['dark','Dark'],['light','Light']])}</label>
        <label><span><b>When the game starts</b><small>What the launcher window does</small></span>${pick('after', [['hide','Hide'],['stay','Stay open'],['close','Close']])}</label>
        <label><span><b>Reduce motion</b><small>Skip slides, springs and zooms</small></span>${sw('data-set="calm"', s.calm)}</label></div></div>`
    $('page').scrollTop = 0; $('page').firstChild.animate([{opacity:0}, {opacity:1}], {duration:s.calm ? 1 : 240})
  }

  // Game menus
  const row = (go, name, icon, note) => `<button class="row" data-go="${go}">${icon ? svg(art[icon]) : ''}<span>${name}${note ? `<small>${note}</small>` : ''}</span></button>`
  const top = name => `<div class="sub"><button class="icon" data-go="${mode === 'pause' ? 'pause' : 'main'}" aria-label="Back">${svg(art.back)}</button>${name}</div>`
  const views = {
    main:() => row('worlds','Singleplayer','world') + row('servers','Multiplayer','people') + row('options','Settings','settings') + row('launcher','Back to launcher','leave'),
    worlds:() => top('Singleplayer') + worlds.map(w => row('enter', w[0], null, w[1])).join(''), servers:() => top('Multiplayer') + servers.map(w => row('enter', w[0], null, w[1])).join(''),
    options:() => top('Settings') + [['fps','FPS counter'],['keys','Keystrokes']].map(([id, name]) => `<label class="row"><span>${name}</span><input type="checkbox" class="sw" data-plugin="${id}" ${profile().plugins[id] ? 'checked' : ''}></label>`).join(''),
    pause:() => row('resume','Resume','play') + row('options','Settings','settings') + row('main','Save and quit to title','leave')
  }
  function show(next, instant) {
    view = next; const panel = $('panel'), body = $('view'), before = panel.offsetHeight
    const swap = () => {
      body.innerHTML = views[next](); panel.classList.toggle('wide', next === 'worlds' || next === 'servers' || next === 'options')
      panel.style.height = 'auto'; const after = body.offsetHeight; panel.style.height = before + 'px'; panel.offsetHeight; panel.style.height = after + 'px'
      body.classList.remove('swap'); selected = null; $('sel').style.opacity = 0
      const first = body.querySelector('.row'); if (!$('game').inert) (first.querySelector('input') || first).focus({preventScroll:true}); select(first); wake(900)
    }
    if (instant || s.calm) swap(); else { body.classList.add('swap'); setTimeout(swap, 130); wake(500) }
  }
  function select(el) {
    if (!el || el === selected) return
    const fresh = !selected, pill = $('sel'); selected = el; if (fresh) pill.style.transitionProperty = 'opacity'
    Object.assign(pill.style, {translate:`0 ${el.offsetTop}px`, height:el.offsetHeight + 'px', opacity:1})
    if (fresh) { pill.offsetWidth; pill.style.transitionProperty = '' }
  }
  function become(next) {
    const was = mode; mode = next; const stage = $('stage'), game = $('game'), launcher = next === 'launcher'
    if (launcher !== (was === 'launcher')) { stage.classList.add('move'); setTimeout(() => stage.classList.remove('move'), 850) }
    fit(); $('win').classList.toggle('away', !launcher); $('win').inert = !launcher; $('home').classList.toggle('off', !launcher); $('home').inert = !launcher
    game.hidden = false; game.offsetWidth; game.classList.toggle('off', launcher); game.inert = launcher; game.classList.toggle('playing', next === 'world'); $('panel').inert = next === 'world'
    game.classList.toggle('inworld', next === 'world' || next === 'pause')
    stage.classList.toggle('ingame', !launcher); stage.classList.toggle('menu', next === 'title' || next === 'pause'); $('gtitle').textContent = next === 'pause' ? 'Paused' : 'Kestrel'
    if (launcher) { open('home'); $('play').focus({preventScroll:true}) }
    if (next === 'title') show('main', true)
    if (next === 'pause') show('pause', true)
    if (next === 'world') document.activeElement?.blur()
    wake(1900)
  }
  const go = to => to === 'launcher' ? become('launcher') : to === 'enter' || to === 'resume' ? become('world') : to === 'main' && mode === 'pause' ? become('title') : show(to)
  function hud() {
    const on = profile().plugins, text = v => `<span class="txt">${v}</span>`
    $('hud').innerHTML = (on.fps ? text('248 FPS') : '') + (on.ping ? text('24 ms') : '') + (on.coords ? text('112, 71, -340') : '') + (on.keys ? `<div class="keys">${['W','A','S','D'].map(k => `<span data-key="${k}">${k}</span>`).join('')}</div>` : '')
  }

  // Search
  const commands = () => [['Play','Start the game',() => become('title')], ...s.profiles.map((p, n) => [p.name,'Profile',() => useProfile(n)]), ...Object.entries(pages).map(([id, n]) => [n,'Page',() => open(id)]),
    [s.tone === 'dark' ? 'Use light appearance' : 'Use dark appearance','Settings',() => { s.tone = s.tone === 'dark' ? 'light' : 'dark'; prefs() }]]
  let hits = [], hit = 0
  function search() {
    const q = $('q').value.trim().toLowerCase(); hits = commands().filter(c => (c[0] + ' ' + c[1]).toLowerCase().includes(q)).slice(0, 7); hit = Math.min(hit, Math.max(0, hits.length - 1))
    $('hits').innerHTML = hits.map((c, i) => `<button tabindex="-1" data-hit="${i}" aria-selected="${i === hit}">${safe(c[0])}<small>${safe(c[1])}</small></button>`).join('') || '<p>Nothing matches. Try a profile or page name.</p>'
  }
  const run = i => { const c = hits[i]; if (c) { $('cmd').close(); c[2]() } }
  function find() { if (mode !== 'launcher' || $('cmd').open) return; $('q').value = ''; hit = 0; search(); $('cmd').showModal() }
  let timer; const say = text => { $('say').textContent = text; $('say').classList.add('on'); clearTimeout(timer); timer = setTimeout(() => $('say').classList.remove('on'), 2200) }
  function prefs() { root.dataset.tone = s.tone; root.toggleAttribute('data-calm', s.calm); save(); paintSide(); if (page === 'settings') open('settings') }
  const away = v => { $('win').classList.toggle('down', v); $('stage').classList.toggle('down', v); $('reopen').hidden = !v; wake(900) }

  // Events
  document.addEventListener('click', e => {
    const b = e.target.closest('button'); if (!b) return
    const d = b.dataset, ids = {play:() => become('title'), find, fold:() => fold(!s.folded), min:() => away(true), close:() => away(true), reopen:() => away(false),
      who:() => say('Player switching comes with the Accounts screen'), max:() => { pos.full = !pos.full; b.setAttribute('aria-label', pos.full ? 'Restore' : 'Maximize'); place() }}
    if (ids[b.id]) ids[b.id]()
    else if (d.page) open(d.page)
    else if (d.profile) useProfile(+d.profile)
    else if (d.go) go(d.go)
    else if (d.hit) run(+d.hit)
    else if (d.server) { become('title'); show('servers', true) }
  })
  document.addEventListener('input', e => { if (e.target === $('q')) { hit = 0; search() } })
  document.addEventListener('change', e => {
    const d = e.target.dataset
    if (d.plugin) { profile().plugins[d.plugin] = e.target.checked; save(); hud(); paintSide() }
    if (d.set) { s[d.set] = e.target.type === 'checkbox' ? e.target.checked : e.target.value; const key = d.set; prefs(); document.querySelector(`[data-set="${key}"]`)?.focus() }
  })
  document.addEventListener('keydown', e => {
    const mod = e.ctrlKey || e.metaKey, k = e.key.toLowerCase()
    if (mod && k === 'k') { e.preventDefault(); return find() }
    if (mod && k === 's') { e.preventDefault(); if (mode === 'launcher') fold(!s.folded); return }
    if ($('cmd').open) {
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); if (hits.length) hit = (hit + (e.key === 'ArrowDown' ? 1 : -1) + hits.length) % hits.length; search() }
      if (e.key === 'Enter') { e.preventDefault(); run(hit) }
      return
    }
    if (e.key === 'Escape') {
      if (mode === 'world') become('pause')
      else if (mode === 'pause') view === 'pause' ? become('world') : show('pause')
      else if (mode === 'title') view === 'main' ? become('launcher') : show('main')
    }
    if ((mode === 'title' || mode === 'pause') && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) {
      e.preventDefault(); const rows = [...$('view').querySelectorAll('button,input')], n = rows.indexOf(document.activeElement); rows[(n + (e.key === 'ArrowDown' ? 1 : -1) + rows.length) % rows.length].focus()
    }
    if (!mod) press(e, true)
  })
  const press = (e, on) => $('hud').querySelector(`[data-key="${CSS.escape(e.key.toUpperCase())}"]`)?.classList.toggle('down', on)
  document.addEventListener('keyup', e => press(e, false)); addEventListener('blur', () => document.querySelectorAll('.keys .down').forEach(k => k.classList.remove('down')))
  for (const type of ['pointerover','focusin']) $('view').addEventListener(type, e => select(e.target.closest('.row')))
  let swiped = 0
  $('spaces').addEventListener('wheel', e => { if (Math.abs(e.deltaX) < 12 || Date.now() - swiped < 500) return; swiped = Date.now(); useProfile(s.profile + Math.sign(e.deltaX)) }, {passive:true})
  document.addEventListener('pointerdown', e => {
    if (!e.target.closest('[data-drag]') || e.target.closest('button') || fixed()) return
    const w = $('win'), dx = e.clientX - w.offsetLeft, dy = e.clientY - w.offsetTop, move = m => { pos.x = m.clientX - dx; pos.y = m.clientY - dy; place() }
    const stop = () => { removeEventListener('pointermove', move); removeEventListener('pointerup', stop); removeEventListener('pointercancel', stop) }
    addEventListener('pointermove', move); addEventListener('pointerup', stop); addEventListener('pointercancel', stop)
  })
  addEventListener('resize', place)

  // Frame loop. It sleeps when nothing moves, so an idle launcher uses no GPU time.
  let until = 0, running = false, render = null, wash = null
  function wake(ms) { until = Math.max(until, performance.now() + ms); if (!running && render) { running = true; requestAnimationFrame(frame) } }
  const rgb = h => [1, 3, 5].map(i => parseInt(h.slice(i, i + 2), 16) / 255), box = el => { const r = el.getBoundingClientRect(); return [r.x, r.y, r.width, r.height] }
  function frame(now) {
    const goal = profile()[s.tone].map(rgb); let moving = false
    wash = wash ? wash.map((c, n) => c.map((v, i) => { const d = goal[n][i] - v; if (Math.abs(d) > .002) moving = true; return v + d * (s.calm ? 1 : .1) })) : goal
    if (mode === 'launcher') fit()
    const ws = getComputedStyle($('win')), ps = getComputedStyle($('stage')), n = k => +ps.getPropertyValue(k), panels = []
    for (const el of $('stage').querySelectorAll('[data-g]')) {
      const rect = box(el); if (rect[2] < 4 || rect[3] < 4) continue
      let alpha = +ps.opacity; for (let q = el; q !== $('stage'); q = q.parentElement) alpha *= +getComputedStyle(q).opacity
      if (alpha > .01) panels.push({rect, alpha, rad:parseFloat(getComputedStyle(el).borderRadius)})
    }
    render({dpr:Math.min(devicePixelRatio || 1, 2), night:+(s.tone === 'dark'), tint:wash, sheet:rgb(s.tone === 'dark' ? '#1d1f25' : '#fcfcfd'), panels,
      win:{rect:box($('win')), rad:parseFloat(ws.borderRadius), alpha:+ws.opacity},
      pane:{rect:box($('stage')), rad:parseFloat(ps.borderRadius), alpha:+ps.opacity, zoom:n('--zoom'), paper:n('--paper'), dim:n('--dim'), world:n('--world')}})
    if (moving || now < until) requestAnimationFrame(frame); else running = false
  }

  $('favs').innerHTML = servers.map((v, i) => `<button class="fav" data-g data-server="${i}" style="--c:${v[2]}"><em>${v[0][0]}</em><span><b>${v[0]}</b><small>${v[1]}</small></span></button>`).join('')
  prefs(); hud(); fold(s.folded); open('home'); place()
  const load = src => new Promise((ok, no) => { const i = new Image(); i.onload = () => ok(i); i.onerror = no; i.src = src })
  try { render = Glass($('gl'), {game:await load(ART.game)}) } catch (error) { console.error(error) }
  if (!render) { root.classList.add('nogl'); say('This browser has no WebGL 2, so the glass is simplified') }
  wake(1200)
  window.Preview = {asleep:() => !running}
})()
