const $=id=>document.getElementById(id), all=q=>[...document.querySelectorAll(q)];
const paths={move:"M12 2v20M2 12h20M9 5l3-3 3 3M5 9l-3 3 3 3M19 9l3 3-3 3M9 19l3 3 3-3",eye:"M2 12Q12 -3 22 12Q12 27 2 12ZM15 12a3 3 0 1 1-6 0 3 3 0 1 1 6 0",off:"M3 3l18 18M3 12q3-6 6-6M12 5q6 0 10 7l-3 4M5 15q5 6 11 3",undo:"M9 5 3 11l6 6M4 11h10q7 0 7 8",redo:"M15 5l6 6-6 6M20 11H10q-7 0-7 8",check:"M4 12l5 5L20 6",grip:"M8 5h.4M8 12h.4M8 19h.4M15 5h.4M15 12h.4M15 19h.4",pin:"M9 3h10l-3 3v5l3 5H5l3-5V6L5 3h4M12 16v6",keys:"M2 6h20v12H2ZM6 10h.5M10 10h.5M14 10h.5M18 10h.5M8 14h8",text:"M5 7V4h14v3M12 4v16M8 20h8",reset:"M3 4v6h6M3 10A9 9 0 1 1 4 17",code:"M7 7l-5 5 5 5M17 7l5 5-5 5M14 4l-4 16",layers:"M2 8l10-5 10 5-10 5ZM2 13l10 5 10-5M2 18l10 5 10-5",tune:"M2 8h8m4 0h8M2 16h12m4 0h4M10 5v6M18 13v6"};
Object.assign(paths,{
 minus:'M5 12h14',plus:'M5 12h14M12 5v14',close:'M6 6l12 12M6 18 18 6',
 palette:'M12 3a9 9 0 1 0 0 18c4 0-2-6 4-6q6 0 5-5a9 9 0 0 0-9-7M7 11h1M10 7h1M15 8h1M7 15h1',
 magnet:'M3 5v8a9 9 0 0 0 18 0V5h-5v8a4 4 0 0 1-8 0V5ZM3 10h5m8 0h5',
 lock:'M5 10h14v11H5ZM8 10V7a4 4 0 0 1 8 0v3',unlock:'M5 10h14v11H5ZM8 10V7a4 4 0 0 1 8 0',
 import:'M12 21V4m-6 6 6-6 6 6M3 15v6h18v-6',export:'M12 3v12m-5-5 5 5 5-5M3 17v4h18v-4',
 trash:'M4 6h16M9 6V3h6v3M6 6l1 15h10l1-15M10 10v7m4-7v7',
 left:'M4 3v18M7 6h13v4H7ZM7 14h8v4H7Z',center:'M12 2v4m0 4v4m0 4v4M3 6h18v4H3ZM7 14h10v4H7Z',right:'M20 3v18M4 6h13v4H4ZM9 14h8v4H9Z'
});
const icon=n=>'<svg aria-hidden="true" viewBox="0 0 24 24"><path d="'+paths[n]+'"/></svg>';
all('[data-icon]').forEach(el=>el.insertAdjacentHTML('afterbegin',icon(el.dataset.icon)));
const props={x:'x',y:'y',scale:'scale',color:'color',background:'background',opacity:'opacity','border-radius':'radius'};
const extras={fps:{label:'label','label-position':'position'},keystrokes:{'mouse-buttons':'mouse','show-cps':'cps'}};
const properties=id=>({...props,...extras[id]});
const fields=Object.values({...props,...extras.fps,...extras.keystrokes});
const draft=document.querySelector('textarea'),names={fps:'FPS counter',keystrokes:'Keystrokes'};
const ids=Object.keys(names), panels=['layers','inspector'];
const clamp=(n,lo,hi)=>Math.max(lo,Math.min(n,hi));
const rect=id=>$(id).getBoundingClientRect();
const playing=()=>document.body.classList.contains('play');
let connectedStarters;
const walkthrough=window.parent!==window && location.hash==='#walkthrough';
const editorKey=key=>walkthrough?'walkthrough-'+key:key;
const storage=editorKey('kestrel-hud-1');
function sendHud(message){
 window.parent.postMessage(message,location.protocol==='file:'?'*':location.origin);
}
function initial(minimal){
 const x=Math.round(innerWidth*(innerWidth<=800?.19:.31)),y=Math.round(innerHeight*.26);
 const shared={x,color:'#ffffff',background:'#151920',radius:minimal?2:7,opacity:minimal?73:92,scale:minimal?80:110,visible:true,locked:false};
 return {fps:{...shared,y,scale:100,label:'FPS',position:'after'},keystrokes:{...shared,y:y+79,visible:!minimal,mouse:true,cps:true}};
}
let profiles=[initial(false),initial(true)],sel='keystrokes',index=0,invalid=false,multi=false;
let selections=['keystrokes','fps'];
const histories=profiles.map(()=>({back:[],next:[]}));
const profile=()=>profiles[index],unit=()=>profile()[sel],snapshot=()=>JSON.stringify(profile());
const selected=()=>multi?ids:[sel];
const moving=()=>selected().filter(id=>profile()[id].visible&&!profile()[id].locked);
function commit(before){
 const h=histories[index];
 if(before!==snapshot()){h.back.push(before);if(h.back.length>100)h.back.shift();h.next=[]}
 buttons();
}
function buttons(){
 const h=histories[index];
 $('undo').disabled=invalid||!h.back.length;$('redo').disabled=invalid||!h.next.length;
 for(const key of ['done','preview','reset','themes','reveal','hidePanels','compactHide'])$(key).disabled=invalid;
 for(const el of all('#alignment button'))el.disabled=invalid||!moving().length;
}
function change(fn){if(invalid)return;const before=snapshot();fn();draw();commit(before)}
function traverse(from,to){
 const h=histories[index];
 if(invalid||!h[from].length)return;
 $('notice').hidden=true;
 h[to].push(snapshot());profiles[index]=JSON.parse(h[from].pop());draw();
}
$('undo').onclick=()=>traverse('back','next');
$('redo').onclick=()=>traverse('next','back');
document.addEventListener('focusout',()=>refreshChrome());
let noticeTimer;
function notify(text){
 clearTimeout(noticeTimer);$('notice').textContent=text;$('notice').hidden=false;
 refreshChrome();noticeTimer=setTimeout(()=>$('notice').hidden=true,2100);
}
// Alignment buttons constrain an axis to the viewport. The saved coordinates
// remain the editing reference. Direct edits release only the affected axis.
function placeUnits(){
 const items=ids.filter(id=>profile()[id].visible);
 const sizes=Object.fromEntries(items.map(id=>{
  const style=getComputedStyle($(id));
  return [id,{width:parseFloat(style.width),height:parseFloat(style.height)}];
 }));
 const projections=axes.map(([axis,size])=>{
  const limit=axis==='x'?innerWidth:innerHeight;
  const pin=axis+'Pin',raw={},max={},pos={};
  for(const id of items){
   const t=profile()[id];
   // Project the original layout first. Apply arrow offsets only after
   // fitting the whole stack so a nudge cannot change its reference edge.
   raw[id]=t[axis]-(t[pin]==null?t[axis+'Offset']??0:0);
   const edge=Math.max(0,Math.floor(limit-sizes[id][size]));
   // Leave room for selection handles when fitting an offscreen position.
   max[id]=t[pin]==null&&raw[id]>edge?Math.max(0,edge-14):edge;
   pos[id]=t[pin]==null?Math.min(raw[id],max[id]):Math.round(max[id]*t[pin]);
  }
  return {axis,size,pin,raw,max,pos};
 });
 if(items.length===2){
  const [a,b]=items;
  const overlaps=()=>projections.every(({pos,size})=>
   pos[a]<pos[b]+sizes[b][size]&&pos[b]<pos[a]+sizes[a][size]);
  // Translate nearby, offscreen elements together. Do not disturb an
  // unrelated layer when the projected rectangles are already separate.
  for(const {size,pin,raw,max,pos} of projections){
   if(items.every(id=>profile()[id][pin]!=null))continue;
   const first=raw[a]<raw[b]?a:b;
   const separated=Math.abs(raw[a]-raw[b])>=sizes[first][size];
   const outside=items.every(id=>raw[id]>max[id]);
   if(!outside&&!(separated&&overlaps()))continue;
   const fixed=items.find(id=>profile()[id][pin]!=null);
   const shift=fixed?pos[fixed]-raw[fixed]:Math.min(...items.map(id=>max[id]-raw[id]));
   for(const id of items)pos[id]=clamp(raw[id]+shift,0,max[id]);
  }
 }
 for(const {axis,size,pos} of projections)for(const id of items){
  const edge=Math.max(0,Math.floor((axis==='x'?innerWidth:innerHeight)-sizes[id][size]));
  pos[id]=clamp(pos[id]+(profile()[id][axis+'Offset']??0),0,edge);
  $(id).style[axis==='x'?'left':'top']=pos[id]+'px';
  $(id).classList.toggle(axis==='x'?'east':'south',pos[id]<12||pos[id]>=edge-12);
 }
}
// Float untouched panels out of the way. Never move a hand-placed panel.
function revealOverlap(){
 if(!$('fps').style.left||playing()||document.body.classList.contains('placing'))return;
 const intersects=(a,b)=>b.width&&b.right>a.left-10&&b.left<a.right+10&&b.bottom>a.top-10&&b.top<a.bottom+10;
 const occupied=ids.filter(k=>profile()[k].visible).map(rect);
 const inspector=$('inspector');
 if(compact&&!Number.isFinite(layout.layers.x)&&occupied.some(r=>intersects(rect('layers'),r)))fitPanel('layers');
 if(compact&&!Number.isFinite(layout.inspector.x)&&!inspector.matches(':has(input[type=range]:active)')){
  if(occupied.some(r=>intersects(rect('inspector'),r)))fitPanel('inspector');
 }
 const layers=rect('layers');
 if(!compact&&!Number.isFinite(layout.layers.x)&&!inspector.matches(':focus-within')&&occupied.some(r=>intersects(layers,r))){
  const spots=occupied.flatMap(b=>[
   [layers.x,b.bottom+16],[b.right+15,layers.y],[b.left-layers.width-15,layers.y]
  ]);
  for(const [x,y] of spots){
   if(x<6||y<72||x+layers.width>innerWidth-6||y+layers.height>innerHeight-6)continue;
   if([...occupied,rect('inspector')].some(b=>intersects(new DOMRect(x,y,layers.width,layers.height),b)))continue;
   $('layers').style.left=x+'px';$('layers').style.top=y+'px';break;
  }
 }
 if(!compact&&!Number.isFinite(layout.inspector.x)&&!inspector.classList.contains('fold')&&!inspector.matches(':has(input[type=range]:active)')){
  const box=rect('inspector');
  const blocked=place=>[...occupied,rect('layers')].some(b=>intersects(place,b));
  if(occupied.some(r=>intersects(box,r))){
   const left=[...occupied.flatMap(b=>[b.x-box.width-22,b.right+22]),innerWidth-box.width-24]
    .filter(x=>x>=10&&x+box.width<=innerWidth-10)
    .sort((a,b)=>Math.abs(a-box.x)-Math.abs(b-box.x))
    .find(x=>!blocked(new DOMRect(x,box.y,box.width,box.height)));
   if(left!==undefined){inspector.style.left=left+'px';inspector.style.right='auto'}
   else{
    const low=Math.ceil(Math.max(...occupied.filter(b=>b.right>box.left-10&&b.left<box.right+10).map(b=>b.bottom)))+16;
    if(innerHeight-low-64>240){
     inspector.style.top=low+'px';
     inspector.style.maxHeight='calc(100dvh - '+(low+64)+'px)';
    }
   }
  }
 }
 const header=document.querySelector('header');
 header.style.translate='';
 const mode=header.getBoundingClientRect();
 const protectedAreas=[...occupied,...panels.map(rect)];
 if(protectedAreas.some(b=>collides(mode,b,4))){
  const xs=[10,innerWidth-mode.width-10,mode.x];
  const ys=[mode.y,4,...occupied.map(b=>b.bottom+16),innerHeight-mode.height-12];
  outer:for(const y of ys)for(const x of xs){
   if(y+mode.height>innerHeight||x<0)continue;
   const option=new DOMRect(x,y,mode.width,mode.height);
   if(protectedAreas.some(b=>collides(option,b,4)))continue;
   header.style.translate=(x-mode.x)+'px '+(y-mode.y)+'px';break outer;
  }
 }
 for(const id of panels){
  const el=$(id);
  el.classList.toggle('covering',occupied.some(b=>intersects(rect(id),b)));
 }

}

// Resolve temporary controls around the actual HUD rectangles and editor chrome.
function collides(a,b,gap=8){
 return b.width>0&&b.right>a.left-gap&&b.left<a.right+gap&&b.bottom>a.top-gap&&b.top<a.bottom+gap;
}
function avoidHint(){
 const hud=ids.map(rect), obstacles=[...hud];
 if(!playing())obstacles.push(...panels.map(rect),rect('mode'),rect('suggestions'));
 for(const id of ['hint','notice']){
  const el=$(id);if(el.hidden)continue;
  el.style.translate='';el.style.visibility='';
  if(id==='notice')el.style.maxWidth='';
  let r=rect(id);if(!r.width)continue;
  const xs=[r.x,10,innerWidth-r.width-10];
  const optional=id==='hint'&&compact&&!playing()&&!el.querySelector('.sample-state.inactive');
  const ys=optional?[r.y]:[r.y,12,innerHeight-r.height-12,...hud.flatMap(b=>[b.bottom+12,b.top-r.height-12]),innerHeight/2-r.height/2];
  let chosen;
  outer:for(const y of ys)for(const x of xs){
   if(x<0||x+r.width>innerWidth||y<0||y+r.height>innerHeight)continue;
   const option=new DOMRect(x,y,r.width,r.height);
   if(obstacles.some(b=>collides(option,b)))continue;
   chosen=option;break outer;
  }
  if(chosen){
   obstacles.push(chosen);
   el.style.translate=(chosen.x-r.x)+'px '+(chosen.y-r.y)+'px';
  }else if(id==='hint'&&!playing())el.style.visibility='hidden';
  else if(id==='notice'){
   // Wrap into the side gutter on tight screens.
   el.style.maxWidth='min(180px, 42vw)';
   r=rect(id);
   outer:for(const x of [8,innerWidth-r.width-8])for(let y=64;y<innerHeight-r.height;y+=8){
    if(obstacles.some(b=>collides(new DOMRect(x,y,r.width,r.height),b,4)))continue;
    el.style.translate=(x-r.x)+'px '+(y-r.y)+'px';break outer;
   }
  }
 }
}
let frame;
$('mode').addEventListener('animationend',refreshChrome);
function refreshChrome(){
 cancelAnimationFrame(frame);
 frame=requestAnimationFrame(()=>{
  revealOverlap();avoidHint();
  const panel=$('inspector');
  const scroll=$('fields').hidden?panel:$('fields');
  const more=scroll.scrollHeight-scroll.clientHeight-scroll.scrollTop>6;
  panel.classList.toggle('more',more&&!panel.classList.contains('fold'));
 });
}
$('fields').addEventListener('scroll',refreshChrome);
function fitMessage(){
 const r=rect(sel);
 return unit().visible&&(r.x!==unit().x||r.y!==unit().y)
  ?'Fit to window · X '+Math.round(r.x)+'  Y '+Math.round(r.y)+' on screen. Layout X / Y in KSS.':'';
}
function showSampleState(){
 const label=document.querySelector('#hint .sample-state');
 if(!label)return;
 const off=ids.filter(id=>$(id).hasAttribute('data-inactive'));
 label.classList.toggle('inactive',off.length>0);
 label.textContent=off.length?'Sample '+off.map(id=>id==='fps'?'FPS':'Keystrokes').join(' + ')+' · Off in Plugins':'Sample FPS';
}
function draw(keep=false){
 const {fps,keystrokes}=profile();
 if(!fps.visible||!keystrokes.visible)multi=false;
 $('fps').firstElementChild.textContent=(fps.position==='before'?[fps.label,'248']:['248',fps.label]).filter(Boolean).join(' ');
 $('mouseKeys').hidden=!keystrokes.mouse;
 for(const small of all('#mouseKeys small'))small.hidden=!keystrokes.cps;
 $('cps').disabled=!keystrokes.mouse;
 for(const [id,t] of Object.entries(profile())){
  const el=$(id);el.hidden=!t.visible;
  el.classList.toggle('selected',selected().includes(id));el.classList.toggle('locked',t.locked);
  el.setAttribute('aria-pressed',String(selected().includes(id)));
  for(const [k,v] of Object.entries({size:(id==='fps'?19:20)*t.scale/100+'px',color:t.color,bg:t.background+'e8',r:t.radius+'px',alpha:t.opacity/100}))el.style.setProperty('--'+k,v);
  const entry=document.querySelector('[data-id="'+id+'"]').parentElement,lock=entry.querySelector('.lock');
  entry.classList.toggle('inactive',el.hasAttribute('data-inactive'));
  entry.classList.toggle('sel',selected().includes(id));entry.classList.toggle('off',!t.visible);
  entry.lastElementChild.innerHTML=icon(t.visible?'eye':'off');entry.lastElementChild.setAttribute('aria-pressed',String(t.visible));
  lock.classList.toggle('active',t.locked);lock.title=(t.locked?'Unlock ':'Lock ')+names[id]+' position';
  lock.innerHTML=icon(t.locked?'lock':'unlock');
 }
 showSampleState();
 placeUnits();
 for(const [i,btn] of [...$('alignment').lastElementChild.children].entries()){
  const pin=i<3?'xPin':'yPin';
  btn.setAttribute('aria-pressed',String(!multi&&unit()[pin]===(i%3)/2));
 }
 $('alignment').firstElementChild.textContent=multi?'Align selection':'Align to canvas';
 $('reveal').hidden=unit().visible;$('reveal').textContent=names[sel]+' hidden · Show';
 const actual=rect(sel),fit=unit().visible&&(actual.x!==unit().x||actual.y!==unit().y);
 $('title').textContent=names[sel]+($(sel).hasAttribute('data-inactive')?' · Off in Plugins':'')+(unit().locked?' · Position locked':fit?' · Fit to window':'');
 $('fit').hidden=!fit;
 $('fit').textContent='Screen X '+Math.round(actual.x)+'  Y '+Math.round(actual.y)+' · Layout below';
 $('zoom').value=unit().scale;$('zoom').disabled=unit().locked;$('percent').textContent=unit().opacity+'%';
 $('fpsOptions').hidden=sel!=='fps';$('keyOptions').hidden=sel==='fps';
 for(const f of ['x','y','scale'])$(f).disabled=unit().locked;
 for(const f of Object.values(properties(sel))){
  if($(f).type==='checkbox')$(f).checked=unit()[f];
  else if($(f).value!==String(unit()[f]))$(f).value=unit()[f];
 }
 $('fg').textContent=unit().color.toUpperCase();$('bg').textContent=unit().background.toUpperCase();
 refreshChrome();
 if(!keep){clearCompletionHistory();const canonical=css();draft.value=unit().canonical===canonical?unit().source:canonical;invalid=false;dismiss()}
 if(!invalid)$('message').textContent=fitMessage()||'Local preview · '+names[sel];
 buttons();
}
function select(id,extend=false){
 if(invalid)return;
 if(id!==sel)$('fields').scrollTop=0;
 multi=extend&&id!==sel&&!multi;sel=id;draw();
}
function focusSelection(){
 const target=unit().visible?$(sel):compact?$('toggle-layers'):$('arrange');
 target.focus({preventScroll:true});
}
$('reveal').onclick=()=>change(()=>unit().visible=true);
all('.entry').forEach(entry=>{
 const id=entry.firstElementChild.dataset.id,lock=document.createElement('button');
 lock.className='lock';entry.insertBefore(lock,entry.lastElementChild);
 entry.firstElementChild.onclick=e=>select(id,e.shiftKey);
 lock.onclick=()=>change(()=>profile()[id].locked=!profile()[id].locked);
 entry.lastElementChild.onclick=()=>change(()=>profile()[id].visible=!profile()[id].visible);
});
for(const f of fields){
 const el=$(f);let before;
 el.onfocus=()=>before=snapshot();
 el.onpointerdown=()=>before=snapshot();
 el.oninput=()=>{
  if(el.type==='number'&&!el.value)return;
  if(before===undefined)before=snapshot();
  if(f==='x'||f==='y')releasePin(unit(),f);
  if(el.type==='checkbox')unit()[f]=el.checked;
  else if(['range','number'].includes(el.type))unit()[f]=clamp(Math.round(+el.value),+el.min,Number(el.max||16384));
  else unit()[f]=el.value;
  draw();
 };
 el.onchange=()=>{commit(before??snapshot());before=snapshot();draw()};
 el.onblur=()=>{if(el.type==='number'&&!el.value)el.value=unit()[f]};
}
$('zoom').onchange=()=>{
 if(unit().locked||!$('zoom').value||!$('zoom').validity.valid){
  $('zoom').value=unit().scale;
  notify('Scale must be a whole number from 60% to 180%');return;
 }
 change(()=>{unit().scale=clamp(Math.round(+$('zoom').value),60,180)});
};
$('zoom').onkeydown=e=>{if(e.key==='Enter')$('zoom').blur()};
$('profile').onchange=()=>{
 if(invalid){$('profile').selectedIndex=index;draft.focus();return}
 selections[index]=sel;index=$('profile').selectedIndex;select(selections[index]);
};
$('reset').onclick=()=>change(()=>{
 const defaults=connectedStarters?.[index]??initial(index);
 for(const id of ids){
  if(profile()[id].locked)continue;
  const {x,y}=defaults[id];releasePin(profile()[id],'x');releasePin(profile()[id],'y');
  Object.assign(profile()[id],{x,y});
 }
 notify('Unlocked positions reset · Ctrl Z to undo');
});
function releasePin(t,axis){delete t[axis+'Pin'];delete t[axis+'Offset']}
function bounds(list){
 const rs=list.map(rect);
 const x=Math.min(...rs.map(r=>r.x)),y=Math.min(...rs.map(r=>r.y));
 return {x,y,width:Math.max(...rs.map(r=>r.right))-x,height:Math.max(...rs.map(r=>r.bottom))-y};
}
const axes=[['x','width'],['y','height']];
for(const [i,name] of ['left','center','right','top','middle','bottom'].entries()){
 const btn=document.createElement('button'),[axis,size]=axes[+(i>=3)],factor=(i%3)/2;
 btn.title='Align '+name;btn.setAttribute('aria-description','Follow the window on resize. Arrows adjust the inset. Drag to release.');btn.innerHTML=icon(['left','center','right'][i%3]);
 if(i>=3)btn.firstElementChild.style.transform='rotate(90deg)';
 $('alignment').lastElementChild.append(btn);
 btn.onclick=()=>change(()=>{
  const box=multi?bounds(ids):{x:0,y:0,width:innerWidth,height:innerHeight};
  for(const id of moving()){
   const t=profile()[id],pin=axis+'Pin';
   t[axis]=Math.min(Math.round(box[axis]+(box[size]-rect(id)[size])*factor),Math.floor((axis==='x'?innerWidth:innerHeight)-rect(id)[size]));
   delete t[axis+'Offset'];
   if(multi||t[pin]===factor)delete t[pin];else t[pin]=factor;
  }
 });
}

// Workspace preferences are independent of themes and Undo.
let workspace={}, compact=innerWidth<=800;
try{workspace=JSON.parse(localStorage.getItem(editorKey('hud-workspace-v4')))||{}}catch{}
const desktop=workspace;
workspace.compact??={};
// Older connected previews persisted this fixed default as a dragged panel.
if(walkthrough&&workspace.compact.layers?.x===210&&workspace.compact.layers.y===74){
 workspace.compact.layers={fold:workspace.compact.layers.fold};
}
workspace.medium??={};
const currentLayout=()=>compact?workspace.compact:innerWidth<=1024?workspace.medium:desktop;
let layout=currentLayout();
function remember(){
 workspace.grid=$('grid').checked;workspace.snap=$('snap').checked;
 try{localStorage.setItem(editorKey('hud-workspace-v4'),JSON.stringify(workspace))}catch{}
}
function fitPanel(id){
 const panel=$(id),pos=layout[id];
 if(!pos||panel.hidden||playing()||document.body.classList.contains('quiet'))return;
 const fold=panel.classList.contains('fold'),w=panel.offsetWidth,h=panel.offsetHeight;
 if(Number.isFinite(pos.x)){
  panel.style.maxHeight='';panel.style.left=clamp(pos.x,0,innerWidth-w)+'px';panel.style.right='auto';
  panel.style.top=clamp(pos.y,0,innerHeight-h-65)+'px';
  }else{
  if(!compact&&id==='layers'&&panel.style.top&&parseFloat(panel.style.top)+h<=innerHeight-6)return;
  if(!compact&&id==='inspector'&&panel.style.top&&parseFloat(panel.style.top)<innerHeight-304)return;
  if(!compact&&id==='inspector'&&panel.style.left&&parseFloat(panel.style.left)+w<innerWidth)return;
  panel.style.left=panel.style.right=panel.style.top='';
  panel.style.maxHeight='';
  if(compact&&!fold){
   // Reserve the upper strip for the toolbar. Choose a free column
   // before reducing height, and keep the active element in view first.
   const live=ids.filter(k=>profile()[k].visible).map(rect);
   const other=rect(id==='layers'?'inspector':'layers');
   const xs=[12,innerWidth-w-12,other.right+10,...live.flatMap(b=>[b.right+12,b.left-w-12])];
   const ys=[65,Math.ceil(other.bottom)+8,...live.map(b=>b.bottom+12)];
   let best=Infinity;
   for(const y of ys)for(const x of xs){
    if(x<4||x+w>innerWidth-4||y<65||y>innerHeight-222)continue;
    const height=Math.min(h,innerHeight-y-14);
    const box=new DOMRect(x,y,w,height);
    if(collides(box,other,5))continue;
    const score=(collides(box,rect(sel),8)?10000:0)+live.filter(b=>collides(box,b,8)).length*1000+y;
    if(score>=best)continue;
    best=score;
    panel.style.left=x+'px';panel.style.right='auto';panel.style.top=y+'px';
    panel.style.maxHeight=innerHeight-y-14+'px';
   }
  }
 }
}
function foldPanel(id,fold,peek=false){
 const el=$(id),btn=el.querySelector('h2 button');
 if(!peek){layout[id].fold=fold;remember()}
 if(innerWidth<=800&&!fold&&!peek){const other=id==='layers'?'inspector':'layers';if(!invalid&&!layout[other].fold)foldPanel(other,true)}
 el.classList.toggle('fold',fold);btn.innerHTML=icon(fold?'plus':'minus');
 btn.title=(fold?'Open ':'Collapse ')+(id==='layers'?'Layers':'Appearance');
 btn.setAttribute('aria-expanded',String(!fold));fitPanel(id);
  $('toggle-'+id).setAttribute('aria-expanded',String(!fold));
 if(compact&&id==='layers'&&!fold&&layout.inspector.fold)fitPanel('inspector');
}
for(const id of panels){
 const el=$(id),head=el.querySelector('h2'),btn=head.querySelector('button');
 layout[id]??={fold:innerWidth<=800};

 let timer,dragging=false;
 el.cancelPeek=()=>clearTimeout(timer);
 function front(){for(const p of panels)$(p).style.zIndex=p===id?5:3}
 el.addEventListener('pointerdown',front);
 $('toggle-'+id).onclick=()=>{if(invalid)return draft.focus();foldPanel(id,!layout[id].fold)};
 btn.onclick=()=>{if(invalid&&id==='inspector')return draft.focus();btn.blur();foldPanel(id,!layout[id].fold)};
 el.onpointerenter=e=>{
  clearTimeout(timer);
  if(layout[id].fold&&e.pointerType==='mouse'&&!compact)timer=setTimeout(()=>{front();foldPanel(id,false,true)},360);
 };
 el.onpointerleave=()=>{
  clearTimeout(timer);
  if(!compact&&layout[id].fold&&!dragging)timer=setTimeout(()=>{if(!compact&&layout[id].fold&&!el.contains(document.activeElement))foldPanel(id,true,true)},380);
 };
 el.addEventListener('pointerdown',e=>{
  clearTimeout(timer);
  if(!head.contains(e.target)&&layout[id].fold)foldPanel(id,false);
 });
 head.onpointerdown=e=>{
  if(e.target.closest('button')||e.button!==0)return;
  const b=rect(id);head.setPointerCapture(e.pointerId);
  head.onpointermove=v=>{
   const dx=v.clientX-e.clientX,dy=v.clientY-e.clientY;
   if(!dragging&&Math.hypot(dx,dy)<3)return;
   dragging=true;
   layout[id]={x:clamp(b.x+dx,0,innerWidth-el.offsetWidth),y:clamp(b.y+dy,0,innerHeight-el.offsetHeight),fold:false};
   foldPanel(id,false,true);
  };
  head.onlostpointercapture=()=>{head.onpointermove=null;if(dragging){
    const other=rect(id==='layers'?'inspector':'layers'),b=rect(id);
    if(Math.abs(b.y-other.y)<43&&Math.min(other.right,b.right)-Math.max(other.left,b.left)>other.width-42){
     const free=[other.right+8,other.left-b.width-8].find(x=>x>=0&&x+b.width<=innerWidth);
     if(free!==undefined)layout[id].x=free;
     else layout[id].y=other.y>60?other.y-54:other.y+54;
     fitPanel(id);
    }
    remember();
   }
   dragging=false;refreshChrome()};
 };
 new ResizeObserver(()=>{fitPanel(id);refreshChrome()}).observe(el);
}
function syncTools(){
 $('stage').classList.toggle('grid',$('grid').checked);
 $('tools').classList.toggle('active',$('snap').checked||$('grid').checked);
 $('tools').firstElementChild.nextSibling.textContent=$('snap').checked?'Snap':$('grid').checked?'Grid':'Free';
 remember();
}
$('snap').checked=workspace.snap!==false;$('grid').checked=!!workspace.grid;
$('snap').onchange=$('grid').onchange=syncTools;
function menu(open){$('settings').hidden=!open;$('tools').setAttribute('aria-expanded',String(open))}
$('tools').onclick=()=>menu($('settings').hidden);
document.addEventListener('pointerdown',e=>{if(!e.target.closest('#settings,#tools'))menu(false)});
$('resetPanels').onclick=()=>{
 for(const id of panels){layout[id]={};$(id).removeAttribute('style');foldPanel(id,innerWidth<=800)}
 menu(false);
};
function togglePanels(){
 menu(false);
 document.body.classList.toggle('quiet');$('notice').hidden=true;
 refreshChrome();
 if(document.body.classList.contains('quiet'))notify('H to show editor');
}
$('compactHide').onclick=$('hidePanels').onclick=togglePanels;
$('arrange').onclick=()=>{for(const id of panels)foldPanel(id,false)};
function snapAxis(axis,size,start,delta,others,bypass){
 const limit=(axis==='x'?innerWidth:innerHeight),len=start[size],guide=$(axis==='x'?'guideX':'guideY');
 guide.hidden=true;
 let pos=start[axis]+delta,best=6.5,target;
 if(!bypass&&$('snap').checked){
  const stops=[0,limit/2,limit];
  for(const box of others)stops.push(box[axis],box[axis]+box[size]/2,box[axis]+box[size]);
  for(const stop of stops)for(const offset of [0,len/2,len]){
   const error=Math.abs(pos+offset-stop);
   if(error<best&&stop-offset>=0&&stop-offset+len<=limit){best=error;target={stop,offset}}
  }
 }
 if(target){
  pos=target.stop-target.offset;
  guide.hidden=false;guide.style[axis==='x'?'left':'top']=clamp(Math.round(target.stop),0,limit-1)+'px';
 }else if(!bypass&&$('grid').checked)pos=Math.round(pos/8)*8;
 return clamp(Math.round(pos),0,Math.floor(limit-len))-start[axis];
}
let dragging=false;
for(const id of ids){
 const el=$(id),handle=document.createElement('span');
 handle.className='handle';handle.title='Drag to resize';el.append(handle);
 el.onfocus=refreshChrome;
 el.onpointerdown=e=>{
  if(e.button!==0||invalid||playing()||dragging)return;
  e.preventDefault();document.activeElement.blur();
  if(e.shiftKey&&sel!==id)select(id,true);
  else if(!multi||!selected().includes(id))select(id);
  el.focus({preventScroll:true});
  if(profile()[id].locked)return notify('Unlock position in Layers to move');
  const list=moving(),old=snapshot(),start=bounds(list),resize=e.target===handle,scale=profile()[id].scale,b=rect(id);
  const others=ids.filter(k=>!list.includes(k)&&profile()[k].visible).map(rect);
  const originals=list.map(rect),saved=JSON.parse(old);
  el.setPointerCapture(e.pointerId);dragging=true;
  el.onpointermove=v=>{
   let dx=v.clientX-e.clientX,dy=v.clientY-e.clientY;
   if(!document.body.classList.contains('placing')&&Math.hypot(dx,dy)<2)return;
   document.body.classList.add('placing');
   if(resize)profile()[id].scale=clamp(Math.round(scale*(1+(dx*b.width+dy*b.height)/(b.width*b.width+b.height*b.height))),60,180);
   else{
    const lock=v.shiftKey&&!e.shiftKey?(Math.abs(dx)>Math.abs(dy)?'y':'x'):null;
    for(const [axis,size] of axes){
     const d=snapAxis(axis,size,start,axis===lock?0:axis==='x'?dx:dy,others,v.altKey||axis===lock);
     list.forEach((k,i)=>{
      const t=profile()[k],pin=axis+'Pin';
      if(d===0){
       t[axis]=saved[k][axis];
       if(saved[k][pin]!=null)t[pin]=saved[k][pin];
       t[axis+'Offset']=saved[k][axis+'Offset']??0;
      }else{
       t[axis]=originals[i][axis]+d;
       releasePin(t,axis);
      }
     });
    }
   }
   draw();
   const r=rect(id),out=$('coords');out.hidden=false;
   out.textContent=resize?profile()[id].scale+'%':'X '+r.x+'   Y '+r.y;
   out.style.left=clamp(r.left,0,innerWidth-out.offsetWidth)+'px';
   const below=r.bottom+14;
   const above=r.top-out.offsetHeight-14;
   const occupiedRects=ids.map(rect);
   const top=[below,above,10].find(y=>y>=0&&y+out.offsetHeight<innerHeight&&
    !occupiedRects.some(b=>collides(new DOMRect(parseFloat(out.style.left),y,out.offsetWidth,out.offsetHeight),b)));
   out.style.top=(top??10)+'px';
  };
  el.onlostpointercapture=()=>{
   dragging=false;el.onpointermove=null;document.body.classList.remove('placing');
   $('guideX').hidden=$('guideY').hidden=$('coords').hidden=true;commit(old);refreshChrome();
  };
 };
}
new ResizeObserver(refreshChrome).observe($('fields'));
const editHint=$('hint').innerHTML;
let previewOrigin;
function preview(on){
 if(invalid)return draft.focus();
 if(!$('notice').textContent.startsWith('Saved')&&!$('notice').textContent.startsWith('Changes kept'))$('notice').hidden=true;
 if(on)previewOrigin=document.activeElement;
 menu(false);document.activeElement.blur();
 document.body.className=on?'play':'edit';
 for(const id of ids)$(id).tabIndex=on?-1:0;
 $('hint').innerHTML=on?'<button id="resume"><span>Try WASD and mouse clicks</span> <kbd>Right Shift</kbd> Edit HUD</button><button id="savePreview" class="primary">Save</button>':editHint;
 if(on){
  const disabled=ids.filter(id=>$(id).hasAttribute('data-inactive')&&profile()[id].visible);
  if(walkthrough){
   $('savePreview').classList.remove('primary');
   $('savePreview').title='Save and keep previewing';
   $('hint').insertAdjacentHTML('beforeend','<button id="finishPreview" class="primary" title="Save and exit the editor">Done</button>');
   $('finishPreview').onclick=()=>saveProfiles(true);
   const hint=$('resume').querySelector('span'), {fps,keystrokes}=profile();
   hint.className='preview-status';
   if(disabled.length)hint.textContent=disabled.map(id=>names[id]).join(' and ')+' off in Plugins';
   else if(!keystrokes.visible)hint.textContent=fps.visible?'Sample FPS':'No visible layers';
   else if(!keystrokes.mouse)hint.textContent='Try WASD';
  }
  $('resume').onclick=()=>preview(false);
  $('savePreview').onclick=()=>saveProfiles();
  // The previous shortcut strip may have been hidden behind Appearance.
  // Lay out its replacement before focusing the first preview action.
  avoidHint();
  $('resume').focus({preventScroll:true});
 }else{
  // Resize in Preview measures disabled samples at zero. Restore layout
  // and coordinates with editor visibility before returning keyboard focus.
  draw(true);
  panels.forEach(fitPanel);
  if(previewOrigin?.isConnected)previewOrigin.focus({preventScroll:true});
  if(document.activeElement===document.body)focusSelection();
 }
 refreshChrome();
}
$('preview').onclick=()=>preview(true);
function saveProfiles(done=false){
 selections[index]=sel;
 if(walkthrough){
  sendHud({type:'hud-saved',hud:{profiles,index,sel,selections},done:done===true});
  notify('Saved in this preview');
  return;
 }
 try{localStorage.setItem(storage,JSON.stringify({profiles,index,sel,selections}));notify('Saved on this device')}
 catch{notify('Changes kept for this session only')}
}
$('done').onclick=()=>{
 saveProfiles(true);
 if(!walkthrough)preview(true);
};
// Only focused canvas presses in Preview contribute to these rolling counts.
const clicks=[[],[]],mouseIds=['lmb','rmb'];
let expiry;
function counters(){
 clearTimeout(expiry);
 const now=performance.now();let next=Infinity;
 clicks.forEach((queue,i)=>{
  while(queue.length&&queue[0]<=now-1000)queue.shift();
  $(mouseIds[i]).firstElementChild.textContent=queue.length+' CPS';
  if(queue.length)next=Math.min(next,queue[0]+1000);
 });
 if(next!==Infinity)expiry=setTimeout(counters,Math.max(1,next-now));
}
$('stage').oncontextmenu=e=>e.preventDefault();
$('stage').onmousedown=e=>{
 if(!playing()||!profile().keystrokes.mouse||!profile().keystrokes.visible||![0,2].includes(e.button))return;
 const i=e.button/2;$(mouseIds[i]).classList.add('pressed');
 if(profile().keystrokes.cps){clicks[i].push(performance.now());counters()}
};
window.onmouseup=e=>{refreshChrome();if([0,2].includes(e.button))$(mouseIds[e.button/2]).classList.remove('pressed')};
const keyCodes=['KeyW','KeyA','KeyS','KeyD','Space'];
let solo=false;
window.onkeydown=e=>{
 if(e.code!=='ShiftRight')solo=false;
 if(e.defaultPrevented||$('library').open)return;
 if(e.key==='Escape'){
  if(invalid)draw();
  else if(!$('settings').hidden)menu(false);
  else if(playing())preview(false);
  else{document.body.classList.remove('quiet');multi=false;draw();document.activeElement.blur()}
  return;
 }
 if(e.target.matches('input[type=text],textarea'))return;
 if(!playing()&&!e.ctrlKey&&!e.altKey&&!e.metaKey&&!invalid&&e.code==='KeyH'){
  e.preventDefault();
  if(!e.repeat){document.activeElement.blur();togglePanels()}
  return;
 }
 if(e.code!=='ShiftRight'&&['INPUT','SELECT'].includes(e.target.tagName))return;
 if(e.code==='ShiftRight'&&!e.repeat){solo=true;return}
 if((e.ctrlKey||e.metaKey)&&['z','y'].includes(e.key.toLowerCase())&&!playing()){
  e.preventDefault();$(e.key==='y'||e.shiftKey?'redo':'undo').click();return;
 }
 if(e.ctrlKey||e.metaKey||e.altKey||invalid||dragging)return;
 if(!playing()&&e.target.matches('.unit')){
  const id=e.target.id;
  if(e.key==='Enter'||e.code==='Space'){
   e.preventDefault();
   if(e.repeat)return;
   select(id);
   if(e.key==='Enter'){
    document.body.classList.remove('quiet');
    foldPanel('inspector',false);
    const field=$('source').hidden?(unit().locked?$('visual'):$('x')):draft;
    field.focus();
   }
   return;
  }
  if(e.key.startsWith('Arrow')&&!selected().includes(id))select(id);
 }
 if(!playing()&&['KeyG','KeyS'].includes(e.code)){
  if(!e.repeat)$(e.code==='KeyG'?'grid':'snap').click()
  return;
 }
 if(keyCodes.includes(e.code)){
  if(e.target.tagName==='BUTTON'&&e.code==='Space')return;
  e.preventDefault();$('keystrokes').children[keyCodes.indexOf(e.code)].classList.add('pressed');
 }
 if(e.key.startsWith('Arrow')&&e.target.closest('header,aside')&&!e.target.matches('[data-id]'))return;
 if(e.key.startsWith('Arrow')&&!playing()&&moving().length){
  e.preventDefault();
  const [axis,size]=axes[+['ArrowUp','ArrowDown'].includes(e.key)],list=moving(),box=bounds(list);
  const step=(e.shiftKey?10:1)*(['ArrowUp','ArrowLeft'].includes(e.key)?-1:1);
  const delta=clamp(step,-box[axis],Math.floor((axis==='x'?innerWidth:innerHeight)-box[axis]-box[size]));
  change(()=>{
   for(const k of list){
    const t=profile()[k],offset=axis+'Offset';
    if(!delta)continue;
    t[offset]=clamp((t[offset]??0)+delta,-16384,16384);
    t[axis]=clamp(t[axis]+delta,0,16384);
   }
  });
 }
};
window.onkeyup=e=>{
 if(keyCodes.includes(e.code))$('keystrokes').children[keyCodes.indexOf(e.code)].classList.remove('pressed');
 if(e.code==='ShiftRight'&&solo){solo=false;preview(!playing())}
};
window.addEventListener('pointerdown',()=>solo=false,true);
window.onblur=()=>{solo=false;all('.pressed').forEach(k=>k.classList.remove('pressed'))};
window.onresize=()=>{
 compact=innerWidth<=800;
 if(layout!==currentLayout()){
  layout=currentLayout();
  for(const id of panels){
   $(id).cancelPeek();$(id).removeAttribute('style');
   layout[id]??={fold:compact};
   const editingCode=id==='inspector'&&!$('source').hidden&&(invalid||document.activeElement===draft);
   if(editingCode)layout[id].fold=false;
   foldPanel(id,layout[id].fold,true);
  }
 }
 draw(invalid||document.activeElement===draft);panels.forEach(fitPanel);dismiss()};
