(() => {
  const {views,s,go,back,save,esc,tip,icon,toast,modal,close} = window.K;
  const button = (action,label,glyph,style='',attrs='') =>
    `<button type="button" class="${style}" data-play="${action}" ${attrs}>${glyph ? icon(glyph) : ''}${label}</button>`;
  const blocked = key => s.lockdown ? 'Suspended' : (s.removedPlugins || []).includes(key) ? 'Removed' : '';
  const account = () => blocked('accounts') || s.disabled.includes('accounts') ? '' :
    button('accounts',esc(s.account ? 'Player · '+s.account : 'Add account'),'user','p-account','title="Switch player"');
  const panel = (body,style='') => `<div class="play"><section class="p-panel ${style}">${body}</section></div>`;
  const heading = (name,hint) => `<div class="row">${button('back','','back','square quiet','aria-label="Back"')}<h1>${name}</h1>${tip(hint)}</div>`;
  const shortcuts=()=>[
    ...(s.firstMenu==='servers'?[['servers','Multiplayer','grid'],['worlds','Singleplayer','world']]:[['worlds','Singleplayer','world'],['servers','Multiplayer','grid']]),
    ['settings','Settings','settings']
  ]
  const titleStyle=(look,background,customMenu=s.customMenu,customStyle=s.customStyle)=>{
    const position=look==='Familiar'?'Center':look==='Modern'?'Left':customMenu
    const style=look==='Custom'?customStyle:look
    return [style==='Familiar'?'p-classic':'',position==='Center'?'p-center':position==='Right'?'p-right':'',background==='Dusk'?'p-dusk':background==='Graphite'?'p-dark':background==='Alpenglow'?'p-alpenglow':''].join(' ')
  }
  const menuItem = (action,label,glyph) => button(action,`<span>${label}</span>${icon('right')}`,glyph,'p-menu');
  let returnFocus=''
  views.title = () => {
    const resume=returnFocus
    returnFocus=''
    if(window.Workspace && (!resume || resume==='home')){
      queueMicrotask(()=>{
        if(document.activeElement.id!=='pickProfile')document.querySelector('.p-intro .p-menu')?.focus({preventScroll:true})
      })
    }else if(resume)queueMicrotask(()=>document.querySelector('.p-intro [data-play="'+resume+'"]')?.focus())
    return `<div class="play p-title ${titleStyle(s.experience,s.wallpaper)}">
    <div class="p-intro">
      ${window.Workspace?`<div class="p-profile">1.8.9 <label>Play profile
        <select id="pickProfile" aria-label="Play profile">${s.profiles.map(name=>`<option ${name===s.profile?'selected':''}>${esc(name)}</option>`).join('')}</select>
      </label></div>`:`<div class="p-caption">1.8.9 &nbsp; / &nbsp; <button class="p-pick" data-play="profiles">${esc(s.profile)} ${icon("down")}</button></div>`}
      <h1>Kestrel</h1>
      ${shortcuts().map(args=>menuItem(...args)).join('')}
      <div class="p-line"></div>
      ${account()}
      ${button('home','Back to launcher','back','quiet')}
      <div class="p-note">Offline preview ${button('design','Customize menu','sliders','quiet')}</div>
    </div>
  </div>`;}

  const filters={worlds:'',servers:''},starOnly={worlds:false,servers:false}
  window.K.clearServerFilters=()=>{
    filters.servers=''
    starOnly.servers=false
  }
  const cleanName=value=>value.normalize('NFC').trim().replace(/\s+/gu,' ')
  const matchKey=value=>cleanName(value.replace(/[\p{Default_Ignorable_Code_Point}\p{Cf}\u2800]/gu,'')).toLowerCase()
  // Preview identity only. Compare names locally without resolving a host.
  function serverDestination(address){
    const [host,port='25565',extra]=address.split(':')
    const labels=host.replace(/\.$/,'').split('.')
    if(address.includes('/')||labels.some(label=>!/^[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?$/i.test(label)))
      return {error:'Enter a host like play.example. Use letters, numbers and internal hyphens, without spaces or a URL.'}
    if(extra!==undefined||!/^[1-9]\d{0,4}$/.test(port)||Number(port)>65535)
      return {error:'Use a port from 1 to 65535 without leading zeros, or omit it for 25565.'}
    return {key:labels.join('.').toLowerCase()+':'+port}
  }
  function filterRows(){
    const panel=document.querySelector('.p-library')
    if(!panel)return
    const items=panel.querySelectorAll('[data-p-match]')
    const list=s.route==='servers'?s.servers:s.worlds, favorites=starOnly[s.route]
    const query=matchKey(filters[s.route])
    items.forEach(row=>row.hidden=!matchKey(row.dataset.pMatch).includes(query)||(favorites&&!list[row.dataset.pIndex].favorite))
    const empty=panel.querySelector('.p-empty')
    empty.hidden=[...items].some(row=>!row.hidden)
    if(!empty.hidden){
      empty.textContent=!list.length ? 'No '+s.route+' yet.'
        : favorites ? (query ? 'No favorites match your search.' : 'No favorites yet. Use the star to add one.')
        : 'No matches. Try a shorter search.'
    }
    panel.querySelector('.p-clear').hidden=!favorites&&!filters[s.route]
  }
  function focusRow(index,control='.p-enter'){
    const rows=[...document.querySelectorAll('.p-library .p-item:not([hidden])')]
    const row=rows.find(r=>Number(r.dataset.pIndex)>=index) || rows.at(-1)
    const fallback=document.querySelector('.p-library .p-clear:not([hidden])') || document.querySelector('.p-library [data-play=new]')
    const next=row?.querySelector(control) || fallback
    next?.focus()
  }
  function library(multi) {
    queueMicrotask(filterRows)
    const items = multi ? s.servers : s.worlds;
    const name = multi ? 'server' : 'world';
    const info = multi ? 'Sample servers only. Joining opens an offline scene. No address is contacted.' :
      'World names and options stay in this prototype. Play opens a still scene.';
    return panel(`
      ${heading(multi ? 'Multiplayer' : 'Singleplayer',info)}
      <div class="p-tools">
        <input type="search" data-p-find value="${esc(filters[s.route])}" aria-label="Search ${name}s" placeholder="Search ${name}s" autocomplete="off">
        ${button('starOnly','', 'star','square p-star',`aria-label="Favorites only" title="Favorites only" aria-pressed="${starOnly[s.route]}"`)}
        ${button('order','Sort', 'sliders','quiet')}
        ${button('new',multi ? 'Add server' : 'Create world','plus','primary')}
      </div>
      <div class="p-list">
        ${items.map((item,i) => {
          const title = esc(item.name);
          const detail = multi ? item.address : [item.mode,item.difficulty || 'Normal',item.terrain || 'Default',item.commands?'Commands on':'Commands off',item.seed?'Seed '+item.seed:''].filter(Boolean).join(' · ');
          return `<div class="p-item" data-p-index="${i}" data-p-match="${title} ${esc(detail)}">
            ${button('favorite','', 'star','square quiet p-star',`aria-pressed="${!!item.favorite}" aria-label="Favorite ${title}" title="Favorite"`) }${multi ? '' : `<span class="p-land land-${Number(item.thumbnail)||0}"></span>`}
            <div class="p-detail"><h3>${title}</h3><p>${esc(detail)}</p></div>
            ${button('edit','','edit','square quiet',`aria-label="Edit ${title}" title="Edit ${name}"`)}
            ${button('remove','','trash','square quiet danger',`aria-label="${multi ? 'Remove' : 'Delete'} ${title}" title="${multi ? 'Remove' : 'Delete'} ${name}"`)}
            ${button('enter',multi ? 'Join' : 'Play','play','p-enter',`aria-label="${multi ? 'Join' : 'Play'} ${title}"`)}
          </div>`;
        }).join('')}
        <p class="p-empty" role="status" hidden></p>
        ${button('clear-filters','Clear filters','x','quiet p-clear','hidden')}
      </div>
      <div class="p-note">${multi ? 'Stars pin servers to your launcher. Joining stays offline.' : 'Sample worlds only. Play opens a scene preview.'}</div>
    `,'p-library');
  }
  views.worlds = () => library(false);
  views.servers = () => library(true);

  const cancel = () => button('cancel','Cancel',null,'quiet');
  function edit(multi,items,index) {
    const item = items[index];
    const label = multi ? (item ? 'Edit server' : 'Add server') : (item ? 'Edit world' : 'Create world');
    const select = (label,key,values) => `<label>${label}<select name="${key}">${values.map(v =>
      `<option ${item?.[key] === v ? 'selected' : ''}>${v}</option>`).join('')}</select></label>`;
    modal(label,`<form id="p-edit" class="p-form" autocomplete="off" novalidate>
      <label>${multi ? 'Server' : 'World'} name<input name="title" maxlength="54" required placeholder="${multi ? 'Pine Club' : 'New valley'}" value="${esc(item?.name || '')}"></label>
      ${multi ? `<label>Server address<input name="address" required maxlength="160" placeholder="play.example:25565" value="${esc(item?.address || '')}"></label>
        <label class="p-check"><input type="checkbox" name="favorite" ${item?.favorite ? 'checked' : ''}> Favorite on launcher</label>
        <p>Try play.example or play.example:25566. The default port is 25565. This preview stays offline.</p>` :
        `<div class="p-fields">${select('Game mode','mode',['Survival','Creative','Adventure','Spectator'])}
        ${select('Difficulty','difficulty',['Normal','Peaceful','Easy','Hard'])}
        ${select('World type','terrain',['Default','Flat','Large biomes','Amplified'])}
        <label>Seed (optional)<input name="seed" maxlength="48" placeholder="Random" value="${esc(item?.seed || '')}"></label></div>
        <label class="p-check"><input type="checkbox" name="commands" ${item?.commands ? 'checked' : ''}> Allow commands</label>
        <p>Leave the seed blank for a random world. No files are created.</p>`}
      <p role="alert" id="p-edit-error" class="p-error"></p><div class="actions">${cancel()}<button class="primary" type="submit">${item ? 'Save changes' : label}</button></div>
    </form>`);
    const form = document.getElementById('p-edit');
    form.elements.title.select();
    const alert=form.querySelector('[role=alert]')
    function clearError(field){
      alert.textContent=''
      field.removeAttribute('aria-invalid')
      field.removeAttribute('aria-describedby')
    }
    form.oninput = ({target}) => {
      if(target.hasAttribute('aria-invalid'))clearError(target)
    }
    form.onsubmit = e => {
      e.preventDefault();
      const data = new FormData(form);
      const name = cleanName(data.get('title'));
      const address = data.get('address')?.trim();
      function error(field,text) {
        const previous=form.querySelector('[aria-invalid]')
        if(previous)clearError(previous)
        alert.textContent=text
        field.setAttribute('aria-invalid','true')
        field.setAttribute('aria-describedby',alert.id)
        field.focus()
      }
      if (!/[^\s\p{Default_Ignorable_Code_Point}\p{Cc}\p{Cf}\p{M}\u2800]/u.test(name))
        return error(form.elements.title,'Enter a visible name.');
      if (items.some(other => other !== item && matchKey(other.name) === matchKey(name)))
        return error(form.elements.title,'That name is in use. Choose another.');
      if(multi){
        const destination=serverDestination(address)
        if(destination.error)return error(form.elements.address,destination.error)
        const duplicate=items.find(other=>other!==item&&serverDestination(other.address).key===destination.key)
        if(duplicate)return error(form.elements.address,'This address is already in your list as '+duplicate.name+'.')
      }
      const changes = multi ? {name,address,favorite:data.has('favorite')} :
        {name,mode:data.get('mode'),difficulty:data.get('difficulty'),terrain:data.get('terrain'),seed:data.get('seed').trim(),commands:data.has('commands')};
      if (!item&&!multi)changes.thumbnail=items.length%3
      if (item) Object.assign(item,changes);
      else items.unshift(changes);
      close();
      if(!item){filters[s.route]='';starOnly[s.route]=false}
      returnToList(item ? index : 0, true);
      document.querySelector('.p-library .p-note').textContent=(item?'Saved':'Added')+' · '+name+' · Offline preview';
    };
  }
  function returnToList(index,reveal=false) {
    window.K.render()
    if(reveal){
      const row=document.querySelector(`[data-p-index="${index}"]`)
      if(!matchKey(row.dataset.pMatch).includes(matchKey(filters[s.route]))){
        filters[s.route]=''
        document.querySelector('[data-p-find]').value=''
      }
      if(starOnly[s.route]&&row.querySelector('[data-play=favorite]').getAttribute('aria-pressed')==='false'){
        starOnly[s.route]=false
        document.querySelector('[data-play=starOnly]').setAttribute('aria-pressed','false')
      }
    }
    filterRows()
    focusRow(index)
  }
  function remove(multi,items,index) {
    const verb = multi ? 'Remove server' : 'Delete world';
    modal(verb + '?',`<p class="p-confirm">This removes <strong>${esc(items[index].name)}</strong> from your sample list. You can’t undo this.</p>
      <div class="actions spread">${button('confirm',verb,'trash','danger')}${button('cancel','Cancel',null,'quiet','autofocus')}</div>`);
    document.querySelector('[data-play="confirm"]').onclick = () => {
      items.splice(index,1);
      close();
      returnToList(Math.max(0,Math.min(index,items.length-1)));
      if(multi){
        // The next add/edit replaces this confirmation in the same place.
        const note=document.querySelector('.p-library .p-note')
        note.setAttribute('role','status')
        note.textContent='Server removed · Offline preview'
      }else toast('World deleted');
    };
  }

  window.K.lookAccent=accent=>`<span class="kaccent"><i></i>${esc(window.K.accentName(accent))} accent <code>${esc(accent.toUpperCase())}</code></span>
      <span class="kaccent-tint"><i></i>Icon tint</span>`
  window.K.lookPreview=()=>{
    const {look,profile,wallpaper,customMenu,customStyle,customMouse,accent}=window.K.previewLook()
    const layers=window.K.displayLayers(look,profile,customMouse)
    const stats=window.K.hudSummary(layers)
    return `
    <div class="kpreviews" role="img" aria-label="${esc(profile)} profile showing ${stats.toLowerCase()}. ${esc(look)} game menu with ${esc(wallpaper)} background.">
      <div class="kland">
        <div class="kpreview-title">In-game display</div>
        ${scene(layers,true)}
      </div>
      <div class="kinset p-title ${titleStyle(look,wallpaper,customMenu,customStyle)}">
        <div class="kpreview-title">Game menu <span>${esc(wallpaper)}</span></div>
        <div class="kshortcuts"><strong>Kestrel</strong>${shortcuts().map(([,name,glyph])=>`<span>${icon(glyph)}${name}</span>`).join('')}</div>
      </div>
    </div>
    <div class="kcaption">
      <div class="kreadout"><strong>${stats}</strong><span>${s.profiles.includes(profile)?'Play profile':'Restores profile'} · <b>${esc(profile)}</b></span></div>
      <div class="kcolors">
        ${window.K.lookAccent(accent)}
      </div>
    </div>`
  }
  function scene(layers=window.K.displayLayers(),mini=false) {
    function layer(id,content) {
      const t = layers?.[id] || {};
      if (t.visible === false || blocked(id) || s.disabled.includes(id)) return '';
      const color = (v,d) => /^#[0-9a-f]{6}$/i.test(v) ? v : d;
      // The setup cards stack samples for readability. The full scene uses saved positions.
      const offset = (axis,unit,fallback) => {
        const pin = t[axis+'Pin'];
        const position = pin == null ? +(t[axis] ?? fallback) + 'px' :
          (+pin*100) + unit + ' - ' + (+pin*100) + '% + ' + Number(t[axis+'Offset']??0)+'px';
        return `clamp(0px,${position},100${unit} - 100%)`;
      };
      const position = mini ? '' : `transform:translate(${offset('x','vw',24)},${offset('y','vh',id==='fps'?76:136)});font-size:${(t.scale??100)*(id==='fps'?.19:.2)}px;`;
      return `<div class="p-layer p-${id}" style="${position}--shade:${color(t.background,'#151920')}e8;color:${color(t.color,'#ffffff')};--radius:${+(t.radius??7)}px;opacity:${(t.opacity??92)/100}">${content}</div>`;
    }
    const cps = layers.keystrokes.cps === false ? '' : `<small title="Clicks per second">${mini?'0 clicks/s':'0 CPS'}</small>`;
    const mouse = layers.keystrokes.mouse === false ? '' : `<div><span>${mini?'Left':'LMB'}${cps}</span><span>${mini?'Right':'RMB'}${cps}</span></div>`;
    const keys = layers.keystrokes.mouseOnly ? mouse : '<b>W</b><b>A</b><b>S</b><b>D</b>'+mouse+'<b></b>';
    const fps = esc(layers.fps.label ?? 'FPS');
    return `<div class="p-scene">
      ${layer('fps',(layers?.fps?.position === 'before' ? fps+' 248' : '248 '+fps)+(mini?'<small>Frames per second</small>':''))}
      ${layer('keystrokes',keys)}
      ${!mini && s.crosshair !== false ? '<i class="p-reticle"></i>' : ''}
      ${s.coords ? '<div class="p-location">X 28 &nbsp; Y 74 &nbsp; Z −14</div>' : ''}
    </div>`;
  }
  window.K.resetQuick = () => {
    tab='All';
    term='';
    quickScroll=0;
  }
  views.world = () => {
    return `<div class="play p-view">${scene()}
    <div class="p-dock">
      <div class="p-note"><strong>${esc(s.activeWorld || 'Valley')}</strong> Preview ${tip('Still scene with sample readings. Use Edit HUD to customize the layout.')}</div>
      ${button('quick','Quick settings <kbd>Right Shift</kbd>','sliders','quiet')}
      ${button('pause','Pause <kbd>Esc</kbd>','menu','quiet')}
    </div></div>`;
  };
  views.pause = () => panel(`<div class="p-caption">${esc(s.activeWorld || 'Valley')} · Preview</div>
    <p>Play profile · <strong>${esc(s.profile)}</strong></p>
    <h1>Paused</h1>
    ${button('world','Resume','play','primary')}
    ${button('quick','Quick settings <kbd>Right Shift</kbd>','sliders')}
    ${button('settings','Settings','settings')}
    ${button('hud','Edit HUD','layers')}
    ${account()}
    ${button(s.multiplayer?'disconnect':'title',s.multiplayer ? 'Disconnect' : 'Save and quit to title','back','quiet')}`, 'p-pause');

  const choices = {fps:'FPS counter',keystrokes:'Keystrokes',crosshair:'Crosshair',coords:'Coordinates',fov:'Field of view',volume:'Master volume',fullscreen:'Fullscreen'};
  let tab = 'All', term = '', recentOrder = [], quickScroll = 0;
  const searchKey = text => text.toLowerCase().replace(/\s+/g,'')
  function hudStatus(key,on) {
    const layer=window.K.displayLayers()[key]
    const visibility=layer.visible===false ? 'Hidden by layout. Use Edit HUD.'
      : !on ? 'Visible when enabled' : layer.mouseOnly ? 'Mouse only on HUD' : 'Shown on HUD'
    return s.profile+' · '+visibility
  }
  const switchLabel = (on,plugin) => (on?'On':'Off')+(plugin?' · All profiles':'')
  function options() {
    const keys = tab === 'Recent' ? recentOrder : Object.keys(choices);
    const query = searchKey(term)
    const rows = keys.filter(k => choices[k] && (tab !== 'Favorites' || s.quickStars.includes(k)) &&
      (searchKey(choices[k]).includes(query) || k.includes(query))).map(key => {
        const name = choices[key], star = s.quickStars.includes(key);
        const plugin = ['fps','keystrokes'].includes(key);
        const reason = plugin ? blocked(key) : '';
        const on = plugin ? !reason && !s.disabled.includes(key) : !!s[key];
        const slider = ['volume','fov'].includes(key);
        return `<div class="p-setting${plugin?' p-plugin':''}">
          ${button('star-'+key,'','star','quiet square p-star',`aria-pressed="${star}" title="Favorite ${name}" aria-label="Favorite ${name}"`)}
          ${slider ? `<label>${name}<input type="range" data-p-slide="${key}" min="${key==='fov'?30:0}" max="${key==='fov'?110:100}" value="${+s[key]}"><output>${+s[key]}</output></label>` :
            button('toggle-'+key,`${name}<span>${reason || switchLabel(on,plugin)}</span>`,'','quiet',`aria-pressed="${on}" ${plugin?'aria-describedby="hud-'+key+'"':''} ${reason ? "disabled" : ""}`)}
          ${plugin?`<small id="hud-${key}">${esc(hudStatus(key,on))}</small>`:''}
        </div>`;
      }).join('');
    return rows || `<p class="p-empty" role="status">${query ? 'No matches in '+tab+'.' : tab === 'Favorites' ? 'Star a setting in All to pin it here.' : 'Settings you change will appear here.'}</p>`;
  }
  function scrollCue(list){
    if(!list?.isConnected)return
    quickScroll=list.scrollTop
    const above=quickScroll>1, below=list.scrollHeight-list.clientHeight-quickScroll>1
    const cue=list.parentElement.querySelector('.p-more')
    const text=above ? (below?'↑ More ↓':'↑ More above') : (below?'More below ↓':'')
    if(cue.textContent!==text)cue.textContent=text
  }
  function refreshQuick(offset=0){
    const list=document.querySelector('.p-quick .p-options')
    list.innerHTML=options()
    list.scrollTop=offset
    scrollCue(list)
    return list
  }
  window.addEventListener('resize',()=>scrollCue(document.querySelector('.p-quick .p-options')))
  views.quick = () => {
    s.quickStars ??= ['fps','crosshair'];
    s.quickRecent ??= [];
    s.crosshair ??= true;
    queueMicrotask(()=>{
      const list=document.querySelector('.p-quick .p-options')
      if(!list)return
      list.scrollTop=quickScroll==='bottom'?list.scrollHeight:quickScroll
      list.addEventListener('scroll',()=>scrollCue(list))
      scrollCue(list)
      document.fonts.ready.then(()=>scrollCue(list))
    })
    return `<div class="play p-quick">${scene()}
      <section class="p-panel">
        <div class="spread"><div class="row"><h2>Quick settings</h2>${tip('Plugins are shared. Edit HUD controls visibility for this profile. Other settings are saved for all profiles.')}</div>
          ${button('world','','x','quiet square','aria-label="Resume"')}</div>
        <div class="p-tools">${button('hud','Edit HUD','layers','primary')}${button('settings','All settings','settings')}</div>
        <input type="search" data-p-find placeholder="Search quick settings" aria-label="Search quick settings" value="${esc(term)}">
        <div class="p-tabs">${['All','Favorites','Recent'].map(t=>button('filter-'+t,t,'','quiet',`aria-pressed="${tab===t}"`)).join('')}</div>
        <div class="p-options">${options()}</div>
        <div class="p-quick-status"><span class="hud-confirm" role="status"></span><span>Shared across profiles</span><span class="p-more" aria-hidden="true"></span></div>
        <div class="p-note">Preview · Audio and video only save preferences.</div>
        <div class="p-tabs">${button('video','Video','monitor')}${button('audio','Audio','volume')}${button('controls','Controls','keyboard')}</div>
      </section></div>`;
  };
  function recent(key) {
    s.quickRecent = [key,...s.quickRecent.filter(k=>k!==key)];
    save();
  }
  document.addEventListener('keydown',e=>{
    if(document.getElementById('sheet').open||e.isComposing)return
    if(e.key==='Enter'&&e.repeat&&['title','servers','worlds','world','pause'].includes(s.route)){
      e.preventDefault()
      return
    }
    if(s.route==='title' && ['ArrowDown','ArrowUp'].includes(e.key)){
      if(e.target.matches('select'))return
      const rows=[...document.querySelectorAll('.p-intro button,.p-intro select')]
      const i=rows.indexOf(document.activeElement)
      rows[(i+(e.key==='ArrowUp'?-1:1)+rows.length)%rows.length]?.focus();e.preventDefault()
    }
    if(!['servers','worlds','quick'].includes(s.route))return
    const input=document.querySelector('[data-p-find]')
    if(e.key==='Escape'&&input?.value){
      input.value=''
      if(s.route==='quick'){
        term=''
        refreshQuick()
        input.focus()
      }else input.dispatchEvent(new Event('input',{bubbles:true}))
      e.preventDefault()
      return
    }
    if(e.target===input&&['Enter','ArrowDown'].includes(e.key)){
      const first=document.querySelector('.p-item:not([hidden]) .p-enter,.p-options button[data-play^="toggle"]:enabled,.p-options input')
      // Explicitly focus the result before a second press starts a preview.
      first?.focus()
      e.preventDefault()
    }
  })
  document.addEventListener('input',e=>{
    const field = e.target;
    if (field.hasAttribute('data-p-slide')) {
      const key = field.dataset.pSlide;
      field.nextElementSibling.value = s[key] = +field.value;
      recent(key);
    }
    if (!field.hasAttribute('data-p-find')) return;
    if (s.route === 'quick') {
      term = field.value;
      refreshQuick()
    } else {
      filters[s.route]=field.value;filterRows()
    }
  });
  document.addEventListener('click',e=>{
    const target = e.target.closest('[data-play]');
    if (!target) return;
    const action = target.dataset.play;
    if(target.closest('.p-intro')&&action!=='design')returnFocus=action;
    const multi = s.route === 'servers', items = multi ? s.servers : s.worlds;
    const index = Number(target.closest('[data-p-index]')?.dataset.pIndex);
    const item = items[index];
    switch(action) {
      case 'design':
        modal('Customize menu',`<div class="p-form"><label>First shortcut<select id="p-first"><option value="worlds">Singleplayer</option><option value="servers">Multiplayer</option></select></label>
        <label>Launcher and title background<select id="p-bg">${window.Workspace?'<option>Alpenglow</option>':''}<option>Valley</option><option>Dusk</option><option>Graphite</option></select></label>
        <p>Both choices apply to every play profile.</p>
        <div class="actions">${cancel()}${button('design-save','Apply','check','primary')}</div></div>`);
        document.querySelector('#p-bg').value=s.wallpaper
        document.querySelector('#p-first').value=s.firstMenu||'worlds'
        return
      case 'design-save':
        returnFocus='design'
        s.firstMenu=document.querySelector('#p-first').value
        s.wallpaper=document.querySelector('#p-bg').value
        close();window.K.render();return
      case 'back': return back();
      case 'disconnect':s.activeWorld='';go('servers',true);return
      case 'cancel': return close();
      case 'confirm': return;
      case 'new': case 'edit': return edit(multi,items,index);
      case 'remove': return remove(multi,items,index);
      case 'order':
        modal('Sort '+s.route,`<div class="stack">${multi?'<p>Sort once. Changing a star later keeps the current order.</p>':''}${button('name-order','Name A–Z')}${button('star-order','Favorites first')}${button('reverse','Reverse order')}</div>`)
        return
      case 'name-order':case 'star-order':case 'reverse':
        if(action==='reverse')items.reverse()
        else items.sort((a,b)=>action==='star-order'?Number(!!b.favorite)-Number(!!a.favorite):a.name.localeCompare(b.name))
        close();window.K.render()
        document.querySelector('[data-play=order]').focus()
        return
      case 'clear-filters':
        filters[s.route]=''
        starOnly[s.route]=false
        window.K.render()
        document.querySelector('[data-p-find]').focus()
        return
      case 'starOnly':
        starOnly[s.route]=!starOnly[s.route];target.setAttribute('aria-pressed',starOnly[s.route]);filterRows();return
      case 'favorite':
        item.favorite = !item.favorite;
        target.setAttribute('aria-pressed',item.favorite);
        save();
        filterRows()
        if(target.closest('.p-item').hidden)focusRow(index,'[data-play=favorite]')
        return
      case 'enter':
        s.activeWorld = item.name;
        s.multiplayer = multi;
        return go('world');
    }
    const [op,key] = action.split('-');
    if (op==='filter') {
      if(tab===key)return
      tab = key;
      // Keep controls under the pointer while editing. Pick up the new
      // most-recent-first order on the next visit to Recent.
      if(tab==='Recent')recentOrder=[...s.quickRecent]
      document.querySelectorAll('.p-tabs [aria-pressed]').forEach(el=>el.setAttribute('aria-pressed',el===target));
      refreshQuick()
    } else if (op==='star' || op==='toggle') {
      const list = op==='star' ? s.quickStars : ['fps','keystrokes'].includes(key) ? s.disabled : null;
      if (list) list.includes(key) ? list.splice(list.indexOf(key),1) : list.push(key);
      else s[key] = !s[key];
      if (op==='toggle') {
        recent(key);
        const on=list ? !list.includes(key) : !!s[key]
        target.setAttribute('aria-pressed',on)
        target.querySelector('span').textContent=switchLabel(on,!!list)
        if(list)target.nextElementSibling.textContent=hudStatus(key,on)
        document.querySelector('.p-scene').outerHTML = scene();
      } else {
        save()
        target.setAttribute('aria-pressed',list.includes(key))
        if(tab==='Favorites'){
          const panel=target.closest('.p-options')
          const index=[...panel.querySelectorAll('.p-star')].indexOf(target)
          const stars=refreshQuick(panel.scrollTop).querySelectorAll('.p-star')
          const next=stars[Math.min(index,stars.length-1)] || document.querySelector('[data-p-find]')
          next.focus()
        }
      }
    } else {
      if(s.route==='quick'){
        const list=document.querySelector('.p-quick .p-options')
        // Hiding layers can wrap their labels. Keep the final visible
        // setting in reach when the player left at the end of the list.
        quickScroll=list.scrollTop>0&&list.scrollHeight-list.clientHeight-list.scrollTop<=1
          ?'bottom':list.scrollTop
      }
      return go(action);
    }
  });
})();
