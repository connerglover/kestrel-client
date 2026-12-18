// Launcher navigation only. All destinations use the connected preview's own router.
(() => {
  'use strict'
  const {views, s, go, inSetup, icon} = window.K
  const destinations = {
    Launcher: [
      ['home', 'Home', 'home', 'play start'],
      ['worlds', 'Worlds', 'world', 'singleplayer'],
      ['servers', 'Servers', 'compass', 'multiplayer favorites'],
      ['profiles', 'Profiles', 'layers', 'switch layout'],
      ['accounts', 'Accounts', 'user', 'player switch identity'],
      ['plugins', 'Plugins', 'box', 'installed extensions'],
      ['files', 'Files', 'folder', 'data screenshots logs'],
      ['settings', 'Settings', 'settings', 'general preferences']
    ],
    Settings: [
      ['video', 'Video', 'monitor', 'graphics resolution fov performance'],
      ['controls', 'Controls', 'keyboard', 'keyboard mouse key bindings'],
      ['audio', 'Audio', 'volume', 'sound music volume'],
      ['themes', 'Theme studio', 'palette', 'appearance layers'],
      ['hud', 'HUD editor', 'edit', 'layout fps keystrokes'],
      ['packs', 'Resource packs', 'images', 'textures'],
      ['profiler', 'Profiler', 'clock', 'performance benchmark'],
      ['author', 'Shader workshop', 'sliders', 'author lighting']
    ],
    Management: [
      ['sources', 'Plugin sources', 'cloud', 'catalog'],
      ['migration', 'Import data', 'download', 'migration'],
      ['backups', 'Backups', 'copy', 'restore'],
      ['updates', 'Updates', 'download', 'versions'],
      ['firewall', 'Permissions', 'shield', 'firewall plugin access'],
      ['expert', 'Expert Mode', 'lock', 'permissions'],
      ['recovery', 'Recovery', 'refresh', 'lockdown safe mode']
    ]
  }

  const dialog = document.createElement('dialog')
  dialog.id = 'commands'
  dialog.setAttribute('aria-label', 'Search Kestrel')
  dialog.innerHTML = `
    <div class="cmd-search">
      ${icon('search')}
      <input autofocus role="combobox" aria-label="Search pages and actions"
        aria-autocomplete="list" aria-controls="cmd-results" aria-expanded="true"
        autocomplete="off" spellcheck="false" placeholder="Search pages and actions">
      <button type="button" aria-label="Close search">Esc</button>
    </div>
    <div id="cmd-results" role="listbox" tabindex="-1" aria-label="Pages and actions"></div>
    <p class="cmd-none" hidden></p>
    <div class="cmd-help">
      <span role="status" aria-atomic="true"></span>
      <span aria-hidden="true"><kbd>↑</kbd><kbd>↓</kbd> Move</span>
      <span aria-hidden="true"><kbd>↵</kbd> Select</span>
    </div>`
  document.body.append(dialog)
  const search = dialog.querySelector('input')
  const closeButton = dialog.querySelector('button')
  const results = dialog.querySelector('#cmd-results')
  const empty = dialog.querySelector('.cmd-none')
  const status = dialog.querySelector('[role=status]')
  let opener, matches, selected

  function navigate(route) {
    go(route)
    if (document.activeElement === document.body) {
      document.getElementById('main')?.focus({preventScroll:true})
    }
  }

  function groups() {
    const actions = [['title','Play','play','launch minecraft java edition game menus',()=>navigate('title')]]
    if (s.route === 'home' && window.Workspace) {
      const editor = ['edit-look','Edit look','edit','edit game menus first launch startup',window.K.editHomeLook]
      if (/^edit\b/i.test(search.value.trim())) actions.unshift(editor)
      else actions.push(editor)
    }
    if (window.Personalize?.open) {
      actions.push(['appearance', 'Customize', 'palette', 'theme palette color appearance accent wallpaper personalize background',
        () => window.Personalize.open(opener)])
    }
    if (window.Workspace?.collapse) {
      const compact = document.getElementById('ws-collapse')?.getAttribute('aria-expanded') === 'false'
      actions.push(['sidebar', compact ? 'Expand sidebar' : 'Collapse sidebar', 'menu', 'toggle rail',
        () => window.Workspace.collapse()])
    }
    return {'Quick actions': actions, ...destinations, 'Find a setting': window.K.settingCommands?.(search.value) || []}
  }

  function select(index, scroll = false) {
    if (!matches.length) return
    const next = (index + matches.length) % matches.length
    if (selected === next) return
    if (selected !== -1) matches[selected].row.setAttribute('aria-selected', 'false')
    selected = next
    const {row} = matches[selected]
    row.setAttribute('aria-selected', 'true')
    search.setAttribute('aria-activedescendant', row.id)
    if (scroll) row.scrollIntoView({block:'nearest'})
  }

  // Offer a destination for one typo only after ordinary search has failed.
  // Restrict this to navigation. A near miss must never trigger a command.
  function nearTitle(query, title) {
    const target=title.toLowerCase()
    if(query.length<4 || Math.abs(query.length-target.length)>1)return false
    let i=0
    while(i<query.length && query[i]===target[i])i++
    if(query.length!==target.length){
      const [longer,shorter]=query.length>target.length?[query,target]:[target,query]
      return longer.slice(i+1)===shorter.slice(i)
    }
    return query.slice(i+1)===target.slice(i+1) ||
      (query[i]===target[i+1] && query[i+1]===target[i] && query.slice(i+2)===target.slice(i+2))
  }

  function filter() {
    const words = search.value.toLowerCase().trim().split(/\s+/)
    matches = []
    selected = -1
    search.removeAttribute('aria-activedescendant')
    results.replaceChildren()
    const sections=groups()
    const query=words.join(' ')
    for (const [name, items] of Object.entries(sections)) {
      appendGroup(name,items,false)
    }
    if(!matches.length)appendGroup('Did you mean?',Object.values(destinations).flat(),true)
    function appendGroup(name,items,suggest) {
      const group = document.createElement('div')
      group.setAttribute('role', 'group')
      group.setAttribute('aria-label', name)
      group.innerHTML = `<div class="cmd-group" aria-hidden="true">${name}</div>`
      for (const [id, title, glyph, aliases, action] of items) {
        if (!action && (id === s.route || typeof views[id] !== 'function')) continue
        const text = [title, name, id, aliases].join(' ').toLowerCase()
        if (suggest ? !nearTitle(query,title) : !words.every(word => text.includes(word))) continue
        const row = document.createElement('div')
        row.id = 'cmd-' + id
        row.setAttribute('role', 'option')
        row.setAttribute('aria-selected', 'false')
        row.innerHTML = `${icon(glyph)}<span>${title}</span>${icon(action ? 'spark' : 'arrow')}`
        const index = matches.length
        row.onmousemove = () => select(index)
        row.onmousedown = event => event.preventDefault()
        row.onclick = () => run(index)
        matches.push({row, run:action || (() => navigate(id))})
        group.append(row)
      }
      if (group.childElementCount > 1) results.append(group)
    }
    results.scrollTop = 0
    empty.hidden = !!matches.length
    if(!matches.length){
      // The current page is omitted from navigation results.
      const hint=s.route==='video'?'shader pack':s.route==='profiles'?'audio':'profiles'
      empty.textContent=`No matches. Try “${hint}”.`
    }
    status.textContent = matches.length + (matches.length === 1 ? ' result' : ' results')
    select(0)
  }

  function open(trigger) {
    if (s.game || inSetup() || ['welcome','title','world','quick','pause','hud','servers','worlds'].includes(s.route)
      || document.querySelector('dialog[open], [aria-modal="true"]:not([hidden])')) return false
    opener = trigger instanceof HTMLElement && trigger !== document.body ? trigger :
      document.getElementById('ws-search') || document.querySelector('[title="Search Kestrel"]') ||
      document.getElementById('main')
    search.value = ''
    filter()
    dialog.showModal()
    search.focus()
    return true
  }

  function dismiss() {
    dialog.close()
    const target = opener?.isConnected ? opener :
      document.getElementById('ws-search') || document.getElementById('main')
    target?.focus({preventScroll:true})
  }

  function run(index) {
    const command = matches[index]
    if (!command || !dialog.open) return
    dismiss()
    command.run()
  }

  search.oninput = filter
  // The compact sidebar dismisses on outside presses. Interacting with the
  // palette must not change the sidebar before a selected action runs.
  dialog.onpointerdown = event => event.stopPropagation()
  closeButton.onclick = dismiss
  dialog.oncancel = event => { event.preventDefault(); dismiss() }
  dialog.onclick = event => {
    if (event.target !== dialog) return
    const rect = dialog.getBoundingClientRect()
    if (event.clientX < rect.left || event.clientX > rect.right ||
        event.clientY < rect.top || event.clientY > rect.bottom) dismiss()
  }
  dialog.onkeydown = event => {
    event.stopPropagation()
    if (event.isComposing) return
    if (event.key === 'Escape') {
      event.preventDefault()
      dismiss()
    } else if (event.key === 'Tab' && !event.ctrlKey && !event.metaKey && !event.altKey) {
      event.preventDefault()
      if (event.target === search) closeButton.focus()
      else search.focus()
    } else if (event.target === search && !event.altKey && !event.ctrlKey && !event.metaKey && !event.shiftKey) {
      if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
        event.preventDefault()
        select(selected + (event.key === 'ArrowDown' ? 1 : -1), true)
      } else if (event.key === 'Enter') {
        event.preventDefault()
        if (!event.repeat) run(selected)
      }
    }
  }
  window.addEventListener('keydown', event => {
    if (event.defaultPrevented || event.isComposing || event.repeat || event.altKey || event.shiftKey ||
        !(event.metaKey || event.ctrlKey) || event.key.toLowerCase() !== 'k') return
    if (event.target.closest('input:not([type=range],[type=checkbox]), textarea, iframe, [contenteditable], [role=textbox], [role=combobox]')) return
    if (open(event.target)) event.preventDefault()
  })
  window.Commands = {open}
})()
