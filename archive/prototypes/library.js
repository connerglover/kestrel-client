(() => {
  const {views, s, go, back, render, save, esc, tip, icon, toast, modal, close, displayLayers, hudLayerShown} = window.K;
  const button = (action, label, style = '', attrs = '') =>
    `<button data-lib="${action}" class="${style}" ${attrs}>${label}</button>`;
  const note = text => `<span class="kl-note">${text}</span>`;
  const bar = content => `<div class="kl-bar">${content}</div>`;
  const list = content => `<div class="kl-list">${content}</div>`;
  const warn = content => `<div class="kl-alert">${content}</div>`;
  const check = (key, title, checked = false) =>
    `<label class="kl-check"><input type="checkbox" data-kl="${key}" ${checked ? 'checked' : ''}>${title}</label>`;
  function select(key, label, options, current) {
    return `<label class="kl-select">${label}<select data-kl="${key}">${options.map(x =>
      `<option ${current === x ? 'selected' : ''}>${esc(x)}</option>`).join('')}</select></label>`;
  }
  const installedPaths = {
    monitor:'M4 4h16a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2ZM12 17v3.5M8 20.5h8M6 13l4-4 3 3 5-5',
    keyboard:'M4 5h16a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2ZM6 9h.2M10 9h.2M14 9h.2M18 9h.2M6 12h.2M10 12h.2M14 12h.2M18 12h.2M8 15.5h8',
    user:'M13 8a3.5 3.5 0 1 1-7 0 3.5 3.5 0 0 1 7 0ZM2.5 19.5c0-6.2 14-6.2 14 0M16 5a3.5 3.5 0 0 1 0 6.5M18.5 15c2 .7 3 2.2 3 4.5',
    compass:'M21.5 12a9.5 9.5 0 1 1-19 0 9.5 9.5 0 0 1 19 0ZM16.4 7.6l-2.7 6.1-6.1 2.7 2.7-6.1Z'
  };
  function row(symbol, title, detail, controls = '', prefix = '', path = '') {
    const glyph = path ? `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${path}"/></svg>` : icon(symbol);
    return `<div class="kl-row">${prefix}${symbol ? `<span class="kl-icon ${['shield','layers','monitor','download'].includes(symbol) ? 'kl-warm' : ''}">${glyph}</span>` : ''}
      <div class="kl-copy"><strong>${title}</strong>${note(detail)}</div>
      ${controls ? `<div class="kl-choices">${controls}</div>` : ''}</div>`;
  }
  function tabs(pages) {
    return `<div class="kl-tabs">${Object.entries(pages).map(([id,title]) =>
      button('go:'+id,title,'',`aria-pressed="${s.route === id}"`)).join('')}
      ${s.route==='plugins'||s.route==='firewall'?notice:''}</div>`;
  }
  const pluginPages = {plugins:'Installed', sources:'Sources'};
  const filePages = {files:'Data folders', migration:'Import', backups:'Backups'};
  const safetyPages = {firewall:'Firewall', expert:'Expert Mode', recovery:'Recovery'};
  function page(title, description, hint, content, action = '', pages) {
    return `<div class="page klib">${s.game ? button('back',icon('back')+' Back','quiet') : ''}
      ${bar(`<div class="kl-copy"><h1>${title}</h1><p>${description} ${tip(hint)}</p></div>${action}`)}
      ${pages ? tabs(pages) : ''}${content}</div>`;
  }
  function show(title, body, actions = '') {
    modal(title, `<div class="klib">${body}${actions ? '<div class="actions">'+actions+'</div>' : ''}</div>`);
  }
  const confirm = (title, detail, action, label, style='primary') =>
    show(title, `<p>${detail}</p>`, button('cancel','Cancel','quiet')+button(action,label,style));
  function done(message) {
    close();
    render();
    const notice = document.querySelector('.kl-confirm');
    if (notice) notice.textContent = message;
    else toast(message);
  }
  const packages = {
    fps:['monitor','Frame counter','Shows frames per second and frame time.','Frame timing'],
    keystrokes:['keyboard','Keystrokes','Highlights movement keys on your HUD.','Logical movement actions'],
    accounts:['user','Account switcher','Adds an account shortcut to the pause menu.','Trusted account selector'],
    compass:['compass','Compass','Adds a direction strip to your HUD.','Facing direction'],
    tide:['layers','Tide','Saves a chart of your recent frame times.','Frame timing']
  };
  const installed = id => !(s.removedPlugins ??= ['tide']).includes(id);
  const active = id => installed(id) && !s.disabled.includes(id) && !s.lockdown;
  const version = id => s.updated?.includes(id) ? '1.1.0' : '1.0.0';
  const publisher = id => id === 'tide' ? 'Northlight · Community' : 'Kestrel · Official';
  const packageName = id => packages[id][1];
  function setActive(id, value) {
    s.disabled = s.disabled.filter(x => x !== id);
    if (!value) s.disabled.push(id);
    if (id === 'tide' && !value) revoke(true);
  }
  function effective(id) {
    if (s.lockdown) return 'Suspended by lockdown';
    if (!active(id)) return 'Off for all profiles';
    if (id==='fps' || id==='keystrokes') {
      const layout = displayLayers();
      if (!hudLayerShown(layout,id)) return 'Hidden by layout';
      return layout[id].mouseOnly ? 'Mouse only on HUD' : 'Shown on HUD';
    }
    return id==='accounts' ? 'In pause menu' : 'Enabled · No preview';
  }
  const scope = () => `Switches apply to all profiles. Previewing <strong>${esc(s.profile)}</strong>.`;
  function packageSwitch(id, inDetails=false) {
    const action = inDetails ? 'detail-toggle:' : 'toggle:';
    return button(action+id,active(id)?'On':'Off','kl-switch',
      `role="switch" aria-label="${packageName(id)}" aria-checked="${active(id)}"
       aria-describedby="${action+id}" ${s.lockdown?'disabled':''}`);
  }
  function packageRow(id) {
    const [glyph,title,detail] = packages[id];
    const status = ` <span class="kl-effective" id="toggle:${id}">${effective(id)}</span>`;
    return row(glyph, title + status, detail,
      button('info:'+id,'Details','quiet',`aria-label="Details for ${title}"`)+packageSwitch(id),
      '', document.documentElement.hasAttribute('data-workspace') && installedPaths[glyph]);
  }
  const locked = () => s.lockdown ? warn('Lockdown is active. Plugins and community sources are suspended. '+button('go:recovery','Recovery')) : '';
  views.plugins = () => {
    const ids = Object.keys(packages).filter(installed);
    return page('Plugins',scope(),
      'A profile’s HUD layout can hide an enabled display. This preview runs no plugin code.',
      locked() + list(ids.map(packageRow).join('') ||
        row('box','No plugins installed','Restore bundled plugins from Sources.',button('go:sources','Sources'))) +
      bar(button('go:firewall',icon('shield')+' Permissions','quiet')+button('go:updates','Updates','quiet')),
      button('catalog',icon('plus')+' Add plugin','primary'),
      {...pluginPages,plugins:`Installed <span aria-hidden="true" class="kl-count">${ids.length}</span>`});
  };
  function catalog() {
    const available = Object.keys(packages).filter(id => !installed(id) && (id === 'tide' ? s.community && !s.lockdown : !s.noOfficial));
    show('Add plugin',`<p>Install first, then turn it on in Plugins. ${tip('Example packages only. No downloads, file picker or code execution.')}</p>` +
      bar(button('file','Choose sample .kplugin')+button('go:sources','Manage sources','quiet')) +
      list(available.map(id=>row(packages[id][0],packageName(id),publisher(id),button('info:'+id,'Review'))).join('') ||
      row('check','No new packages','All packages in the active catalogs are installed.')));
  }
  function details(id) {
    const third = id === 'tide';
    show(packageName(id)+' · '+version(id),
      `<p>${packages[id][2]} ${tip('Sample package details. Installation and removal only change this preview.')}</p>`+
      (installed(id) ? bar(`<div class="kl-copy"><strong class="kl-effective" id="detail-toggle:${id}">${effective(id)}</strong>${note(scope())}</div>`+packageSwitch(id,true)) : bar(''))+
      list(row('box','Built by '+publisher(id), third ? 'Source unknown · Correspondence unverified' : 'Open source · Bundled build · Correspondence unverified')+
      row('eye','Read access',packages[id][3]+' · No network access'))+
      warn('Prebuilt code can be harmful. Check the publisher and your server’s rules before enabling.')+
      (installed(id) ? '' : note('Source builds unavailable without an isolated builder.')),
      installed(id) ? button('remove:'+id,'Remove','danger')+button('go:firewall','Permissions') :
      button('install:'+id,'Install disabled','primary'));
  }
  views.sources = () => page('Plugin sources','Manage catalogs separately from installed plugins.',
    'All catalogs and refresh results are fictional. No network activity.',
    locked()+list(row('box','Kestrel',s.noOfficial?'Removed · Bundled catalog available offline':'Official · 4 bundled packages',
      s.noOfficial ? button('official','Restore offline') : button('catalog','Browse')+button('official','Remove','danger'))+
      (s.community ? row('world','Northlight',s.lockdown?'Community · Suspended':'Community · northlight.invalid · 1 package',
        button('refresh','Refresh','',s.lockdown?'disabled':'')+button('community','Remove','danger')) : ''))+
    bar(note('Removing a source keeps installed plugins. You can restore the official catalog at any time.')),
    button('newsource',icon('plus')+' Add source','primary',s.community||s.lockdown?'disabled':''),pluginPages);

  const folders = [
    ['Plugins','box','Installed packages'],['Shader packs','monitor','Rendering presets'],['Themes','layers','Styles and layouts'],
    ['Resource packs','box','Textures and fonts'],['Versions','download','Installed builds'],['Worlds','world','Local saves'],
    ['Screenshots','eye','Captured images'],['Logs','grid','Local diagnostics'],['Caches','refresh','Temporary files'],['Backups','folder','Restore points']
  ];
  views.files = () => page('Files','Manage your Kestrel data.',
    'These folders are samples. Nothing on your device is read, moved or deleted.',
    list(folders.map(([name,glyph,desc],index)=>row(glyph,name,desc,button('folder:'+index,'Open '+icon('right'),'quiet',`aria-label="Open ${name}"`))).join('')),
    button('folder:root',icon('folder')+' Data directory'),filePages);
  const importItems = ['Settings and FOV','Keybindings','Worlds','Screenshots','Resource packs'];
  const sources = ['Choose source','Vanilla','Lunar','Badlion','Feather','Prism','Modrinth','MultiMC'];
  const importProfile = () => window.K.inSetup() ? window.K.previewLook().profile : s.profile;
  // A completed preview is separate from the current folder's pending checks.
  // Earlier previews kept the source and categories together in their label.
  const previousImport = () => {
    if(s.lastImport)return s.lastImport.source===s.importSource ? s.lastImport.items : [];
    const [source, names] = (s.importSummary || '').split(' · ');
    return source === s.importSource ? importItems.filter(item=>names?.split(', ').includes(item)) : [];
  };
  const destination = profile => 'Kestrel / Data · '+esc(profile)+' profile';
  const notice = '<span class="kl-confirm" role="status"></span>';
  function finish(message, action) {
    done(message);
    control(action)?.focus();
  }
  views.migration = () => page('Import data','Preview a copy from a sample folder. Your files stay untouched.',
    'This walkthrough uses example folders only. It never scans your device.',
    list(row('folder','Choose a location','Destination · '+destination(importProfile()),
      select('source','Source',sources,s.importSource)+
      button('directory','Select folder','',!s.importSource || s.importSource===sources[0]?'disabled':'')))+
    (s.sampleFolder ? bar('<h2>'+esc(s.importSource)+' / Personal</h2>'+notice)+
      list(`<div class="kl-items">${importItems.map((item,i)=>check('item'+i,item,s.importItems?.includes(item))).join('')}</div>`)+
      bar('<div class="kl-copy">'+note('Accounts, tokens, plugins and unrelated files are excluded.')+'</div>'+
        button('copy','Copy selected','primary',s.importItems?.length?'':'disabled')) : '')+
    (s.importSummary ? bar('<div class="kl-copy"><strong>Last preview · '+esc(s.importSummary)+'</strong>'+
      (s.importProfile?note('Destination · '+destination(s.importProfile)):'')+'</div>'+
      (!s.sampleFolder&&previousImport().length ? button('editImport','Edit selection') : '')) : '')+
    (s.sampleFolder?'':notice),'',filePages);
  // Give older previews stable numbers once, even for identical timestamps.
  if (s.backupSequence == null) {
    s.backupSequence = s.points?.length || 0;
    if (s.points) s.points = s.points.map((point,i)=>'Backup #'+(s.backupSequence-i)+' · '+point);
  }
  views.backups = () => page('Backups','<strong>'+esc(s.profile)+'</strong> profile · Preview settings, layouts and bindings only. Worlds and screenshots are excluded.',
    'Sample restore points only. Restoring here does not change your actual files or preferences.',
    list(row('refresh','Automatic backup','Choose Never to keep backups manual.',
      select('schedule','When',['Never','Before updates','Daily'],s.schedule))+
      row('folder','Retention','Applies to automatic backups only.',select('retention','Keep',['All','7 days','30 days','90 days'],s.retention)))+
    bar('<h2>Manual restore points</h2>'+notice)+list(s.points?.length ?
      s.points.map((point,i)=>row('folder',esc(point),'Settings · Layouts · Bindings',button('restore:'+i,'Restore')+button('delete:'+i,'Delete','danger'))).join('') :
      row('folder','No backups yet','Create a restore point before changing your setup.')),
    button('backup',icon('plus')+' Back up now','primary'),filePages);

  const releases = {
    client:['Kestrel','Improved small-window navigation.','monitor'],
    fps:['Frame counter','Smoother frame graph.','layers'],
    tide:['Tide','New permission request · Send frame averages to Northlight.','world']
  };
  const selection = new Set();
  const tideReset = 'This revokes Tide’s session and saved access across all profiles. Saved denials stay in place.';
  const available = () => Object.keys(releases).filter(id => id==='client' || (installed(id) && (id==='tide' ? s.community && !s.lockdown : !s.noOfficial)));
  function updateRow(id) {
    const [name, description, glyph] = releases[id];
    const updated = s.updated?.includes(id);
    const held = s.held?.[id];
    const selectable = !updated && !held && id!=='tide';
    const release = updated ? 'Installed' : held || '1.1.0 available';
    const notes = held?.startsWith('Pinned') ? '1.1.0 notes · '+description : description;
    return row(glyph,name+' · '+(updated?'1.1.0':'1.0.0'),
      release+' · '+notes,
      updated ? button('rollback:'+id,'Roll back') : held ? button('resume:'+id,'Resume') :
      (id==='tide' ? button('review','Review') : '')+button('pin:'+id,'Pin')+button('skip:'+id,'Skip','quiet'),
      selectable ? `<input type="checkbox" aria-label="Update ${name}" data-kl="update-${id}" ${selection.has(id)?'checked':''}>`:'');
  }
  const selected = () => available().filter(id => selection.has(id) && !s.updated?.includes(id) && !s.held?.[id] && id!=='tide');
  views.updates = () => page('Updates','Only install updates you choose.',
    'This preview uses sample versions. No servers are contacted and no software is installed.',
    list(row('sliders','Update preferences','Automatic checks never install updates.',
      select('channel','Channel',['Stable','Beta','Nightly','Local'],s.channel)+select('checks','Check',['Manually','Weekly','Monthly'],s.checks)))+
    bar('<div class="kl-copy"><h2>Sample releases</h2>'+note('Only unchanged permissions qualify for bulk updates.')+'</div>'+
      button('apply','Install selected ('+selected().length+')','primary',selected().length?'':'disabled'))+
    bar('<div class="kl-copy">'+note('<strong>Pin</strong> holds 1.0.0 until you resume. <strong>Skip</strong> declines only 1.1.0.')+'</div>'+notice)+
    list(available().map(updateRow).join(''))+bar(button('go:sources','Manage sources','quiet')),
    button('refresh',icon('refresh')+' Check now'));
  const decisions = ['Allow once','Allow for session','Always allow this scope','Deny','Deny without asking again'];
  const sessions = new Map();
  const independent = () => !active('tide');
  const refusal = item => item.decision === decisions[4];
  // Older preview entries predate separate sample and installed scopes.
  // Bind them once, before a plugin can be installed or turned off.
  for(const item of s.tideGrants||[])item.sample??=independent();
  const inScope = item => item.profile === s.profile && !!item.sample === independent();
  window.K.clearProfileGrants=name=>{
    sessions.delete(name);
    s.tideGrants=(s.tideGrants||[]).filter(x=>x.profile!==name);
  };
  const currentGrant = () => sessions.get(s.profile) === independent()
    ? {decision:decisions[1]} : (s.tideGrants||[]).find(inScope);
  const grantAction = () => !currentGrant() ? 'request' : refusal(currentGrant()) ? 'forget' : 'revoke';
  function revoke(all) {
    if (all) sessions.clear();
    else if (sessions.get(s.profile) === independent()) sessions.delete(s.profile);
    s.tideGrants = (s.tideGrants||[]).filter(item=>refusal(item)||(!all&&!inScope(item)));
  }
  function log(message,all=false) {
    const scope=all?'All profiles':'Tide · Profile · '+s.profile+(independent()?' · Independent sample':'');
    s.auditLog = [{message,scope},...(s.auditLog||[])].slice(0,10);
  }
  const sampleLabel = () => independent()
    ? 'Independent sample · Tide is '+(installed('tide')?'disabled':'not installed')+'.' : '';
  const lockdownNote = 'Stops plugins and revokes access for all profiles. Suspends community sources. Plugins and Expert Mode stay off afterward. Saved denials stay.';
  function focusSafety(action){
    const next=action==='briefing'?document.getElementById('kl-briefing')
      : document.querySelector(`#main [data-lib="${action}"]:enabled`) || document.querySelector('#main .kl-tabs [aria-pressed=true]');
    next?.focus({preventScroll:true});
    next?.scrollIntoView({block:'nearest'});
  }
  function safetyDone(message,action){
    done(message);
    focusSafety(action);
  }
  function request() {
    show('Tide · Network request',
      '<div class="kl-request">'+
      warn((sampleLabel()||'Preview only.')+' No connection or DNS lookup will occur.')+
      list(row('box','Tide '+version('tide')+' · Northlight','Profile · '+esc(s.profile))+
        row('world','POST to stats.invalid/frames','Send one average FPS value for comparison. The recipient could store your IP address and link future requests.'))+
      note(s.expert?'Session access ends on reload. Saved choices apply to this profile.':'Allowing network access requires Expert Mode. You can still deny.')+
      bar(decisions.map((choice,i)=>button('decide:'+i,choice,i===3?'primary':'',!s.expert && i<3?'disabled':'')).join(''))+
      '</div>');
  }
  function tideRow(){
    const grant=currentGrant();
    const detail=grant?esc(grant.decision)+' · stats.invalid':'Blocked until approved';
    const policy=!grant?'':refusal(grant)?'Denied without asking. Forget denial to review future requests.':
      grant.decision===decisions[1]?'Allowed without asking until reload.':'Allowed without asking until revoked.';
    const label=grant ? (refusal(grant)?'Forget denial':'Revoke') : 'Review request';
    const context=sampleLabel()?note(sampleLabel()):'';
    const scope=grant?note('POST to stats.invalid/frames · One average FPS value. '+policy):'';
    return row('world','Tide · Send frame averages',`<span>${detail}</span>${scope}${context}`,
      button(grantAction(),label,'',s.lockdown?'disabled':''));
  }
  function auditEntry(item){
    if(typeof item==='string')return row('',esc(item),'Earlier preview · Profile not recorded');
    return row('',esc(item.message),esc(item.scope));
  }
  views.firewall = () => page('Firewall','Review plugin access for '+esc(s.profile)+'.',
    'This is a permission walkthrough. No traffic is sent and decisions affect only this preview.',
    locked()+list(row('shield','Expert Mode',s.expert?'On · Requests without a decision prompt you.':'Off · Plugin network access is blocked.',button('go:expert','Manage'))+
      tideRow()+
      (s.lockdown?'':row('lock','Emergency stop',lockdownNote,button('lock','Emergency lockdown','danger')))+
      row('shield','Revoke access','Remove permissions across all profiles. Keep saved denials and history.',
        button('revokeAll','Revoke all profiles','danger',sessions.size || s.tideGrants?.some(item=>!refusal(item))?'':'disabled')))+
    bar('<h2 class="kl-copy">Recent decisions</h2>'+button('clear','Clear log','quiet',s.auditLog?.length?'':'disabled'))+
    '<p class="kl-history-note">Clear log removes this history only. Access and denials stay.</p>'+
    list(s.auditLog?.length?s.auditLog.map(auditEntry).join(''):row('shield','No activity','The last ten decisions appear here.')),
    '',safetyPages);
  views.expert = () => page('Expert Mode','Unlock individual requests for sensitive access.',
    'This practice flow has no effect on your device or any real permissions.',
    locked() + (s.expert ? list(row('shield','Expert Mode is on','Turning it off revokes access across all profiles. Saved denials stay.',button('off','Turn off','danger'))) :
    `<div class="kl-list kl-padded">
      <h2 id="kl-briefing" tabindex="-1">Before you continue</h2>
      <p>You can use ordinary plugins without Expert Mode. Enable it only if you need a specific integration and understand the exact operation it requests. Turning it on gives no plugin permission by itself.</p>
      <h3>Device and data</h3>
      <p>Malicious packages can exploit vulnerabilities or misuse access you grant. They can damage files, corrupt settings or consume enough memory, processing time or bandwidth to interrupt play. Keep an independent backup before trying unfamiliar software.</p>
      <h3>Privacy and account safety</h3>
      <p>A remote service can keep data you send and link requests to your IP address. Revoking a grant cannot retrieve that data. A fake sign-in or misleading prompt can lead to account loss. Never share passwords, recovery codes or access tokens with a plugin.</p>
      <h3>Server rules and trust</h3>
      <p>Check the rules wherever you play. Using a restricted feature can result in a ban. A familiar publisher name, signature or public source code cannot guarantee safety. Deny unexpected requests, especially if someone pressures you to approve quickly.</p>
      <h3>Emergency response</h3>
      <p>Open Recovery and choose Emergency lockdown to stop plugins, cancel requests, close connections, revoke grants and suspend community sources. Remove suspicious packages before resuming. If you shared credentials, secure your account through its official provider.</p>
      ${check('ack1','I understand the risks to my device and data.')}
      ${check('ack2','I understand the privacy, account and server risks.')}
      ${check('ack3','I know how to activate Emergency lockdown.')}
      <label class="kl-check">Type EXPERT<input type="text" data-kl="phrase" autocomplete="off" autocapitalize="off" spellcheck="false" aria-describedby="kl-expert-reason"></label>
      <p id="kl-expert-reason" role="status">${s.lockdown?'End lockdown in Recovery first.':'Check all three statements and type EXPERT in capitals.'}</p>
      ${button('enable','Enable Expert Mode','primary','disabled')}
    </div>`),'',safetyPages);
  views.recovery = () => page('Recovery','Repair your setup without loading plugins.',
    'These tools change only sample preferences. No game launch or file restoration occurs.',
    list(row('shield',s.lockdown?'Lockdown is active':'Emergency lockdown',
      s.lockdown ? 'All profiles. Ending lockdown restores community sources. Plugins and Expert Mode stay off. Saved denials stay.' : lockdownNote,
      s.lockdown ? button('unlock','End lockdown') : button('lock','Activate lockdown','danger'))+
      row('box','Plugins','Disable all turns off plugins for every profile and revokes access. Saved denials stay. Re-enable plugins individually in Manage.',button('disable','Disable all')+button('go:plugins','Manage'))+
      row('monitor','Display','Return to windowed mode and the Kestrel shader.',button('display','Reset display'))+
      row('folder','Data and profiles','Inspect your folders or recover an earlier setup.',button('go:files','Files')+button('go:backups','Backups')+button('go:profiles','Profiles'))+
      row('user','Account and access','Manage identities and plugin permissions.',button('go:accounts','Accounts')+button('go:firewall','Firewall'))),
    '',safetyPages);

  const field = key => document.querySelector(`[data-kl="${key}"]`);
  const control = key => document.querySelector(`[data-lib="${key}"]`);
  const checkedItems = () => importItems.filter((item,i)=>field('item'+i)?.checked);
  const canEnable = () => !s.lockdown && ['ack1','ack2','ack3'].every(key=>field(key)?.checked) && field('phrase')?.value==='EXPERT';
  document.addEventListener('input',event=>{
    const key = event.target.dataset.kl;
    if (!key) return;
    if (key.startsWith('ack')||key==='phrase') {
      const valid=canEnable()
      control('enable').disabled=!valid
      const value=field('phrase').value
      document.getElementById('kl-expert-reason').textContent=s.lockdown?'End lockdown in Recovery first.'
        : valid?'Ready to enable. Each request still needs a decision.'
        : value && value!=='EXPERT'?'Type EXPERT exactly, in capitals.'
        : value==='EXPERT'?'Check all three statements to continue.'
        : 'Check all three statements and type EXPERT in capitals.'
    }
    if (key.startsWith('item')) {
      s.importItems = checkedItems();
      control('copy').disabled = !s.importItems.length;
      save();
    }
    if (key.startsWith('update-')) {
      const id = key.slice(7);
      if (event.target.checked) selection.add(id);
      else selection.delete(id);
      control('apply').disabled = !selected().length;
      control('apply').textContent = 'Install selected ('+selected().length+')';
    }
  });
  document.addEventListener('change',event=>{
    const key = event.target.dataset.kl;
    if (key==='source') {
      if (s.importSource===event.target.value) return;
      s.importSource = event.target.value;
      s.sampleFolder = false;
      s.importItems = [];
      render();
      field('source').focus();
    } else if (['checks','channel','schedule','retention'].includes(key)) {
      s[key] = event.target.value;
      if (key==='channel' && selection.size) {
        selection.clear();
        done('Channel changed · Selection cleared');
        return field(key).focus();
      }
      save();
      document.querySelector('.kl-confirm').textContent='Preview preference saved';
    }
  });
  document.addEventListener('click',event=>{
    const target = event.target.closest('[data-lib]');
    if (!target) return;
    const [action,id] = target.dataset.lib.split(':');
    switch(action) {
      case 'go':
        close();
        go(id);
        if(id==='migration')field('source').focus();
        if(id==='backups')field('schedule').focus();
        if(id==='files')document.querySelector('.kl-tabs [aria-pressed=true]')?.focus();
        if(id==='expert')focusSafety(s.expert?'off':'briefing');
        if(id==='firewall')focusSafety('go:expert');
        if(id==='recovery')focusSafety(s.lockdown?'unlock':'lock');
        return;
      case 'cancel': return close();
      case 'back': return back();
      case 'catalog': return catalog();
      case 'info': return details(id);
      case 'file': return details('tide');
      case 'install':
        s.removedPlugins = (s.removedPlugins??['tide']).filter(x=>x!==id);
        setActive(id,false);
        close();
        if(s.route!=='plugins') go('plugins');
        return done('Installed disabled · '+packageName(id));
      case 'remove': return confirm('Remove '+packageName(id)+'?',
        (id==='accounts'?'You will lose the in-game account shortcut. Launcher accounts remain available. ':
        id==='tide'?'This also revokes all Tide grants. ':'Its display will disappear. ')+
        'You can reinstall from Add plugin.', 'uninstall:'+id,'Remove','danger');
      case 'uninstall':
        selection.delete(id);
        (s.removedPlugins??=['tide']).push(id);
        setActive(id,false);
        return done('Removed '+packageName(id));
      case 'detail-toggle':
      case 'toggle': {
        if (s.lockdown || !installed(id)) return;
        setActive(id,!active(id));
        for (const key of ['toggle:'+id,'detail-toggle:'+id]) {
          const toggle = control(key);
          if (!toggle) continue;
          toggle.setAttribute('aria-checked',active(id));
          toggle.textContent = active(id)?'On':'Off';
          document.getElementById(key).textContent = effective(id);
        }
        const notice = document.querySelector('.kl-confirm');
        if (notice) notice.textContent = packageName(id)+(active(id)?' enabled':' disabled');
        save();
        return;
      }
      case 'official':
        s.noOfficial=!s.noOfficial;
        if (s.noOfficial) selection.delete('fps');
        return done(s.noOfficial?'Official source removed':'Restored from sample distribution');
      case 'newsource': return confirm('Add Northlight?',
        'Sample community catalog · northlight.invalid/catalog.json. Anyone can publish a source. Review the publisher before installing any packages. No connection will be made.',
        'community','Add source');
      case 'community':
        s.community=!s.community;
        return done(s.community?'Community source added':'Community source removed');
      case 'refresh':
        target.disabled=true;
        target.textContent='Checking…';
        return setTimeout(()=>{
          if(target.isConnected) {
            if (s.route==='updates') {
              target.disabled=false;
              target.innerHTML=icon('refresh')+' Check now';
              document.querySelector('.kl-confirm').textContent='Offline · Showing cached samples';
              if (document.activeElement===document.body) target.focus();
              return;
            }
            render();
            toast('Offline · Showing cached samples');
          }
        },850);
      case 'folder': {
        const name = folders[id]?.[0] || '';
        const destination = ({Plugins:'plugins',Backups:'backups',Themes:'themes','Shader packs':'video','Resource packs':'packs',Versions:'updates',Worlds:'worlds'})[name];
        return show(name||'Data directory',
          bar(icon('folder')+' Kestrel / Data / '+name)+
          note('Sample location only. In the desktop app, close Kestrel before manually moving files.')+
          (!name?bar(folders.map(([label],i)=>button('folder:'+i,label)).join('')):''),
          destination?button('go:'+destination,'Manage '+name):button('cancel','Done'));
      }
      case 'directory': return confirm('Choose sample folder','Preview '+esc(s.importSource)+' / Personal. No device files are accessed.','preview','Use folder');
      case 'editImport':
      case 'preview':
        if(action==='editImport')s.importItems=previousImport();
        s.sampleFolder=true;
        done(action==='preview'?'Five sample categories found':'Edit your preview');
        return field('item0').focus();
      case 'copy': {
        const items = checkedItems();
        if (!items.length) return;
        s.importSummary=s.importSource+' · '+items.join(', ');
        s.lastImport={source:s.importSource,items};
        s.importProfile=importProfile();
        s.sampleFolder=false;
        return finish('Preview complete · Originals preserved','editImport');
      }
      case 'backup':
        (s.points??=[]).unshift('Backup #'+(++s.backupSequence)+' · '+s.profile+' · '+new Date().toLocaleString());
        return finish('Sample backup created','backup');
      case 'restore': return confirm('Restore this backup?',esc(s.points[id])+' · Simulate restoring settings, layouts and bindings.','restored:'+id,'Restore');
      case 'restored': return finish('Restore preview complete','restore:'+id);
      case 'delete': return confirm('Delete restore point?',esc(s.points[id]),'discard:'+id,'Delete','danger');
      case 'discard':
        s.points.splice(Number(id),1);
        return finish('Restore point removed',s.points.length?'restore:'+Math.min(Number(id),s.points.length-1):'backup');
      case 'pin': case 'skip': case 'resume':
        selection.delete(id);
        (s.held??={})[id] = ({pin:'Pinned to 1.0.0',skip:'Skipped 1.1.0',resume:''})[action];
        return finish(s.held[id]||'Update available',(s.held[id]?'resume:':'pin:')+id);
      case 'apply': {
        const chosen = selected();
        (s.updated??=[]).push(...chosen);
        selection.clear();
        return finish('Sample updates installed','rollback:'+chosen[0]);
      }
      case 'review': return confirm('Review Tide 1.1.0',
        'Community build by Northlight. Source unknown. This version can request sending average FPS to stats.invalid. '+tideReset+' You still decide on network access separately.',
        'upgrade','Install without grants');
      case 'upgrade': revoke(true); (s.updated??=[]).push('tide'); return finish('Tide updated · Access reset','rollback:tide');
      case 'rollback': return confirm('Roll back '+releases[id][0]+'?', 'Return to sample version 1.0.0. '+
        (id==='tide'?tideReset:'Plugin permissions stay unchanged.'),'revert:'+id,'Roll back');
      case 'revert':
        s.updated=s.updated.filter(x=>x!==id);
        if(id==='tide') revoke(true);
        return finish('Restored 1.0.0',id==='tide'?'review':'pin:'+id);
      case 'request': return request();
      case 'decide':
        if (s.lockdown || (!s.expert && Number(id)<3)) return;
        if (id==='1') sessions.set(s.profile,independent());
        if (['2','4'].includes(id)) (s.tideGrants??=[]).push({profile:s.profile,sample:independent(),decision:decisions[id]});
        log('Tide · '+decisions[id]);
        return safetyDone('Sample decision · '+decisions[id],grantAction());
      case 'forget':
        s.tideGrants=(s.tideGrants||[]).filter(item=>!inScope(item)||!refusal(item));
        log('Tide · Denial forgotten');
        return safetyDone('Denial forgotten · Access remains blocked','request');
      case 'revoke': case 'revokeAll':
        revoke(action==='revokeAll');
        log(action==='revokeAll'?'Tide · Access revoked for all profiles':'Profile decision revoked',action==='revokeAll');
        return safetyDone('Access revoked',grantAction());
      case 'clear': s.auditLog=[]; return safetyDone('History cleared · Permissions unchanged',grantAction());
      case 'enable':
        if (!canEnable()) return;
        s.expert=true;
        return safetyDone('Expert Mode enabled · No access granted','off');
      case 'off': s.expert=false; revoke(true); return safetyDone('Expert Mode off · Access revoked','briefing');
      case 'lock': case 'disable':
        Object.keys(packages).forEach(key=>setActive(key,false));
        if (action==='disable') return safetyDone('All plugins disabled · Access revoked','disable');
        s.lockdown=true;
        s.expert=false;
        log('Lockdown activated',true);
        if (s.route!=='recovery') go('recovery');
        return safetyDone('Lockdown active · All grants revoked','unlock');
      case 'unlock': s.lockdown=false; return safetyDone('Lockdown ended · Plugins remain disabled','lock');
      case 'display': s.shader='Kestrel'; s.fullscreen=false; return safetyDone('Display reset','display');
    }
  });
})();
