(() => {
  'use strict'
  const {s, views, icon, esc, modal, close, render, toast, hudSummary, displayLayers, defaultHud} = window.K
  const starters = ['Competitive', 'Minimal']
  const data = s.spaces ??= {items:{}, folders:[], next:1}
  const {items, folders} = data
  let current = 0
  const slot = preset => Number(preset === 'Minimal')
  const fresh = preset => ({
    folder:0, preset, layout:defaultHud(slot(preset)), selection:slot(preset) ? 'fps' : 'keystrokes'
  })

  // The connected editor has two slots. A custom profile borrows its starter's
  // slot only while selected. Save a private copy before handing that slot on.
  function capture(name) {
    const i = slot(items[name].preset)
    items[name].layout = structuredClone(s.hud.profiles[i])
    items[name].selection = s.hud.selections?.[i] ?? items[name].selection
  }
  function restore(item) {
    const i = slot(item.preset)
    s.hud.profiles[i] = structuredClone(item.layout)
    if (s.hud.selections) s.hud.selections[i] = item.selection
  }
  function sync() {
    for (const name of s.profiles) {
      // Pin defaults before the first switch, while the original player is known.
      if (!s.accounts.includes(s.bindingsByProfile[name])) s.bindingsByProfile[name] = s.account
      if (!Object.hasOwn(items,name)) {
        items[name] = fresh(name === 'Minimal' ? 'Minimal' : 'Competitive')
        capture(name)
      }
    }
    capture(s.profile)
    for (const preset of starters) {
      if (items[preset] && items[s.profile].preset !== preset) capture(preset)
    }
  }
  window.K.switchSpace = (from,to) => {
    sync()
    if (from === to) return
    const preset = items[from].preset
    if (from !== preset) restore(items[preset] ?? fresh(preset))
    restore(items[to])
  }

  const folder = id => folders.find(f => f.id === id)
  function path(id) {
    const chain = []
    for (let f=folder(id); f && !chain.includes(f); f=folder(f.parent)) chain.unshift(f)
    return chain
  }
  const inFolder = id => s.profiles.filter(name => items[name].folder === id)
  const children = id => folders.filter(f => f.parent === id)
  const count = id => children(id).length + inFolder(id).length
  const folderPath = id => ['Profiles', ...path(id).map(f=>f.name)].join(' / ')
  const player = name => s.accounts.includes(s.bindingsByProfile[name]) ? s.bindingsByProfile[name] : s.account
  const summary = name => hudSummary(name === s.profile ? displayLayers() : items[name].layout, true)
  const button = (action,label,glyph='',style='quiet') =>
    '<button type="button" data-space="'+action+'" class="'+style+'">'+(glyph ? icon(glyph) : '')+esc(label)+'</button>'
  const tool = (action,label,glyph) =>
    '<button type="button" data-space="'+action+'" class="quiet square" aria-label="'+esc(label)+'" title="'+esc(label)+'">'+icon(glyph)+'</button>'

  function entry(name) {
    const i = s.profiles.indexOf(name)
    const active = name === s.profile
    const glyph = items[name].layout.keystrokes.visible ? 'keyboard' : 'monitor'
    return `<div class="kh-entry sp-entry${active?' sp-current':''}">
      <i>${icon(glyph)}</i><div><h3 tabindex="-1">${esc(name)}</h3><p>${esc(player(name)||'No player')} · ${esc(summary(name))}</p></div>
      <section class="sp-tools">
        ${active ? '<b>'+icon('check')+' Active</b>' : '<button data-action="choose:'+i+'">Select</button>'}
        <button data-space="copy:${i}" class="quiet" aria-label="Duplicate ${esc(name)}">${icon('copy')}Duplicate</button>
        ${button('share:'+i,'Share','arrow')}${tool('edit:'+i,'Edit '+name,'edit')}
      </section></div>`
  }
  views.profiles = () => {
    sync()
    if (!folder(current)) current = 0
    const total = s.profiles.length
    const nav = [{id:0,name:current?'Profiles':total+' profile'+(total===1?'':'s')},...path(current)]
    return `<section class="page sp-page">
      <header><div class="row"><button class="quiet square" data-action="back" aria-label="Back">${icon('back')}</button><h1>Profiles</h1></div>
        <div class="sp-tools">${button('new-folder','New folder','folder')}${button('new','New profile','plus','primary')}</div>
      </header>
      <p>Each profile keeps its own HUD and player. Settings and plugin switches are shared.</p>
      <div class="sp-locations">
        <button class="quiet sp-active" data-space="active" title="Show active profile">
          <span>Active · <strong>${esc(s.profile)}</strong></span>
          <span>${icon('folder')}${esc(folderPath(items[s.profile].folder))}</span>${icon('arrow')}
        </button>
        <nav class="sp-path" aria-label="Profile folders">${nav.map(f=>f.id===current ? '<strong aria-current="page">'+esc(f.name)+'</strong>' : button('folder:'+f.id,f.name)+icon('right')).join('')}</nav>
      </div>
      <div class="sp-list">
      ${children(current).map(f=>`<div class="sp-folder">
        ${button('folder:'+f.id,f.name,'folder')}<small>${count(f.id)} ${count(f.id)===1?'item':'items'}</small>
        ${tool('edit-folder:'+f.id,'Edit folder '+f.name,'edit')}</div>`).join('')}
      ${inFolder(current).map(entry).join('')}
      ${count(current) ? '' : '<p class="sp-empty">Empty folder. Create a profile here or edit an existing profile to move it here.</p>'}
      </div>
      <footer><div class="sp-tools">
        <button class="quiet" data-action="go:plugins">${icon('box')}Manage plugins</button>
        <button data-action="go:hud">${icon('layers')}Edit HUD</button></div></footer>
    </section>`
  }

  function locations(selected, moving) {
    const choices = [{id:0,label:'Profiles'},...folders
      .filter(f=>!moving || !path(f.id).includes(moving))
      .map(f=>({id:f.id,label:path(f.id).map(parent=>parent.name).join(' / ')}))
      .sort((a,b)=>a.label.localeCompare(b.label))]
    return `<label>${moving?'Parent folder':'Folder'}<select name="folder">${choices.map(f=>
      `<option value="${f.id}" ${f.id===selected?'selected':''}>${esc(f.label)}</option>`).join('')}</select></label>`
  }
  function finish(message, focus) {
    close()
    render()
    document.querySelector('[data-space="'+focus+'"]')?.focus()
    toast(message)
  }
  const nameLimit = 28
  function nameField(id,label,initial='') {
    return `<div class="sp-name">
      <label for="sp-${id}">${label}</label><small id="sp-${id}-help"></small>
      <input id="sp-${id}" name="${id}" required value="${esc(initial)}" autocomplete="off" aria-describedby="sp-${id}-help">
    </div>`
  }
  function validateName(field,error='') {
    const n = Array.from(field.value.trim()).length
    if (n > nameLimit) error = 'Too long · '+n+' of '+nameLimit+' characters'
    document.getElementById(field.id+'-help').textContent = error || n+' / '+nameLimit
    field.setAttribute('aria-invalid',String(Boolean(error)))
    return !error
  }
  function form(title,label,initial,body,save,remove,submit) {
    modal(title,`<form id="sp-form" class="stack" novalidate>${nameField('alias',label,initial)}
      ${body}<div class="actions">${remove}<button type="button" data-dismiss>Cancel</button>
        <button class="primary">${save}</button></div></form>`)
    const el = document.getElementById('sp-form')
    const fields = el.elements
    for (const field of el.querySelectorAll('.sp-name input')) {
      validateName(field)
      field.oninput = () => validateName(field)
    }
    const add = el.querySelector('#sp-add-folder')
    if (add) {
      const inline = el.querySelector('#sp-inline')
      fields.child.disabled = true
      add.onclick = () => {
        inline.hidden = !inline.hidden
        add.setAttribute('aria-expanded',String(!inline.hidden))
        add.textContent = inline.hidden ? 'New folder' : 'Use existing'
        fields.folder.parentElement.firstChild.textContent = inline.hidden ? 'Folder' : 'Parent folder'
        fields.child.disabled = inline.hidden
        if (!inline.hidden) fields.child.focus()
      }
      fields.folder.onchange = () => validateName(fields.child)
    }
    fields.alias.focus()
    fields.alias.select()
    el.onsubmit = event => {
      event.preventDefault()
      const name = fields.alias.value.trim()
      if (!validateName(fields.alias,name?'':'Enter a name.')) return fields.alias.focus()
      const parent = Number(fields.folder.value)
      let nested = ''
      if (add && !fields.child.disabled) {
        nested = fields.child.value.trim()
        const conflict = children(parent).some(f=>f.name.toLowerCase()===nested.toLowerCase())
        if (!validateName(fields.child,!nested?'Enter a folder name.':conflict?'Folder already exists.':'')) return fields.child.focus()
      }
      const problem = submit(name,parent,fields,nested)
      if (problem) {
        validateName(fields.alias,problem)
        fields.alias.focus()
      }
    }
  }
  function editFolder(target) {
    const blocked = target && count(target.id)
    const hint = blocked ? '<p>Move the contents out before deleting this folder.</p>' : ''
    const remove = target ? `<button type="button" class="danger" data-space="remove-folder:${target.id}" ${blocked?'disabled':''}>Delete folder</button>` : ''
    form(target?'Edit folder':'New folder','Folder name',target?.name??'',locations(target?.parent??current,target)+hint,
      target?'Save':'Create folder',remove,(name,parent)=>{
        if (children(parent).some(f=>f!==target && f.name.toLowerCase()===name.toLowerCase())) return 'A folder here already has this name.'
        if (target && path(parent).includes(target)) return 'Choose a different parent folder.'
        const f = target ?? {id:data.next++}
        Object.assign(f,{name,parent})
        if (!target) folders.push(f)
        current = parent
        finish(target?'Folder updated':'Folder created','folder:'+f.id)
      })
  }
  function copyName(source) {
    const used = new Set(s.profiles.map(name=>name.toLowerCase()))
    const letters = Array.from(source)
    for (let n=1; ; n++) {
      const suffix = n===1 ? ' copy' : ' copy '+n
      const limit = nameLimit-suffix.length
      let stem = letters.slice(0,limit).join('').trimEnd()
      if (letters.length > limit) {
        const words = stem.replace(/\s+\S*$/, '').replace(/[\s+–—-]+$/, '')
        if (words.length >= stem.length/2) stem = words
      }
      const suggestion = stem+suffix
      if (!used.has(suggestion.toLowerCase())) return suggestion
    }
  }
  function profileForm(kind,index) {
    const old = s.profiles[index], editing = kind==='edit', copying = kind==='copy'
    const active = editing && old===s.profile
    const initial = editing ? old : copying ? copyName(old) : ''
    const source = kind === 'new' ? null : items[old]
    const account = source ? player(old) : s.account
    const choices = s.accounts.map(a=>`<option ${a===account?'selected':''}>${esc(a)}</option>`).join('')
    const preset = kind==='new' ? `<label>Starter layout<select name="preset">
      <option value="Competitive">Competitive · FPS and keystrokes</option><option value="Minimal">Minimal · FPS only</option></select></label>` : ''
    const playerField = active && s.activeWorld ? '<p>Disconnect before switching players.</p>' :
      `<label>Player<select name="player" ${choices?'':'disabled'}>${choices||'<option value="">No players available</option>'}</select></label>`
    const hint = editing ? 'Renaming clears permission choices.'+(active?' Switch profiles before deleting the active one.':'') :
      copying ? 'Copies the HUD from '+esc(old)+'. Permissions stay separate.' : 'You can edit your HUD after selecting this profile.'
    const remove = editing ? `<button type="button" class="danger" data-space="remove:${index}" ${active?'disabled':''}>Delete profile</button>` : ''
    const destination = locations(source?.folder??current)
    const chooser = copying ? `<div class="sp-destination">${destination}
      <button type="button" id="sp-add-folder" aria-expanded="false" aria-controls="sp-inline">New folder</button>
      <div id="sp-inline" hidden>${nameField('child','New folder name')}</div></div>` : destination
    form(editing?'Edit profile':copying?'Duplicate profile':'New profile','Profile name',initial,
      preset+playerField+chooser+'<p>'+hint+'</p>',editing?'Save':'Create profile',remove,(name,parent,fields,nested)=>{
        if (Object.hasOwn(Object.prototype,name) || [...s.profiles,...starters].some(p=>!(editing&&p===old)&&p.toLowerCase()===name.toLowerCase()))
          return 'Choose a unique profile name.'
        const chosen = fields.player?.value ?? s.account
        if (name !== old) window.K.clearProfileGrants(name)
        if (editing) {
          if (name !== old) {
            window.K.clearProfileGrants(old)
            delete items[old]
            delete s.bindingsByProfile[old]
            s.profiles[index] = name
            if (active) s.profile = name
            if (s.customProfile === old) s.customProfile = name
          }
          if (active) s.account = chosen
        } else s.profiles.push(name)
        items[name] = editing ? source : copying ? structuredClone(source) : fresh(fields.preset.value)
        const target = nested ? data.next++ : parent
        if (nested) folders.push({id:target,parent,name:nested})
        items[name].folder = current = target
        s.bindingsByProfile[name] = chosen
        finish(editing?'Profile saved':'Created '+name,'edit:'+s.profiles.indexOf(name))
      })
  }
  function removeProfile(index) {
    const name = s.profiles[index]
    if (name===s.profile) return
    modal('Delete '+name+'?','<p>This removes the layout and its permission choices. Players stay available.</p><div class="actions"><button data-dismiss>Cancel</button><button id="sp-delete" class="danger">Delete</button></div>')
    document.getElementById('sp-delete').onclick = () => {
      s.profiles.splice(index,1)
      delete items[name]
      delete s.bindingsByProfile[name]
      window.K.clearProfileGrants(name)
      finish('Profile deleted','new')
    }
  }
  function share(index) {
    const name = s.profiles[index]
    const layout = items[name].layout
    const measure = item => `${item.scale}% at X ${item.x}, Y ${item.y}`
    const keys = layout.keystrokes
    const clicks = !keys.visible || !keys.mouse ? 'hidden' : keys.cps ? 'shown with CPS' : 'buttons only'
    const placement = [
      s.wallpaper+' · '+s.accent,
      'FPS '+(layout.fps.visible ? measure(layout.fps) : 'hidden'),
      'Keystrokes '+(keys.visible && !keys.mouseOnly ? measure(keys) : 'hidden'),
      'Clicks '+clicks
    ].join('\n')
    const fields = [
      ['Theme and layout',placement],
      ['Controls',`Forward ${s.bindings?.Forward??'W'} · Jump ${s.bindings?.Jump??'Space'} · Sensitivity ${s.sensitivity??65}%`],
      ['Shader preferences',`${s.shader} · ${s.preset??'Balanced'} · ${s.fov}° field of view`],
      ['Plugin names',[['fps','Frame counter'],['keystrokes','Keystrokes'],['accounts','Account switcher'],['compass','Compass'],['tide','Tide']]
        .filter(([id])=>!(s.removedPlugins??['tide']).includes(id)).map(([,label])=>label).join(', ')||'None installed']
    ]
    const selected = new Set(fields.keys())
    function options() {
      modal('Share '+name,`<div class="sp-share">${fields.map(([key],i)=>`<label><input type="checkbox" value="${i}" ${selected.has(i)?'checked':''}>${key}</label>`).join('')}
        <p>Excludes accounts, permissions and code. Preview only, no file is written.</p>
        <div class="actions"><button data-dismiss>Cancel</button><button class="primary" id="sp-preview">Preview export</button></div></div>`)
      const preview = document.getElementById('sp-preview')
      preview.closest('.sp-share').onchange = e => {
        const i = Number(e.target.value)
        if (e.target.checked) selected.add(i)
        else selected.delete(i)
        preview.disabled = !selected.size
      }
      preview.onclick = () => {
        modal('Export preview · '+name,`<div class="sp-share">${fields.map(([key,value],i)=>selected.has(i)?`<section><strong>${key}</strong><p>${esc(value)}</p></section>`:'').join('')}
          <div class="actions"><button id="sp-revise">Back</button><button class="primary" data-dismiss>Done</button></div></div>`)
        document.getElementById('sp-revise').onclick = options
        document.getElementById('sp-revise').focus()
      }
    }
    options()
  }
  document.addEventListener('click',event=>{
    if (event.target.closest('.sp-entry [data-action^="choose:"]')) {
      document.querySelector('.sp-current h3')?.focus({preventScroll:true})
      return
    }
    const el = event.target.closest('[data-space]')
    if (!el || s.route!=='profiles') return
    const [action,value] = el.dataset.space.split(':')
    const id = Number(value)
    switch (action) {
      case 'active': {
        current = items[s.profile].folder
        render()
        const row = document.querySelector('.sp-current')
        row.scrollIntoView({block:'nearest'})
        row.querySelector('h3').focus({preventScroll:true})
        break
      }
      case 'folder': current=id; render(); document.querySelector('[data-space="new"]')?.focus(); break
      case 'new-folder': case 'edit-folder': editFolder(folder(id)); break
      case 'remove-folder':
        if (folder(id) && !count(id)) {
          folders.splice(folders.indexOf(folder(id)),1)
          finish('Empty folder deleted','new-folder')
        }
        break
      case 'new': case 'copy': case 'edit': profileForm(action,id); break
      case 'remove': removeProfile(id); break
      case 'share': share(id); break
    }
  })
})()
