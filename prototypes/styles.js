// Both edits and imports pass through the same bounded property checks.
function validate(f,v){
 if(f==='label')return typeof v==='string'&&v.length<=20&&!/[\x00-\x1f]/.test(v);
 if(f==='position')return ['before','after'].includes(v);
 if(['visible','locked','mouse','cps'].includes(f))return typeof v==='boolean';
 if(['color','background'].includes(f))return typeof v==='string'&&/^#[a-f0-9]{6}$/i.test(v);
 return Number.isInteger(v)&&v>=Number($(f).min)&&v<=Number($(f).max||16384);
}
function styleData(obj,keys,legacy=false){
 const defaults=initial(false),data={};
 for(const id of keys){
  if(!obj?.[id])throw Error('Missing '+names[id]);
  const row={};
  for(const f of Object.keys(defaults[id])){
   const value=legacy&&!(f in obj[id])?defaults[id][f]:obj[id][f];
   if(!validate(f,value))throw Error('Invalid '+f);
   row[f]=value;
  }
  if(legacy&&typeof obj[id].source==='string'&&obj[id].source.length<=4096&&typeof obj[id].canonical==='string'){
   row.source=obj[id].source;
   row.canonical=obj[id].canonical;
  }
  for(const key of ['xPin','yPin']){
   const value=obj[id][key]??null;
   if(![null,0,0.5,1].includes(value))throw Error('Invalid canvas alignment');
   row[key]=value;
   const offset=key[0]+'Offset',inset=obj[id][offset]??0;
   if(!Number.isInteger(inset)||Math.abs(inset)>16384)throw Error('Invalid alignment offset');
   row[offset]=inset;
  }
  data[id]=row;
 }
 return data;
}
function format(f,v){
 if(f==='label')return JSON.stringify(v);
 if(['scale','opacity'].includes(f))return String(v/100);
 return String(v)+(['radius','x','y'].includes(f)?'px':'');
}
function css(){
 return '#'+sel+' {\n'+Object.entries(properties(sel)).map(([k,f])=>'  '+k+': '+format(f,unit()[f])+';').join('\n')+'\n}';
}
function parseStyle(source){
 const match=source.trim().match(/^#([a-z]+)\s*\{([\s\S]+)\}$/);
 if(source.includes('{')&&!source.includes('}'))throw Error('Missing closing brace }');
 if(!match||match[1]!==sel)throw Error('Expected #'+sel+' { … }');
 const rule=/\s*([a-z-]+)\s*:\s*("(?:[^"\\]|\\.)*"|[^\s;"{}]+)\s*(?:;|$)/y;
 const result={...unit()},props=properties(sel),body=match[2].trimEnd(),seen=new Set();
 let at=0;
 while(at<body.length){
  rule.lastIndex=at;
  const pair=rule.exec(body);
  const offset=source.indexOf('{')+1+at+body.slice(at).search(/\S/);
  const line=source.slice(0,offset).split('\n').length;
  if(!pair||!Object.hasOwn(props,pair[1]))throw Error('Line '+line+' · Check property or semicolon');
  if(seen.has(pair[1]))throw Error('Line '+line+' · Duplicate '+pair[1]);
  seen.add(pair[1]);
  const [,key,raw]=pair,f=props[key];
  let v=raw;
  if(f==='label'){try{v=JSON.parse(raw)}catch{throw Error('Use a quoted label')}}
  else if(['mouse','cps'].includes(f))v=raw==='true'?true:raw==='false'?false:null;
  else if(['opacity','scale'].includes(f))v=/^(?:\d+(?:\.\d{1,2})?|\.\d{1,2})$/.test(raw)?Math.round(+raw*100):null;
  else if(['radius','x','y'].includes(f))v=/^\d+px$/.test(raw)?parseInt(raw):null;
  if(!validate(f,v)){
   const hint={opacity:'0.1–1',scale:'0.6–1.8',x:'0–16384px',y:'0–16384px',radius:'0–32px',color:'#RRGGBB',background:'#RRGGBB',position:'before or after',label:'quoted text, up to 20 characters'};
   throw Object.assign(Error(key+' · Use '+(hint[f]||'true or false')),{field:f});
  }
  if(unit().locked&&['x','y','scale'].includes(f)&&v!==unit()[f])throw Error('Unlock position in Layers');
  if((f==='x'||f==='y')&&v!==unit()[f])releasePin(result,f);
  result[f]=v;at=rule.lastIndex;
 }
 return result;
}
function tabs(code,focusTab=false){
 if(invalid&&!code)return draft.focus();
 $('visual').classList.toggle('active',!code);$('code').classList.toggle('active',code);
 $('source').hidden=!code;$('fields').hidden=code;$('fields').scrollTop=0;$('inspector').scrollTop=0;
 for(const tab of [$('visual'),$('code')]){
  const active=tab.classList.contains('active');
  tab.setAttribute('aria-selected',String(active));tab.tabIndex=active?0:-1;
 }
 if(focusTab)$(code?'code':'visual').focus();
 else if(code)draft.focus();
}
document.querySelector('.tabs').onkeydown=e=>{
 if(!['ArrowLeft','ArrowRight','ArrowUp','ArrowDown','Home','End'].includes(e.key))return;
 e.preventDefault();
 tabs(e.key==='Home'?false:e.key==='End'?true:e.target===$('visual'),true);
};
$('code').onclick=()=>tabs(true);$('visual').onclick=()=>tabs(false);
const popup=$('suggestions');
let options=[],current=0;
function dismiss(){if(!popup.hidden)refreshChrome();popup.hidden=true;$('source').classList.remove('completing');draft.removeAttribute('aria-activedescendant')}
function mark(){
 for(const [i,b] of [...popup.children].entries())b.setAttribute('aria-selected',String(i===current));
 const active=popup.children[current];draft.setAttribute('aria-activedescendant',active.id);
 active.scrollIntoView({block:'nearest'});
}
// Browser undo does not include setRangeText completions. Keep incomplete
// edits local until a declaration validates, then use normal document history.
const partial=[],partialRedo=[];
function clearCompletionHistory(){partial.length=partialRedo.length=0}
function cursorState(){return {value:draft.value,at:draft.selectionStart}}
function undoPartial(redo){
 const from=redo?partialRedo:partial,to=redo?partial:partialRedo;
 if(!from.length)return;
 to.push(cursorState());
 const state=from.pop();
 draft.value=state.value;draft.setSelectionRange(state.at,state.at);
 dismiss();applyDraft();
}
function accept(i){
 const {start,end,text}=options[i];
 partial.push(cursorState());partialRedo.length=0;
 draft.setRangeText(text,start,end,'end');draft.focus();dismiss();applyDraft();
 if(text.endsWith(': '))suggest(true);
}
function suggest(force=false){
 dismiss();
 const source=draft.value;
 if(force&&draft.selectionStart===draft.selectionEnd&&source.trimEnd().endsWith('}')&&draft.selectionStart>source.lastIndexOf('}')){
  const at=source.lastIndexOf('}');draft.setSelectionRange(at,at);
 }
 const at=draft.selectionStart;
 if(!force&&at!==draft.selectionEnd)return;
 const before=source.slice(0,at),after=source.slice(at);
 const props=properties(sel),fragment=before.split(/[;{\n]/).pop().trimStart();
 const m=fragment.match(/^([a-z-]+)\s*:\s*(.*)$/);
 let choices=[],prefix=fragment,kind='property';
 if(m&&Object.hasOwn(props,m[1])){
  const f=props[m[1]];prefix=m[2];kind='value';
  choices=[format(f,unit()[f]),...({
   mouse:['true','false'],cps:['true','false'],position:['before','after'],label:['"FPS"','"Frames"','""'],
   color:['#ffffff','#ffab70','#a4f3ef'],background:['#151920','#000000','#253044'],
   scale:['0.8','1','1.25','1.5'],opacity:['0.5','0.75','1'],radius:['0px','4px','8px','16px'],x:['0px','16px','32px'],y:['0px','16px','32px']
  })[f]];
 }else if(!before.includes('{')&&/^#?\w*$/.test(fragment)){kind='selector';choices=['#'+sel]}
 else if(/^[a-z-]*$/.test(fragment))choices=Object.keys(props);
 if(!force&&!prefix&&!m)return;
 const tail=after.match(kind==='value'?/^[^;\n}]*/:/^[a-z-]*/i)[0].trimEnd();
 const available=[...new Set(choices)];
 const narrowed=available.filter(v=>v.startsWith(prefix)&&(force||v!==prefix));
 options=(force&&!narrowed.length?available:narrowed).map(v=>{
  let text=v;
  if(kind==='property'&&!after.slice(tail.length).trimStart().startsWith(':'))text+=': ';
  if(kind==='value'&&!after.slice(tail.length).trimStart().startsWith(';'))text+=';';
  return {start:at-prefix.length,end:Math.max(at+tail.length,draft.selectionEnd),v,text};
 });
 if(!options.length)return;
 popup.replaceChildren();current=0;
 for(const [i,item] of options.entries()){
  const b=document.createElement('button'),small=document.createElement('small');
  b.id='suggestion'+i;b.setAttribute('role','option');b.tabIndex=-1;b.textContent=item.v;
  small.textContent=kind==='property'?'property':kind;
  b.append(small);b.onpointerdown=e=>e.preventDefault();b.onclick=()=>accept(i);popup.append(b);
 }
 popup.style.width=options.length===1&&options[0].v.length<11?'174px':'';
 popup.hidden=false;$('source').classList.toggle('completing',invalid);
 const editor=rect('inspector'),r=draft.getBoundingClientRect();
 const line=parseFloat(getComputedStyle(draft).lineHeight);
 const y=clamp(r.top+11+line*before.split('\n').length-draft.scrollTop,r.top+line,r.bottom);
 // Keep the editing line and shortcuts clear. Prefer an adjacent column.
 const w=popup.offsetWidth,h=popup.offsetHeight;
 const fixed=[rect('mode'),rect('message'),$('inspector').querySelector('.tabs').getBoundingClientRect(),$('source').querySelector('.sub').getBoundingClientRect()];
 const limits=[...fixed,...ids.map(rect),rect('layers')];
 const left=clamp(r.left,6,innerWidth-w-6);
 const candidates=[
  ...[editor.left-w-6,editor.right+6].flatMap(x=>[
   y-h/2,...limits.flatMap(b=>[b.bottom+6,b.top-h-6])
  ].map(top=>new DOMRect(x,clamp(top,6,innerHeight-h-6),w,h))),
  new DOMRect(left,y+4,w,h),new DOMRect(left,y-line-h-5,w,h)
 ].filter(b=>b.left>=4&&b.right<=innerWidth-4&&b.top>=4&&b.bottom<=innerHeight-4);
 const best=candidates.find(b=>limits.every(a=>!collides(a,b,4)))||candidates.find(b=>fixed.every(a=>!collides(a,b,4)))||candidates[0];
 popup.style.left=(best?.left??left)+'px';
 popup.style.top=(best?.top??Math.max(4,y-h-line-5))+'px';
 mark();refreshChrome();
}
// Replacing 0.92 with 1.2 briefly forms a valid 1. Keep the pre-edit
// value and both undo stacks until the user leaves this numeric token.
let opacityEdit=null,invalidField;
draft.onbeforeinput=()=>{
 const start=draft.selectionStart,end=draft.selectionEnd;
 if(opacityEdit&&start===end&&start===opacityEdit.caret&&unit()===opacityEdit.current)return;
 opacityEdit=null;
 if(invalid||!/[;{]\s*opacity\s*:\s*[\d.]*$/.test(draft.value.slice(0,start))||
    !/^[\d.]*$/.test(draft.value.slice(start,end)))return;
 const h=histories[index];
 opacityEdit={original:unit(),back:h.back.slice(),next:h.next};
};
function applyDraft(){
 try{
  const result=parseStyle(draft.value),old=snapshot(),original=css();
  profile()[sel]=result;
  const canonical=css();
  if(canonical!==original){
   result.source=draft.value;result.canonical=canonical;
   clearCompletionHistory();
  }
  invalid=false;draw(true);commit(old);
  $('message').textContent=fitMessage()||'Preview updated';
 }catch(e){
  invalid=true;invalidField=e.field;
  if(opacityEdit&&invalidField==='opacity'){
   profile()[sel]=opacityEdit.original;
   histories[index]={back:opacityEdit.back.slice(),next:opacityEdit.next};
   draw(true);
  }
  buttons();
  const action=invalidField==='opacity'?'Esc keeps '+format('opacity',unit().opacity):'Esc to discard';
  $('message').textContent=e.message+' · '+action;
 }
}
draft.oninput=()=>{
 clearCompletionHistory();applyDraft();
 if(opacityEdit){opacityEdit.current=unit();opacityEdit.caret=draft.selectionStart}
 suggest();
};
draft.onblur=draft.onclick=()=>{opacityEdit=null;dismiss()};
draft.addEventListener('wheel',dismiss);
$('inspector').addEventListener('scroll',dismiss);
draft.onkeydown=e=>{
 if(e.key==='Escape'&&invalid&&popup.hidden&&invalidField==='opacity'){
  e.preventDefault();opacityEdit=null;draw();
  $('message').textContent='Kept opacity '+format('opacity',unit().opacity);
  return;
 }
 if((e.ctrlKey||e.metaKey)&&['z','y'].includes(e.key.toLowerCase())){
  const redo=e.shiftKey||e.key.toLowerCase()==='y';
  if((redo?partialRedo:partial).length){e.preventDefault();undoPartial(redo);return}
  if(invalid)return;
  e.preventDefault();dismiss();
  const at=draft.selectionStart;
  $(e.shiftKey||e.key==='y'?'redo':'undo').click();draft.setSelectionRange(at,at);
  return;
 }
 if((e.ctrlKey||e.metaKey)&&e.code==='Space'){e.preventDefault();suggest(true);return}
 if(popup.hidden)return;
 if(['Enter','Tab','ArrowDown','ArrowUp','Escape'].includes(e.key)){
  e.preventDefault();
  if(e.key==='Escape')dismiss();
  else if(e.key==='Enter'||e.key==='Tab')accept(current);
  else{current=(current+(e.key==='ArrowDown'?1:-1)+options.length)%options.length;mark()}
 }else if(['ArrowLeft','ArrowRight','End','Home'].includes(e.key))dismiss();
};

// Local prototype snapshots only. No URLs, active content or pack assets.
const themeKey=editorKey('kestrel-hud-themes-v1'),saved=[],scopeName={all:'Entire HUD',...names};
function normalize(t){
 if(t?.version!==1||!Object.hasOwn(scopeName,t.scope)||typeof t.scope!=='string'||typeof t.name!=='string'||!t.name.trim()||t.name.length>36)throw Error('Expected a Kestrel HUD theme v1');
 return {version:1,scope:t.scope,name:t.name.trim(),data:styleData(t.data,t.scope==='all'?ids:[t.scope])};
}
function status(text){$('themeStatus').textContent=text}
function saveLibrary(text){
 try{localStorage.setItem(themeKey,JSON.stringify(saved));status(text)}
 catch{status('Storage unavailable · Changes kept for this session')}
 showLibrary();scrollCue();
}
function addTheme(t){
 if(saved.length>=64)throw Error('64 themes saved. Remove one first.');
 if(saved.some(old=>old.name.toLowerCase()===t.name.toLowerCase()))throw Error('Name already saved. Choose another name.');
 saved.unshift(t);saveLibrary('Saved '+t.name+' as a theme. Use Done to save the active profile.');
}
function control(title,art,act){
 const b=document.createElement('button');b.title=title;
 if(art)b.innerHTML=icon(art);else b.textContent=title;
 b.onclick=act;return b;
}
function renderLook(t,local){
 const row=document.createElement('div'),mini=document.createElement('div'),chip=document.createElement('span'),summary=document.createElement('div'),desc=document.createElement('small');
 row.className='look';mini.className='mini';summary.className='summary';
 const style=t.data.fps||t.data.keystrokes;
 if(t.data.fps){
  const label=document.createElement('b');
  label.textContent=style.label??'FPS';label.title=label.textContent;
  if(style.position==='before')chip.append(label,'248');else chip.append('248',label);
 }else chip.textContent='W A S D';
 Object.assign(chip.style,{color:style.color,background:style.background,borderRadius:style.radius+'px',opacity:style.opacity/100});
 mini.append(chip);summary.textContent=t.name;desc.textContent=local?scopeName[t.scope]:'Colors, opacity and corners';
 summary.append(desc);row.append(mini,summary);
 if(local){
  row.append(control('Export '+t.name,'export',()=>{
   const url=URL.createObjectURL(new Blob([JSON.stringify(t,null,2)],{type:'application/json'}));
   const a=document.createElement('a');a.href=url;a.download=t.name.replace(/[^a-z0-9_-]/gi,'_')+'.hud.json';a.click();
   setTimeout(()=>URL.revokeObjectURL(url),5000);
  }),control('Remove '+t.name,'trash',()=>{
   const n=saved.indexOf(t);saved.splice(n,1);saveLibrary('Removed '+t.name+'. ');
   $('themeStatus').append(control('Undo',null,()=>{saved.splice(n,0,t);saveLibrary('Restored '+t.name)}));
  }));
 }
 const use=control('Apply',null,()=>{
  change(()=>{for(const [key,value] of Object.entries(t.data))Object.assign(profile()[key],value)});
  $('library').close();notify(t.name+' applied · Ctrl Z to undo');
 });
 use.className='use';use.setAttribute('aria-label','Apply '+t.name);row.append(use);
 $(local?'saved':'builtins').append(row);
}
function showLibrary(){
 $('saved').replaceChildren();$('builtins').replaceChildren();
 if(!saved.length){const empty=document.createElement('small');empty.textContent='Save your current design above to start a collection.';$('saved').append(empty)}
 for(const t of saved)renderLook(t,true);
 for(const [name,color,background,opacity,radius] of [['Graphite','#ffffff','#151920',92,7],['Glacier','#b7ffff','#132b40',94,3],['Ember','#ffce94','#381e21',98,14]]){
  const look={color,background,opacity,radius};
  renderLook({name,data:{fps:look,keystrokes:look}},false);
 }
}
$('themes').onclick=()=>{
 status('');showLibrary();$('library').showModal();$('library').scrollTop=0;scrollCue();
};
function scrollCue(){
 const box=$('library');
 $('moreThemes').hidden=box.scrollHeight-box.clientHeight-box.scrollTop<8;
}
$('library').onscroll=scrollCue;
new ResizeObserver(scrollCue).observe($('library'));
$('closeLibrary').onclick=()=>$('library').close();
$('createTheme').onsubmit=e=>{
 e.preventDefault();
 try{addTheme(normalize({name:$('themeName').value,scope:$('scope').value,data:profile(),version:1}));$('themeName').value=''}
 catch(err){status(err.message)}
};
$('importTheme').onclick=()=>$('file').click();
$('file').onchange=async e=>{
 const file=e.target.files[0];e.target.value='';if(!file)return;
 try{
  if(file.size>16384)throw Error('Choose a HUD theme under 16 KiB.');
  addTheme(normalize(JSON.parse(await file.text())));
 }catch(err){status(err instanceof SyntaxError?'Invalid JSON · No changes made':err.message)}
};
try{
 const items=JSON.parse(localStorage.getItem(themeKey));
 if(Array.isArray(items))for(const item of items.slice(0,64))saved.push(normalize(item));
}catch{notify('Could not read a saved theme')}
function loadEditor(read){
try{
 const data=read();
 if(data?.profiles?.length===2&&[0,1].includes(data.index)){
  profiles=data.profiles.map(p=>styleData(p,ids,true));index=data.index;$('profile').selectedIndex=index;
  if(Array.isArray(data.selections)&&data.selections.length===2&&data.selections.every(id=>ids.includes(id)))selections=data.selections;
  sel=ids.includes(data.sel)?data.sel:profile().keystrokes.visible?'keystrokes':'fps';
 }
}catch{notify('Could not load settings · Using defaults')}
syncTools();draw();
for(const id of panels)foldPanel(id,!!layout[id].fold);
// Do not accept clicks before handlers and the selected profile are ready.
document.body.inert=false;
if(walkthrough)focusSelection();
document.fonts.ready.then(()=>draw(invalid||document.activeElement===draft));

}
if(walkthrough){
 function receiveHud(event){
  if(event.source!==window.parent||event.origin!==window.origin||event.data?.type!=='hud-open')return;
  window.removeEventListener('message',receiveHud);
  document.documentElement.style.setProperty('--hot',event.data.accent);
  if(Array.isArray(event.data.labels)) {
   const picker=$('profile');
   for(const option of picker.options){
    const name=event.data.labels[option.index];
    option.disabled=option.hidden=!name;
    if(name)option.textContent=name;
   }
   // Native single-line selects clip the suffix that distinguishes copies.
   // Keep native keyboard and picker behavior under the wrapping label.
   if(event.data.labels.some(name=>name&&!['Competitive','Minimal'].includes(name))){
    const field=document.createElement('div'),label=document.createElement('span');
    field.className='named-profile';
    label.setAttribute('aria-hidden','true');
    picker.before(field);
    field.append(picker,label);
    label.textContent=event.data.labels[event.data.hud.index];
    picker.addEventListener('change',()=>{label.textContent=picker.value});
   }
  }
  for(const id of ids) $(id).toggleAttribute('data-inactive',event.data.inactive?.includes(id));
  connectedStarters=event.data.starters;
  loadEditor(()=>event.data.hud);
 }
 window.addEventListener('message',receiveHud);
 sendHud({type:'hud-ready'});
}else loadEditor(()=>JSON.parse(localStorage.getItem(storage)));
