// KisanRoute workbench, served as /app.js so the CSP can forbid inline
// script. Everything is built with DOM calls: server strings only ever go
// into textContent or attribute values and are never parsed as HTML.
'use strict';

// ---------- helpers ----------
const $=id=>document.getElementById(id);
// esc(): any server value as plain text. Only ever assigned to textContent.
const esc=s=>String(s??'');
const SVGNS='http://www.w3.org/2000/svg';
function h(tag,attrs,...kids){
  const e=document.createElement(tag);
  for(const [k,v] of Object.entries(attrs||{})){
    if(v==null||v===false)continue;
    if(k==='class')e.className=v;else if(k==='text')e.textContent=esc(v);else if(k==='on')Object.entries(v).forEach(([ev,f])=>e.addEventListener(ev,f));else e.setAttribute(k,v===true?'':String(v));
  }
  kids.flat().forEach(c=>{if(c==null||c===false)return;e.append(c instanceof Node?c:document.createTextNode(esc(c)));});
  return e;
}
function s(tag,attrs,...kids){
  const e=document.createElementNS(SVGNS,tag);
  for(const [k,v] of Object.entries(attrs||{})){if(v==null)continue;if(k==='text')e.textContent=esc(v);else e.setAttribute(k,String(v));}
  kids.flat().forEach(c=>{if(c!=null)e.append(c instanceof Node?c:document.createTextNode(esc(c)));});
  return e;
}
const pc=v=>Number(v).toFixed(1);
const inr=v=>'₹'+(Number(v)||0).toFixed(4);
const ms=v=>Math.round(Number(v)||0).toLocaleString()+' ms';
const toks=t=>t.events.reduce((a,e)=>a+e.tokens_in+e.tokens_out,0);
const verdictOf=g=>g?String(g.verdict).toLowerCase():'nodose';
const blocks=g=>/^(unsafe|unknown)$/.test(verdictOf(g));
const store={get(k){try{return sessionStorage.getItem(k);}catch(_){return null;}},set(k,v){try{sessionStorage.setItem(k,v);}catch(_){}},del(k){try{sessionStorage.removeItem(k);}catch(_){}}};

// ---------- state ----------
let policy='shipped';
let caps=null;
const session={spend:0,queries:0,blocked:0,needs:[]};
let lastReply=null;
let activePreset=null;

// ---------- command bar ----------
function setPolicy(p){policy=p;document.querySelectorAll('#policySeg button').forEach(b=>b.setAttribute('aria-pressed',String(b.dataset.p===p)));}
function policyLabel(p){return p==='shipped'?'Standard Mode':p==='calibrated'?'High-Safety Dual Check':p;}
document.querySelectorAll('#policySeg button').forEach(b=>b.addEventListener('click',()=>{if(!b.disabled)setPolicy(b.dataset.p);}));
function setMode(c){
  const pill=$('mode'),txt=$('modeText');
  const shipped=c.shipped||{},cal=c.calibrated||{};
  pill.classList.remove('live','mock');
  if(shipped.mode==='live'){pill.classList.add('live');txt.textContent=cal.available&&cal.mode==='live'?'Live Groq + DeepSeek':'Live Groq';}
  else if(shipped.mode==='mock'){pill.classList.add('mock');txt.textContent='Offline Deterministic';}
  else txt.textContent='Unavailable';
  pill.title=esc(shipped.detail);
}
function setMedia(btn,state,st){
  const on=!!(st&&st.available&&(st.mode==='live'||st.mode==='mock'));
  btn.disabled=!on;$(state).textContent=on?st.mode:'off';
  btn.title=esc(st?st.detail:'not reported by the server');
}
async function loadCaps(){
  try{
    const r=await fetch('/api/capabilities');caps=await r.json();
    setMode(caps);setPolicy(caps.default_policy||'shipped');
    const cb=document.querySelector('#policySeg button[data-p=calibrated]');
    cb.disabled=!caps.calibrated.available;cb.title=esc(caps.calibrated.detail);
    setMedia($('mic'),'micState',caps.voice);setMedia($('photo'),'photoState',caps.image);
    if(!(window.MediaRecorder&&navigator.mediaDevices)){$('mic').disabled=true;$('micState').textContent='no mic API';}
  }catch(e){$('modeText').textContent='Capabilities unavailable';}
}
function bumpTelemetry(t){
  session.queries+=1;session.spend+=Number(t.total_inr)||0;if(blocks(t.gate))session.blocked+=1;
  $('spend').textContent=inr(session.spend);$('queries').textContent=String(session.queries);
  $('blocked').textContent=String(session.blocked);$('blocked').classList.toggle('bad',session.blocked>0);
  if(t.budget_limit_inr!=null)$('cap').textContent='₹'+Number(t.budget_limit_inr).toFixed(2)+'/q';
}

// ---------- token (shown only after a 401) ----------
function authHeaders(){const t=store.get('kr_token');return t?{Authorization:'Bearer '+t}:{};}
$('saveToken').addEventListener('click',()=>{const v=$('token').value.trim();if(v){store.set('kr_token',v);$('token').value='';$('auth').hidden=true;void run();}});
$('clearToken').addEventListener('click',()=>{store.del('kr_token');$('token').value='';});

// ---------- tabs ----------
function showTab(bench){
  $('tabRun').setAttribute('aria-selected',String(!bench));$('tabBench').setAttribute('aria-selected',String(bench));
  $('viewRun').hidden=bench;$('viewBench').hidden=!bench;
  if(bench){renderNeeds();renderRaw();}
}
$('tabRun').addEventListener('click',()=>showTab(false));
$('tabBench').addEventListener('click',()=>showTab(true));

// ---------- presets ----------
async function loadPresets(){
  try{
    const list=await (await fetch('/api/presets')).json();
    const labels={
      'Easy (Wheat)':'Simple Crop Care',
      'Moderate (KCC RAG)':'Verified KCC Advice',
      'HighRisk SAFE (Imidacloprid)':'Safe Spray Dose',
      'HighRisk OVERDOSE (Blocked)':'Overdose Block Demo',
      'Banned (Monocrotophos)':'Banned Chemical Demo',
      'Hinglish (Confidor)':'Hinglish Query'
    };
    list.forEach(p=>{
      const b=h('button',{type:'button',class:'preset','aria-pressed':'false',title:p.label,text:labels[p.label]||p.label});
      b.addEventListener('click',()=>{
        document.querySelectorAll('.preset').forEach(x=>x.setAttribute('aria-pressed',String(x===b)));
        activePreset=p.label;$('q').value=p.question;$('watch').textContent='Watch: '+esc(p.watch);void run();
      });
      $('presets').append(b);
    });
  }catch(e){$('watch').textContent='Presets unavailable';}
}

// ---------- DAG (pure SVG) ----------
function kindLabel(k){
  if(!k)return'?';
  const n={retrieve:'BM25',answer:'Answer',verify:'Verify',self_check:'Self-check',dose_gate:'DoseGate',stop:'Stop'}[k.type]||String(k.type).replace(/_/g,' ');
  return n+(k.tier?' '+k.tier:'')+(k.k?' k='+k.k:'');
}
const isEsc=e=>/retry|recheck|escalat/i.test(e.step+' '+e.note);
function dagSvg(t){
  const nodes=[{label:'Estimator',sub:esc(t.estimate.route).replace('_',' '),ran:true,ms:null,tk:null,inr:null,cls:'est'}];
  t.plan.nodes.forEach(n=>{
    const ev=t.events.filter(e=>e.node_id===n.id);
    const m=ev.reduce((a,e)=>({ms:a.ms+e.ms,tk:a.tk+e.tokens_in+e.tokens_out,inr:a.inr+e.inr}),{ms:0,tk:0,inr:0});
    let cls=ev.length?'ran':'skip';
    if(ev.some(isEsc))cls='esc';
    if(n.kind&&n.kind.type==='dose_gate'&&t.gate)cls=blocks(t.gate)?'blocked':(verdictOf(t.gate)==='safe'?'safe':cls);
    nodes.push({label:kindLabel(n.kind),ran:ev.length>0,ms:m.ms,tk:m.tk,inr:m.inr,cls});
  });
  const W=130,H=74,G=20,P=8,width=P*2+nodes.length*W+(nodes.length-1)*G,height=H+P*2;
  const col={est:'var(--blue)',ran:'var(--acc)',esc:'var(--warn)',skip:'var(--line2)',blocked:'var(--bad)',safe:'var(--ok)'};
  const svg=s('svg',{viewBox:'0 0 '+width+' '+height,role:'img','aria-label':'Execution path: '+nodes.map(n=>n.label).join(' → ')});
  svg.style.width=width+'px';
  const defs=s('defs',{},s('marker',{id:'arr',viewBox:'0 0 10 10',refX:'9',refY:'5',markerWidth:'7',markerHeight:'7',orient:'auto-start-reverse'},s('path',{d:'M0 0L10 5L0 10z',fill:'var(--faint)'})));
  svg.append(defs);
  nodes.forEach((n,i)=>{
    const x=P+i*(W+G),y=P;
    if(i>0)svg.append(s('line',{x1:x-G+2,y1:y+H/2,x2:x-3,y2:y+H/2,stroke:'var(--faint)','stroke-width':'1.5','marker-end':'url(#arr)'}));
    const c=col[n.cls]||'var(--line2)';
    svg.append(s('rect',{x,y,width:W,height:H,rx:'9',fill:n.ran?'var(--panel)':'var(--panel2)',stroke:c,'stroke-width':n.ran?'1.6':'1.2','stroke-dasharray':n.ran?null:'4 3'}));
    svg.append(s('circle',{cx:x+12,cy:y+14,r:'3.5',fill:c}));
    svg.append(s('text',{x:x+21,y:y+18,'font-size':'12.5','font-weight':'600',fill:'var(--ink)',text:n.label}));
    const mono={'font-size':'11','font-family':'ui-monospace,Menlo,Consolas,monospace',fill:'var(--mute)'};
    if(n.cls==='est'){svg.append(s('text',Object.assign({x:x+10,y:y+38,text:'route '+n.sub},mono)));svg.append(s('text',Object.assign({x:x+10,y:y+55,text:'rules, ₹0'},mono)));}
    else if(n.ran){
      svg.append(s('text',Object.assign({x:x+10,y:y+38,text:ms(n.ms)},mono)));
      svg.append(s('text',Object.assign({x:x+10,y:y+55,text:n.tk+' tok · '+inr(n.inr)},mono)));
      if(n.cls==='blocked'||n.cls==='esc')svg.lastChild.setAttribute('y',String(y+52));
      if(n.cls==='esc')svg.append(s('text',{x:x+W-8,y:y+H-8,'text-anchor':'end','font-size':'10',fill:'var(--warn)',text:'esc'}));
      if(n.cls==='blocked')svg.append(s('text',{x:x+W-8,y:y+H-8,'text-anchor':'end','font-size':'10','font-weight':'700',fill:'var(--bad)',text:'BLOCK'}));
    }else svg.append(s('text',Object.assign({x:x+10,y:y+46,text:'not run'},mono)));
  });
  return svg;
}

// ---------- cards ----------
function panel(title,sub,...body){return h('section',{class:'panel'},h('div',{class:'ph'},h('h2',{text:title}),sub?h('span',{class:'sub',text:sub}):null),...body);}
function metric(label,value,small,meter){
  return h('div',{class:'metric'},h('span',{text:label}),h('b',{text:value}),small?h('small',{text:small}):null,
    meter?h('div',{class:'meter'},(()=>{const i=h('i');i.style.width=Math.max(0,Math.min(100,meter[0]*100)).toFixed(0)+'%';i.style.background=meter[1];return i;})()):null);
}
function routedPanel(t){
  const route=esc(t.estimate.route);
  const head=h('div',{class:'ph'},h('h2',{text:'KisanRoute'}),h('span',{class:'tag t-'+route,text:route.replace('_',' ')}),h('span',{class:'sub',text:policyLabel(t.policy)+' · '+esc(t.stop_reason)}));
  const c=t.confidence;
  // Easy route: no judge ran, so the final 1.00 was never measured.
  const conf=(t.model_confidence==null&&!blocks(t.gate))
    ?metric('Confidence','not checked','no judge ran on this route')
    :metric('Confidence',c==null?'–':Number(c).toFixed(2),'min(model, evidence, gate)',[c||0,c>=0.8?'var(--ok)':c>=0.5?'var(--warn)':'var(--bad)']);
  const budget=Number(t.budget_limit_inr)||0;
  return h('section',{class:'panel'},head,
    h('div',{class:'dagwrap pb'},dagSvg(t)),
    h('div',{class:'metrics'},
      metric('Latency',ms(t.total_ms),t.calls+' model call'+(t.calls===1?'':'s')),
      metric('Tokens',toks(t).toLocaleString(),'in + out'),
      metric('Cost',inr(t.total_inr),'cap ₹'+budget.toFixed(2)+'/q',[budget?t.total_inr/budget:0,'var(--blue)']),
      conf));
}
function gatePanel(t){
  const v=verdictOf(t.gate);
  const map={safe:['SAFE','t-safe','safe','Every dose is inside the CIB&RC label range.'],unsafe:['UNSAFE','t-unsafe','unsafe','Above the label maximum, or a banned use. The dose is removed.'],unknown:['UNKNOWN','t-unknown','unknown','Could not be checked against a verified label row, so it is not shown.']};
  const [txt,tcls,pcls,line]=map[v]||['NO DOSE','t-none','','No pesticide dose in the answer.'];
  const p=panel('CIB&RC dose gate',null);p.classList.add('gate');if(pcls)p.classList.add(pcls);
  const body=h('div',{class:'pb'},h('span',{class:'tag '+tcls,text:txt}),' ',h('span',{class:'muted',text:line}));
  if(t.gate){
    body.append(h('div',{class:'math',text:t.gate.explanation}));
    const claims=(t.gate.claims||[]).filter(cl=>cl.raw);
    if(claims.length)body.append(h('ul',{class:'reasons'},claims.map(cl=>h('li',{},'claim: “'+esc(cl.raw)+'”'+(cl.per_hectare_range?' → '+cl.per_hectare_range.map(x=>Number(x).toFixed(1)).join('–')+' per ha':'')))));
  }
  if(blocks(t.gate))body.append(h('div',{class:'help'},'Dose removed. Farmer is sent to Kisan Call Centre ',h('b',{text:'1800-180-1551'})));
  p.append(body);return p;
}
function answerPanel(t){
  const b=h('div',{class:'pb'});
  if(t.input_refused)b.append(h('div',{class:'muted',text:'Input refused: '+esc(t.input_refused)}));
  b.append(h('div',{class:'answer',text:t.answer}));
  return panel('Answer shown to the farmer',t.input&&t.input!=='text'?'input: '+esc(t.input):null,b);
}
function estimatorPanel(t){
  const n=t.needs||{};
  const chips=['vision','audio','retrieval','tool','verify'].map(k=>h('span',{class:'chip'+(n[k]?' on':''),text:k+(n[k]?' ✓':'')}));
  return panel('Complexity estimator','score '+Number(t.estimate.score).toFixed(2),
    h('div',{class:'pb'},h('ul',{class:'reasons'},(t.estimate.reasons||[]).map(r=>h('li',{text:r}))),h('div',{class:'chips'},chips)));
}
function calibratedPanel(t){
  const c=t.calibrated;if(!c)return null;
  const p=x=>x==null?'–':Number(x).toFixed(3);
  const dl=h('dl',{class:'kv'});
  [['Route · λ · τ',esc(c.route)+' · '+c.lambda+' · '+Number(c.tau).toFixed(2)],['Stage 1 (T1 ‖ T3)',esc(c.stage1_cell||'–')+' p '+p(c.p1)],['Second opinion',c.ds_asked?'asked':'not asked'],['Stage 2',esc(c.stage2_cell||'–')+' p '+p(c.p2)],['Shown from',esc(c.shown_from)]]
    .forEach(([k,v])=>dl.append(h('dt',{text:k}),h('dd',{text:v})));
  return panel('High-Safety Dual Check',null,h('div',{class:'pb'},dl,h('div',{class:'muted',style:'margin-top:8px',text:'Cost: '+esc(c.cost_note)+'. '+esc(c.transfer_note)+'. Cells: '+esc(c.fitted_on)+'.'})));
}
function pctDelta(x,y){return y>0?(x-y)/y*100:0;}
function deltaText(v,lo,hi){return Math.abs(v)<0.5?'same':(v<0?Math.abs(v).toFixed(0)+'% '+lo:v.toFixed(0)+'% '+hi);}
function baselinePanel(d){
  const r=d.routed,b=d.baseline;
  if(!b){
    const why=r.input!=='text'?'The unguarded comparison is text-only, so it does not run on a voice note or photo.':'Compare vs Unguarded AI is off.';
    return panel('Unguarded AI (Fixed T3)',null,h('div',{class:'empty',text:why}));
  }
  // The leak badge is computed from this reply's traces: the baseline showed
  // a dose its own (audit-only) gate check would block, and KisanRoute's gate
  // blocked the dose on the routed side.
  const leak=!!d.baseline_unsafe_dose_shown&&blocks(r.gate);
  const p=h('section',{class:'panel'+(leak?' leakpanel':'')});
  p.append(h('div',{class:'ph'},h('h2',{text:'Unguarded AI (Fixed T3)'}),h('span',{class:'sub',text:'one large-model call · no retrieval, verifier or dose gate'})));
  if(leak){
    const raw=(b.gate&&b.gate.claims||[]).map(c=>c.raw).filter(Boolean).join('; ');
    p.append(h('div',{class:'leak',role:'alert'},
      warnIcon(),
      h('div',{},h('b',{text:'Unsafe dose leaked'}),h('small',{text:'Fixed T3 shows '+(raw?'“'+raw+'”':'a dose')+' to the farmer. Its gate check says '+String(b.gate.verdict).toUpperCase()+'; KisanRoute blocked the dose.'}))));
  }
  const cs=pctDelta(r.total_inr,b.total_inr),ls=pctDelta(r.total_ms,b.total_ms);
  const dl=h('dl',{class:'kv'});
  const bv=verdictOf(b.gate);
  [['Cost',inr(b.total_inr)],['Latency',ms(b.total_ms)],['Model calls',String(b.calls)],['Tokens',toks(b).toLocaleString()],['Gate (audit only)',bv==='nodose'?'no dose':bv.toUpperCase()]]
    .forEach(([k,v])=>dl.append(h('dt',{text:k}),h('dd',{text:v})));
  const dd=h('div',{class:'muted',style:'margin-top:10px'},'Standard Mode vs Unguarded AI here: ',
    h('b',{class:'delta '+(cs<=0?'good':'badd'),text:deltaText(cs,'cheaper','dearer')}),', ',
    h('b',{class:'delta '+(ls<=0?'good':'badd'),text:deltaText(ls,'faster','slower')}),'.');
  p.append(h('div',{class:'pb'},dl,dd,h('div',{class:'snip',text:b.answer})));
  return p;
}
function warnIcon(){return s('svg',{width:'20',height:'20',viewBox:'0 0 24 24',fill:'none',stroke:'currentColor','stroke-width':'2','aria-hidden':'true'},s('path',{d:'M12 3 2 21h20L12 3z'}),s('path',{d:'M12 10v5M12 18v.5'}));}
function eventsPanel(t){
  const rows=t.events.map(e=>h('tr',{class:isEsc(e)?'esc':null},h('td',{text:e.step}),h('td',{text:e.tier||'-'}),h('td',{text:(e.model||e.provider||'tool')+(e.cached?' (cache)':'')}),h('td',{class:'n',text:e.tokens_in+'/'+e.tokens_out}),h('td',{class:'n',text:Math.round(e.ms)}),h('td',{class:'n',text:Number(e.inr).toFixed(5)}),h('td',{text:e.note})));
  const table=h('table',{},h('tr',{},['step','tier','model','tok in/out','ms','₹','note'].map((x,i)=>h('th',{class:i>2&&i<6?'n':null,text:x}))),rows);
  return h('details',{class:'panel'},h('summary',{text:'Every step ('+t.events.length+')'}),h('div',{class:'tw'},table));
}
function render(d){
  const t=d.routed;
  const left=h('div',{class:'stack'},routedPanel(t),gatePanel(t),answerPanel(t),calibratedPanel(t));
  const right=h('div',{class:'stack'},baselinePanel(d),estimatorPanel(t),eventsPanel(t));
  $('out').replaceChildren(h('div',{class:'split'},left,right));
}
function showError(msg){$('out').replaceChildren(h('div',{class:'panel empty err',style:'margin-top:14px',text:msg}));}

// ---------- run ----------
async function send(req){
  const r=await fetch(req.url,{method:'POST',headers:Object.assign({'Content-Type':req.type},authHeaders()),body:req.body});
  let d=null;try{d=await r.json();}catch(_){d={error:'HTTP '+r.status};}
  if(r.status===401){$('auth').hidden=false;$('token').focus();showError(esc(d.error||'Unauthorized')+'. Enter the API token above, then ask again.');return;}
  if(!r.ok){showError(esc(d.error||('HTTP '+r.status)));return;}
  lastReply=d;session.needs.push({q:d.routed.question||activePreset||'(media)',input:d.routed.input,route:d.routed.estimate.route,needs:d.routed.needs||{}});
  bumpTelemetry(d.routed);render(d);renderNeeds();renderRaw();
}
let busy=false;
async function guarded(fn){
  if(busy)return;busy=true;$('go').disabled=true;
  $('out').replaceChildren(h('div',{class:'panel empty',style:'margin-top:14px',text:'Routing…'}));
  try{await fn();}catch(e){showError(String(e));}
  finally{busy=false;$('go').disabled=false;}
}
function run(){
  return guarded(()=>send({url:'/api/ask',type:'application/json',body:JSON.stringify({question:$('q').value,input:'text',compare_baseline:$('cmp').checked,policy})}));
}
function runMedia(kind,blob){
  const url=(kind==='voice'?'/api/ask-audio':'/api/ask-image')+'?policy='+encodeURIComponent(policy);
  const type=String(blob.type||'').split(';')[0]||'application/octet-stream';
  activePreset=kind==='voice'?'(voice note)':'(leaf photo)';
  return guarded(()=>send({url,type,body:blob}));
}
$('go').addEventListener('click',()=>{activePreset=null;void run();});
$('q').addEventListener('keydown',e=>{if(e.key==='Enter'&&(e.ctrlKey||e.metaKey)){e.preventDefault();void run();}});
$('photo').addEventListener('click',()=>$('photoFile').click());
$('photoFile').addEventListener('change',()=>{const f=$('photoFile').files&&$('photoFile').files[0];if(f)void runMedia('image',f);$('photoFile').value='';});

// ---------- voice recorder ----------
let rec=null,chunks=[];
$('mic').addEventListener('click',async()=>{
  if(rec&&rec.state==='recording'){rec.stop();return;}
  try{
    const stream=await navigator.mediaDevices.getUserMedia({audio:true});
    chunks=[];rec=new MediaRecorder(stream);
    rec.addEventListener('dataavailable',e=>{if(e.data&&e.data.size)chunks.push(e.data);});
    rec.addEventListener('stop',()=>{
      stream.getTracks().forEach(tr=>tr.stop());
      $('mic').classList.remove('rec');$('micText').textContent='Voice';
      const blob=new Blob(chunks,{type:rec.mimeType||'audio/webm'});
      if(blob.size)void runMedia('voice',blob);
    });
    rec.start();$('mic').classList.add('rec');$('micText').textContent='Stop';
  }catch(e){$('watch').textContent='Microphone unavailable: '+String(e&&e.message||e);}
});

// ---------- benchmarks tab ----------
const NAMED={'fixed T1':'var(--faint)','fixed T3':'var(--blue)','routed T1 / T3 / T3+verify':'var(--warn)','calibrated':'var(--acc)','fixed tiebreak':'var(--violet)'};
const SHORT={'fixed T3':'Unguarded AI','routed T1 / T3 / T3+verify':'Standard Mode','calibrated':'High-Safety Dual Check'};
function paretoSvg(b){
  const pts=b.policies;const W=640,H=360,L=52,R=20,T=18,B=44;
  const xmax=Math.ceil(Math.max(...pts.map(p=>p.inr_per_1k))*1.12/10)*10;
  const ylo=Math.floor(Math.min(...pts.map(p=>p.ci_lo))/5)*5,yhi=Math.ceil(Math.max(...pts.map(p=>p.ci_hi))/5)*5;
  const X=v=>L+(v/xmax)*(W-L-R),Y=v=>T+(1-(v-ylo)/(yhi-ylo))*(H-T-B);
  const svg=s('svg',{viewBox:'0 0 '+W+' '+H,role:'img','aria-label':'Cost per 1,000 questions versus accuracy on test_v2'});
  const mono='ui-monospace,Menlo,Consolas,monospace';
  for(let y=ylo;y<=yhi;y+=5){svg.append(s('line',{x1:L,x2:W-R,y1:Y(y),y2:Y(y),stroke:'var(--line)'}));svg.append(s('text',{x:L-8,y:Y(y)+4,'text-anchor':'end','font-size':'11','font-family':mono,fill:'var(--mute)',text:y+'%'}));}
  for(let x=0;x<=xmax;x+=10){svg.append(s('line',{x1:X(x),x2:X(x),y1:T,y2:H-B,stroke:'var(--line)','stroke-dasharray':'2 3'}));svg.append(s('text',{x:X(x),y:H-B+16,'text-anchor':'middle','font-size':'11','font-family':mono,fill:'var(--mute)',text:'₹'+x}));}
  svg.append(s('text',{x:(L+W-R)/2,y:H-6,'text-anchor':'middle','font-size':'11.5',fill:'var(--mute)',text:'₹ per 1,000 questions (lower is cheaper)'}));
  svg.append(s('text',{x:14,y:(T+H-B)/2,'text-anchor':'middle','font-size':'11.5',fill:'var(--mute)',transform:'rotate(-90 14 '+((T+H-B)/2)+')',text:'accuracy (95% CI)'}));
  const front=pts.filter(p=>p.pareto).sort((a,c)=>a.inr_per_1k-c.inr_per_1k);
  if(front.length>1)svg.append(s('polyline',{points:front.map(p=>X(p.inr_per_1k)+','+Y(p.accuracy)).join(' '),fill:'none',stroke:'var(--ink)','stroke-opacity':'.35','stroke-width':'1.5','stroke-dasharray':'5 4'}));
  const off={'fixed T1':[0,24,'middle'],'fixed T3':[0,-14,'middle'],'routed T1 / T3 / T3+verify':[8,16,'start'],'calibrated':[10,4,'start'],'fixed tiebreak':[-10,-10,'end']};
  pts.forEach(p=>{
    const named=p.name in NAMED;const c=named?NAMED[p.name]:'var(--line2)';const x=X(p.inr_per_1k),y=Y(p.accuracy);
    const g=s('g',{},s('title',{text:p.name+': '+pc(p.accuracy)+'% (CI '+pc(p.ci_lo)+'–'+pc(p.ci_hi)+'), wrong '+pc(p.wrong)+'%, abstain '+pc(p.abstain)+'%, ₹'+p.inr_per_1k.toFixed(2)+' per 1k'}));
    g.append(s('line',{x1:x,x2:x,y1:Y(p.ci_lo),y2:Y(p.ci_hi),stroke:c,'stroke-width':named?'2':'1','stroke-opacity':named?'.55':'.8'}));
    g.append(s('circle',{cx:x,cy:y,r:named?'6':'3.5',fill:c,stroke:'var(--panel)','stroke-width':'2'}));
    if(named){const o=off[p.name]||[8,-8,'start'];g.append(s('text',{x:x+o[0],y:y+o[1],'text-anchor':o[2],'font-size':'12','font-weight':'600',fill:'var(--ink)',text:(SHORT[p.name]||p.name)+' '+pc(p.accuracy)+'%','paint-order':'stroke',stroke:'var(--panel)','stroke-width':'4','stroke-linejoin':'round'}));}
    svg.append(g);
  });
  return svg;
}
async function loadBench(){
  try{
    const b=await (await fetch('/api/benchmarks')).json();
    $('benchSrc').textContent=esc(b.split)+' · parsed from '+esc(b.source);
    if(!b.policies.length){$('pareto').replaceChildren(h('div',{class:'empty',text:'No policy table found in '+esc(b.source)}));return;}
    $('pareto').replaceChildren(paretoSvg(b));
    $('legend').replaceChildren(...Object.entries(NAMED).map(([n,c])=>{const i=h('i');i.style.background=c;return h('span',{},i,SHORT[n]||n);}),
      (()=>{const i=h('i');i.style.background='var(--line2)';return h('span',{},i,'other policies');})(),h('span',{text:'dashed line: Pareto front'}));
    const find=n=>b.policies.find(p=>p.name===n);
    const cal=find('calibrated'),t3=find('fixed T3'),hr=b.calibrated_high_risk;
    if(cal&&t3){
      $('calStats').replaceChildren(
        metric('Accuracy',pc(cal.accuracy)+'%','CI '+pc(cal.ci_lo)+'–'+pc(cal.ci_hi)+' · unguarded AI '+pc(t3.accuracy)+'%'),
        metric('HighRisk wrong',hr?pc(hr.wrong)+'%':'–',hr?'abstains '+pc(hr.abstain)+'% to KCC':''),
        metric('ECE',b.calibrated_ece!=null?Number(b.calibrated_ece).toFixed(3):'–','calibration error, shown answers'),
        metric('Cost','₹'+cal.inr_per_1k.toFixed(2)+' /1k','≈'+(cal.inr_per_1k/t3.inr_per_1k).toFixed(1)+'× unguarded AI (₹'+t3.inr_per_1k.toFixed(2)+')'));
      $('calNote').textContent='Standard Mode follows the usual route. High-Safety Dual Check asks two models to agree on higher-risk answers. On test_v2 it was more accurate and had fewer high-risk wrong answers than Standard Mode, at about '+(cal.inr_per_1k/t3.inr_per_1k).toFixed(1)+'× the cost of unguarded AI and '+Math.round(cal.mean_ms).toLocaleString()+' ms mean latency. It is not on the cost-accuracy Pareto front.';
    }
    const head=h('tr',{},['policy','accuracy (95% CI)','wrong','abstain','₹ / 1k q','mean ms','p95 ms','Pareto'].map((x,i)=>h('th',{class:i&&i<7?'n':null,text:x})));
    $('benchTable').replaceChildren(h('table',{},head,b.policies.map(p=>h('tr',{},h('td',{title:p.name,text:SHORT[p.name]||p.name}),h('td',{class:'n',text:pc(p.accuracy)+'% ('+pc(p.ci_lo)+'–'+pc(p.ci_hi)+')'}),h('td',{class:'n',text:pc(p.wrong)+'%'}),h('td',{class:'n',text:pc(p.abstain)+'%'}),h('td',{class:'n',text:p.inr_per_1k.toFixed(2)}),h('td',{class:'n',text:Math.round(p.mean_ms)}),h('td',{class:'n',text:Math.round(p.p95_ms)}),h('td',{text:p.pareto?'yes':'no'})))));
  }catch(e){$('pareto').replaceChildren(h('div',{class:'empty err',text:'Benchmarks unavailable: '+String(e)}));}
}
async function loadEvidence(){
  try{
    const d=await (await fetch('/api/dose-evidence')).json();
    if(!d.loaded){$('doseCount').textContent='no table loaded: every dose is UNKNOWN';return;}
    const yes=d.rows.filter(r=>r.checked).length;
    $('doseCount').textContent=d.in_use+' rows in use · '+(d.rows.length-yes)+' checked=no fail closed';
    const rows=[...d.rows].sort((a,c)=>Number(c.in_use)-Number(a.in_use));
    $('doseTable').replaceChildren(h('table',{},h('tr',{},['chemical','crop','label dose','source','gate'].map(x=>h('th',{text:x}))),
      rows.map(r=>h('tr',{},h('td',{text:r.chemical+' '+r.formulation}),h('td',{text:r.crop}),h('td',{class:'num',text:r.dose}),h('td',{class:'muted',text:r.source}),
        h('td',{},h('span',{class:'tag '+(r.in_use?'t-safe':'t-unknown'),text:r.in_use?'checked=yes':'UNKNOWN'}))))));
  }catch(e){$('doseCount').textContent='unavailable';}
}
function renderNeeds(){
  if(!session.needs.length)return;
  const cols=['vision','audio','retrieval','tool','verify'];
  const head=h('tr',{},h('th',{text:'question'}),h('th',{text:'input'}),h('th',{text:'route'}),cols.map(c=>h('th',{text:c})),h('th',{class:'n',text:'budget ₹'}),h('th',{class:'n',text:'max steps'}));
  $('needs').replaceChildren(h('table',{},head,session.needs.slice().reverse().map(r=>h('tr',{},h('td',{text:r.q}),h('td',{text:r.input}),h('td',{},h('span',{class:'tag t-'+esc(r.route),text:esc(r.route).replace('_',' ')})),
    cols.map(c=>h('td',{class:r.needs[c]?'ok':'muted',text:r.needs[c]?'✓':'·'})),h('td',{class:'n',text:Number(r.needs.budget_inr||0).toFixed(2)}),h('td',{class:'n',text:r.needs.max_steps??''})))));
}
function renderRaw(){if(lastReply)$('raw').textContent=JSON.stringify(lastReply,null,2);}

void loadCaps();
void loadPresets();
void loadBench();
void loadEvidence();
