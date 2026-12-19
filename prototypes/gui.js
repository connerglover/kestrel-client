(()=>{
'use strict'
const $=id=>document.getElementById(id), views=Object.create(null), stack=[]
const paths={play:"M5 3l15 9-15 9Z",plus:"M12 4v16M4 12h16",edit:"M4 16L17 3l4 4L8 20l-5 1Z M14 6l4 4",trash:"M4 6h16M9 6V3h6v3M6 6l1 15h10l1-15M10 10v7m4-7v7",back:"M20 12H4m7-7-7 7 7 7",right:"M9 5l7 7-7 7",down:"M5 9l7 7 7-7",settings:"M8 4l2-2h4l1 3 3 1 3 3-1 3 1 3-3 4-3 0-1 3h-4l-2-3H5l-3-5 2-2-1-4 3-3Z M16 12a4 4 0 1 1-8 0 4 4 0 1 1 8 0",user:"M16 8a4 4 0 1 1-8 0 4 4 0 1 1 8 0M4 21a8 6 0 0 1 16 0",folder:"M3 5h7l2 2h9v13H3Z",check:"M4 12l5 5L20 6",search:"M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0M15 15l6 6",world:"M22 12a10 10 0 1 0-20 0 10 10 0 1 0 20 0M2 12h20M12 2q-9 10 0 20 9-10 0-20",heart:"M12 21 3 12C-2 4 8 0 12 7 16 0 26 4 21 12Z",layers:"M2 8l10-5 10 5-10 5ZM2 13l10 5 10-5M2 18l10 5 10-5",shield:"M12 2l9 4v5q0 7-9 11-9-4-9-11V6Z M8 12l3 3 5-6",refresh:"M4 11a8 8 0 0 1 15-4l2 3m0-6v6h-6M3 14l2 3a8 8 0 0 0 15-4M3 20v-6h6",grid:"M3 3h7v7H3ZM14 3h7v7h-7ZM3 14h7v7H3ZM14 14h7v7h-7Z",keyboard:"M2 5h20v14H2ZM6 9h1m4 0h1m4 0h1M8 15h8",star:"M12 2l3 7h7l-5 5 1 7-6-3-6 3 1-7-5-5h7Z",x:"M5 5l14 14M5 19 19 5",sliders:"M2 8h8m4 0h8M2 16h12m4 0h4M10 5v6M16 13v6",download:"M12 2v13m-5-5 5 5 5-5M3 16v5h18v-5",eye:"M2 12Q12-3 22 12 12 27 2 12M15 12a3 3 0 1 0-6 0 3 3 0 1 0 6 0",box:"M3 7l9-5 9 5v10l-9 5-9-5ZM3 7l9 5 9-5M12 12v10",menu:"M3 6h18M3 12h18M3 18h18",monitor:"M2 4h20v13H2ZM12 17v4m-5 0h10",home:"M3 11l9-8 9 8v10h-6v-7H9v7H3Z",images:"M3 3h18v18H3ZM3 17l5-5 4 4 4-5 5 6M8 7h1",volume:"M3 9h4l6-5v16l-6-5H3ZM17 8q4 4 0 8M20 5q6 7 0 14",spark:"M12 2q1 9 10 10-9 1-10 10-1-9-10-10 9-1 10-10Z",lock:"M5 10h14v11H5ZM8 10V7a4 4 0 0 1 8 0v3",trophy:"M6 3h12v6a6 6 0 0 1-12 0ZM6 5H2q0 6 4 6M18 5h4q0 6-4 6M12 15v6m-5 0h10",palette:"M12 3a9 9 0 1 0 0 18c4 0-2-6 4-6q6 0 5-5a9 9 0 0 0-9-7M7 11h1M10 7h1M15 8h1M7 15h1",copy:"M9 9h12v12H9ZM5 15H3V3h12v2",file:"M5 3h9l5 5v13H5ZM14 3v6h5",arrow:"M4 12h16m-7-7 7 7-7 7",pin:"M9 3h6v5l4 6H5l4-6ZM12 14v8",clock:"M22 12a10 10 0 1 0-20 0 10 10 0 1 0 20 0M12 6v6l4 2",cloud:"M6 18a4 4 0 0 1 0-8 6 6 0 0 1 12 0 4 4 0 0 1 0 8Z",power:"M12 2v10M7 5a9 9 0 1 0 10 0"}
paths.tools=paths.sliders
paths.compass="M22 12a10 10 0 1 0-20 0 10 10 0 1 0 20 0M17 7l-3 7-7 3 3-7Z M10 10l4 4"
const esc=x=>String(x??'').replace(/[&<>"']/g,c=>'&#'+c.charCodeAt(0)+';')
const icon=x=>'<svg class="gicon" viewBox="0 0 24 24" aria-hidden="true"><path d="'+(paths[x]||paths.grid)+'"/></svg>'
const tip=t=>'<span tabindex="0" role="note" class="sim-tip" aria-label="'+esc(t)+'" data-tip="'+esc(t)+'">i</span>'
const assigned=name=>s.profiles.filter(key=>s.bindingsByProfile?.[key]===name||(key===s.profile&&name===s.account))
const workspace=document.documentElement.hasAttribute('data-workspace')
const store=workspace?'kestrel-workspace-v1':'kestrel-walkthrough-v1'
const s={route:'welcome',game:false,activeWorld:'',account:'Robin',accounts:['Robin','Finch'],profile:'Competitive',profiles:['Competitive','Minimal'],servers:[{name:'Summit',address:'summit.example',favorite:true},{name:'Meadow',address:'meadow.example',favorite:true}],worlds:[{name:'Pine Ridge',mode:'Survival'}],fov:90,volume:65,shader:'Kestrel',fullscreen:false,experience:'Modern',compact:false,accent:'#ffa567',expert:false,disabled:[],motion:true,wallpaper:'Valley',launchBehavior:'Minimize'}
if(workspace)Object.assign(s,{accent:'#83dbaa',wallpaper:'Alpenglow'})
try{Object.assign(s,JSON.parse(localStorage.getItem(store)))}catch{}
// Older visits persisted the default on first render. Only migrate that
// implicit choice. An applied Twilight theme or manual color is intentional.
if(workspace&&!s.workspaceTheme&&!s.manualAccent&&s.accent==='#c1b8ff')s.accent='#83dbaa'
s.bindingsByProfile??={};s.bindingsByProfile[s.profile]=s.account
// A first visit to Accounts can precede opening Profiles. Pin the initial
// assignments before switching so untouched profiles keep their player.
for(const profile of s.profiles)s.bindingsByProfile[profile]??=s.account
const looks=['Familiar','Modern','Custom']
const accentColors={'#ffa567':'Orange','#93c5fd':'Blue','#8ee2c4':'Mint','#d6adff':'Lavender','#ffa8bb':'Pink'}
const accentName=hex=>accentColors[hex]??(workspace&&['#83dbaa','#08603c'].includes(hex)?'Slate':'Custom')
if(!looks.includes(s.experience))s.experience='Modern'
const hudNames=['Competitive','Minimal']
const hudIndex=profile=>Number((s.spaces?.items?.[profile]?.preset??profile)==='Minimal')
function defaultHud(minimal){
 const base={x:24,y:76,color:'#ffffff',background:'#151920',radius:minimal?2:7,opacity:minimal?73:92,visible:true,locked:false}
 return {
  fps:{...base,scale:100,label:'FPS',position:'after'},
  keystrokes:{...base,y:136,scale:100,visible:!minimal,mouse:true,cps:true}
 }
}
s.hud??={profiles:[defaultHud(false),defaultHud(true)],selections:['keystrokes','fps']}
function useLayout(profile){
 const hud=s.hud
 hud.index=hudIndex(profile)
 hud.sel=hud.selections?.[hud.index]??(hud.index?'fps':'keystrokes')
}
useLayout(s.profile)
const inSetup=()=>stack[0]==='welcome'
s.customProfile??=s.experience==='Custom'?s.profile:'Minimal'
s.customMenu??='Right'
s.customStyle??='Modern'
const mouseDisplay=keys=>!keys.mouse?'Hidden':keys.cps?'With CPS':'Buttons only'
function hudSummary(layers,short=false){
 const items=[]
 if(hudLayerShown(layers,'fps'))items.push('Frame rate')
 if(hudLayerShown(layers,'keystrokes')){
  const keys=layers.keystrokes
  if(!keys.mouseOnly)items.push('keys')
  if(keys.mouse)items.push(short?(keys.cps?'clicks':'mouse'):keys.cps?'click rate':'mouse buttons')
 }
 if(!items.length)return 'Counters hidden'
 const summary=items.join(', ')+(items.length===1?' only':'')
 return summary[0].toUpperCase()+summary.slice(1)
}
// Older drafts paused the mouse display when movement keys were hidden.
if(!s.independentMouse){
 if(s.customProfile==='Minimal')s.customMouse='Hidden'
 for(const draft of [...Object.values(s.customDrafts??{}),...Object.values(s.setupDrafts??{})]){
  if(draft.setupProfile==='Minimal')draft.setupMouse='Hidden'
 }
 s.independentMouse=true
}
s.customMouse??=mouseDisplay(s.hud.profiles[0].keystrokes)
// A look can override the mouse display without altering either saved HUD layout.
function displayLayers(look=s.experience,profile=s.profile,mouse=hudIndex(profile)===hudIndex(s.customProfile)?s.customMouse:null){
 const layers=s.hud.profiles[hudIndex(profile)]
 if(look!=='Custom'||!mouse)return layers
 const keys=layers.keystrokes
 return {...layers,keystrokes:{...keys,mouse:mouse!=='Hidden',cps:mouse==='With CPS',
  visible:keys.visible||mouse!=='Hidden',mouseOnly:!keys.visible}}
}
const draftKeys=['setupProfile','setupMenu','setupStyle','setupMouse']
const presetProfile=look=>look==='Familiar'?'Minimal':'Competitive'
const savedSource=()=>s.customSource??'Custom'
const draftSource=()=>s.setupSource??savedSource()
const draftLabel=source=>'From '+source
function savedDraft(source){
 if(source===savedSource())return {setupProfile:s.customProfile,setupMenu:s.customMenu,setupStyle:s.customStyle,setupMouse:s.customMouse}
 return s.customDrafts?.[source]??{
  setupProfile:presetProfile(source),setupMenu:source==='Familiar'?'Center':'Left',setupStyle:source,
  setupMouse:source==='Familiar'?'Hidden':mouseDisplay(s.hud.profiles[0].keystrokes)
 }
}
const draftFor=source=>s.setupDrafts?.[source]??savedDraft(source)
const draftSources=()=>[...new Set([savedSource(),...Object.keys(s.customDrafts??{}),...Object.keys(s.setupDrafts??{})])]
function hudLayerShown(layers,id){
 return layers[id].visible&&!s.lockdown&&!s.removedPlugins?.includes(id)&&!s.disabled.includes(id)
}
// A preset can have an older custom draft. Show what Home uses first and
// keep that draft intact, even if the player changed profile on Home.
function homeLook(){
 if(!s.setupFromHome||(s.experience==='Custom'&&s.profile===s.customProfile))return null
 const {position,style}=savedMenu(),keys=displayLayers().keystrokes
 return {setupProfile:s.profile,setupMenu:position,setupStyle:style,setupMouse:keys.visible?mouseDisplay(keys):'Hidden'}
}
const activeLook=()=>s.setupLook?null:homeLook()
function updateDraft(key,value){
 const active=activeLook()
 if(key==='setupSource'){
  if(value===''){
   delete s.setupLook
   delete s.setupSource
   return
  }
  s.setupLook='Custom'
  s.setupSource=value
  return
 }
 if(active){
  let source=s.experience
  const used=draftSources()
  for(let n=2;used.includes(source);n++)source=s.experience+' '+n
  s.setupLook='Custom'
  s.setupSource=source
 }
 const source=draftSource()
 s.setupDrafts={...s.setupDrafts,[source]:{...(active??draftFor(source)),[key]:value}}
}
function focusLookEditor(){
 document.querySelector('.kcustom select')?.focus({preventScroll:true})
}
function editHomeLook(){
 s.setupFromHome=true
 stack.push('welcome')
 go('themes',true)
 focusLookEditor()
}
function editSetupLook(){
 const {look}=previewLook()
 if(look!=='Custom'){
  const draft=draftFor(look)
  s.setupDrafts={...s.setupDrafts,[look]:draft}
  s.setupSource=look
 }
 s.setupLook='Custom'
 go('themes')
 focusLookEditor()
}
// Preserve an open draft made before separate preset drafts were added.
for(const key of draftKeys){
 if(s[key]!=null){updateDraft(key,s[key]);delete s[key]}
}
function previewLook(){
 const look=s.setupLook??s.experience
 const active=activeLook()
 const {setupProfile:customProfile,setupMenu:customMenu,setupStyle:customStyle,setupMouse:customMouse}=active??draftFor(draftSource())
 const profile=(active||look==='Custom')?customProfile:presetProfile(look)
 return {look,profile,customProfile,customMenu,customStyle,customMouse,accent:s.setupAccent??s.accent,wallpaper:s.setupWallpaper??s.wallpaper}
}
function setupChanged(){
 const {look,profile,accent,wallpaper}=previewLook()
 const draftChanged=Object.entries(s.setupDrafts??{}).some(([source,draft])=>{
  const saved=savedDraft(source)
  return draftKeys.some(key=>draft[key]!==saved[key])
 })
 return look!==s.experience||profile!==s.profile||draftSource()!==savedSource()||draftChanged||accent!==s.accent||
  wallpaper!==s.wallpaper||(s.setupManualAccent!=null&&s.setupManualAccent!==s.manualAccent)
}
function savedMenu(){
 return {position:s.experience==='Familiar'?'Center':s.experience==='Modern'?'Left':s.customMenu,
  style:s.experience==='Custom'?s.customStyle:s.experience}
}
function skipSetup(){
 if(!setupChanged())return go('home')
 const {position:menu,style}=savedMenu()
 const stats=hudSummary(displayLayers())
 modal('Discard appearance changes?',`
  <p>Skipping discards your edits and opens Home with these saved settings.</p>
  <div class="ksaved"><strong>Saved look you’ll keep · ${esc(s.experience)}</strong>
   <div>${esc(style)} buttons · ${esc(menu)} menu</div>
   <div>${esc(s.profile)} profile · ${stats}</div>
   <div>${esc(s.wallpaper)} background · ${esc(accentName(s.accent))} ${esc(s.accent.toUpperCase())}</div></div>
  <div class="actions"><button data-dismiss autofocus>Keep editing</button><button class="danger" data-action="go:home">Discard and skip</button></div>`)
}
function finishSetup(){
 const hex=$('setupHex')
 if(hex?.getAttribute('aria-invalid')==='true'){
  hex.focus()
  return
 }
 const {look,profile,customProfile,customMenu,customStyle,customMouse,accent,wallpaper}=previewLook()
 s.customDrafts={...s.customDrafts,[savedSource()]:savedDraft(savedSource()),...s.setupDrafts}
 if(!activeLook()){
  s.customSource=draftSource()
  Object.assign(s,{experience:look,customProfile,customMenu,customStyle,customMouse})
 }
 Object.assign(s,{accent,wallpaper})
 if(s.setupManualAccent)s.manualAccent=s.setupManualAccent
 // A chosen swatch or typed value stays fixed even if it matches Slate today.
 if(workspace&&s.setupAccent)s.workspaceTheme={...s.workspaceTheme,accent,manualAccent:true}
 if(!s.profiles.includes(profile))s.profiles.push(profile)
 choose(profile,false)
 go('home')
}
let timer
function toast(t){const el=$('status');el.textContent=t;el.hidden=false;clearTimeout(timer);timer=setTimeout(()=>el.hidden=true,3300)}
// A temporary player can be selected on several profiles. Keep all such
// names in memory and persist each profile's last durable selection instead.
const sessionPlayers=new Set(),savedPlayers=new Map(),previousPlayers=new Map()
function savedPlayer(profile){
 const prior=savedPlayers.get(profile)
 return s.accounts.includes(prior)?prior:s.accounts.find(name=>!sessionPlayers.has(name))||''
}
function restoredProfiles(name){
 return s.profiles.filter(key=>sessionPlayers.has(s.bindingsByProfile[key])&&savedPlayer(key)===name)
}
function playerScope(name){
 const active=assigned(name),restored=restoredProfiles(name)
 const details=[sessionPlayers.has(name)?'Session only':'Saved locally']
 if(active.length)details.push(active.join(', '))
 if(restored.length)details.push('After reload: '+restored.join(', '))
 if(details.length===1)details.push('No linked profiles')
 return esc(details.join(' · '))
}
function accountSnapshot(){
 const bindingsByProfile=Object.fromEntries(s.profiles.map(profile=>{
  const player=s.bindingsByProfile[profile]
  if(player&&!sessionPlayers.has(player))savedPlayers.set(profile,player)
  return [profile,sessionPlayers.has(player)?savedPlayer(profile):player]
 }))
 if(!sessionPlayers.size)return s
 const temporary=sessionPlayers.has(s.account)
 return {...s,bindingsByProfile,accounts:s.accounts.filter(name=>!sessionPlayers.has(name)),
  account:temporary?savedPlayer(s.profile):s.account,
  ...(temporary&&s.activeWorld?{activeWorld:'',route:'title'}:{})}
}
function save(){try{localStorage.setItem(store,JSON.stringify(accountSnapshot()))}catch{toast('Storage unavailable. Changes last for this visit.')}}
function close(){document.body.append($('tooltip'));$('sheet').close();$('tooltip').hidden=true}
let pluginScroll=0,pluginControl
document.addEventListener('focusin',e=>{
 if(e.target.matches('#main[data-route="plugins"] .kl-row button[data-lib]'))pluginControl=e.target.dataset.lib
})
function modal(title,html){document.body.append($('tooltip'));$('tooltip').hidden=true;const el=$('sheet');el.innerHTML='<div class="spread"><h2 id="sheetTitle">'+esc(title)+'</h2><button class="square quiet" aria-label="Close" data-dismiss>'+icon('x')+'</button></div>'+html;if(!el.open)el.showModal()}
function render(){
 const main=$('main'),same=main?.dataset.route===s.route,scroll=same?main.scrollTop:0
 if(main?.dataset.route==='plugins')pluginScroll=main.scrollTop
 const setup=inSetup()&&s.route==='migration'
 const full=inSetup()||['title','worlds','servers','world','pause','quick','hud','welcome'].includes(s.route)
 const accent=inSetup()||s.route==='welcome'?previewLook().accent:s.accent
 applyAccent(accent)
 document.body.classList.toggle('compact',s.compact);document.body.classList.toggle('still',!s.motion)
 $('tooltip').hidden=true
 const content='<main id="main" tabindex="-1" data-route="'+esc(s.route)+'">'+(setup?'<div class="return-setup"><button data-action="go:welcome">'+icon('back')+' Back to setup</button></div>':'')+(views[s.route]?.()??'<div class="page">In progress</div>')+'</main>'
 const shell=!s.game&&!full
 $('app').innerHTML=window.Workspace ? window.Workspace.frame(content,shell,mark) : (shell?rail():'')+content
 if(!same)$('main').classList.add('arrive')
 if(s.route==='plugins'){
  const list=$('main')
  list.scrollTop=pluginScroll
  if(!same){
   const control=pluginControl&&list.querySelector(`button[data-lib="${pluginControl}"]:enabled`)
   const target=control||list
   target.focus({preventScroll:true})
  }
 }else $('main').scrollTop=scroll
 save()
}
let quickOrigin='world',quickTool='',serverOrigin='',pinnedServer=null,hudOrigin=''
function go(r,replace=false){
 const previous=s.route
 const leavingSettings=!!$('ks-search')
 const fromHome=s.setupFromHome
 if(r==='welcome'||r==='home')delete s.setupFromHome
 if(r==='home'){
  for(const key of ['setupLook','setupSource','setupDrafts','setupAccent','setupManualAccent','setupWallpaper'])delete s[key]
 }
 if(!Object.hasOwn(views,r)){toast('This screen is still being designed.');return}
 if(r==='hud'){
  hudOrigin=document.activeElement.closest('[data-action="go:hud"]')?'[data-action="go:hud"]':
   document.activeElement.closest('[data-settings="go-hud"]')?'[data-settings="go-hud"]':'#ws-search'
 }
 if(r==='servers'&&previous!=='pause'){
  pinnedServer=null
  serverOrigin=previous==='home'?(document.activeElement.closest('.ws-favorites')?'.ws-all':'#ws-nav [data-action="go:servers"]'):''
  if(serverOrigin==='.ws-all')window.K.clearServerFilters()
 }
 if(previous==='pause'&&r==='servers'&&serverOrigin)stack.push('home')
 if(r==='quick'&&['pause','world'].includes(previous)){
  window.K.resetQuick()
  quickOrigin=previous
  quickTool=''
 }
 if(previous==='quick')quickTool=r
 close();$('status').hidden=true
 if(['title','home','world','welcome'].includes(r)){stack.length=0;if(r!=='world')s.activeWorld='';s.game=r!=='home'&&r!=='welcome'}
 else if(!replace&&s.route!==r)stack.push(s.route)
 if(r==='accounts'&&s.game&&!s.activeWorld&&s.disabled.includes('accounts')){toast('Account controls are available in the launcher.');return}
 s.route=r;s.inSetup=inSetup();render()
 if(workspace&&['worlds','servers'].includes(r)){
  const search=document.querySelector('[data-p-find]')
  search?.focus()
  if(search){
   const end=search.value.length
   search.setSelectionRange(r==='worlds'?0:end,end)
  }
 }
 if(workspace&&r==='settings')$('ks-search')?.focus()
 if(r==='quick'){
  const tool=quickTool&&document.querySelector('.p-quick [data-play="'+quickTool+'"]')
  const target=tool||document.querySelector('.p-quick [data-p-find]')
  target?.focus({preventScroll:true})
 }
 if(workspace&&r==='pause'){
  const from=previous==='quick'?'quick':leavingSettings?'settings':'world'
  document.querySelector('.p-pause [data-play="'+from+'"]')?.focus()
 }
 if(workspace&&r==='world')$('main')?.focus({preventScroll:true})
 if(workspace&&r==='home'&&['servers','worlds'].includes(previous)){
  const pin=previous==='servers'&&pinnedServer&&document.querySelector('[data-action="join:'+s.servers.indexOf(pinnedServer)+'"]')
  const source=pin||(previous==='servers'&&serverOrigin&&document.querySelector(serverOrigin))
  const target=source||document.querySelector('#ws-nav [data-action="go:'+previous+'"]')
  target?.focus()
 }
 if(workspace&&r==='home'&&previous==='title')$('ws-play')?.focus({preventScroll:true})
 if(workspace&&r==='home'&&leavingSettings)document.querySelector('#ws-nav [data-action="go:settings"]')?.focus()
 else if(r==='home'&&['themes','welcome'].includes(previous))document.querySelector('.kh-launch button, #ws-play')?.focus({preventScroll:true})
 if(r==='welcome'&&['themes','migration'].includes(previous)){
  const trigger=previous==='migration'?'[data-action="go:migration"]':fromHome?'.klooks [aria-checked=true]':'[data-action=custom]'
  document.querySelector(trigger)?.focus()
 }
}
function back(){if($('sheet').open)return close()
 if(s.route==='welcome')return skipSetup()
 if(s.route==='quick'&&stack.at(-1)===quickOrigin)stack.pop()
 const fixed={world:'pause',pause:'world',quick:quickOrigin,title:'home',home:'home'}
 go(fixed[s.route]||stack.pop()||(s.game?(s.activeWorld?'pause':'title'):'home'),true)}
window.K={views,editHomeLook,defaultHud,s,go,back,render,save,esc,tip,icon,toast,modal,close,inSetup,homeLook,previewLook,hudIndex,accentColors,accentName,displayLayers,hudSummary,draftKeys,draftSource,draftSources,draftLabel,updateDraft,hudLayerShown,applyAccent}
const mark='<svg class="falcon" aria-hidden="true" viewBox="0 0 44 40"><path fill="currentColor" fill-rule="evenodd" d="M1 3 27 9 40 16 43 22 33 20 27 24 22 37 9 23 21 26 12 17 24 20ZM25 13 30 17 34 16Z"/></svg>'
const act=(a,label,ic,cl='')=>`<button data-action="${a}" class="${cl}" aria-label="${esc(label)}" title="${esc(label)}">${ic?icon(ic):''}<span>${esc(label)}</span></button>`
const nav=(r,label,ic)=>act('go:'+r,label,ic,'quiet '+(s.route===r?'on':''))
function rail(){
 return `<nav aria-label="Launcher" id="rail">
 <div class="kbrand">${mark}<span>Kestrel</span></div>
 ${nav('home','Home','home')}${nav('profiles','Profiles','layers')}${nav('plugins','Plugins','box')}${nav('files','Files','folder')}
 <div class="kl-space"></div>
 ${nav('updates','Updates','download')}${nav('firewall','Firewall','shield')}${nav('recovery','Recovery','refresh')}${nav('settings','Settings','settings')}
 <button class="quiet kperson" data-action="go:accounts" aria-label="Accounts" title="Accounts"><b>${esc(s.account.slice(0,1)||'?')}</b><span>${esc(s.account||'Add account')}</span>${icon('right')}</button></nav>`
}
const opt=(xs,v)=>xs.map(x=>`<option ${x===v?'selected':''}>${esc(x)}</option>`).join('')
views.home=()=>{
 const profileDetails=hudSummary(displayLayers())
 const {position,style}=savedMenu()
 const source=savedSource()
 const draft=s.experience==='Custom'&&source!=='Custom'?draftLabel(source):''
 return `<div class="landing ${s.wallpaper==='Dusk'?'dusk':s.wallpaper==='Graphite'?'mono':''}">
 <section class="kh-hero"><div class="kh-top spread">
 <div class="kh-look"><strong>Game menu · ${esc(s.experience)}${draft?' <small>'+esc(draft)+'</small>':''}</strong>
 <span>${esc(position)} position · ${esc(style)} buttons · All profiles</span>
 <span class="kh-colors">${esc(s.wallpaper)} background <i></i> ${esc(s.accent.toUpperCase())}</span></div>
 <div class="kh-actions">${act('edit-look','Edit look','edit','quiet')}${act('go:themes','Theme studio','palette','quiet')}</div></div>
 <div class="kh-copy"><h1>Kestrel</h1><p>Java Edition &nbsp;·&nbsp; 1.8.9 &nbsp;·&nbsp; Offline preview ${tip('Play opens sample menus. No game, connection or plugins will run.')}</p>
 <div class="row kh-launch">${act('go:title','Play','play','primary')}<label>${icon('layers')}<span>Play profile</span><select id="pickProfile" aria-label="Play profile">${opt(s.profiles,s.profile)}</select></label></div>
 <div class="kh-meta">${act('go:accounts',s.account||'Add account','user','quiet')}<span>·</span>${act('go:profiles',profileDetails,'layers','quiet')}</div>
 </div></section>
 <section class="kh-list"><div class="spread"><h2>Favorite servers</h2>${act('browse','All servers','right','quiet')}</div>
 ${s.servers.some(t=>t.favorite)?s.servers.map((v,i)=>v.favorite?`<button class="kh-server" data-action="join:${i}"><i>${icon(i%2?'world':'spark')}</i><span>${esc(v.name)}<small>${esc(v.address)}</small></span><span>Join ${icon('arrow')}</span></button>`:'').join(''):'<p>Star a server in Multiplayer to add a shortcut.</p>'}
 </section></div>`
}
// Keep the chosen fill exact. Lift small marks and outlines on graphite.
function applyAccent(hex){
 if(!/^#[a-f0-9]{6}$/i.test(hex))hex='#ffa567'
 const rgb=hex.slice(1).match(/../g).map(x=>parseInt(x,16))
 const luminance=channels=>channels.reduce((sum,c,i)=>{
  const v=c/255
  return sum+[.2126,.7152,.0722][i]*(v<=.04045?v/12.92:((v+.055)/1.055)**2.4)
 },0)
 const level=luminance(rgb)
 // Retain the hue of a dark accent when lifting its contrast on graphite.
 const peak=Math.max(...rgb),span=peak-Math.min(...rgb)
 const tint=rgb.map(c=>255-(peak-c)*70/Math.max(span,30))
 let mark=rgb
 for(let step=1;step<=20&&luminance(mark)<.42;step++){
  mark=rgb.map((c,i)=>Math.round(c+(tint[i]-c)*step/20))
 }
 const root=document.documentElement.style
 root.setProperty('--accent',hex)
 root.setProperty('--on-accent',level<.18?'#fff':level<.22?'#000':'#101419')
 root.setProperty('--hot',mark===rgb?hex:'#'+mark.map(v=>v.toString(16).padStart(2,'0')).join(''))
 root.setProperty('--accent-edge',level<.25?'var(--hot)':'transparent')
 document.documentElement.toggleAttribute('data-accent-lift',mark!==rgb)
}
views.welcome=()=>{
 const {look,customProfile,customMenu,customMouse}=previewLook()
 const source=draftSource()
 const customStats=hudSummary(displayLayers('Custom',customProfile,customMouse),true)
 const experiences=[
  ['monitor','Centered menu · '+hudSummary(displayLayers('Familiar','Minimal'),true)],
  ['keyboard','Left menu · '+hudSummary(displayLayers('Modern','Competitive'),true)],
  ['sliders',`${customMenu==='Center'?'Centered':esc(customMenu)} menu · ${customStats}`]
 ]
 const resume=look!=='Custom'&&draftSources().includes(look)
 const editLabel=look==='Custom'?'Edit Custom':resume?'Resume '+look+' draft':'Customize '+look
 const skipNote=setupChanged()?'Skip discards edits and keeps '+s.experience+'.':'Skip keeps '+s.experience+'.'
 const importNote=s.importSummary?'Last preview · '+s.importSummary:'Optional · Preview an import from another launcher.'
 return `<div class="kstart"><section>
 <header class="spread"><div class="kbrand">${mark} Kestrel</div><div class="kskip"><p id="skipNote">${esc(skipNote)}</p><button class="quiet" aria-describedby="skipNote" data-action="skip">Skip setup</button></div></header>
 <div class="kbody">
 <div><h1>Choose your look</h1><p>Your profile saves what you see during play.</p>
 <div class="kmodes"><div class="klooks" role="radiogroup" aria-label="Starting look">${experiences.map(([symbol,description],i)=>`
 <button role="radio" aria-labelledby="look-${i}" aria-describedby="look-info-${i}" aria-checked="${look===looks[i]}" tabindex="${look===looks[i]?0:-1}" data-action="exp:${i}">${icon(symbol)}
 <span><strong id="look-${i}">${looks[i]}</strong>${i===2&&source!=='Custom'?'<small class="kdraft">'+esc(draftLabel(source))+'</small>':''}<small id="look-info-${i}">${description}</small></span>
 <span class="kcheck">${look===looks[i]?icon('check'):''}</span></button>`).join('')}</div>
 <div class="kedit-row"><button class="kedit" data-action="custom">${icon('edit')}${editLabel}</button>${resume?'<p>Preset shown</p>':''}</div></div>
 </div>
 <div class="kexample" aria-live="polite">
 ${window.K.lookPreview()}
 </div></div>
 <footer class="spread">
 <div class="ksetup-meta"><div class="kimport">${act('go:migration','Import','folder')}<p>${esc(importNote)}</p></div>
 <p class="kprivacy-line">${icon('shield')} <span class="privacy-note">Local preview · No login or telemetry</span></p></div>
 <div class="kfinish">${act('finish','Continue to Home','arrow','primary')}</div></footer>
 </section></div>`
}
function heading(title,copy){return `<div class="row">${act('back','Back','back','square kh-icon quiet')}<h1>${title}</h1></div><p>${copy}</p>`}
views.accounts=()=>`<section class="page stack kh-page">${heading('Accounts','Choose a sample player for <strong>'+esc(s.profile)+'</strong>. Switching affects only this profile.')}
 ${s.accounts.map((name,i)=>`<div class="kh-entry" role="group" aria-labelledby="player-${i}">
 <i aria-hidden="true">${esc([...name][0])}</i><div><h3 id="player-${i}" tabindex="-1">${esc(name)}</h3>
 <p>${playerScope(name)}</p></div>
 ${name===s.account?'<b>'+icon('check')+' Selected</b>':act('use:'+i,'Switch','user')}
 ${act('forget:'+i,'Remove '+name,'trash','square kh-icon quiet')}</div>`).join('')||'<p>No players saved. Add a sample player to get started.</p>'}
 <div class="row">${act('add','Add account','plus','primary')}<p role="status" id="player-status"></p></div></section>`
views.profiles=()=>`<section class="page stack kh-page">${heading('Profiles','Choose a layout and plugin set before playing. '+tip('The walkthrough previews sharing and plugin choices. No packages or files are imported.'))}
 ${s.profiles.map((name,i)=>`<div class="kh-entry"><i>${icon('layers')}</i><div><h3>${esc(name)}</h3><p>${esc(s.bindingsByProfile?.[name]||'Uses active player')} · ${name==='Minimal'?'FPS only':name==='Competitive'?'FPS and keystrokes':'Custom layout'}</p></div>${name===s.profile?'<b>Active</b>':act('choose:'+i,'Select')}${act('copy:'+i,'Duplicate '+name,'copy','square kh-icon quiet')}${act('share:'+i,'Share','arrow','quiet')}${act('manage:'+i,'Edit '+name,'edit','quiet square kh-icon')}</div>`).join('')}
 <div class="row">${act('new','New profile','plus','primary')}${act('go:plugins','Manage plugins','box')}${act('go:hud','Edit HUD','layers')}</div></section>`
function choose(name,refresh=true){
 if(!s.profiles.includes(name))return
 if(s.activeWorld&&s.bindingsByProfile[name]&&s.bindingsByProfile[name]!==s.account){toast('Disconnect before selecting a different player.');return}
 s.bindingsByProfile??={}
 s.bindingsByProfile[s.profile]=s.account
 window.K.switchSpace?.(s.profile,name)
 s.profile=name
 if(s.accounts.includes(s.bindingsByProfile[name]))s.account=s.bindingsByProfile[name]
 useLayout(name)
 if(refresh)render()
}
function showPlayers(name,message,added=false){
 render()
 $('player-status').textContent=message
 const i=s.accounts.indexOf(name)
 const focus=added?document.querySelector('[data-action="use:'+i+'"]'):$('player-'+i)
 const target=focus||document.querySelector('[data-action="add"]')
 target?.focus()
}
function switchTo(name){
 const swap=()=>{
  const leave=!!s.activeWorld
  if(leave)s.activeWorld=''
  if(s.account&&!sessionPlayers.has(s.account))previousPlayers.set(s.profile,s.account)
  s.account=name;s.bindingsByProfile[s.profile]=name;close()
  const message=name+' selected for '+s.profile
  if(leave){go('title');toast(message)}else showPlayers(name,message)
 }
 if(!s.activeWorld)return swap()
 modal('Disconnect first?',`<p>Leave ${esc(s.activeWorld)} before switching to ${esc(name)}.</p><div class="actions"><button data-dismiss>Cancel</button><button id="swap" class="primary">Disconnect and switch</button></div>`)
 $('swap').onclick=swap
}
function forgetPlayer(i){
 const name=s.accounts[i],affected=assigned(name),remaining=s.accounts.filter(v=>v!==name)
 const restored=restoredProfiles(name),saved=remaining.filter(v=>!sessionPlayers.has(v))
 const selected=s.account===name,leave=selected&&s.activeWorld
 const previous=previousPlayers.get(s.profile)
 // Assigning a temporary player here could hide an unchosen saved fallback.
 // A session override remains available through Switch after removal.
 const options=saved.length?saved:remaining
 const replacement=selected&&options.includes(previous)?previous:
  options.includes(s.account)?s.account:options[0]
 const scope=remaining.length===saved.length?'':saved.length?
  '<p>Choose a saved player. You can switch to a temporary player afterward.</p>':
  '<p>Only temporary players remain. No player will be selected on reload.</p>'
 const impact=affected.length?`<p>Affected profiles · ${esc(affected.join(', '))}</p>
  ${remaining.length?`${scope}<label class="row">Replace with <select id="replacement">${opt(options,replacement)}</select></label>`:
  '<p>No player will be selected.</p>'}`:restored.length?'':'<p>No profiles use this player.</p>'
 const onReload=restored.length?`<p>${esc(restored.join(', '))} will keep the temporary player until reload.</p>
  ${saved.length?`<label class="row">After reload <select id="restored-player">${opt(saved,saved[0])}</select></label>`:
  '<p>No saved player will remain after reload.</p>'}`:''
 modal('Remove '+name+'?',`<div class="stack">${impact}${onReload}
  ${leave?'<p>You will leave '+esc(s.activeWorld)+' before switching players.</p>':''}</div>
  <div class="actions"><button data-dismiss>Cancel</button><button class="danger" id="forget">Remove</button></div>`)
 $('forget').onclick=()=>{
  const next=$('replacement')?.value||''
  if(leave)s.activeWorld=''
  s.accounts.splice(i,1);sessionPlayers.delete(name)
  for(const key of affected)s.bindingsByProfile[key]=next
  for(const map of [savedPlayers,previousPlayers])for(const [key,value] of map)if(value===name)map.delete(key)
  const restore=$('restored-player')?.value
  if(restore)for(const key of restored){
   savedPlayers.set(key,restore)
   previousPlayers.set(key,restore)
  }
  if(selected)s.account=next
  close()
  const message='Removed '+name+(selected&&next?' · '+next+' selected':'')
  if(leave){go('title');toast(message)}else showPlayers(s.account,message)
 }
}
function create(kind,i){
 const player=kind==='add',names=player?s.accounts:s.profiles
 modal(player?'Add account':kind==='new'?'New profile':'Duplicate profile',`<form id="kcreate" class="stack"><label>${player?'Sample player':'Profile name'}<input required name="alias" maxlength="28" autocomplete="off" value="${kind==='copy'?esc(s.profiles[i]+' copy'):''}"></label>
 ${player?`<p role="alert" id="alias-error" class="danger" hidden></p>
 <label class="row"><input type="checkbox" name="session" aria-describedby="session-help"> Session only</label>
 <p id="session-help">Use a made-up name. Session players disappear on reload. Other names stay in this browser.</p>`:`<label>Player<select name="player">${opt(s.accounts,s.account)}</select></label><p>${kind==='copy'?'Copies ordinary preferences only. Permissions stay separate.':'You can edit your HUD after selecting this profile.'}</p>`}
 <div class="actions"><button type="button" data-dismiss>Cancel</button><button class="primary">${player?'Add player':'Create profile'}</button></div></form>`)
 const form=$('kcreate');form.elements.alias.focus()
 if(player){
  const input=form.elements.alias
  input.setAttribute('aria-describedby','alias-error')
  input.oninput=()=>{input.removeAttribute('aria-invalid');$('alias-error').hidden=true}
 }
 form.onsubmit=e=>{e.preventDefault();const f=form.elements,name=f.alias.value.trim()
 if(player){
  const duplicate=names.some(v=>v.toLowerCase()===name.toLowerCase())
  if(!name||duplicate||Object.hasOwn(Object.prototype,name)){
   const error=$('alias-error')
   error.textContent=duplicate?'That name is already in use. Choose another.':'Choose a different sample name.'
   error.hidden=false;f.alias.setAttribute('aria-invalid','true');f.alias.focus();f.alias.select()
   return
  }
  names.push(name)
  if(f.session.checked)sessionPlayers.add(name)
  close();showPlayers(name,'Added '+name+' · Switch to select this player',true)
  return
 }
 if(!name||names.includes(name)||Object.hasOwn(Object.prototype,name)){
 f.alias.setCustomValidity('Choose a different name.');f.alias.reportValidity();f.alias.oninput=()=>f.alias.setCustomValidity('');return}
 names.push(name);s.bindingsByProfile??={};s.bindingsByProfile[name]=f.player.value;close();render();toast('Added '+name)}
}
document.addEventListener('change',e=>{
 if(e.target.id==='pickProfile'){choose(e.target.value);$('pickProfile')?.focus({preventScroll:true})}
})
document.addEventListener('click',e=>{
 const el=e.target.closest('[data-action]');if(!el)return
 const [a,id]=el.dataset.action.split(':'),i=Number(id)
 switch(a){
 case 'go':return go(id)
 case 'back':return back()
 case 'exp':
  s.setupLook=looks[i]
  render()
  document.querySelector('.klooks [aria-checked=true]').focus()
  break
 case 'skip':return skipSetup()
 case 'finish':return finishSetup()
 case 'custom':return editSetupLook()
 case 'edit-look':return editHomeLook()
 case 'browse':s.game=true;go('servers');break
 case 'join':
  pinnedServer=s.servers[i]
  serverOrigin='.ws-all'
  window.K.clearServerFilters()
  s.multiplayer=true;s.activeWorld=s.servers[i].name;go('world');break
 case 'choose':return choose(s.profiles[i])
 case 'use':return switchTo(s.accounts[i])
 case 'forget':return forgetPlayer(i)
 case 'add':case 'copy':case 'new':return create(a,i)
 case 'manage':{
  const old=s.profiles[i]
  modal('Edit profile',`<form id="krename" class="stack"><label>Profile name <input required maxlength="28" name="rename" value="${esc(old)}"></label><div class="actions"><button type="button" id="kremove" class="danger" ${old===s.profile?'disabled':''}>Delete profile</button><button class="primary">Save</button></div>${old===s.profile?'<p>Switch profiles before deleting the active one.</p>':''}</form>`)
  $('krename').onsubmit=e=>{
   e.preventDefault()
   const field=e.target.elements.rename,name=field.value.trim()
   if(!name||Object.hasOwn(Object.prototype,name)||(old!==name&&s.profiles.includes(name))){field.setCustomValidity('Enter a unique profile name.');field.reportValidity();field.oninput=()=>field.setCustomValidity('');return}
   if(old!==name){s.profiles[i]=name;if(old===s.profile)s.profile=name;s.bindingsByProfile[name]=s.bindingsByProfile[old];delete s.bindingsByProfile[old]}
   close();render()
  }
  $('kremove').onclick=()=>{modal('Delete '+old+'?',`<p>The sample profile will be removed. Accounts stay available.</p><div class="actions"><button data-dismiss>Cancel</button><button id="remove-profile" class="danger">Delete</button></div>`)
   $('remove-profile').onclick=()=>{s.profiles.splice(i,1);delete s.bindingsByProfile[old];close();render()}}
  break}
 case 'share':{
  const choices=['Theme and layout','Controls','Shader preferences','Plugin names']
  function options(selected){
   modal('Share '+s.profiles[i],`<div class="stack">${choices.map((x,j)=>'<label class="row"><input type="checkbox" '+(selected.includes(x)?'checked':'')+'> '+x+'</label>').join('')}<p>Excludes accounts, permissions and code. ${tip('The native launcher will export selected data to a file.')}</p></div><div class="actions"><button data-dismiss>Cancel</button><button class="primary" id="kshare">Preview export</button></div>`)
   $('kshare').onclick=()=>{const items=[...$('sheet').querySelectorAll('input:checked')].map(x=>x.parentElement.textContent.trim());modal('Export preview · '+s.profiles[i],`<p>${esc(items.join(' · ')||'Nothing selected')}</p><div class="actions"><button id="change-export">Back</button><button class="primary" data-dismiss>Done</button></div>`);$('change-export').onclick=()=>options(items)}
  }
  options(choices);break}
 }
})
views.hud=()=>'<iframe title="HUD editor" id="kh-frame" src="hud.html#walkthrough"></iframe>'
window.addEventListener('message',e=>{
 if(!e.source||e.source!==$('kh-frame')?.contentWindow||e.origin!==window.origin)return
 if(e.data?.type==='hud-ready'){
  const hud=structuredClone(s.hud)
  if(s.experience==='Custom'){
   const keys=hud.profiles[hudIndex(s.customProfile)].keystrokes
   Object.assign(keys,{mouse:s.customMouse!=='Hidden',cps:s.customMouse==='With CPS'})
  }
  const labels=hudNames.map((name,i)=>i===hud.index?s.profile:s.profiles.includes(name)?name:null)
  const inactive=['fps','keystrokes'].filter(id=>s.lockdown||s.removedPlugins?.includes(id)||s.disabled.includes(id))
  e.source.postMessage({type:'hud-open',hud,starters:[defaultHud(false),defaultHud(true)],labels,inactive,accent:document.documentElement.style.getPropertyValue('--hot')},location.protocol==='file:'?'*':location.origin)
 }else if(e.data?.type==='hud-saved'){
  if(s.experience==='Custom'){
   const index=hudIndex(s.customProfile)
   const edited=e.data.hud.profiles[index].keystrokes
   s.customMouse=mouseDisplay(edited)
   const {mouse,cps}=s.hud.profiles[index].keystrokes
   Object.assign(edited,{mouse,cps})
  }
  s.hud=e.data.hud
  if(s.hud.index!==hudIndex(s.profile)){
   const name=hudNames[s.hud.index]
   // Preview can save more than once. Keep the editor's borrowed slot
   // bound to its named copy until the user leaves with Done.
   if(e.data.done&&s.profiles.includes(name))choose(name,false)
   useLayout(s.profile)
  }
  save()
  if(e.data.done){
   back()
   if(document.activeElement===document.body){
    const trigger=hudOrigin&&document.querySelector(hudOrigin)
    const target=trigger?.getClientRects().length?trigger:$('ws-search')||$('main')
    target.focus()
   }
   const confirmation=document.querySelector('.hud-confirm,#main[data-route=plugins] .kl-confirm')
   if(confirmation){
    confirmation.textContent='HUD saved in this preview'
    setTimeout(()=>{
     if(confirmation.textContent==='HUD saved in this preview')confirmation.textContent=''
    },3300)
   }else toast('HUD saved in this preview')
  }
 }
})
document.addEventListener('click',e=>{if(e.target.closest('[data-dismiss]'))close()})
window.addEventListener('keydown',e=>{
 if(e.key==='Escape'&&!$('tooltip').hidden){
  $('tooltip').hidden=true;e.preventDefault();e.stopImmediatePropagation()
 }
},true)
// A tap dismisses Quick. Using right Shift to capitalize search text does not.
let shiftTap=false
window.addEventListener('blur',()=>shiftTap=false)
window.addEventListener('keyup',e=>{
 if(e.code!=='ShiftRight')return
 if(shiftTap&&s.route==='quick'&&!$('sheet').open)back()
 shiftTap=false
})
window.addEventListener('keydown',e=>{
 if(e.code!=='ShiftRight')shiftTap=false
 if($('sheet').open||e.defaultPrevented)return
 if(e.target.matches('.kstart [role=radio]')){
  const buttons=[...e.target.closest('[role=radiogroup]').querySelectorAll('[role=radio]')]
  const i=buttons.indexOf(e.target)
  const next={ArrowRight:i+1,ArrowDown:i+1,ArrowLeft:i-1,ArrowUp:i-1,Home:0,End:buttons.length-1}[e.key]
  if(next!=null){
   e.preventDefault()
   const button=buttons[(next+buttons.length)%buttons.length]
   button.focus({preventScroll:true})
   button.click()
   return
  }
 }
 if(e.key==='Enter'&&s.route==='home'&&e.target===document.body){e.preventDefault();if(!e.repeat)go('title');return}
 if(e.key==='Escape'){e.preventDefault();back()}
 else if(e.code==='ShiftRight'&&!e.repeat&&['world','pause','quick'].includes(s.route)){
  if(s.route==='quick')shiftTap=true
  else go('quick')
 }
})
function hint(e){const el=e.target.closest('[data-tip]'),t=$('tooltip')
 if(!el){t.hidden=true;return}
 const b=el.getBoundingClientRect();($('sheet').open?$('sheet'):document.body).append(t)
 t.textContent=el.dataset.tip;t.hidden=false
 t.style.width=''
 const panel=el.closest('.p-quick .p-panel')
 if(panel){
  const left=panel.getBoundingClientRect().left
  if(left>=220){
   const layers=[...document.querySelectorAll('.p-quick .p-scene > *')]
    .map(layer=>layer.getBoundingClientRect()).filter(r=>r.width&&r.left<left)
   // Fit beside the heading first. A narrower tip can sit to the right
   // of a counter when the keys and coordinates occupy the lower rows.
   const widths=[Math.min(300,left-16),...layers.map(r=>Math.floor(left-r.right-14))]
   for(const width of widths){
    if(width<160||width>300)continue
    t.style.width=width+'px'
    const x=left-t.offsetWidth-8,h=t.offsetHeight
    const positions=[Math.max(4,Math.min(innerHeight-h-4,b.top)),4,...layers.map(r=>r.bottom+5)]
    const y=positions.find(y=>y+h<=innerHeight-4&&layers.every(r=>r.right<=x-5||y+h<=r.top-5||y>=r.bottom+5))
    if(y===undefined)continue
    t.style.left=x+'px'
    t.style.top=y+'px'
    return
   }
   t.style.width=Math.min(300,left-16)+'px'
   t.style.left=(left-t.offsetWidth-8)+'px'
   t.style.top='4px'
   return
  }
 }
 if(el.closest('#ws-nav,.p-library')&&b.right+t.offsetWidth+14<innerWidth){
  t.style.left=(b.right+9)+'px'
  t.style.top=Math.max(4,Math.min(innerHeight-t.offsetHeight-4,b.top+(b.height-t.offsetHeight)/2))+'px'
  return
 }
 t.style.left=Math.max(6,Math.min(innerWidth-t.offsetWidth-6,b.left-12))+'px'
 t.style.top=(b.bottom+t.offsetHeight+10>innerHeight?b.top-t.offsetHeight-8:b.bottom+7)+'px'}
for(const evt of ['mouseover','focusin']) document.addEventListener(evt,hint)
document.addEventListener('focusout',()=>$('tooltip').hidden=true)
document.addEventListener('DOMContentLoaded',()=>{
 const route=location.hash.slice(1)
 if(workspace&&!Object.hasOwn(views,route)){
  s.route='home';s.game=false;s.inSetup=false;s.activeWorld=''
 }
 const restoreSetup=(!route||route==='welcome')&&s.inSetup&&['themes','migration'].includes(s.route)
 if(restoreSetup)stack.push('welcome')
 else if(Object.hasOwn(views,route)){s.route=route;s.game=['title','worlds','servers','world','pause','quick'].includes(route)}
 s.inSetup=inSetup()
 render()
 if(['quick','servers','worlds'].includes(s.route))document.querySelector('[data-p-find]')?.focus()
 if(workspace&&s.route==='worlds')document.querySelector('[data-p-find]')?.select()
 if(workspace&&s.route==='settings')$('ks-search')?.focus()
 if(s.route==='welcome')document.querySelector('.klooks [aria-checked=true]').focus({preventScroll:true})
 if(s.route==='themes'&&s.inSetup)focusLookEditor()
})
})()
