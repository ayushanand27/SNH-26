// KisanRoute dashboard script, served as /app.js so the CSP can forbid inline
// scripts. Every server string is passed through esc() or textContent.
'use strict';
let kind='text';
const $=id=>document.getElementById(id);
const esc=s=>String(s??'').replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
const inr=v=>'₹'+(v||0).toFixed(4);
const ms=v=>Math.round(v||0).toLocaleString()+' ms';
const toks=t=>t.events.reduce((a,e)=>a+e.tokens_in+e.tokens_out,0);
let policy='shipped';
function setKind(k){kind=k;document.querySelectorAll('.seg button[data-k]').forEach(b=>b.setAttribute('aria-pressed',String(b.dataset.k===k)));$('media').hidden=(k==='text');}
function setPolicy(p){policy=p;document.querySelectorAll('.seg button[data-p]').forEach(b=>b.setAttribute('aria-pressed',String(b.dataset.p===p)));}
document.querySelectorAll('.seg button[data-k]').forEach(b=>b.onclick=()=>setKind(b.dataset.k));
document.querySelectorAll('.seg button[data-p]').forEach(b=>b.onclick=()=>setPolicy(b.dataset.p));
async function loadCaps(){
  try{
    const c=await (await fetch('/api/capabilities')).json();
    const chip=(name,s)=>'<span class="cap '+esc(s.mode)+'" title="'+esc(s.detail)+'">'+name+': '+(s.available?esc(s.mode):'off')+'</span>';
    $('caps').innerHTML=chip('Voice',c.voice)+chip('Photo',c.image)+chip('Calibrated',c.calibrated)+'<span class="cap" title="Policy used when none is picked">default: '+esc(c.default_policy)+'</span>';
    setPolicy(c.default_policy);
    const cb=document.querySelector('.seg button[data-p=calibrated]');
    if(!c.calibrated.available){cb.disabled=true;cb.title=c.calibrated.detail;}
  }catch(e){$('caps').textContent='Capabilities unavailable: '+e;}
}
function bar(v,c){v=Math.max(0,Math.min(1,v||0));return '<div class="bar"><i style="width:'+(v*100).toFixed(0)+'%;background:'+c+'"></i></div>';}
const confColor=c=>c>=0.8?'var(--ok)':c>=0.5?'var(--warn)':'var(--bad)';
const isEsc=e=>/retry|recheck|escalat/i.test(e.step+' '+e.note);
function kindLabel(k){if(!k)return'?';const n={retrieve:'Retrieve',answer:'Answer',verify:'Verify',self_check:'Self-check',dose_gate:'Dose gate',stop:'Stop'}[k.type]||String(k.type).replace(/_/g,' ');return n+(k.tier?' '+k.tier:'')+(k.k?' k='+k.k:'');}
function verdictInfo(g){
  if(!g)return{cls:'none',text:'NO DOSE',line:'No pesticide dose in the answer.'};
  const v=String(g.verdict).toLowerCase();
  if(v==='safe')return{cls:'safe',text:'SAFE',line:'Every dose is inside the CIB&RC label range.'};
  if(v==='unsafe')return{cls:'unsafe',text:'UNSAFE · BLOCKED',line:'A dose is above the label maximum (or the chemical is banned for this crop).'};
  if(v==='unknown')return{cls:'unknown',text:'UNVERIFIABLE · BLOCKED',line:'A dose could not be checked against the label table, so it is not shown.'};
  return{cls:'none',text:'NO DOSE',line:'No pesticide dose in the answer.'};
}
async function loadPresets(){
  try{
    const r=await fetch('/api/presets');const list=await r.json();
    list.forEach(p=>{const b=document.createElement('button');b.className='preset';b.textContent=p.label;
      b.onclick=()=>{$('q').value=p.question;setKind(p.input);$('watch').textContent='Watch: '+p.watch;void run();};$('presets').appendChild(b);});
  }catch(e){$('watch').textContent='Presets unavailable: '+e;}
}
function estimatorCard(t){
  const e=t.estimate,n=t.needs||{};
  const need=[['vision',n.vision],['audio',n.audio],['retrieval',n.retrieval],['tool',n.tool],['verify',n.verify]].map(([k,v])=>'<span class="chip'+(v?' on':'')+'">'+k+(v?' ✓':'')+'</span>').join('');
  return '<section class="card"><h2>Complexity estimator</h2><span class="badge r-'+esc(e.route)+'">'+esc(String(e.route).replace('_',' ').toUpperCase())+'</span> <span class="mute">score '+e.score.toFixed(2)+' · input '+esc(t.input)+'</span>'+bar(e.score,'var(--brand2)')+
   '<ul class="reasons">'+e.reasons.map(r=>'<li>'+esc(r)+'</li>').join('')+'</ul><div class="chips">'+need+'</div>'+
   '<div class="mute" style="margin-top:6px">Budget ₹'+(n.budget_inr??0).toFixed(2)+' · max '+(n.max_steps??0)+' steps</div></section>';
}
function gateCard(t){
  const vi=verdictInfo(t.gate);const blocked=t.gate&&/unsafe|unknown/i.test(t.gate.verdict);
  const claims=(t.gate?.claims||[]).map(c=>'<li>'+esc(c.raw)+(c.per_hectare_range?' → '+c.per_hectare_range.map(x=>x.toFixed(1)).join('–')+' per ha':'')+'</li>').join('');
  return '<section class="card gate '+vi.cls+'"><h2>CIB&amp;RC dose gate</h2><span class="badge v-'+vi.cls+'">'+vi.text+'</span><div class="mute" style="margin-top:6px">'+vi.line+'</div>'+
   (t.gate?'<div class="mute" style="margin-top:6px">'+esc(t.gate.explanation)+'</div>':'')+(claims?'<ul class="reasons">'+claims+'</ul>':'')+
   (blocked?'<div class="hl">Dose removed. Farmer is sent to Kisan Call Centre: 1800-180-1551</div>':'')+'</section>';
}
function dagCard(t){
  const ran=new Set(t.events.map(e=>e.node_id));const escN=new Set(t.events.filter(isEsc).map(e=>e.node_id));
  const nodes=t.plan.nodes.map(n=>{const ev=t.events.filter(e=>e.node_id===n.id);const r=ran.has(n.id);
    const m=ev.reduce((a,e)=>({ms:a.ms+e.ms,tk:a.tk+e.tokens_in+e.tokens_out,inr:a.inr+e.inr}),{ms:0,tk:0,inr:0});
    return '<div class="node'+(r?' ran':' skip')+(escN.has(n.id)?' esc':'')+'"><b>'+esc(kindLabel(n.kind))+'</b>'+(r?'<div class="m">'+ms(m.ms)+'</div><div class="m">'+m.tk+' tok · '+inr(m.inr)+'</div>'+(escN.has(n.id)?'<div class="m" style="color:var(--warn)">escalated</div>':''):'<div class="m">not run</div>')+'</div>';}).join('<span class="arrow">→</span>');
  const c=t.confidence;
  return '<section class="card"><h2>Execution path (DAG) · '+esc(t.stop_reason)+'</h2><div class="dag">'+nodes+'</div>'+
   '<div class="grid g4" style="margin-top:6px">'+
   '<div><div class="mute">Latency</div><div class="big">'+ms(t.total_ms)+'</div></div>'+
   '<div><div class="mute">Tokens in+out</div><div class="big">'+toks(t).toLocaleString()+'</div></div>'+
   '<div><div class="mute">Cost (budget ₹'+(t.budget_limit_inr??0).toFixed(2)+')</div><div class="big">'+inr(t.total_inr)+'</div>'+bar(t.budget_limit_inr?t.total_inr/t.budget_limit_inr:0,'var(--acc)')+'</div>'+
   (t.model_confidence==null&&!(t.gate&&/unsafe|unknown/i.test(t.gate.verdict))
    ?'<div><div class="mute">Confidence</div><div class="big">not checked</div><div class="mute">no judge ran on this route</div></div>'
    :'<div><div class="mute">Confidence = min(model, evidence, gate)</div><div class="big">'+(c==null?'–':c.toFixed(2))+'</div>'+bar(c,confColor(c))+'</div>')+
   '</div></section>';
}
function col(title,t,win,note){
  const vi=verdictInfo(t.gate);
  return '<div class="col'+(win?' win':'')+'"><h3>'+title+'</h3><div class="kv"><span>Cost</span><span>'+inr(t.total_inr)+'</span><span>Latency</span><span>'+ms(t.total_ms)+'</span><span>Model calls</span><span>'+t.calls+'</span><span>Tokens</span><span>'+toks(t).toLocaleString()+'</span><span>Dose gate</span><span><span class="badge v-'+vi.cls+'">'+vi.text.split(' ·')[0]+'</span></span></div>'+
   (note?'<div class="mute" style="margin-top:6px">'+note+'</div>':'')+'<div class="snip">'+esc(t.answer)+'</div></div>';
}
function cmpCard(d){
  const r=d.routed,b=d.baseline;if(!b)return '';
  const pct=(x,y)=>y>0?((x-y)/y*100):0;const cs=pct(r.total_inr,b.total_inr),ls=pct(r.total_ms,b.total_ms);
  const word=(v,lo,hi)=>Math.abs(v)<0.5?'same':(v<0?Math.abs(v).toFixed(0)+'% '+lo:v.toFixed(0)+'% '+hi);
  const leak=d.baseline_unsafe_dose_shown;
  return '<section class="card" style="margin-top:12px"><h2>Side by side on this question</h2><div class="cmp">'+
   col('KisanRoute (routed)',r,true,'Dose gate applied before the farmer sees it.')+
   col('Fixed T3 (one call, no checks)',b,false,leak?'<b style="color:var(--bad)">Shows a dose the gate would block.</b> Its gate verdict is audit only.':'Gate verdict is audit only; nothing is removed.')+
   '</div><div class="delta">KisanRoute is <b>'+word(cs,'cheaper','dearer')+'</b> and <b>'+word(ls,'faster','slower')+'</b> than Fixed T3 here'+(leak?', and it does not show the dose Fixed T3 shows.':'.')+
   ' <span class="mute">One question is a demo, not an evaluation: see README Results for the frozen-split numbers.</span></div></section>';
}
function calCard(t){
  const c=t.calibrated;if(!c)return '';
  const p=(x)=>x==null?'–':x.toFixed(3);
  return '<section class="card" style="margin-top:12px"><h2>Calibrated policy</h2><div class="kv">'+
   '<span>Route · λ · τ</span><span>'+esc(c.route)+' · '+c.lambda+' · '+c.tau.toFixed(2)+'</span>'+
   '<span>Stage 1 (T1 ‖ T3)</span><span>'+esc(c.stage1_cell||'–')+' p '+p(c.p1)+'</span>'+
   '<span>Second opinion asked</span><span>'+(c.ds_asked?'yes':'no')+'</span>'+
   '<span>Stage 2</span><span>'+esc(c.stage2_cell||'–')+' p '+p(c.p2)+'</span>'+
   '<span>Shown from</span><span>'+esc(c.shown_from)+'</span></div>'+
   '<div class="mute" style="margin-top:6px">Cost: '+esc(c.cost_note)+'.<br>'+esc(c.transfer_note)+'. Cells: '+esc(c.fitted_on)+'.</div></section>';
}
function eventsCard(t){
  const rows=t.events.map(e=>'<tr'+(isEsc(e)?' class="esc"':'')+'><td>'+esc(e.step)+'</td><td>'+esc(e.tier||'-')+'</td><td>'+esc(e.model||e.provider||'tool')+(e.cached?' (cache)':'')+'</td><td class="n">'+e.tokens_in+'/'+e.tokens_out+'</td><td class="n">'+Math.round(e.ms)+'</td><td class="n">'+e.inr.toFixed(5)+'</td><td>'+esc(e.note)+'</td></tr>').join('');
  return '<section class="card" style="margin-top:12px"><details><summary>Every step ('+t.events.length+')</summary><div class="tablewrap"><table><tr><th>step</th><th>tier</th><th>model</th><th>tokens in/out</th><th>ms</th><th>₹</th><th>note</th></tr>'+rows+'</table></div></details></section>';
}
async function run(){
  const o=$('out'),go=$('go');go.disabled=true;o.innerHTML='<div class="card grid">Routing…</div>';
  try{
    const auth={};let tok=null;try{tok=sessionStorage.getItem('kr_token');}catch(_){}
    if(tok)auth['Authorization']='Bearer '+tok;
    const f=$('media').files&&$('media').files[0];
    const r=(kind!=='text'&&f)
      ?await fetch((kind==='voice'?'/api/ask-audio':'/api/ask-image')+'?policy='+encodeURIComponent(policy),{method:'POST',headers:Object.assign({'Content-Type':f.type||'application/octet-stream'},auth),body:f})
      :await fetch('/api/ask',{method:'POST',headers:Object.assign({'Content-Type':'application/json'},auth),body:JSON.stringify({question:$('q').value,input:kind,compare_baseline:$('cmp').checked,policy:policy})});
    const d=await r.json();
    if(r.status===401){const t=window.prompt('This server needs an access token');if(t){try{sessionStorage.setItem('kr_token',t.trim());}catch(_){}}
      o.innerHTML='<div class="card err grid">'+esc(d.error)+(t?' Token saved for this tab; ask again.':'')+'</div>';return;}
    if(!r.ok){o.innerHTML='<div class="card err grid">'+esc(d.error)+'</div>';return;}
    const t=d.routed;
    o.innerHTML='<div class="grid g2">'+estimatorCard(t)+gateCard(t)+'</div><div class="grid">'+dagCard(t)+
      '<section class="card"><h2>Answer shown to the farmer</h2>'+(t.input_refused?'<div class="mute">Input refused: '+esc(t.input_refused)+'</div>':'')+'<div class="answer"></div></section></div>'+cmpCard(d)+calCard(t)+eventsCard(t);
    o.querySelector('.answer').textContent=t.answer;
  }catch(e){o.innerHTML='<div class="card err grid">'+esc(e)+'</div>';}
  finally{go.disabled=false;}
}
$('go').onclick=()=>{void run();};
void loadCaps();
void loadPresets();
