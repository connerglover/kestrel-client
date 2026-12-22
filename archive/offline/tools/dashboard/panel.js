'use strict';
const $=id=>document.getElementById(id)
const areas={
 home:['Overview','M3 3h7v7H3z M14 3h7v7h-7z M3 14h7v7H3z M14 14h7v7h-7z'],
 agents:['Sub-agents','M16 21v-2a5 5 0 0 0-5-5H8a5 5 0 0 0-5 5v2 M13.5 7a4 4 0 1 1-8 0a4 4 0 1 1 8 0 M17 4a4 4 0 0 1 0 7.5 M18 14a5 5 0 0 1 3 5v2'],
 game:['Gameplay','M3 12h5l3-9 4 18 3-9h4'],
 renderer:['Renderer','M3 7l9-5 9 5v10l-9 5-9-5z M3 7l9 5 9-5 M12 12v10'],
 gui:['GUI & HUD','M3 4h18v16H3z M3 9h18 M10 9v11'],
 launcher:['Launcher','M4 3l17 9-17 9z'],
 core:['Core runtime','M8 6l-6 6 6 6 M16 6l6 6-6 6 M14 3l-4 18'],
 plugins:['Plugins','M3 4h7a3 3 0 1 1 5 0h5v7a3 3 0 1 0 0 6v4h-7a3 3 0 1 0-5 0H3z'],
 security:['Security','M12 2l9 4v6q0 6-9 10-9-4-9-10V6z M8 12l3 3 5-6'],
 bench:['Performance','M2 18a10 10 0 1 1 20 0 M12 15l5-7 M3 19h18'],
 research:['Research','M4 3h16v18H4z M8 8h8 M8 12h8 M8 16h4'],
 delivery:['Delivery','M3 8h18v13H3z M2 3h20v5H2z M9 13h6']
}
const priorities={home:['HOST-01','HOST-02','ARC-01','UI-15'],game:['HOST-01','HOST-02'],core:['ARC-01','ARC-07'],renderer:['ARC-03','GPU-01'],gui:['KSS-01','KSS-02'],launcher:['UI-15','UI-16'],plugins:['SDK-01','SDK-02'],security:['SEC-01','SEC-02'],bench:['PERF-07','PERF-02'],delivery:['GATE-00','GATE-01'],research:['RES-09','RES-08']}
const labels={Verified:'Verified',Partial:'Partial',Open:'Open',Blocked:'Blocked',Deferred:'Deferred'}
const icon=k=>'<svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d="'+areas[k][1]+'"/></svg>'
const esc=x=>String(x??'').replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]))
const pct=(a,b)=>b?(100*a/b).toFixed(a&&a<b?1:0):'0'
const meter=(a,b)=>'<span class="meter"><i style="width:'+pct(a,b)+'%"></i></span>'
const count=(rows,s)=>rows.filter(t=>t.status===s).length
const time=s=>new Date(s).toLocaleString('en-US',{month:'short',day:'numeric',hour:'numeric',minute:'2-digit'})
const liveMode=location.protocol==='http:'||location.protocol==='https:'
let data,current,selected,role='Basic',frame=0,prototype='hud',agentFilter='All'
let etag,polling=false
let assignments=[]
const progressKey='kestrel.gameplay.1.8.9.highWater.v2'
let highestShown=0
const gameplayMark=n=>Number.isInteger(n)&&n>0&&n<=100&&(n===100||n%3===0)
function gameplayAlerts(snapshot){
 // Older saved reports used the entire project as the denominator.
 const report=snapshot?.progressAlerts
 if(!report?.total)return null
 const game=snapshot.rows.filter(row=>row.area==='game'&&row.status!=='Deferred')
 return report.total===game.length&&report.verified===count(game,'Verified')?report:null
}
function progressHighWater(){
 // Share only the threshold across tabs. File-mode and private storage may be unavailable.
 try{
  const saved=Number(localStorage.getItem(progressKey))
  if(gameplayMark(saved))highestShown=Math.max(highestShown,saved)
 }catch{}
 return highestShown
}
function nextNotification(next){
 if(!gameplayMark(next))return ''
 const seen=progressHighWater()
 if(seen===100)return ''
 // A regression must not promise a repeat of an already announced milestone.
 const upcoming=next>seen?next:Math.min(100,seen+3)
 return '<small id="next-progress">Next 1.8.9 gameplay notification at '+upcoming+'%</small>'
}
function notifyProgress(report){
 if(!Array.isArray(report?.crossed)||!report.crossed.length||document.hidden)return
 progressHighWater()
 const milestones=report.crossed.filter(n=>gameplayMark(n)&&n>highestShown)
 if(!milestones.length)return
 highestShown=milestones.at(-1)
 try{localStorage.setItem(progressKey,String(highestShown))}catch{}
 const reached=milestones.map(n=>n+'%').join(', ')
 $('progress-alert').hidden=false
 $('progress-message').textContent='1.8.9 gameplay reached '+reached+'. '+report.verified+' of '+report.total+
  ' requirements verified ('+report.percent+'%).'
}
$('dismiss-progress').onclick=()=>{
 $('progress-alert').hidden=true
 $('progress-message').textContent=''
}
document.addEventListener('visibilitychange',()=>notifyProgress(gameplayAlerts(data)))
function activity(team,now=Date.now()){
 return team.agents.map(a=>{
  if(a.state!=='Running')return a
  const observed=Date.parse(a.observed??team.observed)
  return !Number.isFinite(observed)||now-observed>=120000?{...a,state:'Stale'}:a
 })
}
const agentCount=state=>assignments.filter(a=>a.state===state).length
const reported=s=>Number.isFinite(Date.parse(s))?new Date(s).toLocaleString('en-US',{month:'short',day:'numeric',hour:'numeric',minute:'2-digit',second:'2-digit'}):'unknown'
function nav(){
 const running=agentCount('Running')
 $('sidebar').innerHTML='<a class="brand" href="#home"><svg viewBox="0 0 120 120">'+data.brand+'<use href="#profile"/></svg>Kestrel</a><nav>'+Object.keys(areas).map(k=>
 (k==='game'?'<div class="label">Work areas</div>':'')+'<a href="#'+k+'" '+(current===k?'aria-current="page"':'')+'>'+icon(k)+areas[k][0]+(k==='agents'?'<small title="'+running+' running" aria-label="'+running+' running">'+running+'</small>':'')+'</a>').join('')+'</nav><footer><span class="dot"></span> Local reports<br><small>'+time(data.generated)+'</small></footer>'
 $('crumb').innerHTML='Development <span> / </span> '+areas[current][0]
}
function progress(rows){
 const total=rows.filter(t=>t.status!=='Deferred'),n=count(total,'Verified')
 const reminder=current==='game'?nextNotification(gameplayAlerts(data)?.next):''
 const sorted=['Verified','Partial','Blocked','Open'].flatMap(k=>total.filter(t=>t.status===k))
 return '<section class="progress"><div class="total"><div><div class="label">Verified completion</div><strong>'+pct(n,total.length)+'<em>%</em></strong></div><div class="fraction"><b>'+n+'</b> / '+total.length+' requirements</div></div>'+
 '<div class="track" aria-label="Requirement map">'+sorted.map(t=>'<a tabindex="-1" class="'+t.status+'" href="#'+t.id+'" title="'+esc(t.id+' · '+t.title+' · '+t.status)+'" aria-label="'+t.id+'"></a>').join('')+'</div>'+
 '<div class="legend">'+['Verified','Partial','Blocked','Open'].map(k=>'<a href="#list-'+k+'" data-list="'+k+'"><i class="'+k+'"></i>'+labels[k]+' <b>'+count(rows,k)+'</b></a>').join('')+
 '<details class="info"><summary>How it counts</summary><p>One equal segment per active requirement. Only verified items count toward completion. Partial work earns no credit. '+count(rows,'Deferred')+' deferred items excluded. This measures coverage, not time remaining.</p></details></div>'+reminder+'</section>'
}
function row(t){
 return '<a class="row" href="#'+t.id+'" data-task-status="'+t.status+'"><i class="'+t.status+'"></i><code>'+t.id+'</code><span>'+esc(t.title)+'</span><small>'+t.status+'</small><b>›</b></a>'
}
function group(key,title,items,open=false,empty='None reported',reports=[]){
 const agents=reports.map(a=>'<a href="#'+a.task+'" class="row" data-agent="'+esc(a.id)+'"><i class="assignment-dot" data-state="'+esc(a.state)+'"></i><code>Agent</code><span>'+esc(a.work)+' · '+esc(a.id)+'</span><small>'+(a.estimate==null?'No estimate':a.estimate+'%')+'</small><b>›</b></a>').join('')
 return '<details id="list-'+key+'" class="group" '+(open?'open':'')+'><summary>'+title+' <small>'+items.length+' tasks'+(reports.length?' · '+reports.length+' assignments':'')+'</small></summary>'+(items.length||reports.length?items.map(row).join('')+agents:'<p>'+empty+'</p>')+'</details>'
}
function queue(rows){
 const todo=rows.filter(t=>!['Verified','Deferred'].includes(t.status))
 const reports=assignments.filter(a=>current==='home'||a.area===current)
 const active=reports.filter(a=>a.state==='Running')
 const running=todo.filter(t=>active.some(a=>a.task===t.id))
 const ready=todo.filter(t=>t.status!=='Blocked'&&!running.includes(t))
 const preferred=priorities[current].map(id=>ready.find(t=>t.id===id)).filter(Boolean)
 const next=[...new Set([...preferred,...ready.filter(t=>t.status==='Open'),...ready])].slice(0,2)
 const remaining=todo.filter(t=>!next.includes(t)&&!running.includes(t))
 return '<section class="queue"><h2>Task queue</h2>'+group('Verified','Finished',rows.filter(t=>t.status==='Verified'),false,'None verified yet.',reports.filter(a=>a.state==='Complete'))+
 group('Running','In progress',running,true,'No active assignment in the latest report.',active)+
 group('Next','Up next',next,true,'No other scheduled work.')+
 group('Remaining','Remaining work',remaining)+
 (count(rows,'Deferred')?group('Deferred','Deferred',rows.filter(t=>t.status==='Deferred')):'')+'</section>'
}
function proof(t){
 if(!t?.evidence||t.evidence==='—')return 'No evidence recorded.'
 return esc(t.evidence.replace(/\[([^\]]+)\]\([^)]+\)/g,'$1'))
}
function evidenceNotes(heading,ids){
 const items=ids.map(id=>data.rows.find(t=>t.id===id)).filter(Boolean)
 if(!items.length)return '<section><h2>'+esc(heading)+'</h2><p>Unreported in this snapshot.</p></section>'
 return '<section><h2>'+esc(heading)+'</h2>'+items.map(t=>
  '<a class="note" href="#'+t.id+'"><b>'+(t.id.startsWith('GATE-')?'Stage '+esc(t.stage)+' · ':'')+esc(t.title)+'</b><p>'+proof(t)+'</p><code>'+t.status+' · '+t.id+' ↗</code></a>'
 ).join('')+'</section>'
}
function workspace(){
 const files=['Cargo.toml','Cargo.lock'].map(name=>{
  const found=data.workspace?.[name]
  return name+' '+(found===true?'present':found===false?'absent':'unreported')
 })
 return '<p id="workspace">Project root · '+files.join(' · ')+'</p>'
}
function overview(){
 const stale=agentCount('Stale')
 const status=id=>data.rows.find(t=>t.id===id)?.status??'Unreported'
 return '<div class="pair"><a href="#game" class="callout"><div class="label">Java Edition 1.8.9</div><b>Authorized native host · '+status('HOST-01')+'</b><p>Real gameplay and launcher · '+status('GATE-02')+'</p></a><a href="#agents" class="callout"><div class="label">Sub-agents</div><b>'+agentCount('Running')+' running · '+agentCount('Complete')+' finished</b><p>'+(stale?'<span class="activity-status">'+stale+' stale</span> · ':'')+'Snapshot '+reported(data.team.observed)+'</p></a></div>'+
 '<section><h2>Work areas</h2><div class="areas">'+Object.keys(areas).slice(2).map(k=>{
 const rows=data.rows.filter(t=>t.area===k&&t.status!=='Deferred'),done=count(rows,'Verified')
 return '<a href="#'+k+'">'+icon(k)+'<span>'+areas[k][0]+'</span>'+meter(done,rows.length)+'<small>'+done+' / '+rows.length+'</small></a>'}).join('')+'</div></section>'
}
function recentActivity(){
 const events=Array.isArray(data.activity)?data.activity.slice(0,12):[]
 const names={Running:'Started',Complete:'Finished',Blocked:'Blocked',Idle:'Idle'}
 const rows=events.map(e=>
  '<li><time datetime="'+esc(e.observed)+'">'+reported(e.observed)+'</time>'+
  '<div><span data-state="'+esc(e.state)+'">'+esc(names[e.state])+'</span> · <b>'+esc(e.id)+'</b>'+
  '<small>'+esc(e.work)+' · '+esc(e.task)+'</small></div><small>'+esc(e.running)+' running</small></li>'
 ).join('')
 return '<details id="recent-activity" class="group"'+($('recent-activity')?.open?' open':'')+'>'+
  '<summary>Recent activity'+(events.length?'<small>Latest '+events.length+'</small>':'')+'</summary>'+
  (rows?'<ol>'+rows+'</ol>':'<p>No recorded assignment changes.</p>')+'</details>'
}
function agentsView(){
 const total=assignments.length,n=agentCount('Complete'),stale=agentCount('Stale')
 const track=assignments.map(a=>{
  const label=esc(a.id+' · '+a.state+' · '+a.work)
  return '<a class="assignment-dot" data-state="'+esc(a.state)+'" href="#'+a.task+'" aria-label="'+label+'" title="'+label+'"></a>'
 }).join('')
 const filtered=assignments.filter(a=>agentFilter==='All'||a.state===agentFilter)
  .sort((a,b)=>Number(b.state==='Running')-Number(a.state==='Running'))
 const empty=total
  ?'<div id="empty-roster"><p role="status" id="roster-message">No assignments match the '+esc(agentFilter)+' filter.</p>'+
   '<button type="button" id="show-all-agents" aria-describedby="roster-message">Show all</button></div>'
  :'<p role="status">No assignments in the latest report.</p>'
 return '<section class="progress"><div class="activity"><div class="activity-count"><b>'+agentCount('Running')+'</b> / '+total+' running</div>'+
 '<div class="activity-meta">'+(stale?'<span class="activity-status">'+stale+' stale</span> · ':'')+'Snapshot '+reported(data.team.observed)+'</div></div>'+
 '<div class="total"><div><div class="label">Assignments finished</div><strong>'+pct(n,total)+'<em>%</em></strong></div><div class="fraction"><b>'+n+'</b> / '+total+' agents</div></div>'+
 '<div class="track">'+track+'</div><p>Running reports expire after two minutes. Estimates apply to the current assignment only. Finished research can leave a feature blocked.</p></section>'+
 '<section><div class="tabs">'+['All','Running','Complete','Stale','Blocked','Idle'].map(s=>tab('team',s,s===agentFilter)).join('')+'</div>'+
 (filtered.map(a=>'<a class="agent" data-agent="'+esc(a.id)+'" data-state="'+esc(a.state)+'" href="#'+a.task+'"><b>'+esc(a.id)+'</b><div>'+esc(a.work)+'<small>'+areas[a.area][0]+' · '+a.task+' · '+reported(a.observed??data.team.observed)+'</small></div><span>'+esc(a.state)+'</span><div>'+(a.estimate==null?'Unreported':a.estimate+'%'+meter(a.estimate,100))+'</div></a>').join('')||empty)+'</section>'
}
function tab(kind,label,on){return '<button data-'+kind+'="'+label+'" aria-pressed="'+on+'">'+label+'</button>'}
function reviewer(){
 const r=data.reviews.find(r=>r.role===role)
 return '<section><h2>Reviewer session</h2><div class="tabs">'+['Basic','Medium','Expert'].map(s=>tab('review',s,s===role)).join('')+'</div>'+
 (r?'<p>'+esc(r.scope)+'</p>'+r.checks.map(c=>'<details class="check"><summary><i class="'+(c.result==='pass'?'Verified':'Blocked')+'"></i><small>'+esc(c.result)+'</small>'+esc(c.title)+'</summary><p>'+esc(c.observation)+'</p><p><b>Recommendation</b> · '+esc(c.action)+'</p><button data-surface="'+c.surface+'">Inspect '+esc(c.surface)+'</button></details>').join(''):'<p>Review pending</p>')+'</section>'
}
function preview(){
 return '<section id="preview"><h2>Design review <small>Owner review pending</small></h2><div class="tabs">'+['hud','identity','launcher'].map(k=>tab('surface',k,k===prototype)).join('')+'<a class="standalone" href="../../prototypes/'+prototype+'.html" target="_blank" rel="noopener">Open full size ↗</a></div><iframe title="Interactive design preview" sandbox="allow-scripts" src="../../prototypes/'+prototype+'.html"></iframe></section>'
}
function gallery(){
 const r=data.renders,f=r.frames?.[frame]
 if(!f)return '<p>No saved GPU frames.</p>'
 return '<section><h2>Render studies <small>'+r.width+' × '+r.height+'</small></h2><div class="gallery"><img src="renders/'+f.file+'" alt="Offscreen alpine landscape at '+f.name+'"><div class="tabs">'+r.frames.map((s,i)=>tab('frame',s.name,i===frame)).join('')+'</div></div><p>'+esc(r.adapter)+' · '+esc(r.backend)+' · wgpu '+esc(r.wgpu)+' · '+f.wall_ms.toFixed(3)+' ms</p><p>'+esc(r.method)+'</p><details class="check"><summary>Readback evidence</summary><p>Raw SHA-256 · '+esc(f.readback_sha256)+'</p><p>PNG SHA-256 · '+esc(f.png_sha256)+'</p></details></section>'
}
function nativeCapture(){
 const n=data.native
 if(!n || !/^native-[a-z0-9_]{8}$/.test(n.directory))return ''
 const base='../../out/dashboard/'+n.directory+'/'
 return '<section class="native"><h2>Historical render <small>CPU replay</small></h2>'+
 '<a href="'+base+'view.png" target="_blank" rel="noopener"><img alt="Oak and stone blocks on flat grass after placement, breaking and a jump" src="'+base+'view.png"></a>'+
 '<p>'+Number(n.ticks)+' ticks · '+Number(n.wall)+' against a wall · '+Number(n.air)+' airborne · landed</p>'+
 '<p>This archived replay used a simplified camera and local textures. It provides no evidence of a playable session or GPU performance.</p>'+
 '<a href="'+base+'ticks.csv" download>Save tick log ↓</a></section>'
}
function custom(k){
 if(k==='home')return overview()
 if(k==='gui')return reviewer()+preview()
 if(k==='renderer')return gallery()+nativeCapture()
 if(k==='launcher')return preview()+reviewer()
 if(k==='game')return evidenceNotes('Authorized native host',['HOST-01'])+
  '<p>Gameplay requires an existing native Java Edition 1.8.9 host with documented rights and interfaces.</p>'+
  evidenceNotes('Real gameplay',['GATE-02','HOST-05','HOST-06','HOST-08'])+
  evidenceNotes('Integration and access',['HOST-02','HOST-03','HOST-04','HOST-07'])+
  (data.rows.some(t=>t.id==='HOST-09')?evidenceNotes('Historical checks',['HOST-09']):'')+nativeCapture()
 if(k==='core')return workspace()+evidenceNotes('Offline runtime',['ARC-01','ARC-07','UI-15','KSS-01','SDK-01'])+
  evidenceNotes('Checks and delivery',['QA-01','QA-03','GATE-01'])
 if(k==='plugins')return evidenceNotes('First plugin contracts',['SDK-01','SDK-02','CAT-01'])
 if(k==='security')return evidenceNotes('Trust boundaries',['SEC-08','SEC-10','EXT-09'])
 if(k==='delivery')return workspace()+evidenceNotes('Verification',['QA-01','QA-02','QA-03','QA-04'])+
  evidenceNotes('Milestones',data.rows.filter(t=>t.id.startsWith('GATE-')).map(t=>t.id))
 const cases={
 research:['Source coverage','143 manifest entries|51 stable · 50 beta · 42 alpha|RES-02','403 catalog entries|Five public lists and 32 feature routes|RES-06','38,400 samples|75 offscreen transfer trials|RES-08'],
 bench:['Offscreen readback · p50','Vulkan via wgpu|57.35 µs in the repeat trial. DX12 measured 83.3 µs.|RES-08','Raw Vulkan|45.5 µs. Bevy on Vulkan measured 60.7 µs.|RES-08','Game comparison|Readback time cannot establish FPS.|PERF-03']
 }[k]
 return '<section><h2>'+cases[0]+'</h2>'+cases.slice(1).map(c=>{const [title,desc,id]=c.split('|');return '<a class="note" href="#'+id+'"><b>'+esc(title)+'</b><p>'+esc(desc)+'</p><code>'+id+' ↗</code></a>'}).join('')+'</section>'
}
function detail(t){
 const a=assignments.filter(a=>a.task===t.id)
 const e=esc(t.evidence).replace(/\[([^\]]+)\]\(([^)]+)\)/g,(_,s,p)=>/^(?:[a-z-]+\.md|\.\.\/(?:README\.md|TODO\.md|AGENTS\.md|Kestrel-Goal\.md|prototypes\/[a-z]+\.html))(?:#[\w-]+)?$/i.test(p)?'<a href="../../docs/'+p+'" target="_blank" rel="noopener">'+s+' ↗</a>':s)
 return '<a class="back" href="#'+t.area+'">← '+areas[t.area][0]+'</a><h1>'+esc(t.title)+'</h1><div class="label">'+t.id+' · Stage '+esc(t.stage)+' · '+t.status+'</div>'+meter(Number(t.status==='Verified'),1)+
 '<section class="spec"><h2>Acceptance test</h2><p>'+esc(t.accept)+'</p><h2>Dependencies</h2><p>'+esc(t.needs).replace(/[A-Z]+-\d+/g,id=>data.rows.some(r=>r.id===id)?'<a href="#'+id+'">'+id+'</a>':id)+'</p><h2>Evidence</h2><p>'+(e==='—'?'No evidence recorded.':e)+'</p>'+a.map(x=>'<p>'+esc(x.id)+' · '+esc(x.work)+' · '+x.state+'</p>').join('')+'</section>'
}
function draw(preservePreview=false){
 const id=location.hash.slice(1)
 selected=data.rows.find(t=>t.id===id)
 current=selected?.area||(Object.hasOwn(areas,id)?id:'home')
 const rows=data.rows.filter(t=>current==='home'||t.area===current)
 const html=selected?detail(selected)+queue(rows):
 (current==='home'&&data.milestone?'<p class="label">'+esc(data.milestone)+'</p>':'')+
 '<h1>'+(current==='home'?'Project overview':areas[current][0])+'</h1>'+(current==='agents'?agentsView()+recentActivity():progress(rows)+custom(current)+queue(rows))
 nav()
 document.title='Kestrel · '+(selected?.id||areas[current][0])
 const previewNode=preservePreview&&$('preview')
 if(previewNode&&!selected&&(current==='gui'||current==='launcher')){
  // Detaching an iframe, even momentarily, destroys the user's prototype edits.
  const template=document.createElement('template')
  template.innerHTML=html
  const sections=[...template.content.children]
  const split=sections.findIndex(section=>section.id==='preview')
  for(const node of [...$('content').children])if(node!==previewNode)node.remove()
  previewNode.before(...sections.slice(0,split))
  previewNode.after(...sections.slice(split+1))
 }else $('content').innerHTML=html
}
function connection(state,label){
 const indicator=$('connection')
 if(!indicator)return
 indicator.hidden=false
 indicator.dataset.state=state
 if(indicator.textContent!==label)indicator.textContent=label
 const checked=new Date().toLocaleString()
 indicator.title=(liveMode?'Checked '+checked:'Saved report')+
  (data?' · Snapshot '+new Date(data.generated).toLocaleString():'')
}
async function poll(){
 if(polling)return
 polling=true
 try{
  const headers=etag?{'If-None-Match':etag}:{}
  const response=await fetch('/api/state',{
   cache:'no-store',headers,mode:'same-origin',redirect:'error',signal:AbortSignal.timeout(8000)
  })
  if(response.status===200){
   const report=await response.json()
   const tag=response.headers.get('ETag')
   window.kestrelUpdate(report,!!tag&&tag!==etag)
   etag=tag
  }else if(response.status!==304||!data){
   throw new Error('Report unavailable')
  }
  connection('live','Live')
 }catch{
  connection('offline','Retrying')
  if(!data)$('content').textContent='Waiting for a report. Retrying automatically.'
 }finally{
  polling=false
  // Age saved assignments even on 304, offline retries and unchanged snapshots.
  if(data)window.kestrelUpdate(data)
 }
}
function refresh(){
 if(liveMode)return poll()
 const s=document.createElement('script')
 s.src='../../out/dashboard/state.js?'+Date.now()
 s.onload=()=>{s.remove();connection('waiting','Saved')}
 s.onerror=()=>{s.remove();connection('offline','Unavailable');$('notice').textContent='Report unavailable. Run python tools/dashboard/refresh.py in the project.'}
 document.head.append(s)
}
function disclosureKey(node){
 return node.id||node.querySelector('summary').textContent
}
window.kestrelUpdate=(d,changed=false)=>{
 if(!d?.generated||!Array.isArray(d.rows)||!d.rows.length||!Array.isArray(d.team?.agents))
  throw new Error('Invalid report')
 const next=activity(d.team)
 if(!changed&&data?.generated===d.generated&&next.length===assignments.length&&
  next.every((a,i)=>a.state===assignments[i].state))return
 const focusedControl=document.activeElement
 const expanded=new Map([...document.querySelectorAll('details')].map(node=>[disclosureKey(node),node.open]))
 const x=window.scrollX,y=window.scrollY,side=$('sidebar').scrollTop
 const previous=data,previousAssignments=assignments
 data=d
 assignments=next
 try{draw(true)}catch(error){data=previous;assignments=previousAssignments;throw error}
 for(const node of document.querySelectorAll('details')){
  const key=disclosureKey(node)
  if(expanded.has(key))node.open=expanded.get(key)
 }
 if($('finder').open){
  const top=$('finder').scrollTop
  const focused=document.activeElement.closest('#matches a')?.hash
  matches()
  if(focused)document.querySelector('#matches a[href="'+focused+'"]')?.focus({preventScroll:true})
  $('finder').scrollTop=top
 }else if(focusedControl&&!focusedControl.isConnected&&document.hasFocus()&&document.activeElement===document.body){
  // Restore only the control that actually had focus before this redraw.
  const {team,agent}=focusedControl.dataset
  if(team)document.querySelector('[data-team="'+CSS.escape(team)+'"]')?.focus({preventScroll:true})
  else if(agent||focusedControl.id==='show-all-agents'){
   const row=agent&&document.querySelector('[data-agent="'+CSS.escape(agent)+'"]')
   const target=row||$('show-all-agents')||document.querySelector('[data-team][aria-pressed="true"]')
   target?.focus({preventScroll:true})
  }
  else if(focusedControl.matches('summary')&&focusedControl.parentElement?.id)
   $(focusedControl.parentElement.id)?.querySelector('summary')?.focus({preventScroll:true})
 }
 $('sidebar').scrollTop=side
 window.scrollTo(x,y)
 $('notice').textContent=''
 notifyProgress(gameplayAlerts(d))
}
function navigate(){
 document.body.classList.remove('show')
 $('menu').setAttribute('aria-expanded','false')
 prototype=location.hash==='#launcher'?'launcher':'hud'
 if(data)draw()
 window.scrollTo(0,0)
 $('content').focus({preventScroll:true})
}
function matches(){
 const query=$('query').value.toLowerCase().trim()
 $('matches').innerHTML=data.rows.filter(t=>[t.id,t.title,t.accept,t.evidence].join(' ').toLowerCase().includes(query)).map(row).join('')||'<p>No matching tasks.</p>'
}
$('query').oninput=matches
$('search').onclick=()=>{if(data){$('finder').showModal();$('query').value='';matches();$('query').focus()}}
$('refresh').onclick=()=>{refresh();$('refresh').animate([{transform:'rotate(0)'},{transform:'rotate(360deg)'}],{duration:350})}
$('menu').onclick=()=>$('menu').setAttribute('aria-expanded',document.body.classList.toggle('show'))
document.addEventListener('keydown',e=>{
 if(e.key==='/'&&!$('finder').open){e.preventDefault();$('search').click()}
 if(e.key==='Escape'&&document.body.classList.contains('show'))$('menu').click()
})
document.addEventListener('click',e=>{
 const b=e.target.closest('a, button')
 if(!b)return
 const d=b.dataset
 if(b.closest('#finder')&&b.tagName==='A')$('finder').close()
 if(b.closest('nav')&&b.hash===location.hash)navigate()
 if(d.list){
   e.preventDefault()
   const targets=[...document.querySelectorAll('.queue [data-task-status]')].filter(a=>a.dataset.taskStatus===d.list)
   if(!targets.length){$('notice').textContent='No '+d.list.toLowerCase()+' tasks in this area.';setTimeout(()=>$('notice').textContent='',1800);return}
   for(const a of targets)a.closest('details').open=true
   targets[0].focus()
 }else if(d.frame){frame=data.renders.frames.findIndex(f=>f.name===d.frame);b.closest('section').outerHTML=gallery()}
 else if(d.review){role=d.review;b.closest('section').outerHTML=reviewer()}
 else if(d.surface){prototype=d.surface;$('preview').outerHTML=preview();$('preview').scrollIntoView({block:'start'})}
 else if(b.id==='show-all-agents'){
  agentFilter='All'
  draw()
  document.querySelector('[data-team="All"]').focus()
 }
 else if(d.team){agentFilter=d.team;draw()}
 for(const key of ['review','surface','frame','team'])if(d[key])document.querySelector('.tabs [data-'+key+'="'+d[key]+'"]')?.focus({preventScroll:true})
})
addEventListener('hashchange',navigate)
prototype=location.hash==='#launcher'?'launcher':'hud'
connection('waiting',liveMode?'Waiting':'Loading')
refresh()
if(liveMode)setInterval(refresh,2000)
else setInterval(()=>{if(!document.hidden&&!$('finder').open)refresh()},12000)
