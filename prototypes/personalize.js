;(() => {
  'use strict'
  const { s, save, icon, esc } = window.K
  const palettes = [
    { name: 'Slate', from: '#191919', to: '#232323', accent: '#83dbaa', light: '#08603c' },
    { name: 'Twilight', from: '#262641', to: '#494377', accent: '#c1b8ff' },
    { name: 'Glacier', from: '#142d48', to: '#28617a', accent: '#86dfff' },
    { name: 'Rose', from: '#3c2038', to: '#843e5d', accent: '#ffaac8' },
    { name: 'Forest', from: '#16332f', to: '#2e6557', accent: '#87e4b4' },
    { name: 'Amber', from: '#3f2b26', to: '#82502d', accent: '#ffcb82' }
  ]
  const paletteAccent = (palette, frame) => frame === 'light' && palette.light ? palette.light : palette.accent
  function theme(saved) {
    const palette = palettes.find(p => p.from === saved?.from && p.to === saved?.to) || palettes[0]
    const frame = saved?.frame === 'light' ? 'light' : 'dark'
    const standard = paletteAccent(palette, frame)
    const accent = typeof saved?.accent === 'string' && /^#[a-f\d]{6}$/i.test(saved.accent)
      ? saved.accent.toLowerCase() : standard
    return {
      version: 1, from: palette.from, to: palette.to, frame, accent,
      // Older themes stored just the color. Keep an explicit choice even
      // when its value happens to match this frame's default.
      manualAccent: saved?.manualAccent === true || accent !== standard,
      wallpaper: ['valley','dusk','graphite'].includes(saved?.wallpaper) ? saved.wallpaper : 'alpenglow',
      compactSidebar: saved?.compactSidebar === true,
      density: 'comfortable', font: 'manrope', radius: 16, width: 226, side: 'left',
      servers: true, pins: ['hud', 'themes', 'video'], motion: true
    }
  }

  function current() {
    const saved = theme({...s.workspaceTheme, accent:s.accent, wallpaper:s.wallpaper.toLowerCase()})
    if (typeof s.sidebarCompact === 'boolean') saved.compactSidebar = s.sidebarCompact
    return saved
  }

  function open(trigger) {
    if (document.getElementById('kt-customize')) return
    const original = current()
    let draft = theme(original)
    const dialog = document.createElement('dialog')
    dialog.id = 'kt-customize'
    dialog.setAttribute('aria-labelledby', 'kt-heading')
    const radio = (name, value, label, art) => `
      <label><input type="radio" name="${name}" value="${esc(value)}">
        <span>${art}${esc(label)}</span>
      </label>`
    dialog.innerHTML = `
      <div class="kt-top">
        <h2 id="kt-heading">Customize</h2>
        ${s.route==='home'?'<button type="button" data-kt="look">Edit look</button>':''}
        <button type="button" data-kt="cancel" aria-label="Close without saving">${icon('x')}</button>
      </div>
      <div class="kt-options">
        <p class="kt-scope">Light and dark style the launcher frame. Accent and background also apply to game menus.</p>
        <fieldset class="kt-mode">
          <legend>Appearance</legend>
          ${radio('frame', 'dark', 'Dark', '<svg class="gicon" viewBox="0 0 24 24" aria-hidden="true"><path d="M21 14A9 9 0 0 1 10 3a9 9 0 1 0 11 11Z"/></svg>')}
          ${radio('frame', 'light', 'Light', '<svg class="gicon" viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="4"/><path d="M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1 1m12 12 1 1M5 19l1-1M18 6l1-1"/></svg>')}
        </fieldset>
        <fieldset class="kt-palette">
          <legend>Palette</legend>
          ${palettes.map(p => radio('palette', p.name, p.name,
            `<i style="--kt-from:${p.from};--kt-to:${p.to};--kt-color:${p.accent}">${icon('check')}</i>`)).join('')}
        </fieldset>
        <div class="kt-accent"><label for="kt-color">Accent color</label>
          <span><input id="kt-color" type="color" name="accent"><i></i><input id="kt-hex" aria-label="Accent hex" spellcheck="false" maxlength="7" pattern="#?[a-fA-F0-9]{6}" required></span>
        </div>
        <fieldset class="kt-scenes">
          <legend>Background</legend>
          ${radio('wallpaper', 'alpenglow', 'Alpenglow', icon('check'))}
          ${radio('wallpaper', 'valley', 'Valley', icon('check'))}
          ${radio('wallpaper', 'dusk', 'Dusk', icon('check'))}
          ${radio('wallpaper', 'graphite', 'Graphite', icon('check'))}
        </fieldset>
        <label class="kt-compact"><span>Compact sidebar<span class="kt-narrow"> on wide screens</span></span>
          <input type="checkbox" name="compactSidebar" role="switch">
        </label>
      </div>
      <div class="kt-actions">
        <button type="button" data-kt="reset">${icon('refresh')} Reset</button>
        <button type="button" data-kt="cancel">Cancel</button>
        <button type="button" data-kt="apply">Apply</button>
      </div>`
    document.body.append(dialog)
    const hex = dialog.querySelector('#kt-hex')
    const edit = dialog.querySelector('[data-kt="look"]')
    const changed = () => JSON.stringify(draft) !== JSON.stringify(original)
    function sync() {
      dialog.dataset.frame = draft.frame
      for (const input of dialog.querySelectorAll('input')) {
        if (input.type === 'color') input.value = draft.accent
        else if (input.type === 'checkbox') input.checked = draft.compactSidebar
        else if (input.name === 'palette') input.checked = palettes.find(p => p.from === draft.from).name === input.value
        else input.checked = draft[input.name] === input.value
      }
      dialog.style.setProperty('--kt-accent', draft.accent)
      hex.value = draft.accent.toUpperCase()
    }
    function preview() {
      if(edit) edit.textContent = changed() ? 'Apply & edit look' : 'Edit look'
      window.dispatchEvent(new CustomEvent('kestrel-theme', { detail: theme(draft) }))
    }
    function finish(apply) {
      if (!dialog.open) return
      if (apply) {
        if (!hex.reportValidity()) return
        s.workspaceTheme = theme(draft)
        s.accent = draft.accent
        // Setup keeps a color value here, separate from the theme's boolean.
        if (draft.manualAccent) s.manualAccent = draft.accent
        else delete s.manualAccent
        s.wallpaper = draft.wallpaper[0].toUpperCase()+draft.wallpaper.slice(1)
        delete s.sidebarCompact
        save()
      } else draft = original
      dialog.close()
      dialog.remove()
      preview()
      const returnTo = trigger?.isConnected ? trigger : document.getElementById('ws-customize')
      returnTo?.focus({ preventScroll: true })
    }
    dialog.addEventListener('input', ({ target }) => {
      if (target === hex) {
        if (!hex.validity.valid) return
        draft.accent = '#'+hex.value.replace('#','').toLowerCase()
        draft.manualAccent = true
        dialog.querySelector('#kt-color').value = draft.accent
        dialog.style.setProperty('--kt-accent',draft.accent)
        preview()
        return
      } else if (target.name === 'palette') {
        const palette = palettes.find(p => p.name === target.value)
        draft.from = palette.from
        draft.to = palette.to
        draft.accent = paletteAccent(palette, draft.frame)
        draft.manualAccent = false
      } else if (target.name === 'frame') {
        draft.frame = target.value
        if (!draft.manualAccent) draft.accent = paletteAccent(palettes.find(p => p.from === draft.from), draft.frame)
      } else if (target.name === 'accent') {
        draft.accent = target.value
        draft.manualAccent = true
      } else if (target.type === 'checkbox') draft.compactSidebar = target.checked
      else if (target.name === 'wallpaper') draft.wallpaper = target.value
      sync()
      preview()
    })
    dialog.addEventListener('cancel', event => {
      event.preventDefault()
      finish(false)
    })
    dialog.addEventListener('keydown', event => event.stopPropagation())
    dialog.addEventListener('click', event => {
      event.stopPropagation()
      const action = event.target.closest('button')?.dataset.kt
      if (action === 'look') {
        if(!hex.reportValidity()) return
        finish(changed())
        window.K.editHomeLook()
      } else if (action === 'reset') {
        draft = theme()
        sync()
        preview()
      } else if (action) finish(action === 'apply')
      else if (event.target === dialog) {
        const rect = dialog.getBoundingClientRect()
        if (event.clientX < rect.left || event.clientX > rect.right ||
            event.clientY < rect.top || event.clientY > rect.bottom) finish(false)
      }
    })
    sync()
    dialog.showModal()
  }
  window.Personalize = { current, open }
})()
