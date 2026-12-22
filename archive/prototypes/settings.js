// Shared offline settings prototype. All controls operate on the preview state.
(() => {
  const {views, s, go, back, render, save, esc, tip, icon, toast, modal, close} = window.K
  const tabs = {
    settings:'General', video:'Video', controls:'Controls', audio:'Audio',
    themes:'Appearance', packs:'Resource packs', profiler:'Profiler'
  }
  const extras = {
    hud:['HUD editor','layers','Move and style your displays'],
    plugins:['Plugins','box','Manage plugins and sources'],
    profiles:['Profiles','user','Choose your active profile'],
    firewall:['Permissions','shield','Privacy, grants and Expert Mode'],
    updates:['Updates','download','Review available versions'],
    files:['Files','folder','Inspect local content']
  }
  const presets = {
    Potato:[4,60,false,false,'Off'], Competitive:[12,360,false,false,'FXAA'],
    Balanced:[16,144,true,true,'FXAA'], Cinematic:[24,120,true,true,'Temporal']
  }
  const tuned = ['distance','cap','particles','shadows','aa']
  const presetForValues = () => Object.keys(presets).find(name =>
    tuned.every((key,i)=>s[key]===presets[name][i])) || 'Custom'
  const presetSummary = () => `${s.preset} · ${s.cap} fps limit · ${s.distance} chunks`
  const performanceHint = () => s.target>s.cap ?
    `The ${s.cap} fps limit takes priority. Lower the ${s.target} fps target or raise the limit.` :
    `Target ${s.target} fps · Limit ${s.cap} fps. Adaptive quality adjusts detail to aim for the target.`
  const bindings = {Forward:'W',Left:'A',Backward:'S',Right:'D',Jump:'Space',Sprint:'Ctrl',Sneak:'Shift',Inventory:'E',Chat:'T',Zoom:'C',Screenshot:'F2'}
  const packs = {'Cloudline':'Sky textures · 32×','Field notes':'Interface icons · 16×','North slope':'Terrain · 64×'}
  const inputs = {
    compact:document.documentElement.hasAttribute('data-workspace')
      ?['Compact sidebar',false,'Use the narrow sidebar even in wide windows. Small windows always start compact.']
      :['Compact launcher',false,'Fit more controls in the sidebar.'],
    motion:['Interface motion',true,'Allow transitions and animated menus.'],
    launchBehavior:['After launch',['Minimize','Stay open','Close'],'What the launcher does when a game starts.'],
    wallpaper:['Background',[...(document.documentElement.hasAttribute('data-workspace')?['Alpenglow']:[]),'Valley','Dusk','Graphite']],
    get experience(){
      const position=s.experience==='Familiar'?'Center':s.experience==='Modern'?'Left':s.customMenu
      return ['Interface',['Modern','Familiar','Custom'],'Game menu · '+esc(position)]
    },
    crosshair:['Crosshair',true], coords:['Coordinates',false],
    fps:['FPS counter',true], keystrokes:['Keystrokes',true],
    shader:['Shader pack',['Kestrel','Lightweight','Workshop'],'Each pack defines its own video options.'],
    resolution:['Resolution',['Native','2560 × 1440','1920 × 1080','1280 × 720']],
    fullscreen:['Fullscreen',false],
    gpu:['Graphics device',['Automatic','Dedicated GPU','Integrated GPU']],
    fov:['Field of view',90,'Wider angles show more at the edges.',30,110,'°'],
    cap:['Frame limit',144,'Limit rendering to reduce power use.',30,500,' fps'],
    distance:['Render distance',16,'Higher distances increase memory use.',2,40,' chunks'],
    brightness:['Brightness',100,'',0,150,'%'],
    aa:['Anti-aliasing',['FXAA','Temporal','Off']],
    particles:['Particles',true], shadows:['Shadows',true],
    softness:['Shadow softness',35,'',0,100,'%'],
    adaptive:['Adaptive quality',false,'Adjust detail to stay near your target frame rate.'],
    target:['Target frame rate',120,'',30,360,' fps'],
    sensitivity:['Mouse sensitivity',65,'',0,200,'%'],
    invert:['Invert vertical axis',false], sprint:['Sprint mode',['Hold','Toggle']],
    volume:['Master volume',80,'',0,100,'%'], music:['Music',30,'',0,100,'%'],
    effects:['Effects',90,'',0,100,'%'], voice:['Narration',80,'',0,100,'%'],
    mute:['Mute in background',false], output:['Output device',['System default','Headphones','Speakers']],
    packStyle:['Interface artwork',['Theme','Resource packs'],'Missing or incompatible panels fall back to the theme.'],
    serverPacks:['Server resource packs',['Ask every time','Decline'],'Review size and origin before accepting.']
  }
  const defaults = () => {
    for(const [id,[,value]] of Object.entries(inputs)) {
      if(!['fps','keystrokes'].includes(id)) s[id] ??= Array.isArray(value) ? value[0] : value
    }
    s.bindings ??= {...bindings}
    s.preset = presetForValues()
    s.packOrder ??= ['Cloudline','Field notes']
    s.workshop ??= ['resolution','brightness','shadows']
    s.paint ??= {...basePaint}
  }
  const button = (op,label,style='',attrs='') =>
    `<button data-settings="${op}" class="${style}" ${attrs}>${label}</button>`
  const route = (key,label,style='') => button('go-'+key,label,style)
  const group = (title,html,aside='') => `<section><div class="ks-head"><h2>${title}</h2>${aside}</div>
    <div class="ks-list">${html}</div></section>`
  const row = (name,control,desc='') => `<div class="ks-row"><div>${name}${desc ? `<p>${desc}</p>` : ''}</div>${control}</div>`
  const mixer = ['volume','music','effects','voice']
  const fieldArt = {
    launchBehavior:'M3 5h18v13H3zM3 9h18M14 12v9m-3-3 3 3 3-3',
    compact:'M3 4h18v16H3zM9 4v16M5.5 8h1M5.5 12h1M5.5 16h1M12 8h6M12 12h4',
    motion:'M3 8h5M2 12h4M3 16h5M13 5l8 7-8 7M9 5l8 7-8 7',
    crosshair:'M12 2v5m0 10v5M2 12h5m10 0h5M12 4a8 8 0 1 1 0 16 8 8 0 0 1 0-16M12 12h.1',
    coords:'M12 21s7-7 7-12a7 7 0 1 0-14 0c0 5 7 12 7 12ZM12 6a3 3 0 1 0 0 6 3 3 0 1 0 0-6',
    fps:'M3 18V8m5 10V4m5 14v-8m5 8V6M2 21h20',
    keystrokes:'M2 6h20v13H2zM6 10h.2m3.8 0h.2m3.8 0h.2m3.8 0h.2M7 15h10',
    output:'M3 16v-4a9 9 0 0 1 18 0v4M3 13h4v7H5a2 2 0 0 1-2-2zM21 13h-4v7h2a2 2 0 0 0 2-2z',
    volume:'M3 9h4l5-5v16l-5-5H3zM16 9q3 3 0 6m3-9q6 6 0 12',
    effects:'M3 10v4m4-8v12m5-16v20m5-15v10m4-7v4',
    music:'M9 17V6l11-3v12M9 9l11-3M9 17a3 3 0 1 1-6 0 3 3 0 1 1 6 0m11-2a3 3 0 1 1-6 0 3 3 0 1 1 6 0',
    voice:'M3 4h18v13H9l-5 4v-4H3zM7 9h10M7 12h6',
    mute:'M3 9h4l5-5v16l-5-5H3zM16 10l5 5m0-5-5 5'
  }
  const illustrated = (name,id) => fieldArt[id] ?
    `<svg aria-hidden="true" class="ks-symbol" viewBox="0 0 24 24"><path d="${fieldArt[id]}"/></svg>${name}` : name
  const field = id => {
    const [name,value,desc,min,max,unit] = inputs[id]
    const attrs = `id="ks-${id}" data-pref="${id}" aria-label="${name}"`
    const plugin = ['fps','keystrokes'].includes(id)
    const locked = plugin && (s.lockdown || s.removedPlugins?.includes(id))
    const current = plugin ? !locked && !s.disabled.includes(id) :
      id==='compact'&&window.Workspace ? window.Workspace.compactSidebar() : s[id]
    let control
    if(Array.isArray(value)) control = `<select ${attrs}>${value.map(v => `<option ${current===v?'selected':''}>${v}</option>`).join('')}</select>`
    else if(typeof value === 'boolean') control = `<input ${attrs} type="checkbox" role="switch" ${locked?'disabled':''} ${current?'checked':''}>`
    else control = `<div class="ks-range"><input ${attrs} type="range" min="${min}" max="${max}" value="${current}">
      ${mixer.includes(id)?`<label class="ks-percent"><input aria-label="${name} percent" type="number" data-level="${id}" min="0" max="100" value="${current}">%</label>`:`<output for="ks-${id}">${current}${unit}</output>`}</div>`
    return row(`<label for="ks-${id}">${illustrated(name,id)}</label>`,control,locked?(s.lockdown?"Suspended during lockdown.":"Restore this plugin in Plugins."):desc)
  }
  const fields = ids => ids.map(field).join('')
  const segmented = (key,options,value) => `<div class="ks-seg">${options.map((name,i) =>
    button(key+'-'+i,name,'quiet',`aria-pressed="${name===value}"`)).join('')}</div>`
  const simulated = text => tip(text || 'These preferences are saved in the prototype only.')
  function general(){
    return group('Launcher '+simulated('Launcher settings apply to all profiles. Launch behavior is simulated here.'),fields(['launchBehavior','compact','motion']),
      route('themes',icon('palette')+' Appearance','quiet'))+
      group('HUD & quick settings '+simulated('These displays use sample values. Layout edits open in the HUD editor.'),
        fields(['crosshair','coords','fps','keystrokes']),route('hud',icon('layers')+' Edit HUD','primary'))+
      `<div class="ks-jumps">${Object.entries(extras).slice(1).map(([id,[name,img,desc]])=>
        route(id,`${icon(img)}<span>${name}<p>${desc}</p></span>${icon('right')}`)).join('')}</div>`
  }
  function video(){
    const full = s.shader==='Kestrel'
    const descriptions = ['Least detail','Faster, shorter view','Detail and speed','Farthest view']
    return group('Video settings '+simulated('Preset images show sample styles. Frame limits are targets. The display and game stay unchanged.'),
      field('shader')+(full?'':fields(s.shader==='Workshop'?s.workshop:['resolution'])+
        `<p id="ks-saved-summary">Saved for Kestrel · ${presetSummary()}. Switch back to see all controls.</p>`),
      route('author',icon('tools')+' Shader workshop'))+
      (full ? `<div id="ks-preset-summary">${presetSummary()}</div>
        <div class="ks-scene">${Object.entries(presets).map(([name,[range,cap]],i) =>
        button('preset-'+i,`<b>${name}</b><small>${descriptions[i]}</small><small>${range} chunks · ${cap} fps</small>`,'',`aria-pressed="${name===s.preset}"`)).join('')}</div>`+
        group('Display',fields(['resolution','fullscreen','gpu','cap','fov']),'<p role="status" id="ks-display-result"></p>')+
        group('World',fields(['distance','brightness','aa','particles','shadows'])+(s.shadows?field('softness'):''))+
        group('Performance',field('adaptive')+(s.adaptive?field('target')+`<p id="ks-target-hint">${performanceHint()}</p>`:''),route('profiler','Open profiler '+icon('right'),'quiet')) : '')+
      group('Display recovery',row('Restore safe display',button('display','Reset display'),'Return to Kestrel, windowed at 1280 × 720 with automatic GPU selection. Keep your preset, frame limit, view and adaptive settings.'))
  }
  const authorable=['resolution','fullscreen','fov','brightness','aa','particles','distance','shadows','cap']
  function author(){
    return group('Shader workshop '+simulated('This builds a local settings page for the Workshop pack. No GPU code runs.'),
      row('Settings layout',button('activate','Use Workshop pack','primary'),'Add controls and change their order. Edits appear immediately below.')+
      authorable.filter(id=>s.workshop.includes(id)===false).map(id=>choice(id,false)).join(''),
      route('video',icon('back')+' Video'))+
      group('Layout preview',s.workshop.map(id=>choice(id,true)).join('')+fields(s.workshop))
  }
  function choice(id,on){
    const i=s.workshop.indexOf(id)
    const move=(step,name,glyph,disabled)=>button(step+'-'+id,glyph,'',`aria-label="${name} ${inputs[id][0]}" ${disabled?'disabled':''}`)
    return row((on?`${i+1}. `:'')+inputs[id][0],on?`<div class="row">${move('raise','Raise','↑',!i)}${move('lower','Lower','↓',i===s.workshop.length-1)}${move('remove','Remove',icon('x'),s.workshop.length===1)}</div>`:button('add-'+id,icon('plus')+' Add'))
  }
  function controls(){
    return group('Mouse & movement '+simulated(),fields(['sensitivity','invert','sprint']))+
      group('Key bindings',Object.entries(s.bindings).map(([name,key])=>row(name,
        `<div class="row">${key===bindings[name]?'':button('default-'+name,'Restore '+bindings[name],'quiet',`aria-label="Restore ${name} to ${bindings[name]}"`)}
        ${button('bind-'+name,esc(key),'ks-key',`aria-label="Rebind ${name}, ${esc(key)}"`)}</div>`)).join('')+
        row('Quick settings','<kbd>Right Shift</kbd>','Reserved in this preview.'),button('restore','Restore defaults'))
  }
  function audio(){
    return group('Sound '+simulated('Mixer values are saved locally. No sound plays and no device is accessed.'),
      fields(['output','volume','music','effects','voice','mute']))
  }
  function focusPack(action){
    render()
    const control=document.querySelector(`[data-settings="${action}"]`)
    control.focus({preventScroll:true})
    // Keep the order and its heading together. On a shorter display give
    // the moved row precedence if the group is taller than the viewport.
    if(control.closest('section')===document.querySelector('#ks-body section')){
      document.getElementById('main').scrollTop=0
    }
    control.closest('section').scrollIntoView({block:'nearest'})
    control.closest('.ks-row').scrollIntoView({block:'nearest'})
    // Leave a complete search field or dock the toolbar flush with the pane.
    const pane=document.getElementById('main')
    const title=pane.querySelector('.ks-title').getBoundingClientRect()
    const top=pane.getBoundingClientRect().top
    if(title.top<top && title.bottom>top){
      pane.scrollTop+=pane.querySelector('.ks-nav').getBoundingClientRect().top-top
    }
  }
  function resources(){
    const covers=[
      '<circle cx="29" cy="10" r="5" fill="#efe9d8"/><path fill="#a8bdc6" d="M0 24 9 17h10l4 4h12l5 4v15H0Z"/><path fill="#4e626d" d="m0 32 16-6 10 5 14-3v12H0Z"/>',
      '<path fill="#e7dcc5" d="m8 7 24-2v27L8 34Z"/><path fill="none" stroke="#736552" stroke-width="2" d="m13 13 14-1m-14 7 9-1m-9 8 13-1"/><path fill="#867d68" d="M8 7h3v27H8Z"/>',
      '<path fill="#95a699" d="M0 26 14 13l8 8 5-4 13 12v11H0Z"/><path fill="#58716b" d="M0 39 25 6l15 23v11H0Z"/><path fill="#e0e9df" d="M15 19 25 6l9 14-9-6-3 5-2-3Z"/>'
    ]
    const list = enabled => (enabled?s.packOrder:Object.keys(packs).filter(k=>!s.packOrder.includes(k))).map((name,i)=>{
      const id=Object.keys(packs).indexOf(name)
      const move=(dir,label,disabled)=>button(dir+'-'+id,label,'',`aria-label="Move ${name} ${dir}" ${disabled?'disabled':''}`)
      return row(`<span class="ks-pack"><svg aria-hidden="true" viewBox="0 0 40 40">${covers[id]}</svg>${name}</span>`,
        `<div class="row">${enabled?move('up','↑',!i)+move('down','↓',i===s.packOrder.length-1):''}
        ${button('pack-'+id,enabled?'Disable':'Enable','',`aria-label="${enabled?'Disable':'Enable'} ${name}"`)}</div>`,packs[name])
    }).join('')
    return group('Active packs '+simulated('Sample packs only. Higher items override matching assets below.'),list(true)||row('No active packs','Default assets'),'<p>Highest priority first</p>')+
      group('Available',list(false)||row('All packs are active',icon('check')),route('files','Manage files '+icon('right'),'quiet'))+
      group('Artwork & downloads',fields(['packStyle','serverPacks']))
  }


  const basePaint = {fill:'#202934',gradient:'#121821',stroke:'#9fb4d0',width:1,radius:16,opacity:78,blur:9}
  const limits={width:8,radius:40,opacity:100,blur:24}
  const units = key => key==='opacity'?'%':key in limits?'px':''
  const kss = () => `.panel {\n${Object.entries(s.paint).map(([key,v])=>`  ${key}: ${v}${units(key)};`).join('\n')}\n}`
  function parse(text) {
    const block = text.trim().match(/^\.panel\s*\{([^{}]*)\}$/)
    if(!block) throw Error('Use one .panel block with opening and closing braces.')
    const result = {}
    for(const decl of block[1].split(';')){
      if(!decl.trim()) continue
      const [key,v,...more] = decl.split(':').map(token=>token.trim())
      if(!Object.hasOwn(basePaint,key)||more.length||!v) throw Error('Check declaration “'+decl.trim().slice(0,30)+'”.')
      if(key in result) throw Error('Duplicate property '+key+'.')
      if(typeof basePaint[key]==='number'){
        if(!new RegExp('^[0-9]{1,3}'+units(key)+'$').test(v)||parseInt(v)>limits[key]) throw Error(`Use 0–${limits[key]}${units(key)} for ${key}.`)
        result[key]=parseInt(v)
      }else if(/^#[a-f0-9]{6}$/i.test(v)) result[key]=v
      else throw Error('Use a six-digit hex color for '+key+'.')
    }
    for(const key in basePaint) if(!(key in result)) throw Error('Missing property '+key+'.')
    return result
  }
  function paintStyle(){
    const {fill,gradient,stroke,width,radius,opacity,blur}=s.paint
    const alpha = Math.round(2.55*opacity).toString(16).padStart(2,'0')
    return `background:linear-gradient(125deg,${fill}${alpha},${gradient}${alpha});border:${width}px solid ${stroke};border-radius:${radius}px;backdrop-filter:blur(${blur}px)`
  }
  function validationText(){
    try{parse(s.panelDraft??kss());return ''}
    catch(e){return e.message}
  }
  function setupPalette(accent){
    const colors={...window.K.accentColors}
    const manualAccent=s.setupManualAccent??s.manualAccent??(Object.hasOwn(colors,s.accent)?null:s.accent)
    if(manualAccent&&!Object.hasOwn(colors,manualAccent))colors[manualAccent]=window.K.accentName(manualAccent)==='Slate'?'Slate':'Custom color'
    const tabColor=Object.hasOwn(colors,accent)?accent:Object.keys(colors)[0]
    return Object.entries(colors).map(([color,name])=>`
      <button role="radio" data-color="${esc(color)}" aria-label="${name} ${esc(color)}" title="${name} ${esc(color.toUpperCase())}" aria-checked="${accent===color}" tabindex="${tabColor===color?0:-1}" style="background:${esc(color)}">${accent===color?icon('check'):''}</button>`).join('')
  }
  function setSetupHex(field,showError=false){
    const value=field.value.trim().toLowerCase()
    const valid=/^#?[0-9a-f]{6}$/.test(value)
    const error=document.getElementById('setupHexError')
    field.setAttribute('aria-invalid',String(!valid))
    error.hidden=valid||!showError
    if(!valid)return
    const accent=value.startsWith('#')?value:'#'+value
    if(showError)field.value=accent.toUpperCase()
    if(accent===(s.setupAccent??s.accent))return
    s.setupAccent=accent
    if(!Object.hasOwn(window.K.accentColors,accent))s.setupManualAccent=accent
    window.K.applyAccent(accent)
    document.querySelector('.kcolors').innerHTML=window.K.lookAccent(accent)
    document.querySelector('.ksetup-palette').innerHTML=setupPalette(accent)
    document.querySelector('.kpicker input').value=accent
    save()
  }
  function setupAppearance(){
    const {profile,wallpaper,customMenu,customStyle,customMouse,accent}=window.K.previewLook()
    const options=(key,label,items,value,display=x=>x)=>`<label>${label}<select data-pref="${key}"${key==='setupProfile'?' aria-describedby="profileNote"':''}>${items.map(x=>`<option value="${esc(x)}" ${x===value?'selected':''}>${esc(display(x))}</option>`).join('')}</select></label>`
    const drafts=window.K.draftSources()
    const homeLook=window.K.homeLook()
    const active=homeLook&&!s.setupLook
    if(homeLook)drafts.unshift('')
    const mouseLabel=value=>value==='With CPS'?'With click rate':value
    const keys=window.K.hudLayerShown(s.hud.profiles[window.K.hudIndex(profile)],'keystrokes')
    const saved=s.experience==='Custom'&&!homeLook?(s.customSource??'Custom'):null
    const sourceName=x=>!x?s.experience+' (saved)':x===saved?'Custom':window.K.draftLabel(x)
    const editingSaved=saved===window.K.draftSource()
    const copyNote=editingSaved&&saved!=='Custom'?'Custom started from '+saved+'.':'Continue saves this copy as Custom.'
    return `<div class="kstart"><section>
     <header class="spread"><div class="kbrand">${icon('palette')} Appearance</div><button data-action="go:welcome">${icon('back')} ${s.setupFromHome?'Choose another look':'Back to setup'}</button></header>
     <div class="kbody"><div class="kcustom">
     <div class="kedit-title"><h1>Edit look</h1>
     ${drafts.length>1?options('setupSource','Editing',drafts,active?'':window.K.draftSource(),sourceName):''}
     <p>${active?'Menu or HUD edits create a Custom look.':esc(copyNote)}</p></div>
     <div class="kchoices">
      ${options('setupMenu','Menu position',['Left','Center','Right'],customMenu)}
      ${options('setupStyle','Menu style',['Modern','Familiar'],customStyle)}
      ${options('setupProfile','Play profile',Array.from(new Set(['Competitive','Minimal',...s.profiles])),profile)}
      ${options('setupMouse','Mouse buttons',['With CPS','Buttons only','Hidden'],customMouse,mouseLabel)}
     </div>
     <p class="kprofile-note" id="profileNote">This layout ${keys?'shows':'hides'} WASD. Switch back here.</p>
     <fieldset class="kshared"><legend>Shared across all looks and profiles</legend>
     <div class="kcolor-group">
      <div class="kcolor-heading"><span>Accent color</span><label>Hex <input id="setupHex" aria-label="Accent hex color" aria-errormessage="setupHexError" value="${esc(accent.toUpperCase())}" maxlength="32" autocomplete="off" autocapitalize="off" spellcheck="false"></label></div>
      <p id="setupHexError" class="khex-error" role="status" hidden>Enter six hex digits, such as #93C5FD.</p>
      <div class="row">
       <div class="ksetup-palette" role="radiogroup" aria-label="Preset colors">${setupPalette(accent)}</div>
       <label class="kpicker" title="Choose another color">${icon('palette')}<input type="color" data-pref="setupAccent" aria-label="Choose accent visually" value="${esc(accent)}"></label>
      </div>
     </div>
     ${options('setupWallpaper','Background · Home and game menu only',inputs.wallpaper[1],wallpaper)}
     </fieldset>
     </div><div class="kexample" aria-live="polite">${window.K.lookPreview()}</div></div>
     <footer class="spread keditor-footer"><div class="kfinish"><button data-action="finish" class="primary">Continue to Home ${icon('arrow')}</button></div></footer>
    </section></div>`
  }
  const paintLabels = {fill:'Gradient start',gradient:'Gradient end',stroke:'Stroke color',
    width:'Stroke width',radius:'Corners',opacity:'Fill opacity',blur:'Glass blur'}
  function colorFields(key,name,value,lock=''){
    const accent=key==='accent'
    return `<div class="ks-color">
      <input type="color" aria-label="${name}" ${accent?'data-pref="accent"':'data-paint="'+key+'"'} value="${esc(value)}" ${lock}>
      <input id="ks-${key}-hex" aria-label="${accent?'Accent':name} hex" data-hex="${key}"
        type="text" autocomplete="off" spellcheck="false" aria-describedby="ks-${key}-hint" value="${esc(value.toUpperCase())}" ${lock}>
      <small id="ks-${key}-hint" hidden>Use six digits, like #83DBAA.</small>
    </div>`
  }
  function visualFields(invalid){
    const lock=invalid?'disabled':''
    return Object.entries(paintLabels).map(([key,name])=>{
      const value=s.paint[key]
      return row(name,typeof value==='string'?colorFields(key,name,value,lock):
        `<div class="ks-range"><input aria-label="${name}" data-paint="${key}" type="range" max="${limits[key]}" value="${value}" ${lock}><output>${value}${units(key)}</output></div>`)
    }).join('')
  }
  function panelMessage(issue){
    if(!issue){
      if(!s.textEdit)return 'Panel styles affect this sample only.'
      return textEdit?.code===find('code')?'Valid KSS · Tab to keep this as the fallback.':'Valid KSS · Sample only'
    }
    const key=Object.keys(paintLabels).find(name=>issue.includes(name))
    const retained=key?' · '+paintLabels[key]+' '+s.paint[key]+units(key):''
    return issue+' Panel before this edit'+retained+'.'
  }
  function themes(){
    const issue=validationText()
    return `<div class="ks-paint">
      <aside id="ks-preview">
        <h2>Theme studio</h2>
        <div class="ks-sample${window.Workspace?' ws-hero':''}" data-wallpaper="${esc(s.wallpaper)}">
          <div id="ks-swatch" style="${paintStyle()}"><b>${icon('layers')} Layers</b><div>${icon('eye')} FPS counter</div><div>${icon('eye')} Keystrokes</div></div>
        </div>
        <p id="ks-error" role="status" ${issue?'class="danger"':''}>${esc(panelMessage(issue))}</p>
        <div class="ks-draft" ${issue?'':'hidden'}>${button('discard','Discard draft','quiet')}</div>
      </aside>
      <div class="ks-editor">
        <div class="ks-head"><h2>Interface</h2>${route('hud','Edit HUD '+icon('right'),'quiet')}</div>
        <p>All profiles share the accent and background on Home and the game menu.</p>
        <div class="ks-list">
          ${row('Accent color',colorFields('accent','Accent color',s.accent))}
          ${fields(['wallpaper','experience'])}
        </div>
        <section id="ks-panel">
          <div class="ks-head"><h2>Panel style</h2>${segmented('edit',['Visual','KSS'],s.textEdit?'KSS':'Visual')}</div>
          ${s.textEdit?`<textarea id="ks-code" aria-label="Panel KSS" aria-describedby="ks-error" aria-invalid="${!!issue}" maxlength="1500" spellcheck="false">${esc(s.panelDraft??kss())}</textarea>`:
            `${issue?'<p>Fix the KSS or discard the draft to use these controls.</p>':''}<div class="ks-list">${visualFields(issue)}</div>`}
          <div class="actions">${button('undo','Undo reset','quiet',s.panelUndo?'':'hidden')}${button('reset','Reset panel')}</div>
        </section>
      </div>
    </div>`
  }
  const samples = [[6,6,5,6,7,6,6,6,7,10,7,6,6,8,6,5,6,7,6,6,7,6,5,6,6,6,6,7,6,6,7,6],
    [7,8,7,8,9,8,8,11,9,8,9,8,8,7,10,9,8,14,9,8,9,8,9,10,9,8,8,9,8,7,9,8]]
  function profiler(){
    const frames=samples[s.traceIndex||0]
    const average=frames.reduce((a,b)=>a+b)/frames.length
    return group('Profiler '+tip('Illustrative samples only. No hardware measurements or comparisons.'),
      `<div class="ks-chart"><p>Sample trace · 32 frames</p><strong>${average.toFixed(2)} ms</strong> average
      <div aria-label="Frame times in milliseconds">${frames.map(ms=>`<i title="${ms} ms" style="height:${6*ms}%"></i>`).join('')}</div></div>`+
      row('Slowest frame',Math.max(...frames)+' ms','Lower shadow quality to reduce rendering work.')+
      (s.devTrace?row('CPU / GPU',s.traceIndex?'4.6 / 8.2 ms':'3.8 / 5.9 ms')+row('Draw calls',s.traceIndex?'482':'327')+
      row('Geometry',s.traceIndex?'1.8 M triangles':'1.2 M triangles')+row('Memory','1.4 GB RAM · 880 MB VRAM')+row('Shadow pass','1.9 ms'):''),
      segmented('trace',['Summary','Developer'],s.devTrace?'Developer':'Summary'))+
      group('Sample history',row('Scenario',segmented('scenario',['Still','Traversal'],s.traceIndex?'Traversal':'Still'))+
        row('Save sample data',button('export',icon('download')+' Export JSON')),route('video','Video settings '+icon('right'),'quiet'))
  }
  const pages = {settings:general, video, themes, packs:resources, controls, audio, profiler, author}
  const terms = {settings:'launcher compact motion crosshair coordinates fps keystrokes quick after launch minimize close stay open',video:'shader graphics gpu display device shadows softness particles brightness field of view fov frame rate cap limit target resolution fullscreen full screen render distance anti-aliasing performance adaptive quality recovery potato competitive balanced cinematic',controls:'mouse movement sensitivity key bindings keybinds keyboard invert vertical axis sprint mode '+Object.keys(bindings).join(' '),audio:'output headphones speakers volume master music sound mute background narration effects device',themes:'interface style accent wallpaper background colors panel gradient glass blur stroke width kss theme opacity fill radius corners',packs:'artwork server textures packs downloads',profiler:'benchmark performance frame times cpu memory gpu developer history',author:'shader workshop layout editor'}
  const targets = {
    settings:['launchBehavior','compact','motion','crosshair','coords','fps','keystrokes'],
    audio:['output',...mixer,'mute'], packs:['packStyle','serverPacks'],
    controls:['sensitivity','invert','sprint']
  }
  function settingMatches(query){
    const videoFields=s.shader==='Kestrel'?
      ['resolution','fullscreen','gpu','cap','fov','distance','brightness','aa','particles','shadows',...(s.shadows?['softness']:[]),'adaptive',...(s.adaptive?['target']:[])]:
      s.shader==='Workshop'?s.workshop:['resolution']
    const term=query.trim().toLowerCase()
    return Object.entries(targets).flatMap(([id,keys])=>keys.map(key=>[id,key,inputs[key][0]]))
      .concat(['shader',...videoFields].map(key=>['video',key,inputs[key][0]]))
      .concat([['themes','code','Panel KSS']])
      .concat(!s.adaptive&&s.shader==='Kestrel'&&'target frame rate'.includes(term)?[['video','adaptive','Target frame rate · Turn on adaptive quality']]:[])
      .concat(Object.keys(bindings).map(name=>['controls',name,name]))
      .filter(([,key,label])=>label.toLowerCase().includes(term)||(key==='fov'&&term==='fov'))
      .sort((a,b)=>a[2].length-b[2].length)
  }
  function revealSetting(page,key){
    if(page==='themes'&&key==='code')s.textEdit=true
    go(page,!!find('search'))
    const target=find(key)||document.querySelector(`[data-settings="bind-${key}"]`)
    if(target?.disabled)target.closest('.ks-row').tabIndex=-1
    const focus=target?.disabled?target.closest('.ks-row'):target
    if(!focus)return
    focus.focus({preventScroll:true})
    // Keep the full heading for early matches. Center only the rows that
    // need scrolling, including when searching again on the same page.
    const pane=document.getElementById('main')
    pane.scrollTop=0
    const row=focus.closest('.ks-row')||focus
    if(row.getBoundingClientRect().bottom>pane.getBoundingClientRect().bottom-12){
      focus.scrollIntoView({block:'center'})
    }
  }
  window.K.settingCommands=query=>{
    if(/^\s*(panel\s+)?kss\s*$/i.test(query))
      return [['setting-code','Panel KSS','sliders','',()=>revealSetting('themes','code')]]
    if(!find('search')||!query.trim())return []
    return settingMatches(query).map(([page,key,label])=>
      ['setting-'+key,label,'sliders',key==='fov'?'fov':'',()=>revealSetting(page,key)])
  }
  function matches(query){
    const index = {...tabs,author:'Shader workshop',...Object.fromEntries(Object.entries(extras).map(([id,[name]])=>[id,name]))}
    const direct = settingMatches(query)
      .map(([id,key,label])=>button('find-'+id+'-'+key,`<span>${label}<p>${tabs[id]}</p></span>${icon('right')}`)).join('')
    const categories = Object.entries(index).filter(([id,name])=>{
      const words=(name+' '+(terms[id]||extras[id]?.[2]||'')).toLowerCase()
      return query.toLowerCase().split(/\s+/).every(w=>words.includes(w))
    }).map(([id,name])=>route(id,name+icon('right'))).join('')
    return direct+categories||'<p role="status">No matching settings. Try “video” or “audio”.</p>'
  }
  const categoryKeys = Object.keys(tabs)
  function categories(id){
    const current = id==='author'?'video':id
    const controls = categoryKeys.map((key,index)=>{
      const number = index+1
      const label = tabs[key]+' <kbd aria-hidden="true">'+number+'</kbd>'
      const state = key===current?'aria-current="page"':'tabindex="-1"'
      return button('go-'+key,label,'quiet',state+' aria-keyshortcuts="Alt+'+number+'"')
    })
    return `<div class="ks-nav" role="toolbar" aria-label="Settings categories">
      ${controls.join('')}<span class="ks-hint">Alt + 1–7</span></div>`
  }
  function openCategory(key){
    go(key,true)
    document.querySelector('.ks-nav [aria-current]')?.focus()
  }
  for(const [id,page] of Object.entries(pages)) views[id]=()=>{
    defaults()
    if(id==='themes'&&window.K.inSetup())return setupAppearance()
    return `<div class="page ks"><div class="ks-title"><div class="row">${button('back',icon('back'),'quiet square','aria-label="Back"')}<h1>Settings</h1></div>
      <input id="ks-search" type="search" placeholder="Find a setting" aria-label="Find a setting"></div>
      <div id="ks-results" hidden></div>
      <div id="ks-body">${categories(id)}
      ${Object.hasOwn(targets,id)||id==='video'?'<p class="ks-scope">Shared across all profiles in this preview</p>':''}
      ${page()}</div></div>`
  }
  const find=id=>document.getElementById('ks-'+id)
  function error(text){
    find('error').textContent=panelMessage(text)
    find('error').classList.toggle('danger',!!text)
    find('preview').querySelector('.ks-draft').hidden=!text
    find('code').setAttribute('aria-invalid',String(Boolean(text)))
  }
  // Replacing 86 with 101 temporarily produces valid prefixes 1 and 10.
  // Keep the panel from before this contiguous edit if parsing later fails.
  let textEdit
  document.addEventListener('beforeinput',e=>{
    const code=e.target
    if(code!==find('code'))return
    const typing=['insertText','deleteContentBackward','deleteContentForward'].includes(e.inputType)
    if(textEdit?.code!==code||code.selectionStart!==textEdit.end||
       code.selectionStart!==code.selectionEnd||!typing){
      textEdit={code,paint:s.paint}
    }
  })
  function panelChanged(){
    delete s.panelUndo
    document.querySelector('#ks-panel [data-settings=undo]').hidden=true
  }
  function themeColor(field,key){
    const value=field.value.trim()
    const valid=/^#?[a-f\d]{6}$/i.test(value)
    const text=find(key+'-hex')
    text.setAttribute('aria-invalid',String(!valid))
    find(key+'-hint').hidden=valid
    if(!valid)return
    const hex='#'+value.replace('#','').toLowerCase()
    if(field===text)field.previousElementSibling.value=hex
    else text.value=hex.toUpperCase()
    if(key==='accent'){
      s.accent=hex
      s.manualAccent=hex
      window.K.applyAccent(hex)
    }else{
      s.paint[key]=hex
      s.panelDraft=null
      panelChanged()
    }
  }
  // The OS picker extends past the right edge of a compact launcher.
  // Keep arbitrary hex entry and offer a short in-pane palette there.
  const quickColors={Mint:'#83dbaa',Sky:'#84bedb',Rose:'#ed9aaf',Sand:'#e6c690',Snow:'#f5f5f5',Ink:'#202020'}
  document.addEventListener('click',e=>{
    const field=e.target.closest('.ks-color')
    const swatch=e.target.closest('.ks-color input[type=color]')
    const choice=e.target.closest('[data-quick-color]')
    const open=document.querySelector('.ks-quick-colors')
    const toggling=open?.parentElement===field
    open?.remove()
    if(choice){
      const hex=field.querySelector('[data-hex]')
      hex.value=choice.dataset.quickColor
      themeColor(hex,hex.dataset.hex)
      find('swatch').style.cssText=paintStyle()
      save()
      hex.focus()
    }else if(swatch&&matchMedia('(max-width:860px)').matches){
      e.preventDefault()
      if(toggling)return
      const group=document.createElement('div')
      group.className='ks-quick-colors'
      group.setAttribute('role','group')
      group.setAttribute('aria-label','Quick colors')
      group.innerHTML=Object.entries(quickColors).map(([name,hex])=>
        `<button aria-label="${name}" title="${name}" data-quick-color="${hex}" style="background:${hex}"></button>`).join('')
      field.append(group)
      group.firstElementChild.focus({preventScroll:true})
      group.scrollIntoView({block:'nearest'})
    }
  })
  function refresh(restore){
    const focus = document.activeElement
    const selector = focus.id ? '#'+focus.id : focus.dataset.color?`[data-color="${focus.dataset.color}"]`:focus.dataset.pref?`[data-pref="${focus.dataset.pref}"]`:`[data-settings="${focus.dataset.settings}"]`
    render()
    const target = document.querySelector(restore||selector)
    target?.focus({preventScroll:true})
    if(restore)target?.scrollIntoView({block:'nearest'})

  }
  document.addEventListener('input',e=>{
    const el=e.target, {pref,paint}=el.dataset
    if(el.id==='setupHex')return setSetupHex(el)
    if(el===find('search')){
      const q=el.value.trim()
      find('results').hidden=!q
      find('body').hidden=!!q
      find('results').innerHTML=q?matches(q):''
      return
    }
    if(el===find('code')){
      panelChanged()
      s.panelDraft=el.value
      try{s.paint=parse(el.value);error()}catch(e){
        if(textEdit?.code===el)s.paint=textEdit.paint
        error(e.message)
      }
      if(textEdit?.code===el)textEdit.end=el.selectionEnd
    }else if(el.dataset.hex||((paint||pref==='accent')&&el.type==='color')){
      themeColor(el,el.dataset.hex||paint||pref)
    }else if(paint){
      panelChanged()
      s.paint[paint]=Number(el.value)
      s.panelDraft=null
      el.nextElementSibling.textContent=el.value+units(paint)
    }else if(pref && el.type==='range'){
      s[pref]=Number(el.value)
      if(mixer.includes(pref))el.nextElementSibling.querySelector('input').value=el.value
      else el.nextElementSibling.textContent=el.value+inputs[pref][5]
      if(tuned.includes(pref)){
        s.preset=presetForValues()
        if(find('preset-summary'))find('preset-summary').textContent=presetSummary()
        document.querySelectorAll('.ks-scene button').forEach((button,i)=>
          button.setAttribute('aria-pressed',Object.keys(presets)[i]===s.preset))
      }
      if(find('target-hint'))find('target-hint').textContent=performanceHint()
    }else return
    if(find('swatch'))find('swatch').style.cssText=paintStyle()
    save()
  })
  document.addEventListener('change',e=>{
    const el=e.target,key=el.dataset.pref
    if(el.dataset.level){
      const id=el.dataset.level
      if(!el.value||!el.validity.valid){
        el.value=s[id]
        toast('Enter a whole percentage from 0 to 100.')
        return
      }
      find(id).value=el.value
      s[id]=el.valueAsNumber
      save()
      return
    }
    if(!key)return
    if(['fps','keystrokes'].includes(key)) s.disabled=el.checked?s.disabled.filter(x=>x!==key):[...s.disabled,key]
    else if(key==='compact'&&window.Workspace)window.Workspace.setCompactSidebar(el.checked)
    else if(key==='setupSource'||window.K.draftKeys.includes(key))window.K.updateDraft(key,el.value)
    else if(el.type!=='range')s[key]=el.type==='checkbox'?el.checked:el.value
    if(key==='setupAccent')s.setupManualAccent=el.value
    refresh()
  })
  document.addEventListener('focusout',e=>{
    if(e.target===textEdit?.code){
      textEdit=null
      if(e.target===find('code')&&e.target.getAttribute('aria-invalid')==='false')error()
    }
    if(e.target.id==='setupHex'&&e.target.isConnected)setSetupHex(e.target,true)
  })
  // Capturing Alt as a binding can close its dialog before the digit arrives.
  let altFromDialog=false
  document.addEventListener('keydown',e=>{
    if(e.target.matches('.ks-paint input[type=range]')&&(e.ctrlKey||e.metaKey)&&/^[zy]$/i.test(e.key)){
      e.preventDefault()
      return
    }
    if(e.key==='Escape'&&document.querySelector('.ks-quick-colors')){
      e.preventDefault()
      e.stopImmediatePropagation()
      const group=document.querySelector('.ks-quick-colors')
      group.parentElement.querySelector('input').focus()
      group.remove()
      return
    }
    if(e.key==='Alt'&&!e.repeat)altFromDialog=!!document.querySelector('dialog[open]')
    const bar=document.querySelector('#ks-body:not([hidden]) .ks-nav')
    if(bar&&!e.isComposing&&!e.defaultPrevented&&!e.ctrlKey&&!e.metaKey&&!e.shiftKey&&
       !document.querySelector('dialog[open]')){
      if(e.altKey&&!altFromDialog&&/^Digit[1-7]$/.test(e.code)&&!e.target.matches('textarea,[contenteditable]')){
        e.preventDefault()
        if(!e.repeat)openCategory(categoryKeys[Number(e.code.slice(-1))-1])
        return
      }
      if(!e.altKey&&bar.contains(e.target)){
        const items=[...bar.querySelectorAll('button')]
        const index=items.indexOf(e.target)
        const next={ArrowLeft:index-1,ArrowRight:index+1,Home:0,End:items.length-1}[e.key]
        if(next!=null){
          e.preventDefault()
          const target=items[(next+items.length)%items.length]
          for(const item of items)item.tabIndex=item===target?0:-1
          target.focus()
          return
        }
      }
    }
    if(e.target.dataset.level&&e.key==='Enter'){
      e.preventDefault()
      find(e.target.dataset.level).focus()
      return
    }
    if(e.target.id==='setupHex'&&e.key==='Enter'){
      e.preventDefault()
      setSetupHex(e.target,true)
      return
    }
    const search=find('search')
    if(e.key==='Escape'&&search?.value&&(e.target===search||find('results').contains(e.target))){
      e.preventDefault()
      e.stopImmediatePropagation()
      search.value=''
      find('results').hidden=true
      find('body').hidden=false
      search.focus()
      return
    }
    if(e.target===search){
      if(e.key==='Enter'&&!find('results').hidden){
        e.preventDefault()
        find('results').querySelector('button')?.click()
      }
    }
    const capture=find('capture')
    if(!capture||e.target!==capture||e.key==='Escape'||e.key==='Tab')return
    e.stopImmediatePropagation()
    e.preventDefault()
    if(e.code==='ShiftRight'){find('swap').innerHTML='';capture.textContent='Right Shift is reserved. Try another key.';return}
    const key=e.key===' '?'Space':e.key==='Control'?'Ctrl':e.key.length===1?e.key.toUpperCase():e.key
    const target=capture.dataset.binding
    const conflict=Object.keys(bindings).find(name=>s.bindings[name]===key&&name!==target)
    if(conflict){
      capture.hidden=true
      find('swap').innerHTML=`<p role="status">${esc(key)} is assigned to ${esc(conflict)}. Swapping gives ${esc(conflict)} the ${esc(s.bindings[target])} key. No changes yet.</p>
        <div class="actions">${button('cancel','Cancel','quiet')}${button('retry','Try another key')}${button('swap-'+target+'-'+conflict,'Swap bindings','primary')}</div>`
      find('swap').querySelector('[data-settings=retry]').focus()
    }else{
      s.bindings[target]=key
      close()
      refresh()
      toast(target+' bound to '+key)
    }
  },true)


  function reorder(list,i,step){
    const j=i+step
    if(j>=0&&j<list.length)[list[i],list[j]]=[list[j],list[i]]
  }
  document.addEventListener('click',e=>{
    const swatch=e.target.closest('[data-color]')
    if(swatch){s.setupAccent=swatch.dataset.color;refresh();return}
    const el=e.target.closest('[data-settings]')
    if(!el)return
    const [op,key,other]=el.dataset.settings.split('-')
    const pack=Object.keys(packs)[key]
    switch(op){
      case 'find':return revealSetting(key,other)
      case 'go': return Object.hasOwn(pages,key)?openCategory(key):go(key)
      case 'back': return back()
      case 'preset':
        s.preset=Object.keys(presets)[key]
        tuned.forEach((id,i)=>s[id]=presets[s.preset][i])
        break
      case 'activate': s.shader='Workshop';return go('video',true)
      case 'add': s.workshop.push(key);break
      case 'remove': s.workshop=s.workshop.filter(id=>id!==key);break
      case 'raise': case 'lower':reorder(s.workshop,s.workshop.indexOf(key),op==='raise'?-1:1);break
      case 'display':
        Object.assign(s,{shader:'Kestrel',fullscreen:false,resolution:'1280 × 720',gpu:'Automatic'})
        refresh('#ks-resolution')
        find('display-result').textContent='Windowed · 1280 × 720 · Automatic GPU'
        find('resolution').scrollIntoView({block:'center'})
        return
      case 'bind':
        modal('Rebind '+key,`<div class="ks"><div tabindex="0" autofocus id="ks-capture" data-binding="${key}">Press a key · Esc cancels</div>
          <div id="ks-swap"></div></div>`)
        find('capture').focus()
        return
      case 'retry':
        find('swap').replaceChildren()
        find('capture').hidden=false
        find('capture').focus()
        return
      case 'swap':
        [s.bindings[key],s.bindings[other]]=[s.bindings[other],s.bindings[key]]
        close()
        toast(key+' and '+other+' swapped.')
        return refresh(`[data-settings="bind-${key}"]`)
      case 'default':{
        const conflict=Object.keys(bindings).find(name=>s.bindings[name]===bindings[key])
        if(conflict)return modal('Restore '+key+'?',`<p>${bindings[key]} is in use by ${conflict}. Swapping gives ${conflict} the key ${esc(s.bindings[key])}.</p>
          <div class="actions">${button('cancel','Cancel')}${button('swap-'+key+'-'+conflict,'Swap bindings','primary')}</div>`)
        s.bindings[key]=bindings[key]
        toast(key+' restored to '+bindings[key])
        return refresh(`[data-settings="bind-${key}"]`)
      }
      case 'restore':
        return modal('Restore all key bindings?',`<p>Replace custom keys with the original bindings.</p><div class="actions">${button('cancel','Cancel')}${button('confirm','Restore','primary')}</div>`)
      case 'cancel':return close()
      case 'confirm': s.bindings={...bindings};close();toast('All key bindings restored.');break
      case 'pack':{
        const disable=s.packOrder.includes(pack)
        s.packOrder=disable?s.packOrder.filter(name=>name!==pack):[...s.packOrder,pack]
        toast(disable?pack+' disabled':pack+' enabled at priority '+s.packOrder.length+' of '+s.packOrder.length)
        return focusPack('pack-'+key)
      }
      case 'up':case 'down':{
        reorder(s.packOrder,s.packOrder.indexOf(pack),op==='up'?-1:1)
        const i=s.packOrder.indexOf(pack)
        const dir=i===0?'down':i===s.packOrder.length-1?'up':op
        toast(pack+' moved to priority '+(i+1)+' of '+s.packOrder.length)
        return focusPack(dir+'-'+key)
      }
      case 'trace':s.devTrace=key==='1';break
      case 'scenario':s.traceIndex=Number(key);break
      case 'export':{
        const a=document.createElement('a')
        a.download='sample-frames.json'
        a.href=URL.createObjectURL(new Blob([JSON.stringify({simulated:true,frameTimesMs:samples[s.traceIndex||0]})],{type:'application/json'}))
        a.click()
        setTimeout(()=>URL.revokeObjectURL(a.href),1000)
        return
      }
      case 'edit':
        s.textEdit=key==='1'
        refresh('[data-settings="edit-'+key+'"]')
        find('panel').scrollIntoView({block:'start'})
        return
      case 'discard':
        s.panelDraft=null
        return refresh(s.textEdit?'#ks-code':'[data-paint=fill]')
      case 'reset':
        s.panelUndo??={paint:s.paint,draft:s.panelDraft}
        s.paint={...basePaint}
        s.panelDraft=null
        return refresh('[data-settings=undo]')
      case 'undo':
        s.paint=s.panelUndo.paint
        s.panelDraft=s.panelUndo.draft
        delete s.panelUndo
        return refresh('[data-settings=reset]')
      default:return
    }
    refresh()
  })
})()
