// The launcher frame owns presentation only. Destinations and trusted actions
// stay with the walkthrough, including the offline-only game and account paths.
(() => {
  'use strict'
  const K = window.K
  const { s, esc, icon, go } = K
  const root = document.documentElement
  const fallback = { from:'#191919', to:'#232323', accent:'#83dbaa', frame:'dark',
    wallpaper:'alpenglow', pins:['hud','themes','video'], compactSidebar:false }
  let theme = window.Personalize?.current() ?? fallback
  let compact = theme.compactSidebar
  let history = [], cursor = -1
  const paths = {
    sidebar:'M3 5Q3 3 5 3H19Q21 3 21 5V19Q21 21 19 21H5Q3 21 3 19Z M9 3V21',
    left:'M14 5l-7 7 7 7', right:'M10 5l7 7-7 7',
    server:'M3 4h18v6H3zM3 14h18v6H3zM6 7h.5M6 17h.5M10 7h1M10 17h1',
    compass:'M21.5 12A9.5 9.5 0 1 1 2.5 12A9.5 9.5 0 1 1 21.5 12M16 8l-2 6-6 2 2-6Z',
    pen:'m14 5 4 4M4 20l4-1L20 7q1-1 0-2l-2-2q-1-1-2 0L4 15ZM14 20h7',
    launch:'M5 12h14m-6-6 6 6-6 6',
    hud:'M8 3H4Q3 3 3 4V8M16 3h4q1 0 1 1v4M21 16v4q0 1-1 1h-4M8 21H4q-1 0-1-1v-4M8 12h8M12 8v8',
    mountain:'m2 19 7-13 4 7 3-5 6 11Z M6 13l3 1 2-2'
  }
  const glyph = name => paths[name] ? `<svg aria-hidden="true" class="gicon" viewBox="0 0 24 24"><path d="${paths[name]}"/></svg>` : icon(name)
  const destinations = {
    home:['Home','home'], profiles:['Profiles','layers'], worlds:['Worlds','world'],
    servers:['Servers','server'], files:['Files','folder'], plugins:['Plugins','box'],
    video:['Video settings','monitor'], hud:['HUD editor','hud'], themes:['Appearance','palette'],
    updates:['Updates','download'], firewall:['Permissions','shield'], backups:['Backups','clock'],
    settings:['Settings','settings'], recovery:['Recovery','refresh'], welcome:['First run','compass']
  }
  const current = () => ({audio:'settings', controls:'settings', packs:'settings', themes:'settings',
    video:'settings', profiler:'settings', sources:'plugins', expert:'firewall', backups:'files',
    migration:'files'})[s.route] || s.route
  function route(id, pinned=false) {
    const [label, ic] = destinations[id]
    const short = {hud:'HUD',themes:'Theme',video:'Video',firewall:'Access'}[id] || label
    const selected = current()===id && !pinned
    return `<button class="ws-link${selected?' is-here':''}" data-action="go:${id}" aria-label="${label}"
      ${selected?'aria-current="page"':''}>${glyph(ic)}${pinned?'':'<span>'+label+'</span>'}<small>${short}</small></button>`
  }
  function sidebar(mark) {
    const name = s.account || 'Add account'
    return `<nav id="ws-nav" aria-label="Launcher">
      <div class="ws-brand">${mark}<span>Kestrel</span>
        <button id="ws-dismiss" aria-label="Close sidebar">${icon('x')}</button></div>
      <div class="ws-scroll">
        <div class="ws-pins" aria-label="Shortcuts">${theme.pins.map(id=>route(id,true)).join('')}</div>
        <div class="ws-group">${['home','worlds','servers'].map(id=>route(id)).join('')}</div>
        <div class="ws-group"><h2>Library</h2>${['profiles','plugins','files'].map(id=>route(id)).join('')}</div>
        <div class="ws-group ws-other">${['updates','firewall','recovery','settings'].map(id=>route(id)).join('')}</div>
      </div>
      <button class="ws-player" data-action="go:accounts" aria-label="Accounts" title="${esc(name)} · Accounts">
        <b>${esc(name.slice(0,1).toUpperCase())}</b><span><strong>${esc(name)}</strong><small>Local preview</small></span>${glyph('down')}
      </button></nav>`
  }
  function toolbar() {
    return `<header id="ws-bar">
      <div class="ws-controls">
        <button id="ws-collapse" aria-controls="ws-nav" aria-expanded="${!compact}" title="Toggle sidebar" aria-label="Toggle sidebar">${glyph('sidebar')}</button>
        <button data-history="-1" aria-label="Back" title="Back" ${cursor<1?'disabled':''}>${glyph('left')}</button>
        <button data-history="1" aria-label="Forward" title="Forward" ${cursor+1>=history.length?'disabled':''}>${glyph('right')}</button>
      </div>
      <button id="ws-search" aria-label="Search Kestrel" aria-keyshortcuts="Control+k Meta+k">
        ${glyph('search')}<span>Search Kestrel</span><kbd>${navigator.platform.includes('Mac')?'⌘ K':'Ctrl K'}</kbd>
      </button>
      <button id="ws-customize" aria-label="Customize" title="Customize">${glyph('pen')}<span>Customize</span></button>
    </header>`
  }
  function thumb(i) {
    const warm = i % 2
    return `<svg class="ws-thumb" viewBox="0 0 60 60" aria-hidden="true">
      <rect width="60" height="60" fill="${warm?'#9ac6bf':'#9cabe4'}"/>
      <circle cx="${warm?19:42}" cy="18" r="9" fill="${warm?'#fff1bc':'#ffe4c5'}"/>
      ${warm ? '<path fill="#759f83" d="M0 34Q12 32 27 23T60 19V60H0Z"/><path fill="#497f72" d="M0 28Q24 32 60 49V60H0Z"/><path fill="#264d48" d="M0 53Q41 35 60 36V60H0Z M38 8l-6 15h2l-7 12h9v9h4v-9h10l-8-12h3Z"/>' :
      '<path fill="#6477b6" d="M0 44 12 27 19 32 33 16 60 48V60H0Z"/><path fill="#fff6f4" d="M21 30 33 16 43 28 33 24 28 30 27 26Z"/><path fill="#384679" d="M0 27 20 42 60 32V60H0Z"/><path fill="#202b51" d="M0 45 23 47 60 36V60H0Z"/>'}</svg>`
  }
  function favorites() {
    const saved = s.servers.map((v,i)=>v.favorite?`<button class="ws-server" data-action="join:${i}" aria-label="Join ${esc(v.name)} in preview" aria-description="${esc(v.address)}" title="${esc(v.name)} · ${esc(v.address)}">
      ${thumb(i)}<span><strong>${esc(v.name)}</strong><small>${esc(v.address)}</small></span>${glyph('launch')}</button>`:'').join('')
    return `<section class="ws-favorites"><div class="spread"><h2>Favorite servers</h2>
      <button class="ws-all" data-action="go:servers">All servers ${glyph('right')}</button></div>
      <div class="ws-servers">${saved||'<button class="ws-empty" data-action="go:servers">'+icon('star')+' Choose favorite servers</button>'}</div></section>`
  }
  K.views.home = () => `<div class="ws-home">
    <section class="ws-hero">
      <div class="ws-copy">
        <div class="ws-edition">Java Edition <i></i> 1.8.9</div>
        <h1>Minecraft</h1>
        <div class="ws-launch">
          <button id="ws-play" class="primary" data-action="go:title" aria-label="Play">${icon('play')}Play</button>
          <label>${icon('layers')}<span>${esc(s.profile)}<small>${esc(K.hudSummary(K.displayLayers(),true))}</small></span>${glyph('down')}<select id="pickProfile" aria-label="Play profile">
            ${s.profiles.map(p=>`<option ${p===s.profile?'selected':''}>${esc(p)}</option>`).join('')}
          </select></label>
        </div>
      </div>
      <button class="ws-badge" data-tour title="Explore the interface using local sample data">${glyph('compass')}Offline preview</button>
    </section>${favorites()}</div>`
  const media = matchMedia('(max-width: 840px)')
  function paint(next) {
    theme = next
    compact = theme.compactSidebar || media.matches
    root.dataset.rail = compact?'compact':'open'
    root.dataset.frame = theme.frame
    root.dataset.palette = theme.from==='#191919'?'slate':'custom'
    root.dataset.scenery = theme.wallpaper
    const tint = color => theme.frame==='light' ? 'color-mix(in srgb,'+color+' 22%, white)' : color
    root.style.setProperty('--ws-from',tint(theme.from))
    root.style.setProperty('--ws-to',tint(theme.to))
    if(root.classList.contains('ws-active')) K.applyAccent(theme.accent)
    document.getElementById('ws-collapse')?.setAttribute('aria-expanded',String(!compact))
  }
  // Use the same navigation in the top layer. The browser makes the toolbar
  // and content inert, even when a settings tab uses sticky positioning.
  const drawer = document.createElement('dialog')
  drawer.id = 'ws-drawer'
  drawer.setAttribute('aria-label','Launcher sidebar')
  function openDrawer() {
    const nav = document.getElementById('ws-nav')
    const selected = nav.querySelector('[aria-current]') || nav.querySelector('.ws-player')
    nav.before(drawer)
    drawer.append(nav)
    root.classList.add('ws-overlay')
    document.getElementById('ws-collapse').setAttribute('aria-expanded','true')
    selected.autofocus = true
    drawer.showModal()
    selected.autofocus = false
  }
  function closeDrawer() {
    if(!drawer.open) return
    drawer.close()
    drawer.replaceWith(document.getElementById('ws-nav'))
    root.classList.remove('ws-overlay')
    const control = document.getElementById('ws-collapse')
    control.setAttribute('aria-expanded','false')
    control.focus({preventScroll:true})
  }
  drawer.oncancel = e=>{ e.preventDefault(); closeDrawer() }
  drawer.onclick = e=>{
    if(e.target===drawer || e.target.closest('#ws-dismiss')) closeDrawer()
  }
  drawer.onkeydown = e=>{
    e.stopPropagation()
    if((e.ctrlKey || e.metaKey) && e.key.toLowerCase()==='k') e.preventDefault()
    if(e.key!=='Tab' || e.altKey || e.ctrlKey || e.metaKey) return
    const first = drawer.querySelector('#ws-dismiss')
    const last = drawer.querySelector('.ws-player')
    if(e.target===(e.shiftKey ? first : last)) {
      e.preventDefault()
      const next = e.shiftKey ? last : first
      next.focus()
    }
  }
  // The wide-screen preference is independent of the temporary narrow rail.
  function compactSidebar() {
    return theme.compactSidebar
  }
  function setCompactSidebar(value) {
    delete s.sidebarCompact
    s.workspaceTheme = {...theme, compactSidebar:value}
    paint(s.workspaceTheme)
  }
  function collapse() {
    if(media.matches) return drawer.open ? closeDrawer() : openDrawer()
    setCompactSidebar(!compactSidebar())
    K.save()
    K.render()
    document.getElementById('ws-collapse')?.focus()
  }
  window.addEventListener('kestrel-theme',e=>{
    paint(e.detail)
    // Customize previews, applies and cancels without rebuilding Settings.
    const preference = document.getElementById('ks-compact')
    if(preference) preference.checked = compactSidebar()
  })
  media.addEventListener('change',()=>{closeDrawer();paint(theme)})
  function frame(content, shell, mark) {
    closeDrawer()
    root.classList.toggle('ws-active',shell)
    paint(window.Personalize?.current() ?? fallback)
    if(!shell) return content
    if(history[cursor]!==s.route) {
      history.splice(++cursor,Infinity,s.route)
      if(history.length>60){history.shift();cursor--}
    }
    return sidebar(mark) + toolbar() + content
  }
  window.Workspace = {frame,collapse,compactSidebar,setCompactSidebar}
  document.addEventListener('click', e=>{
    const b=e.target.closest('button')
    if(!b)return
    if(b.id==='ws-collapse')collapse()
    if(b.id==='ws-customize')window.Personalize.open(b)
    if(b.id==='ws-search')window.Commands.open(b)
    if(b.dataset.history){
      const next=cursor+Number(b.dataset.history)
      if(history[next]){
        cursor=next
        go(history[cursor],true)
      }
    }
    if(b.hasAttribute('data-tour'))K.modal('Offline preview',`<div class="stack">
      <p>Play opens the game menus with sample worlds and servers. You can try the controls, edit your HUD and switch profiles. Nothing connects to a server or signs you in.</p>
      <button class="primary" data-action="go:welcome">Try first run</button>
      <button data-action="edit-look">Edit game menus</button>
      <button data-action="go:hud">Open HUD editor</button></div>`)
  })
})()
