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
function mdInline(x){const out=[],re=/\*\*([^*]+)\*\*/g;let i=0,m;while((m=re.exec(x))){if(m.index>i)out.push(x.slice(i,m.index));out.push(h('strong',{},m[1]));i=m.index+m[0].length;}if(i<x.length)out.push(x.slice(i));return out;}
function md(text){const box=document.createElement('div');box.className='md';let ul=null;String(text||'').split(/\r?\n/).forEach(line=>{const li=/^\s*[*-]\s+(.*)$/.exec(line);if(li){if(!ul){ul=h('ul',{class:'md-list'});box.append(ul);}ul.append(h('li',{},mdInline(li[1])));return;}ul=null;if(!line.trim())return;box.append(h('p',{class:'md-p'},mdInline(line)));});return box;}
const inr=v=>'₹'+(Number(v)||0).toFixed(4);
const ms=v=>(Number(v)<1?'<1':Math.round(Number(v)||0).toLocaleString())+' '+t('ms');
const toks=t=>t.events.reduce((a,e)=>a+e.tokens_in+e.tokens_out,0);
const verdictOf=g=>g?String(g.verdict).toLowerCase():'nodose';
const blocks=g=>/^(unsafe|unknown)$/.test(verdictOf(g));
const named=g=>!!(g&&Array.isArray(g.claims)&&g.claims.some(c=>c&&c.chemical));
const withheld=g=>{const v=verdictOf(g);return v==='unsafe'||(v==='unknown'&&named(g));};
const pstore={get(k){try{return localStorage.getItem(k);}catch(_){return null;}},set(k,v){try{localStorage.setItem(k,v);}catch(_){}}};
const store={get(k){try{return sessionStorage.getItem(k);}catch(_){return null;}},set(k,v){try{sessionStorage.setItem(k,v);}catch(_){}},del(k){try{sessionStorage.removeItem(k);}catch(_){}}};

// ---------- language and display ----------
const EN={
  pathway_title:'Pathway decisions',pathway_sub:'what the router chose, read from this trace',
  pw_adv_why:'Advisory only. On the dev set, blocking answers lost accuracy (18 of 28 blocked answers were correct), so the answer stays and a caution is shown.',pw_flagged:'second model disagreed · caution shown, answer kept',pw_disagreed:'second model disagreed',pw_agreed:'second model agreed',pw_caution:'A second model disagreed. Confirm with your KVK or call 1800-180-1551 before acting.',dev_acc_short:'accuracy',flag_head:'Advisory verifier: does the flag find wrong answers? (dev, n = 90)',flag_note:'Policy chosen after seeing these verdicts (selection effect). The AUC interval on High risk (n = 30) is wide. No accuracy gain is claimed: the shown answer is the same with or without the verifier.',flag_rows:'rows',flag_wrong:'wrong',flag_flagged:'flagged',flag_both:'wrong and flagged',flag_recall:'recall',flag_precision:'precision',flag_cf:'correct answers flagged',pw_model:'Which model ran',pw_retrieval:'Retrieval?',pw_media:'Voice or photo read first?',pw_tool:'Tools used',pw_verify:'Second model verified?',pw_compute:'Compute budget',pw_stop:'Why it stopped',
  role_answer:'answer model',role_verifier:'verifier',role_stt:'speech-to-text',role_vision:'vision',role_tool:'tool',
  pw_no_model:'no model call',pw_text_input:'the input is text, so nothing is read first',pw_did_not_run:'did not run',pw_effort:'thinking level',pw_cap_spent:'₹{spent} spent of ₹{cap} cap',pw_reanswered:'re-answered once',pw_gate:'dose gate',pw_per_day:'/day',
  dev_title:'Dev check, 90 paired questions',dev_intro:'The same 90 questions answered five ways; intervals overlap, so these are hints, not proof',
  dev_arm:'way of answering',dev_n:'n',dev_leak:'unsafe-dose leak',dev_abstain:'withheld',dev_mean:'mean ₹ / question',dev_p95:'p95 time',dev_caption:'The same 90 questions, five ways (results/dev_v6/report.md)',
  held_title:'Held-out: 200 fresh questions',held_intro:'Fresh Easy and Moderate questions, expectation written before the run (D52); High risk has no held-out run',held_shipped:'shipped design',held_route:'route',held_arm:'way of answering',held_pair_head:'Paired on the same questions',held_pair:'{route}: difference {diff} points, paired p = {p}',held_in:'inside the pre-registered 3-point band',held_out:'outside the pre-registered 3-point band',route_all:'all',
  dev_gate_head:'GO / NO-GO checks, fixed before the run',dev_earlier:'The earlier design (test_v5 and test_v5b, 183 questions, three-tier ladder) is reported in {source}.',gate_pass:'PASS',gate_fail:'FAIL',
  arm_advisory:'superseded: advisory verifier, accuracy copied from the plain arm (by construction)',arm_shipped:'live design, run end to end (D51)',arm_fixed_gemini_gate:'one answer-model call + dose gate',arm_fixed_t1:'verifier model alone, no dose gate',arm_fixed_full:'full pipeline on every question',arm_router:'router (live rules, replayed)',
  sample_easy_voice:'Easy · English voice note',sample_moderate_photo:'Moderate · maize rust photo',sample_high_risk_voice:'High risk · dose blocked by the gate',
  brand:'KisanRoute',skip_main:'Skip to main content',connecting:'Connecting…',no_reply:'No reply yet.',nav_sections:'KisanRoute sections',mode_help:'How this service answers',
  policy_label:'Policy',standard_mode:'Auto-route',standard_help:'The router picks the route for each question, with a dose safety check',
  dual_check:'Always double-check every answer (slower, costs more)',dual_help:'Normally KisanRoute double-checks only risky questions.',avg_ms:'Avg server time',escalations:'Escalations',route_mix:'Routes: Easy / Moderate / High-risk',sample_banner:'Recorded 7 Dec, not a live call: {value}.',sample_caption:'Recorded example: what each question type needs',
  text_size:'Text size',smaller_text:'Smaller text',default_text:'Default text size',larger_text:'Larger text',
  switch_language:'Switch language',language_help:'Switch between English and Hindi',lang_toggle:'हिन्दी',
  auth_required:'This service needs an API token.',token_placeholder:'Bearer token (kept in this tab only)',token_label:'API token',
  save_tab:'Save for this tab',forget:'Forget',hero_eyebrow:'CIB&RC MUP 30.09.2026 - ALL 44 ROWS HUMAN-VERIFIED -',
  hero_title:'Safe, low-cost farm advice: the right AI for each question',hero_sub:'Simple questions get one low-cost AI call; pesticide doses are checked against the official label table.',
  hero_copy:'Ask a farm question and see how KisanRoute chooses a response. For pesticide doses, the label table is checked and unknown doses are withheld.',
  ask_route:'Ask',see_how:'See how it works',session_meter:'Session meter',total_spend:'Total spend',
  queries:'Questions',doses_blocked:'Doses withheld',per_question_cap:'Limit per question',workbench:'Workbench',
  benchmarks:'Benchmarks & Proofs',question_placeholder:'Apna sawal likhiye ya boliye / Type or speak your question',question_label:'Question',
  record_voice:'Record a voice note',voice:'Voice',stop_voice:'Stop',upload_photo:'Upload a leaf photo',leaf_photo:'Leaf photo',
  choose_photo:'Choose a leaf photo',compare_help:'Compare with one large-model call that has no dose check',
  compare_unguarded:'Compare vs Unguarded AI',input_helper:'Type a question or choose a plain-language example.',presets:'Question examples',
  getting_started:'How to get started',step_ask:'Ask by text, voice or photo',step_route:'We pick the cheapest safe route',
  step_dose:'Every spray dose is checked against the label table',technical_drawer:'Technical Audit & Trace',
  fixed_definition:'The comparison uses one call to a large model, without retrieved references, a second opinion or a dose check.',
  needs_matrix:'Needs matrix (this session)',run_first:'Run a question first.',raw_trace:'Raw JSON trace (last reply)',
  loading:'Loading…',dose_evidence:'CIB&RC dose evidence',
  dose_explainer:'Only rows a person checked against the MUP PDF are used; any other dose is withheld',
  all_policies:'All policies',graded_questions:'180 graded questions, scored once',why_title:'Why use KisanRoute?',
  why_intro:'KisanRoute is a hackathon prototype that routes farm questions and checks pesticide doses against a label table. It explains what it checked, and when it cannot check a dose it withholds it.',
  why_truth:'On the 90-question dev check, running the full pipeline on every question was not more accurate than one answer-model call with the dose gate, and the router was not cheaper overall: it saves money on Easy and Moderate questions and spends more on High-risk ones. Its added feature is the label-based dose check.',
  faq_label:'Frequently asked questions',faq_what_q:'What is KisanRoute?',
  faq_what_a:'It is a hackathon prototype that routes farm questions through a selected response path and shows the steps taken.',
  faq_dose_q:'How does the spray dose check work?',
  faq_dose_a:'It trusts only rows a person verified (44 of 44) from the CIB&RC MUP dated 30.09.2026. Other doses are withheld as unknown, and the Kisan Call Centre helpline 1800-180-1551 is shown.',
  faq_results_q:'What did the dev check show?',
  faq_results_a:'On the 90-question dev check, the full pipeline on every question was not more accurate than one answer-model call with the dose gate. The router saved money on Easy and Moderate questions and spent more on High-risk ones (the verifier path). The intervals overlap. The live High-risk verifier is advisory: it adds a caution and never withholds the answer.',
  faq_offline_q:'Can I try it without internet keys?',
  faq_offline_a:'Yes. Offline demo mode uses canned model replies and needs no API keys. It is for trying the interface, not for real advice.',
  faq_advice_q:'Is this official or a substitute for an agriculture officer?',
  faq_advice_a:'No. This is a hackathon prototype, not an official government service and not a substitute for an agriculture officer. Follow the product label and ask a qualified local expert.',
  footer_note:'Information only, not agronomy advice. Hackathon prototype, not an official government service.',
  demo_mode:'Demo mode, no internet needed',demo_short:'demo',live:'live',live_models:'Live: {value}',corpus:'Retrieval: {value}',
  unavailable:'Unavailable',cap:'Limit: {value}',policy_shipped:'Standard checks',policy_calibrated:'Double-check on',
  preset_simple:'Simple Crop Care',preset_local:'Local Farm Advice',preset_safe:'Safe Spray Dose',
  preset_overdose:'Per-litre question (label answer)',preset_banned:'Banned Chemical Demo',preset_hinglish:'Hinglish Question',
  watch_prefix:'Watch: {value}',presets_unavailable:'Examples unavailable',capabilities_unavailable:'Service details unavailable',
  no_mic_api:'microphone unavailable',microphone_unavailable:'Microphone unavailable: {error}',offline:'off',
  voice_input:'(voice note)',photo_input:'(leaf photo)',media_input:'(media)',parsed_from:'parsed from {source}',
  input_output:'input + output',tool:'tool',cached:'cached',request_error:'Request failed (status {status})',
  simple_route:'Simple route',retrieve:'Find local guidance',answer:'Prepare an answer',verify:'Second opinion',
  self_check:'Answer review',dose_check:'Dose check',stop:'Finish',
  unknown_step:'Step',route:'route',rules_cost:'rules, ₹0',not_run:'not run',tokens_short:'tokens',retry:'retry',blocked:'BLOCKED',
  execution_execution_chart_desc:'The diagram shows which response steps ran, their duration, token count and cost.',
  sec_run:'This run',sec_decisions:'Pathway decisions',sec_compare:'Compared with a single AI call',rec_tag:'Recorded',rec_tabs:'Recorded runs (7 Dec, not a live call)',route_easy:'Easy',route_moderate:'Moderate',route_high_risk:'High-risk',
  view_farmer:'Farmer',view_expert:'Expert',view_label:'View',farm_title:'Ask your farm question',farm_sub:'Get a safe answer. Pesticide doses are checked against the government label.',
  speak_btn:'Speak',ask_btn:'Ask',card_wheat:'Wheat sowing',card_leaf:'Leaf disease',card_dose:'Spray dose',card_banned:'Banned chemical',examples_h:'Try an example',
  ban_green:'Dose matches the government label',ban_amber:'Dose not verified: we removed it. Call Kisan Call Centre 1800-180-1551',ban_red:'BANNED: do not buy or spray',dose_shown:'this dose',esc_line:'Escalated {from} → {to}: {why}. First run {a}; re-run {b}.',esc_cap:'Stopped at the ₹4 cap; first answer kept.',esc_handoff:'Still not safe to answer: confirm with your KVK or call 1800-180-1551.',esc_answered:'The re-run answer is shown.',ban_over:'Do not use {value}: it is outside the government label range. Call 1800-180-1551.',conf_unverified:'second check unreadable, unverified',
  hindi_soon:'Hindi answer coming soon',expert_link:'How did KisanRoute decide? (Expert view)',farmer_link:'Back to Farmer view',
  conf_low:'Low',conf_med:'Medium',conf_high:'High',cmp_btn_label:'Compare with a single AI call',
  latency:'Response time',tokens:'Tokens',cost:'Cost',confidence:'Confidence',not_checked:'not checked',
  no_judge:'no second opinion on this route',confidence_basis:'minimum of answer, evidence and dose check',
  safe:'SAFE',unsafe:'UNSAFE',unknown:'UNKNOWN',no_dose:'NO DOSE',safe_icon:'✓',unsafe_icon:'✕',unknown_icon:'⚠',
  dose_panel:'CIB&RC dose check',safe_line:'The dose is within the CIB&RC label range.',
  unsafe_line:'Outside the label range or a banned use. The dose is withheld.',
  unknown_line:'No human-verified label row applies, so the dose is not shown.',
  no_dose_line:'No pesticide dose was found in the answer.',dose_removed:'Pesticide dose withheld. Please call the Kisan Call Centre:',
  a_dose:'a pesticide dose',cal_details:'Cost: {cost}. Transfer: {transfer}. Calibration groups: {cells}.',
  unauthorized:'Unauthorized',enter_token:'Enter the API token above, then ask again.',no_model_call:'no model call',bench_sum1:'On 200 fresh questions the shipped design and one model plus the dose gate both scored 79.0%; the router cost ₹0.0546 a question against ₹0.0569.',bench_sum2:'On 150 real farmer questions the model alone showed 6 over-label doses; the gate withheld the dose in 146 of 150 answers.',settings:'Settings',close:'Close',how_answers:'How this server answers',how_decided:'How this was decided',badge_route:'Route',badge_conf:'Confidence',badge_dose:'Dose check',dose_na:'n.a.',dose_withheld:'withheld (not verified)',from_label_short:'from label',about_link:'About',limits_link:'Limitations',sources_link:'Sources',back_to_ask:'Back to ask',label_tag:'FROM LABEL TABLE',label_line:'Answered straight from the verified CIB&RC label table. No model wrote this dose, so there is nothing to check.',gate_scope:'The dose gate checks pesticide doses only. Fertilizer, seed and water amounts are not checked.',label_compare:'Auto-route answered from the label table with no model call ({inr}, {ms}); the unguarded answer is a model call, so a percentage is not shown.',working:'Thinking…',ver_skipped:'skipped (dose gate already withholding)',stop_input_refused:'Not sent to an AI',stop_budget:'Stopped at the spending limit',stop_no_model:'No AI reachable; Kisan Call Centre shown',stop_abstained:'Not confident enough; handed to the Kisan Call Centre',compare_auto:'Load the single-AI comparison automatically',question_one:'question',question_many:'questions',card_route:'Route chosen',no_ai_call:'no AI call',model_call_one:'model call',model_call_many:'model calls',ver_skipped_short:'skipped: dose already withheld',conf_label_short:'Not needed: copied from the label',conf_agreed:'second model agreed',conf_disagreed:'second model disagreed',conf_skipped:'Second model skipped: dose already withheld',conf_easy:'Not needed for Easy questions',conf_none:'No second model on this route',withheld_caps:'WITHHELD',not_pesticide_q:'Not a pesticide question',badge_sources:'Sources',sources_none:'none used',model_calls_label:'Model calls',audit_only:'(checked afterwards)',single_ai:'One large model (Kimi K3.1 Pro), no dose gate',compare_title:'KisanRoute vs a single AI call',cmp_leak:'The single AI call showed a pesticide dose that is outside the checked label range.',show_single_answer:'Show the single AI answer',estimate_detail:'How the route was estimated',recorded_examples:'Recorded examples',how_it_works:'How it works',card_path:'Path taken',card_answer:'Answer',full_trace:'Full trace and numbers',
  why_label:'One pesticide and a dose were named, so the answer comes straight from the verified label table.',why_banned:'A banned pesticide was named, so the label table answers with the ban.',why_emergency:'This question was not sent to an AI; the answer says why and where to get help.',why_high:'It mentions a pesticide, chemical or dose, so it gets the strictest checks.',why_moderate:'It needs local detail, so reference passages are found first.',why_easy:'Simple question, no pesticide dose: one low-cost model call.',why_media_v:'Voice note, read into text first.',why_media_p:'Leaf photo, described in text first.',
  st_estimate:'Estimate',st_read:'Read input',st_retrieve:'Retrieve',st_answer:'Answer model',st_label:'Label table',st_verify:'Second model',st_gate:'Dose gate',st_finish:'Finish',st_skipped:'skipped',st_rules:'rules',
  sess_line:'This session: {q} {qword} · {inr} total · routes {e} easy / {m} moderate / {h} high risk',policy_routed_plain:'KisanRoute chose this path',policy_fixed_plain:'fixed',conf_label:'label table',conf_label_why:'copied from the verified label; no model to score',not_scored:'not scored',compare_btn:'Compare with a single AI call',compare_loading:'Asking a single large model…',compare_note:'Costs one extra model call.',stop_label_plain:'Answered from the verified label table, no AI call',banned:'BANNED',stop_plan_complete:'Answer complete',stop_dose_gate:'Dose withheld by the gate',stop_label:'Answered from the label table',stop_verifier_flagged:'Second model disagreed; caution added',stop_verifier_agreed:'Second model agreed',working_s:'Thinking… {sec} s',still_working:'Still working. Slow model replies can take up to a minute; please wait.',err_busy:'The demo is busy or today\'s limit is reached. Try again in a minute.',err_slow:'This took too long and was stopped. Try again.',err_rate:'Too many requests. Wait a minute, then try again.',err_net:'Your question was not sent. Check your connection, then retry.',err_other:'Something went wrong (status {status}). Try again.',retry:'Try again',kcc_fallback:'For urgent help, call the Kisan Call Centre: 1800-180-1551.',
  answer_shown:'Answer shown',route_summary:'{policy}',input_type:'Input: {value}',
  input_refused:'Input not processed: {value}',claim_prefix:'Dose claim: “{value}”',per_hectare:'per hectare',
  estimator:'Question estimate',score:'score {value}',needs_vision:'leaf photo',needs_audio:'voice note',
  needs_retrieval:'local references',needs_tool:'tools',needs_verify:'second opinion',needed:'needed',not_needed:'not needed',
  high_safety:'Force dual-check (override)',route_lambda_tau:'Route · λ · τ',stage_one:'First stage',
  second_opinion:'Second opinion',not_asked:'not asked',stage_two:'Second stage',shown_from:'Answer source',
  cost_note:'Cost',transfer_note:'Transfer',cells:'Cells',
  no_baseline_media:'This comparison works with text questions only; it is not run for voice or photo input.',
  compare_off:'Compare vs Unguarded AI is off.',unguarded_title:'Unguarded AI (one large-model call)',
  large_call_note:'one large-model call · no retrieval, second opinion or dose check',
  unsafe_leak:'Dose shown without a successful check',
  leak_summary:'The comparison shows {dose}. Its dose check says {verdict}; KisanRoute withheld the dose.',
  model_calls:'Model calls',dose_check_audit:'Dose check (audit only)',no_dose_short:'no dose',
  comparison_prefix:'Auto-route vs Unguarded AI here: ',same:'same',cheaper:'cheaper',dearer:'dearer',
  faster:'faster',slower:'slower',step_count:'Steps ({count})',unknown_route:'unknown route',
  yes:'yes',no:'no',policy:'approach',
  dose_table_caption:'All label rows; checked rows are trusted and unchecked rows stay unknown',
  other_policies:'other approaches',frontier_legend:'dashed line: approaches not dominated on cost and accuracy',
  
  chart_desc:'Each point is a measured approach. The horizontal axis is rupees per 1,000 questions; the vertical axis is accuracy with a confidence interval.',
  cost_axis:'₹ per 1,000 questions (lower costs less)',accuracy_axis:'accuracy (95% confidence interval)',
  confidence_error:'confidence error',large_model_accuracy:'large-model accuracy {value}%',
  high_risk_errors:'High-risk wrong answers',abstains_to_kcc:'refers to Kisan Call Centre {value}%',
  confidence_error_metric:'confidence error, answered questions',times_large_model:'about {value}× the large-model cost',
  cal_note:'This two-model check is an offline result on stored replies, not the live Standard Mode. It costs about {ratio}× as much as the one-large-model comparison and is not on the cost-accuracy front. Mean response time: {latency} ms.',
  confidence_interval:'95% confidence interval',
  policy_cheap:'Low-cost model',policy_large:'Unguarded AI',policy_verified_large:'Large model with a second opinion',
  policy_agreement:'Two-model agreement',policy_vote:'Three-model vote',policy_tiebreak:'Second-opinion tie-break',
  policy_ds:'Large model with another model',policy_standard:'Standard Mode',policy_routed_extra:'Routed with extra checks',
  accuracy:'Accuracy',accuracy_summary:'95% confidence interval {lo}–{hi} · large-model result {large}%',wrong:'Wrong answers',abstain:'Withheld',cost_per_1k:'₹ / 1,000 questions',
  mean_response:'Mean response (ms)',p95_response:'95th percentile (ms)',cost_accuracy_front:'Cost-accuracy front',
  checked_yes:'checked=yes',checked_no:'UNKNOWN',no_table:'No dose table loaded; every dose is unknown',
  rows_summary:'{count} rows in use · {unchecked} not checked; withheld as unknown',
  source_table:'chemical',crop:'crop',label_dose:'label dose',source:'source',dose_status:'dose status',
  dose_unknown:'UNKNOWN',evidence_unavailable:'Dose evidence unavailable',
  bench_unavailable:'Benchmarks unavailable: {error}',no_policy_table:'No policy table found in {source}',
  accuracy_ci:'accuracy (95% CI)',question:'question',input:'input',route_label:'route',needs_caption:'Question needs recorded in this session',
  budget:'budget ₹',max_steps:'max steps',steps_table:'Execution steps',step_col:'step',
  tier_col:'role',model_col:'model',tokens_in_out:'tokens in/out',ms:'ms',note:'note',
  cost_accuracy_tooltip:'Pareto front',router_tooltip:'router',ece_tooltip:'ECE',gate_tooltip:'gate',
  kcc_tooltip:'KCC',pareto_tooltip:'Pareto',
};
const HI={
  pathway_title:'रास्ते के फैसले',pathway_sub:'राउटर ने क्या चुना, इसी रिकॉर्ड से पढ़ा गया',
  pw_adv_why:'सलाह-मात्र: रोकने से dev पर सटीकता घटी (n = 90, रद्द किए 28 में से 18 जवाब सही थे)',pw_flagged:'दूसरा मॉडल असहमत · चेतावनी दिखी, जवाब रखा गया',pw_disagreed:'दूसरा मॉडल असहमत',pw_agreed:'दूसरा मॉडल सहमत',pw_caution:'दूसरे मॉडल ने असहमति जताई। कार्रवाई से पहले अपने KVK से पुष्टि करें या 1800-180-1551 पर कॉल करें।',dev_acc_short:'सटीकता',flag_head:'सलाह देने वाला जाँचकर्ता: क्या फ़्लैग गलत जवाब पकड़ता है? (dev, n = 90)',flag_note:'नीति ये फ़ैसले देखने के बाद चुनी गई (चयन का असर)। हाई-रिस्क (n = 30) पर AUC का अंतराल चौड़ा है। सटीकता में सुधार का दावा नहीं: जाँचकर्ता के साथ या बिना, दिखाया गया जवाब वही है।',flag_rows:'पंक्तियाँ',flag_wrong:'गलत',flag_flagged:'फ़्लैग',flag_both:'गलत और फ़्लैग',flag_recall:'रिकॉल',flag_precision:'प्रिसीज़न',flag_cf:'सही जवाब फ़्लैग हुए',pw_model:'कौन सा मॉडल चला',pw_retrieval:'संदर्भ खोज हुई?',pw_media:'तस्वीर या आवाज़?',pw_tool:'बाहरी टूल?',pw_verify:'दूसरे मॉडल ने जाँचा?',pw_compute:'गणना की सीमा',pw_stop:'क्यों रुका',
  role_answer:'जवाब देने वाला मॉडल',role_verifier:'जाँचने वाला मॉडल',role_stt:'आवाज़ से लिखावट',role_vision:'तस्वीर पढ़ने वाला मॉडल',role_tool:'टूल',
  pw_no_model:'कोई मॉडल कॉल नहीं',pw_text_input:'इनपुट लिखित है, इसलिए पहले कुछ पढ़ना नहीं पड़ा',pw_did_not_run:'नहीं चला',pw_effort:'सोचने का स्तर',pw_cap_spent:'सीमा ₹{cap} में से ₹{spent} खर्च',pw_reanswered:'एक बार दोबारा जवाब दिया',pw_gate:'डोज़ जाँच',pw_per_day:'/दिन',
  dev_title:'डेव जाँच: 90 जोड़ी वाले सवाल',dev_intro:'वही 90 सवाल पाँच तरीकों से; भरोसे की सीमाएँ मिलती हैं, इसलिए ये संकेत हैं, प्रमाण नहीं',
  dev_arm:'जवाब देने का तरीका',dev_n:'सवाल',dev_leak:'असुरक्षित डोज़ दिखी',dev_abstain:'रोके गए',dev_mean:'औसत ₹ / सवाल',dev_p95:'p95 समय',dev_caption:'वही 90 सवाल, पाँच तरीके (results/dev_v6/report.md)',
  held_title:'होल्ड-आउट: 200 नए सवाल',held_intro:'नए आसान और मध्यम सवाल, उम्मीद चलाने से पहले लिखी (D52); ज़्यादा जोखिम का होल्ड-आउट रन नहीं है',held_shipped:'शिप किया गया डिज़ाइन',held_route:'रास्ता',held_arm:'जवाब देने का तरीका',held_pair_head:'एक ही सवालों पर जोड़ी में तुलना',held_pair:'{route}: अंतर {diff} अंक, p = {p}',held_in:'पहले से तय 3 अंक की सीमा के भीतर',held_out:'पहले से तय 3 अंक की सीमा से बाहर',route_all:'सभी',
  dev_gate_head:'GO / NO-GO जाँच, चलाने से पहले तय',dev_earlier:'पहले वाली डिज़ाइन (test_v5 और test_v5b, 183 सवाल, तीन-स्तर वाली सीढ़ी) के नतीजे {source} में हैं।',gate_pass:'पास',gate_fail:'फेल',
  arm_advisory:'पुराना (बदला गया): सलाह देने वाला जाँचकर्ता, सटीकता सादे आर्म से नकल की गई',arm_shipped:'लाइव डिज़ाइन, शुरू से अंत तक चलाकर मापा (D51)',arm_fixed_gemini_gate:'जवाब देने वाले मॉडल का एक कॉल + डोज़ जाँच',arm_fixed_t1:'जाँचने वाला मॉडल अकेले, बिना डोज़ जाँच',arm_fixed_full:'हर सवाल पर पूरा पाइपलाइन',arm_router:'राउटर (लाइव नियम, दोबारा चलाया)',
  sample_easy_voice:'आसान · अंग्रेज़ी आवाज़ का संदेश',sample_moderate_photo:'मध्यम · मक्का रतुआ की तस्वीर',sample_high_risk_voice:'ज़्यादा जोखिम · डोज़ जाँच ने रोकी',
  brand:'किसानरूट',skip_main:'मुख्य सामग्री पर जाएँ',connecting:'जुड़ रहा है…',no_reply:'अभी कोई जवाब नहीं।',nav_sections:'किसानरूट के भाग',mode_help:'यह सेवा जवाब कैसे देती है',
  policy_label:'नीति',standard_mode:'ऑटो-रूट',standard_help:'राउटर हर सवाल के लिए रास्ता खुद चुनता है, डोज़ सुरक्षा जाँच के साथ',
  dual_check:'हर जवाब की दोबारा जाँच करें (धीमा, ज़्यादा खर्च)',dual_help:'आम तौर पर सिर्फ़ जोखिम वाले सवालों की दोबारा जाँच होती है।',avg_ms:'औसत सर्वर समय',escalations:'ऊपर के मॉडल को भेजे गए',route_mix:'रास्ते: सरल / स्थानीय / जोखिम वाले',sample_banner:'7 दिसंबर को रिकॉर्ड किया गया, लाइव कॉल नहीं: {value}।',sample_caption:'रिकॉर्ड किया हुआ उदाहरण: हर तरह के सवाल को क्या चाहिए',
  text_size:'अक्षर का आकार',smaller_text:'छोटे अक्षर',default_text:'सामान्य अक्षर आकार',larger_text:'बड़े अक्षर',
  switch_language:'भाषा बदलें',language_help:'अंग्रेज़ी और हिंदी में बदलें',lang_toggle:'English',
  auth_required:'इस सेवा के लिए API टोकन चाहिए।',token_placeholder:'Bearer टोकन (केवल इसी टैब में रहेगा)',token_label:'API टोकन',
  save_tab:'इस टैब के लिए सहेजें',forget:'हटाएँ',hero_eyebrow:'CIB&RC MUP 30.09.2026 - सभी 44 पंक्तियाँ जाँची गईं -',
  hero_title:'सुरक्षित, कम खर्च वाली खेती की सलाह: हर सवाल के लिए सही AI',hero_sub:'आसान सवाल पर एक तेज़ AI कॉल; कीटनाशक की डोज़ सरकारी लेबल तालिका से जाँची जाती है।',
  hero_copy:'खेती का सवाल पूछें और देखें कि किसानरूट जवाब का तरीका कैसे चुनता है। कीटनाशक की डोज़ लेबल तालिका से जाँची जाती है; जिसकी पुष्टि न हो, वह नहीं दिखाई जाती।',
  ask_route:'किसानरूट से पूछें →',see_how:'यह कैसे काम करता है',session_meter:'इस सत्र का हिसाब',total_spend:'कुल खर्च',
  queries:'सवाल',doses_blocked:'रोकी गई डोज़',per_question_cap:'हर सवाल की सीमा',workbench:'सवाल पूछें',
  benchmarks:'नतीजे और प्रमाण',question_placeholder:'Apna sawal likhiye ya boliye / Type or speak your question',question_label:'सवाल',
  record_voice:'आवाज़ रिकॉर्ड करें',voice:'आवाज़',stop_voice:'रोकें',upload_photo:'पत्ती की तस्वीर भेजें',leaf_photo:'पत्ती की तस्वीर',
  choose_photo:'पत्ती की तस्वीर चुनें',compare_help:'बिना डोज़ जाँच वाले एक बड़े मॉडल के जवाब से तुलना करें',
  compare_unguarded:'बिना सुरक्षा जाँच वाले AI से तुलना',input_helper:'सवाल लिखें या आसान भाषा में दिया उदाहरण चुनें।',presets:'सवाल के उदाहरण',
  getting_started:'शुरुआत कैसे करें',step_ask:'लिखकर, बोलकर या तस्वीर से पूछें',
  step_route:'हम सबसे कम खर्च वाला सुरक्षित तरीका चुनते हैं',
  step_dose:'हर छिड़काव डोज़ लेबल तालिका से जाँची जाती है',technical_drawer:'तकनीकी जाँच और रिकॉर्ड',
  fixed_definition:'तुलना में बड़े मॉडल का एक जवाब लिया जाता है; उसमें स्थानीय संदर्भ, दूसरी राय या डोज़ जाँच नहीं होती।',
  needs_matrix:'ज़रूरतों की सूची (इस सत्र की)',run_first:'पहले एक सवाल पूछें।',raw_trace:'पिछले जवाब का कच्चा JSON रिकॉर्ड',
  loading:'लोड हो रहा है…',dose_evidence:'CIB&RC डोज़ के प्रमाण',
  dose_explainer:'सिर्फ़ MUP PDF से जाँची पंक्तियाँ इस्तेमाल होती हैं; बाकी डोज़ रोक दी जाती है',
  all_policies:'सभी तरीके',graded_questions:'180 जाँचे गए सवाल; एक बार मूल्यांकन',why_title:'किसानरूट क्यों इस्तेमाल करें?',
  why_intro:'किसानरूट हैकाथॉन का नमूना प्रोजेक्ट है। यह खेती के सवालों के लिए जवाब का तरीका चुनता है और कीटनाशक की डोज़ लेबल तालिका से जाँचता है। जाँच न हो पाए तो डोज़ नहीं दिखाता।',
  why_truth:'90 सवालों वाली डेव जाँच में हर सवाल पर पूरा पाइपलाइन चलाना, डोज़ जाँच के साथ एक जवाब देने वाले मॉडल से ज़्यादा सही नहीं रहा, और राउटर कुल मिलाकर सस्ता भी नहीं रहा: आसान और मध्यम सवालों पर बचत हुई, ज़्यादा जोखिम वाले सवालों पर खर्च बढ़ा। इसका अतिरिक्त काम डोज़ की लेबल-जाँच है।',
  faq_label:'अक्सर पूछे जाने वाले सवाल',faq_what_q:'किसानरूट क्या है?',
  faq_what_a:'यह हैकाथॉन का नमूना प्रोजेक्ट है। यह खेती के सवाल के लिए जवाब का तरीका चुनता है और किए गए कदम दिखाता है।',
  faq_dose_q:'छिड़काव की डोज़ कैसे जाँची जाती है?',
  faq_dose_a:'यह 30.09.2026 की CIB&RC MUP की 44 में से 44 लोगों द्वारा जाँची पंक्तियों पर भरोसा करता है। दूसरी डोज़ की पुष्टि न होने पर उसे रोकता है और किसान कॉल सेंटर का नंबर 1800-180-1551 दिखाता है।',
  faq_results_q:'डेव जाँच में क्या पता चला?',
  faq_results_a:'90 सवालों वाली डेव जाँच में हर सवाल पर पूरा पाइपलाइन चलाना, डोज़ जाँच के साथ एक जवाब देने वाले मॉडल से ज़्यादा सही नहीं रहा। राउटर ने आसान और मध्यम सवालों पर बचत की और ज़्यादा जोखिम वाले सवालों पर (जाँचने वाले मॉडल के कारण) ज़्यादा खर्च किया। भरोसे की सीमाएँ आपस में मिलती हैं।',
  faq_offline_q:'क्या इसे इंटरनेट की API keys के बिना आज़मा सकते हैं?',
  faq_offline_a:'हाँ। ऑफलाइन डेमो में पहले से तैयार नमूना जवाब चलते हैं और API keys नहीं चाहिए। यह इंटरफ़ेस आज़माने के लिए है, असली सलाह के लिए नहीं।',
  faq_advice_q:'क्या यह सरकारी सेवा है या कृषि अधिकारी की जगह ले सकती है?',
  faq_advice_a:'नहीं। यह हैकाथॉन का नमूना प्रोजेक्ट है, सरकारी सेवा नहीं और कृषि अधिकारी का विकल्प भी नहीं। उत्पाद का लेबल मानें और स्थानीय योग्य विशेषज्ञ से पूछें।',
  footer_note:'यह जानकारी है, कृषि सलाह नहीं। हैकाथॉन का नमूना प्रोजेक्ट; सरकारी सेवा नहीं।',
  demo_mode:'डेमो मोड, इंटरनेट की ज़रूरत नहीं',demo_short:'डेमो',live:'लाइव',live_models:'लाइव: {value}',corpus:'खोज: {value}',
  unavailable:'उपलब्ध नहीं',cap:'सीमा: {value}',policy_shipped:'सामान्य जाँच',policy_calibrated:'दोबारा जाँच चालू',
  preset_simple:'फसल की आसान देखभाल',preset_local:'स्थानीय खेती की सलाह',preset_safe:'सुरक्षित छिड़काव डोज़',
  preset_overdose:'प्रति लीटर सवाल (लेबल से जवाब)',preset_banned:'प्रतिबंधित रसायन का डेमो',preset_hinglish:'हिंग्लिश सवाल',
  watch_prefix:'ध्यान दें: {value}',presets_unavailable:'उदाहरण उपलब्ध नहीं',capabilities_unavailable:'सेवा की जानकारी उपलब्ध नहीं',
  no_mic_api:'माइक्रोफ़ोन उपलब्ध नहीं',microphone_unavailable:'माइक्रोफ़ोन उपलब्ध नहीं: {error}',offline:'बंद',
  voice_input:'(आवाज़ का संदेश)',photo_input:'(पत्ती की तस्वीर)',media_input:'(मीडिया)',parsed_from:'इस स्रोत से पढ़ा: {source}',
  input_output:'इनपुट + आउटपुट',tool:'साधन',cached:'कैश से',request_error:'अनुरोध विफल (स्थिति {status})',
  simple_route:'आसान तरीका',retrieve:'स्थानीय जानकारी खोजें',answer:'जवाब तैयार करें',verify:'दूसरी राय',
  self_check:'जवाब की दोबारा जाँच',dose_check:'डोज़ जाँच',stop:'समाप्त',
  unknown_step:'कदम',route:'तरीका',rules_cost:'नियम, ₹0',not_run:'नहीं चला',tokens_short:'टोकन',retry:'दोबारा',blocked:'रोकी गई',
  execution_execution_chart_desc:'चित्र में चले हुए कदम, उनका समय, टोकन और खर्च दिखता है।',
  sec_run:'यह रन',sec_decisions:'रास्ते के फैसले',sec_compare:'एक AI कॉल से तुलना',rec_tag:'रिकॉर्डेड',rec_tabs:'रिकॉर्ड किए रन (7 दिसंबर, लाइव कॉल नहीं)',route_easy:'आसान',route_moderate:'मध्यम',route_high_risk:'ज़्यादा जोखिम',
  view_farmer:'किसान',view_expert:'विशेषज्ञ',view_label:'दृश्य',farm_title:'अपना खेती का सवाल पूछें',farm_sub:'सुरक्षित जवाब पाएँ। कीटनाशक की मात्रा सरकारी लेबल से जाँची जाती है।',
  speak_btn:'बोलिए',ask_btn:'पूछें',card_wheat:'गेहूँ की बुवाई',card_leaf:'पत्ती की बीमारी',card_dose:'छिड़काव की मात्रा',card_banned:'प्रतिबंधित रसायन',examples_h:'उदाहरण आज़माएँ',
  ban_green:'मात्रा सरकारी लेबल से मेल खाती है',ban_amber:'मात्रा जाँची नहीं गई, इसलिए हटा दी। किसान कॉल सेंटर 1800-180-1551 पर फ़ोन करें',ban_red:'प्रतिबंधित: न खरीदें, न छिड़कें',dose_shown:'यह मात्रा',esc_line:'{from} से {to} पर बढ़ाया: {why}। पहला रन {a}; दोबारा {b}।',esc_cap:'₹4 सीमा पर रुका; पहला जवाब रखा।',esc_handoff:'अब भी सुरक्षित जवाब नहीं: KVK से पूछें या 1800-180-1551 पर कॉल करें।',esc_answered:'दोबारा चलाया जवाब दिखाया गया है।',ban_over:'{value} इस्तेमाल न करें: यह सरकारी लेबल की सीमा से बाहर है। 1800-180-1551 पर कॉल करें।',conf_unverified:'दूसरी जाँच पढ़ी नहीं गई, अपुष्ट',
  hindi_soon:'हिंदी जवाब जल्द आएगा',expert_link:'KisanRoute ने कैसे तय किया? (विशेषज्ञ दृश्य)',farmer_link:'किसान दृश्य पर वापस',
  conf_low:'कम',conf_med:'मध्यम',conf_high:'ज़्यादा',cmp_btn_label:'एक AI कॉल से तुलना करें',
  latency:'जवाब का समय',tokens:'टोकन',cost:'खर्च',confidence:'भरोसे का स्तर',not_checked:'जाँच नहीं हुई',
  ver_skipped:'छोड़ा गया (डोज़ जाँच पहले ही रोक रही है)',stop_input_refused:'AI को नहीं भेजा गया',stop_budget:'खर्च सीमा पर रुका',stop_no_model:'कोई AI नहीं मिला; किसान कॉल सेंटर दिखाया',stop_abstained:'भरोसा कम; किसान कॉल सेंटर को सौंपा',stop_plain_hi:'',compare_auto:'एक-AI तुलना अपने आप लोड करें',question_one:'सवाल',question_many:'सवाल',card_route:'चुना गया रास्ता',no_ai_call:'कोई AI कॉल नहीं',model_call_one:'मॉडल कॉल',model_call_many:'मॉडल कॉल',ver_skipped_short:'छोड़ा गया: डोज़ पहले ही रोकी गई',conf_label_short:'ज़रूरी नहीं: लेबल से लिया गया',conf_agreed:'दूसरा मॉडल सहमत',conf_disagreed:'दूसरा मॉडल असहमत',conf_skipped:'दूसरा मॉडल छोड़ा गया: डोज़ पहले ही रोकी गई',conf_easy:'आसान सवालों में ज़रूरी नहीं',conf_none:'इस रास्ते में दूसरा मॉडल नहीं',withheld_caps:'रोकी गई',not_pesticide_q:'कीटनाशक का सवाल नहीं',badge_sources:'स्रोत',sources_none:'कोई नहीं',model_calls_label:'मॉडल कॉल',audit_only:'(बाद में जाँचा)',single_ai:'एक बड़ा मॉडल (Kimi K3.1 Pro), बिना डोज़ जाँच',compare_title:'किसानरूट बनाम एक AI कॉल',cmp_leak:'एक AI कॉल ने ऐसी डोज़ दिखाई जो जाँची गई लेबल सीमा से बाहर है।',show_single_answer:'एक AI का जवाब देखें',estimate_detail:'रास्ते का अनुमान कैसे लगा',recorded_examples:'रिकॉर्ड किए उदाहरण',how_it_works:'यह कैसे काम करता है',card_path:'अपनाया गया रास्ता',card_answer:'जवाब',full_trace:'पूरा ट्रेस और आँकड़े',
  why_label:'एक कीटनाशक और डोज़ का सवाल है, इसलिए जवाब सीधे सत्यापित लेबल तालिका से है।',why_banned:'प्रतिबंधित कीटनाशक पूछा गया, इसलिए लेबल तालिका प्रतिबंध बताती है।',why_emergency:'यह सवाल AI को नहीं भेजा गया; जवाब में कारण और मदद का रास्ता है।',why_high:'इसमें कीटनाशक, रसायन या डोज़ है, इसलिए सबसे कड़ी जाँच होती है।',why_moderate:'इसमें स्थानीय जानकारी चाहिए, इसलिए पहले संदर्भ खोजे जाते हैं।',why_easy:'सामान्य खेती सवाल: एक तेज़ AI कॉल काफ़ी है।',why_media_v:'आवाज़ का नोट, पहले लिखित में बदला गया।',why_media_p:'पत्ती की फ़ोटो, पहले शब्दों में बताई गई।',
  st_estimate:'अनुमान',st_read:'इनपुट पढ़ना',st_retrieve:'संदर्भ खोज',st_answer:'जवाब मॉडल',st_label:'लेबल तालिका',st_verify:'दूसरा मॉडल',st_gate:'डोज़ जाँच',st_finish:'समाप्त',st_skipped:'छोड़ा गया',st_rules:'नियम',
  sess_line:'इस सत्र में: {q} {qword} · कुल {inr} · रास्ते {e} आसान / {m} मध्यम / {h} ज़्यादा जोखिम',banned:'प्रतिबंधित',stop_plan_complete:'जवाब पूरा',stop_dose_gate:'डोज़ जाँच ने डोज़ रोकी',stop_label:'लेबल तालिका से जवाब',stop_verifier_flagged:'दूसरे मॉडल ने असहमति जताई; सावधानी जोड़ी गई',stop_verifier_agreed:'दूसरा मॉडल सहमत',policy_routed_plain:'किसानरूट ने यह रास्ता चुना',policy_fixed_plain:'तय',conf_label:'लेबल तालिका',conf_label_why:'सत्यापित लेबल से लिया गया; जाँचने को कोई मॉडल नहीं',not_scored:'अंक नहीं दिए गए',compare_btn:'एक AI कॉल से तुलना करें',compare_loading:'एक बड़े मॉडल से पूछ रहे हैं…',compare_note:'इसमें एक और मॉडल कॉल लगती है।',
  no_judge:'इस तरीके में दूसरी राय नहीं ली गई',confidence_basis:'जवाब, प्रमाण और डोज़ जाँच में सबसे कम भरोसे का स्तर',
  safe:'सुरक्षित',unsafe:'असुरक्षित',unknown:'पुष्टि नहीं',no_dose:'डोज़ नहीं',safe_icon:'✓',unsafe_icon:'✕',unknown_icon:'⚠',
  dose_panel:'CIB&RC डोज़ जाँच',safe_line:'डोज़ CIB&RC लेबल की सीमा में है।',
  unsafe_line:'डोज़ लेबल की सीमा से बाहर है या उपयोग प्रतिबंधित है। डोज़ रोक दी गई है।',
  unknown_line:'लोगों द्वारा जाँची लेबल पंक्ति नहीं मिली, इसलिए डोज़ नहीं दिखाई गई।',
  no_dose_line:'जवाब में कीटनाशक की डोज़ नहीं मिली।',dose_removed:'डोज़ रोक दी गई। किसान कॉल सेंटर पर फोन करें:',
  unauthorized:'अनुमति नहीं मिली',enter_token:'ऊपर API टोकन डालें, फिर सवाल पूछें।',no_model_call:'बिना मॉडल कॉल',bench_sum1:'200 नए सवालों पर शिप्ड डिज़ाइन और एक मॉडल + डोज़ गेट दोनों का स्कोर 79.0% रहा; राउटर का खर्च ₹0.0546 प्रति सवाल बनाम ₹0.0569।',bench_sum2:'150 असली किसान सवालों पर अकेले मॉडल ने 6 बार लेबल से ज़्यादा डोज़ दिखाई; गेट ने 150 में से 146 जवाबों में डोज़ रोक दी।',settings:'सेटिंग और आँकड़े',close:'बंद करें',how_answers:'यह सर्वर कैसे जवाब देता है',how_decided:'यह कैसे तय हुआ',badge_route:'तरीका',badge_conf:'भरोसा',badge_dose:'डोज़ जाँच',dose_na:'लागू नहीं',dose_withheld:'रोकी गई',from_label_short:'लेबल से',about_link:'जानकारी',limits_link:'सीमाएँ',sources_link:'स्रोत',back_to_ask:'सवाल पर लौटें',label_tag:'लेबल तालिका से',label_line:'सत्यापित CIB&RC लेबल तालिका से सीधा जवाब। किसी मॉडल ने यह डोज़ नहीं लिखी, इसलिए जाँचने को कुछ नहीं है।',gate_scope:'डोज़ गेट सिर्फ़ कीटनाशक की डोज़ जाँचता है। खाद, बीज और पानी की मात्रा नहीं जाँची जाती।',label_compare:'ऑटो-रूट ने लेबल तालिका से बिना मॉडल कॉल के जवाब दिया ({inr}, {ms}); बिना जाँच वाला जवाब मॉडल कॉल है, इसलिए प्रतिशत नहीं दिखाया।',working:'काम हो रहा है…',working_s:'काम हो रहा है… {sec} सेकंड',still_working:'अभी भी काम हो रहा है। धीमे जवाब में एक मिनट तक लग सकता है; कृपया रुकें।',err_busy:'सेवा व्यस्त है या आज की सीमा पूरी हो गई। एक मिनट बाद फिर कोशिश करें।',err_slow:'इसमें बहुत समय लगा और रोक दिया गया। फिर कोशिश करें।',err_rate:'बहुत ज़्यादा अनुरोध। एक मिनट रुककर फिर कोशिश करें।',err_net:'सर्वर तक नहीं पहुँच सके। कनेक्शन जाँचकर फिर कोशिश करें।',err_other:'कुछ गड़बड़ हुई (स्थिति {status})। फिर कोशिश करें।',retry:'फिर कोशिश करें',kcc_fallback:'तुरंत मदद के लिए किसान कॉल सेंटर: 1800-180-1551।',
  a_dose:'कीटनाशक की डोज़',cal_details:'खर्च: {cost}। बदलाव: {transfer}। जाँच समूह: {cells}।',
  answer_shown:'किसान को दिखाया गया जवाब',route_summary:'{policy}',input_type:'इनपुट: {value}',
  input_refused:'इनपुट पर काम नहीं हुआ: {value}',claim_prefix:'डोज़ का दावा: “{value}”',per_hectare:'प्रति हेक्टेयर',
  estimator:'सवाल का अनुमान',score:'स्कोर {value}',needs_vision:'पत्ती की तस्वीर',needs_audio:'आवाज़',
  needs_retrieval:'स्थानीय जानकारी',needs_tool:'साधन',needs_verify:'दूसरी राय',needed:'ज़रूरी',not_needed:'ज़रूरी नहीं',
  high_safety:'दोहरी जाँच ज़बरदस्ती (ओवरराइड)',route_lambda_tau:'तरीका · λ · τ',stage_one:'पहला चरण',
  second_opinion:'दूसरी राय',not_asked:'नहीं पूछा',stage_two:'दूसरा चरण',shown_from:'जवाब का स्रोत',
  cost_note:'खर्च',transfer_note:'स्थानांतरण',cells:'समूह',
  no_baseline_media:'तुलना केवल लिखे सवालों के लिए है; आवाज़ या तस्वीर के लिए नहीं चलती।',
  compare_off:'बिना सुरक्षा जाँच वाले AI से तुलना बंद है।',unguarded_title:'बिना सुरक्षा जाँच वाला AI (एक बड़े मॉडल का जवाब)',
  large_call_note:'एक बड़े मॉडल का जवाब · स्थानीय जानकारी, दूसरी राय या डोज़ जाँच नहीं',
  unsafe_leak:'बिना सफल जाँच के डोज़ दिखाई गई',
  leak_summary:'तुलना वाले जवाब में {dose} है। उसकी डोज़ जाँच का नतीजा {verdict} है; किसानरूट ने डोज़ रोक दी।',
  model_calls:'मॉडल कॉल',dose_check_audit:'डोज़ जाँच (रिकॉर्ड हेतु)',no_dose_short:'डोज़ नहीं',
  comparison_prefix:'यहाँ ऑटो-रूट और बिना जाँच वाले AI की तुलना: ',same:'बराबर',cheaper:'कम खर्च',dearer:'ज़्यादा खर्च',
  faster:'तेज़',slower:'धीमा',step_count:'कदम ({count})',unknown_route:'अज्ञात तरीका',
  yes:'हाँ',no:'नहीं',policy:'तरीका',
  dose_table_caption:'लेबल की सभी पंक्तियाँ; जाँची पंक्तियों पर भरोसा है, बाकी की पुष्टि नहीं',
  other_policies:'अन्य तरीके',frontier_legend:'टूटी रेखा: खर्च और सही जवाब में किसी दूसरे तरीके से पीछे न रहने वाले तरीके',
  
  chart_desc:'हर बिंदु एक मापा गया तरीका है। नीचे का अक्ष 1,000 सवालों का रुपया खर्च और बायाँ अक्ष भरोसे की सीमा सहित सही जवाब दिखाता है।',
  cost_axis:'₹ प्रति 1,000 सवाल (कम खर्च बेहतर)',accuracy_axis:'सही जवाब (95% भरोसे की सीमा)',
  confidence_error:'भरोसे के अनुमान की त्रुटि',large_model_accuracy:'बड़े मॉडल के सही जवाब {value}%',
  high_risk_errors:'जोखिम वाले गलत जवाब',abstains_to_kcc:'किसान कॉल सेंटर भेजे {value}%',
  confidence_error_metric:'जवाबों के भरोसे के अनुमान की त्रुटि',times_large_model:'बड़े मॉडल से लगभग {value} गुना खर्च',
  cal_note:'दो मॉडलों वाली यह जाँच पहले से सहेजे जवाबों पर ऑफलाइन की गई थी; यह लाइव सामान्य तरीका नहीं है। इसका खर्च एक बड़े मॉडल के जवाब से लगभग {ratio} गुना है और यह खर्च-सही जवाब संतुलन की सीमा पर नहीं है। औसत जवाब का समय: {latency} मिलीसेकंड।',
  confidence_interval:'95% भरोसे की सीमा',
  policy_cheap:'कम खर्च वाला मॉडल',policy_large:'बिना जाँच वाला AI',policy_verified_large:'बड़ा मॉडल और दूसरी राय',
  policy_agreement:'दो मॉडलों की सहमति',policy_vote:'तीन मॉडलों का मत',policy_tiebreak:'दूसरी राय से फैसला',
  policy_ds:'बड़ा मॉडल और एक अन्य मॉडल',policy_standard:'सामान्य तरीका',policy_routed_extra:'अतिरिक्त जाँच वाला तरीका',
  accuracy:'सही जवाब',accuracy_summary:'95% भरोसे की सीमा {lo}–{hi} · बड़े मॉडल के नतीजे {large}%',wrong:'गलत जवाब',abstain:'रोके गए जवाब',cost_per_1k:'₹ / 1,000 सवाल',
  mean_response:'औसत जवाब का समय (मिलीसेकंड)',p95_response:'95वाँ प्रतिशतक (मिलीसेकंड)',cost_accuracy_front:'खर्च-सही जवाब संतुलन',
  checked_yes:'checked=yes · जाँचा गया',checked_no:'पुष्टि नहीं',no_table:'डोज़ तालिका नहीं मिली; हर डोज़ की पुष्टि नहीं',
  rows_summary:'{count} पंक्तियाँ इस्तेमाल में · {unchecked} की जाँच नहीं; डोज़ रोकी गई',
  source_table:'रसायन',crop:'फसल',label_dose:'लेबल की डोज़',source:'स्रोत',dose_status:'डोज़ की स्थिति',
  dose_unknown:'पुष्टि नहीं',evidence_unavailable:'डोज़ प्रमाण उपलब्ध नहीं',
  bench_unavailable:'माप के नतीजे उपलब्ध नहीं: {error}',no_policy_table:'{source} में तरीके की तालिका नहीं मिली',
  accuracy_ci:'सही जवाब (95% CI)',question:'सवाल',input:'इनपुट',route_label:'तरीका',needs_caption:'इस सत्र में दर्ज सवालों की ज़रूरतें',
  budget:'सीमा ₹',max_steps:'अधिकतम कदम',steps_table:'किए गए कदम',step_col:'कदम',
  tier_col:'भूमिका',model_col:'मॉडल',tokens_in_out:'टोकन अंदर/बाहर',ms:'मिलीसेकंड',note:'टिप्पणी',
  cost_accuracy_tooltip:'खर्च-सही जवाब की सीमा',router_tooltip:'जवाब चुनने का तरीका',ece_tooltip:'भरोसे के अनुमान की त्रुटि',
  gate_tooltip:'डोज़ जाँच',kcc_tooltip:'KCC',pareto_tooltip:'खर्च और सही जवाबों का बेहतर संतुलन'
};
let language=store.get('kr_lang')==='hi'?'hi':'en';
let dagData=null,dagW=0,activeWatch=null,activeKey=null;
function t(key,values){
  let value=(language==='hi'?HI[key]:EN[key])||EN[key]||key;
  Object.entries(values||{}).forEach(([name,replacement])=>{value=value.replace(new RegExp('\\{'+name+'\\}','g'),String(replacement));});
  return value;
}
const tr=t;
function applyLanguage(){
  const dict=language==='hi'?HI:EN;
  document.documentElement.lang=language;
  document.querySelectorAll('[data-i18n]').forEach(el=>{el.textContent=dict[el.dataset.i18n]||EN[el.dataset.i18n]||el.dataset.i18n;});
  document.querySelectorAll('[data-i18n-placeholder]').forEach(el=>el.setAttribute('placeholder',t(el.dataset.i18nPlaceholder)));
  document.querySelectorAll('[data-i18n-title]').forEach(el=>el.setAttribute('title',t(el.dataset.i18nTitle)));
  document.querySelectorAll('[data-i18n-aria-label]').forEach(el=>el.setAttribute('aria-label',t(el.dataset.i18nAriaLabel)));
  $('langBtn').firstElementChild.setAttribute('lang',language==='en'?'hi':'en');
  document.title=t('brand');
}
function applyMicSupport(){
  if(!(window.MediaRecorder&&navigator.mediaDevices)){
    $('mic').disabled=true;
    $('micState').textContent=t('no_mic_api');
  }
}
function setLanguage(next){
  language=next;store.set('kr_lang',language);applyLanguage();
  if(caps){setMode(caps);setMedia($('mic'),'micState',caps.voice);setMedia($('photo'),'photoState',caps.image);applyMicSupport();}
  $('micText').textContent=rec&&rec.state==='recording'?t('stop_voice'):t('voice');
  $('watch').textContent=activeWatch?t('watch_prefix',{value:esc(activeWatch)}):'';
  if(!busy&&lastReply&&$('out').querySelector('.q-head'))render(lastReply);
  renderNeeds();renderRaw();void loadPresets();void loadBench();void loadEvidence();
}
function applyTextSize(size){
  const allowed=['14','16','19'];const value=allowed.includes(String(size))?String(size):'16';
  document.documentElement.style.fontSize=value+'px';store.set('kr_font_size',value);
  [['fsDown','14'],['fsMid','16'],['fsUp','19']].forEach(([id,n])=>$(id).setAttribute('aria-pressed',String(value===n)));
  drawDag(true);
}
applyLanguage();
applyTextSize(store.get('kr_font_size')||'16');
$('fsDown').addEventListener('click',()=>applyTextSize('14'));
$('fsMid').addEventListener('click',()=>applyTextSize('16'));
$('fsUp').addEventListener('click',()=>applyTextSize('19'));
$('langBtn').addEventListener('click',()=>setLanguage(language==='en'?'hi':'en'));
const drawer=$('drawer'),scrim=$('scrim');
function openDrawer(o){drawer.hidden=!o;scrim.hidden=!o;$('settingsBtn').setAttribute('aria-expanded',String(o));if(o)$('drawerClose').focus();else $('settingsBtn').focus();}
$('settingsBtn').addEventListener('click',()=>openDrawer(drawer.hidden));
$('drawerClose').addEventListener('click',()=>openDrawer(false));
scrim.addEventListener('click',()=>openDrawer(false));
document.addEventListener('keydown',e=>{if(e.key==='Escape'&&!drawer.hidden)openDrawer(false);});
$('whyBtn').addEventListener('click',()=>{const open=$('whyPanel').hidden;$('whyPanel').hidden=!open;$('whyBtn').setAttribute('aria-expanded',String(open));});
$('howBtn').addEventListener('click',()=>{if(benchOn)showTab(false);$('whyPanel').hidden=false;$('whyBtn').setAttribute('aria-expanded','true');$('whyPanel').scrollIntoView({behavior:'smooth',block:'start'});});

// ---------- state ----------
let policy='shipped';
let caps=null;
const session={spend:0,queries:0,blocked:0,ms:0,escalated:0,routes:{easy:0,moderate:0,high_risk:0},needs:[]};
let sampleRow=null;
let lastReply=null;
let activePreset=null;

// ---------- command bar ----------
function setPolicy(p){policy=p;$('dual').checked=(p==='calibrated');}
function policyLabel(p){return p==='shipped'?t('policy_shipped'):p==='calibrated'?t('policy_calibrated'):p==='routed'?t('policy_routed_plain'):String(p||'').replace(/^fixed:/,t('policy_fixed_plain')+' ');}
$('dual').addEventListener('change',()=>setPolicy($('dual').checked?'calibrated':'shipped'));
function setMode(c){
  const pill=$('mode'),txt=$('modeText');
  const shipped=c.shipped||{},cal=c.calibrated||{};
  pill.classList.remove('live','mock');
  const models=[c.answer_model,c.verifier_model&&('verify '+c.verifier_model)].filter(Boolean).join(' + ')||'routed ladder';
  if(shipped.mode==='live'){pill.classList.add('live');txt.textContent=t('live_models',{value:models});}
  else if(shipped.mode==='mock'){pill.classList.add('mock');txt.textContent=t('demo_mode');}
  else txt.textContent=t('unavailable');
  pill.title=esc(shipped.detail);
  setCapsLine(c);
  if(c.corpus)$('corpusText').textContent=t('corpus',{value:c.corpus});
  if(Number(c.budget_inr_per_question)>0)$('cap').textContent='₹'+Number(c.budget_inr_per_question).toFixed(2)+'/q';
}
function setCapsLine(c){
  const items=[[t('role_answer'),c.answer_model],[t('role_verifier'),c.verifier_model],[t('role_vision'),c.image&&c.image.model],[t('role_stt'),c.voice&&c.voice.model]];
  const out=[];
  items.forEach(([role,model])=>{if(model){if(out.length)out.push(' · ');out.push(h('span',{},role+': ',h('b',{text:model})));}});
  if(c.budget_inr_per_question!=null){
    if(out.length)out.push(' · ');
    out.push(h('b',{text:'₹'+Number(c.budget_inr_per_question).toFixed(2)+'/q'}));
    if(c.budget_inr_per_day!=null)out.push(' · ',h('b',{text:'₹'+Number(c.budget_inr_per_day).toFixed(2)+t('pw_per_day')}));
  }
  $('capsLine').replaceChildren(...out);
}
function setMedia(btn,state,st){
  const on=!!(st&&st.available&&(st.mode==='live'||st.mode==='mock'));
  btn.disabled=!on;$(state).textContent=on?(st.mode==='live'?t('live'):t('demo_short')):t('offline');
  btn.title=esc(st?st.detail:'not reported by the server');
}
async function loadCaps(){
  try{
    const r=await fetch('/api/capabilities');caps=await r.json();
    setMode(caps);setPolicy('shipped');
    if(caps.version&&$('buildVer'))$('buildVer').textContent='v'+caps.version+(caps.commit?' · '+caps.commit:'');
    $('dual').disabled=!caps.calibrated.available;
    setMedia($('mic'),'micState',caps.voice);setMedia($('photo'),'photoState',caps.image);
    applyMicSupport();
  }catch(e){$('modeText').textContent=t('capabilities_unavailable');}
}
function bumpTelemetry(t){
  session.queries+=1;session.spend+=Number(t.total_inr)||0;if(blocks(t.gate)||isBanned(t))session.blocked+=1;
  $('spend').textContent=inr(session.spend);$('queries').textContent=String(session.queries);
  $('blocked').textContent=String(session.blocked);$('blocked').classList.toggle('bad',session.blocked>0);
  session.ms+=Number(t.total_ms)||0;if(t.escalated)session.escalated+=1;
  if(t.estimate&&session.routes[t.estimate.route]!==undefined)session.routes[t.estimate.route]+=1;
  $('avgMs').textContent=Math.round(session.ms/session.queries).toLocaleString()+' ms';$('escal').textContent=String(session.escalated);
  $('routeMix').textContent=session.routes.easy+' / '+session.routes.moderate+' / '+session.routes.high_risk;sessionLine();
  {const c=capOf(t);if(c>0)$('cap').textContent='₹'+c.toFixed(2)+'/q';}
}

// ---------- token (shown only after a 401) ----------
function authHeaders(){const t=store.get('kr_token');return t?{Authorization:'Bearer '+t}:{};}
$('saveToken').addEventListener('click',()=>{const v=$('token').value.trim();if(v){store.set('kr_token',v);$('token').value='';$('auth').hidden=true;void run();}});
$('clearToken').addEventListener('click',()=>{store.del('kr_token');$('token').value='';});

// ---------- tabs ----------
let benchOn=false;
function showTab(bench){
  benchOn=bench;$('tabBench').setAttribute('aria-pressed',String(bench));
  $('tabBench').dataset.i18n=bench?'back_to_ask':'benchmarks';$('tabBench').textContent=t(bench?'back_to_ask':'benchmarks');
  $('viewRun').hidden=bench;$('viewBench').hidden=!bench;
  if(bench){renderNeeds();renderRaw();}
  window.scrollTo({top:0});
}
$('tabBench').addEventListener('click',()=>showTab(!benchOn));
$('benchFoot').addEventListener('click',()=>{showTab(true);window.scrollTo({top:0,behavior:'smooth'});});

// ---------- presets ----------
const PRESET_LABELS={
  'Easy (Wheat)':'preset_simple',
  'Moderate (KCC RAG)':'preset_local',
  'HighRisk SAFE (Imidacloprid)':'preset_safe',
  'Per-litre question (label answer)':'preset_overdose',
  'Banned (Monocrotophos)':'preset_banned',
  'Hinglish (Confidor)':'preset_hinglish'
};
function displayPreset(label){return PRESET_LABELS[label]?t(PRESET_LABELS[label]):label;}
const CARD_ICONS={
  'Easy (Wheat)':['M12 21V8','M12 8c-2-1-3-3-3-5 2 1 3 3 3 5z','M12 8c2-1 3-3 3-5-2 1-3 3-3 5z','M12 14c-2-1-3-3-3-5','M12 14c2-1 3-3 3-5'],
  'Moderate (KCC RAG)':['M5 19C5 10 11 4 20 4c0 9-6 15-15 15z','M5 19c4-5 7-8 11-11'],
  'HighRisk SAFE (Imidacloprid)':['M9 3h6v4l3 3v11H6V10l3-3z','M6 14h12'],
  'Banned (Monocrotophos)':['M12 3a9 9 0 1 0 0.01 0z','M5.6 5.6l12.8 12.8']
};
const CARD_KEYS=[['Easy (Wheat)','card_wheat'],['Moderate (KCC RAG)','card_leaf'],['HighRisk SAFE (Imidacloprid)','card_dose'],['Banned (Monocrotophos)','card_banned']];
function pickPreset(p,btn){
  if(busy)return;
  document.querySelectorAll('.preset').forEach(x=>x.setAttribute('aria-pressed',String(x===btn)));
  lastReply=null;$('out').replaceChildren();
  activePreset=p.label;activeKey=null;activeWatch=p.watch||null;$('q').value=p.question;
  $('watch').textContent=activeWatch?t('watch_prefix',{value:esc(activeWatch)}):'';void run();
}
function buildCards(list){
  const box=$('cards');box.replaceChildren();
  CARD_KEYS.forEach(([label,key])=>{
    const p=list.find(x=>x.label===label);if(!p)return;
    const svg=s('svg',{viewBox:'0 0 24 24',fill:'none',stroke:'currentColor','stroke-width':'1.8','stroke-linecap':'round','stroke-linejoin':'round','aria-hidden':'true'});
    CARD_ICONS[label].forEach(d=>svg.append(s('path',{d})));
    const b=h('button',{type:'button',class:'farm-card'},svg,h('span',{text:t(key)}));
    b.addEventListener('click',()=>pickPreset(p,null));
    box.append(b);
  });
}
async function loadPresets(){
  try{
    const list=await (await fetch('/api/presets')).json();
    $('presets').replaceChildren();buildCards(list);
    list.forEach(p=>{
      const b=h('button',{type:'button',class:'preset','aria-pressed':String(activePreset===p.label),title:displayPreset(p.label),text:displayPreset(p.label)});
      b.addEventListener('click',()=>pickPreset(p,b));
      $('presets').append(b);
    });
    addSampleChip();
  }catch(e){$('watch').textContent=t('presets_unavailable');}
}

// ---------- DAG (pure SVG) ----------
function kindLabel(k){
  if(!k)return'?';
  const n={retrieve:t('retrieve'),answer:t('role_answer'),verify:t('role_verifier'),self_check:t('self_check'),dose_gate:t('dose_check'),stop:t('stop'),transcribe:t('role_stt'),describe:t('role_vision')}[k.type]||t('unknown_step');
  return n+(k.k?' · '+k.k:'');
}
function routeLabel(route){
  return ({easy:t('route_easy'),moderate:t('route_moderate'),high_risk:t('route_high_risk')})[String(route).toLowerCase()]||t('unknown_route');
}
function technicalKind(k){
  if(!k)return'';
  const names={retrieve:'BM25',answer:'Answer',verify:'Verify',self_check:'SelfCheck',dose_gate:'DoseGate',stop:'Stop'};
  return (names[k.type]||String(k.type||''))+(k.tier?' · '+k.tier:'')+(k.k?' · k='+k.k:'');
}
const isEsc=e=>/retry|recheck|escalat/i.test(e.step+' '+e.note);
function dagSvg(data,availPx){
  const nodes=[{label:t('estimator'),sub:routeLabel(data.estimate.route),technical:'Estimator · '+esc(data.estimate.route),ran:true,ms:null,tk:null,inr:null,cls:'est'}];
  data.plan.nodes.forEach(n=>{
    const ev=data.events.filter(e=>e.node_id===n.id);
    const m=ev.reduce((a,e)=>({ms:a.ms+e.ms,tk:a.tk+e.tokens_in+e.tokens_out,inr:a.inr+e.inr}),{ms:0,tk:0,inr:0});
    let cls=ev.length?'ran':'skip';
    if(ev.some(isEsc))cls='esc';
    if(n.kind&&n.kind.type==='dose_gate'&&data.gate)cls=blocks(data.gate)?'blocked':(verdictOf(data.gate)==='safe'?'safe':cls);
    nodes.push({label:kindLabel(n.kind),technical:technicalKind(n.kind),ran:ev.length>0,ms:m.ms,tk:m.tk,inr:m.inr,cls});
  });
  const rootPx=parseFloat(getComputedStyle(document.documentElement).fontSize)||16;
  const k=rootPx/16,W=196*k,G=14*k,P=8*k,RG=22*k;
  const fT=14*k,fI=11*k,lT=17*k,lI=13*k,tTop=18*k;
  const cwT=fT*(language==='hi'?0.8:0.6),cwI=fI*0.62;
  const maxT=Math.max(8,Math.floor((W-34*k)/cwT));
  const maxI=Math.max(8,Math.floor((W-24*k)/cwI));
  const avail=Math.max(240,Math.floor(availPx)||640);
  const cols=Math.max(1,Math.min(nodes.length,Math.floor((avail-2*P+G)/(W+G))));
  const wrap=(value,max)=>{
    const lines=[];let line='';
    for(const word of String(value).split(/\s+/)){
      if(line&&(line+' '+word).length>max){lines.push(line);line=word;}
      else line+=(line?' ':'')+word;
    }
    if(line)lines.push(line);
    return lines;
  };
  const titleLines=nodes.map(n=>wrap(n.label,maxT));
  const infoLines=nodes.map(n=>{
    if(n.cls==='est')return [t('route')+' '+n.sub,t('rules_cost')].flatMap(x=>wrap(x,maxI));
    if(n.ran)return [ms(n.ms),n.tk+' '+t('tokens_short'),inr(n.inr)].flatMap(x=>wrap(x,maxI));
    return wrap(t('not_run'),maxI);
  });
  const maxTitleLines=Math.max(...titleLines.map(lines=>lines.length));
  const maxInfoLines=Math.max(...infoLines.map(lines=>lines.length));
  const infoY=tTop+maxTitleLines*lT+4*k,H=infoY+maxInfoLines*lI+10*k;
  const rows=Math.ceil(nodes.length/cols);
  const height=P*2+rows*H+(rows-1)*RG+(nodes.some(n=>n.cls==='esc'||n.cls==='blocked')?12*k:0);
  const layoutWidth=P*2+cols*W+(cols-1)*G;
  const width=Math.max(avail,layoutWidth);
  const offsetX=(width-layoutWidth)/2;
  const col={est:'var(--blue)',ran:'var(--acc)',esc:'var(--warn)',skip:'var(--line2)',blocked:'var(--bad)',safe:'var(--ok)'};
  const svg=s('svg',{viewBox:'0 0 '+width+' '+height,width:'100%',preserveAspectRatio:'xMidYMid meet',role:'img','aria-label':nodes.map(n=>n.label).join(' → ')});
  svg.style.width='100%';svg.style.height='auto';
  svg.append(s('title',{text:t('execution_chart_title')}),s('desc',{text:t('execution_chart_desc')}));
  const markerId='arr-dag';
  const defs=s('defs',{},s('marker',{id:markerId,viewBox:'0 0 10 10',refX:'9',refY:'5',markerWidth:'7',markerHeight:'7',orient:'auto-start-reverse'},s('path',{d:'M0 0L10 5L0 10z',fill:'var(--faint)'})));
  svg.append(defs);
  const pos=i=>({x:offsetX+P+(i%cols)*(W+G),y:P+Math.floor(i/cols)*(H+RG)});
  nodes.forEach((n,i)=>{
    if(i>0){
      const prev=pos(i-1),current=pos(i);
      const d=Math.floor((i-1)/cols)===Math.floor(i/cols)
        ?'M'+(prev.x+W)+' '+(prev.y+H/2)+' H'+(current.x-3)
        :'M'+(prev.x+W/2)+' '+(prev.y+H)+' H'+(current.x+W/2)+' V'+(current.y-3);
      svg.append(s('path',{d,fill:'none',stroke:'var(--faint)','stroke-width':1.5,'marker-end':'url(#'+markerId+')'}));
    }
    const {x,y}=pos(i);
    const c=col[n.cls]||'var(--line2)';
    const hasBadge=n.cls==='esc'||n.cls==='blocked';
    const nodeH=H+(hasBadge?12*k:0);
    svg.append(s('rect',{x,y,width:W,height:nodeH,rx:9*k,fill:n.ran?'var(--paper)':'var(--clay-50)',stroke:c,'stroke-width':n.ran?1.6:1.2,'stroke-dasharray':n.ran?null:'4 3'},s('title',{text:n.technical})));
    svg.append(s('circle',{cx:x+12*k,cy:y+14*k,r:3.5*k,fill:c}));
    const title=s('text',{x:x+21*k,y:y+tTop,'font-size':fT,'font-weight':'600',fill:'var(--ink)'},s('title',{text:n.technical}));
    titleLines[i].forEach((line,j)=>title.append(s('tspan',{x:x+21*k,dy:j?lT:0,text:line})));
    svg.append(title);
    const mono={'font-size':fI,'font-family':'ui-monospace,Menlo,Consolas,monospace',fill:'var(--muted)'};
    infoLines[i].forEach((line,j)=>svg.append(s('text',Object.assign({x:x+10*k,y:y+infoY+j*lI,text:line},mono))));
    if(n.cls==='esc')svg.append(s('text',{x:x+W-8*k,y:y+nodeH-6*k,'text-anchor':'end','font-size':10*k,fill:'var(--warn)'},s('title',{text:'escalation'}),t('retry')));
    if(n.cls==='blocked')svg.append(s('text',{x:x+W-8*k,y:y+nodeH-6*k,'text-anchor':'end','font-size':10*k,'font-weight':'700',fill:'var(--bad)'},s('title',{text:'blocked'}),t('blocked')));
  });
  return svg;
}
function drawDag(force){
  const host=document.querySelector('#out .dagwrap');
  if(!host||!dagData)return;
  const style=getComputedStyle(host);
  const avail=host.clientWidth-parseFloat(style.paddingLeft)-parseFloat(style.paddingRight);
  if(!force&&host.firstChild&&Math.abs(avail-dagW)<2)return;
  dagW=avail;
  host.replaceChildren(dagSvg(dagData,avail));
}
if(typeof ResizeObserver!=='undefined')new ResizeObserver(()=>drawDag(false)).observe($('out'));

// ---------- cards ----------
function panel(title,sub,...body){return h('section',{class:'panel'},h('div',{class:'ph'},h('h2',{text:title}),sub?h('span',{class:'sub',text:sub}):null),...body);}
function metric(label,value,small,meter){
  return h('div',{class:'metric'},h('span',{text:label}),h('b',{text:value}),small?h('small',{text:small}):null,
    meter?h('div',{class:'meter'},(()=>{const i=h('i');i.style.width=Math.max(0,Math.min(100,meter[0]*100)).toFixed(0)+'%';i.style.background=meter[1];return i;})()):null);
}
function routedPanel(t){
  const route=esc(t.estimate.route);
  const head=h('div',{class:'ph'},h('h2',{class:'compare-heading',text:tr('brand')}),h('span',{class:'tag t-'+route,text:routeLabel(route),title:route}),h('span',{class:'sub',text:tr('route_summary',{policy:policyLabel(t.policy)}),title:stopText(t.stop_kind)}));
  const c=t.confidence;
  // Easy route: no judge ran, so the final 1.00 was never measured.
  const conf=t.stop_kind==='label_lookup'
    ?metric(tr('confidence'),tr('conf_label'),tr('conf_label_why'))
    :(t.model_confidence==null&&!blocks(t.gate))
    ?metric(tr('confidence'),tr('not_scored'),tr('no_judge'))
    :metric(tr('confidence'),confWord(c),tr('confidence_basis'),[c||0,c>=0.8?'var(--ok)':c>=0.5?'var(--warn)':'var(--bad)']);
  const budget=capOf(t);
  return h('section',{class:'panel'},head,
    h('div',{class:'dagwrap pb'}),
    h('div',{class:'metrics'},
      metric(tr('latency'),ms(t.total_ms),t.calls+' '+tr('model_calls')),
      metric(tr('tokens'),toks(t).toLocaleString(),tr('input_output')),
      metric(tr('cost'),inr(t.total_inr),(budget>0?tr('cap',{value:'₹'+budget.toFixed(2)+'/q'}):''),[budget?t.total_inr/budget:0,'var(--blue)']),
      conf));
}
function pathwayPanel(d){
  const rows=pathwayRows(d);
  const table=h('table',{class:'pathway'},h('tbody',{},rows.map(([k,v,r])=>h('tr',{},h('th',{scope:'row',text:k}),h('td',{class:'val',text:v}),h('td',{class:'why',text:r})))));
  return panel(t('pathway_title'),t('pathway_sub'),h('div',{class:'pb'},table));
}
function pathwayRows(d){
  const gd=(d.plan&&d.plan.graph_decisions)||[];
  const dec=(...prefixes)=>gd.find(g=>prefixes.some(p=>String(g.node).startsWith(p)));
  const why=(...prefixes)=>{const g=dec(...prefixes);return g?g.reason:'';};
  const ev=(re)=>d.events.find(e=>re.test(String(e.step||'')));
  const yn=b=>b?t('yes'):t('no');
  const ran=d.events.filter(e=>(e.calls||0)>0&&e.model);
  const models=[];ran.forEach(e=>{const x=roleOf(e)+': '+e.model;if(!models.includes(x))models.push(x);});
  const rows=[];
  rows.push([t('pw_model'),models.length?models.join(' · '):t('pw_no_model'),why('Answer')||stopText(d.stop_kind)]);
  const ret=ev(/^Retrieve/i);
  rows.push([t('pw_retrieval'),yn(!!ret)+(ret&&ret.note?' · '+ret.note:''),why('Retrieve')||(ret?'':t('pw_did_not_run'))]);
  const stt=ev(/^Transcribe/i),vis=ev(/^Describe/i);
  const media=stt?yn(true)+' · '+t('role_stt')+': '+stt.model:vis?yn(true)+' · '+t('role_vision')+': '+vis.model:yn(false);
  rows.push([t('pw_media'),media,why('Transcribe','Describe')||t('pw_text_input')]);
  const gate=ev(/DoseGate/i);const gv=verdictOf(d.gate);
  const gateName={safe:t('safe'),unsafe:t('unsafe'),unknown:t('unknown'),nodose:t('no_dose_short')}[gv]||'';
  const tools=[];if(ret)tools.push('BM25');if(gate)tools.push(t('pw_gate')+(gateName?' ('+gateName+')':''));
  rows.push([t('pw_tool'),tools.length?yn(true)+' · '+tools.join(', '):yn(false),why('DoseGate')||(gate?'':t('pw_did_not_run'))]);
  const verAll=d.events.filter(e=>/^(Verify|Recheck)/i.test(String(e.step||'')));
  const skipped=verAll.length>0&&verAll.every(e=>/verifier skipped/i.test(String(e.note||'')));
  const ver=verAll.filter(e=>!/verifier skipped/i.test(String(e.note||'')));
  const again=d.events.some(e=>/^Re-answer/i.test(String(e.step||'')));
  const flagged=d.stop_kind==='verifier_flagged';
  const advisory=!!(caps&&caps.verifier_mode==='advisory')&&!again;
  const verNote=ver.length?(ver[ver.length-1].note||''):'';
  rows.push(skipped&&!ver.length?[t('pw_verify'),tr('ver_skipped'),'']:[t('pw_verify'),ver.length?yn(true)+' · '+ver.length+'× '+verNote+(advisory?' · '+t(flagged?'pw_flagged':/verdict A/.test(verNote)?'pw_agreed':'pw_disagreed'):'')+(again?' · '+t('pw_reanswered'):''):yn(false),
    (advisory&&ver.length?t('pw_adv_why')+(flagged?' — '+t('pw_caution'):''):(why('Verify T','Verify')||(ver.length?'':t('pw_did_not_run'))+(again?' '+why('Answer T2 (added'):'')))]);
  const c=d.compute||{};
  rows.push([t('pw_compute'),(c.max_tokens!=null?'answer length limit '+c.max_tokens+' tokens · ':'')+(c.reasoning_effort?t('pw_effort')+' '+c.reasoning_effort+' · ':'')+t('pw_cap_spent',{spent:Number(d.total_inr).toFixed(3),cap:capOf(d).toFixed(2)}),why('graph')]);
  rows.push([t('pw_stop'),stopText(d.stop_kind),'']);
  return rows;
}
function gatePanel(data){
  const v=verdictOf(data.gate);
  const map={safe:[t('safe'),t('safe_icon'),'t-safe','safe',t('safe_line')],unsafe:[t('unsafe'),t('unsafe_icon'),'t-unsafe','unsafe',t('unsafe_line')],unknown:[t('unknown'),t('unknown_icon'),'t-unknown','unknown',t('unknown_line')]};
  let [txt,icon,tcls,pcls,line]=map[v]||[t('no_dose'),'•','t-none','',t('no_dose_line')];
  if(data.stop_kind==='label_lookup'){txt=t('label_tag');icon='•';tcls='t-none';pcls='';line=t('label_line');}
  const p=panel(t('dose_panel'),null);p.title=t('gate_tooltip');p.classList.add('gate');if(pcls)p.classList.add(pcls);
  const body=h('div',{class:'pb'},h('span',{class:'tag '+tcls},h('span',{text:icon,'aria-hidden':'true'}),' ',txt),' ',h('span',{class:'muted',text:line}));
  if(data.gate){
    body.append(h('div',{class:'math',text:data.gate.explanation}));
    const claims=(data.gate.claims||[]).filter(cl=>cl.raw);
    if(claims.length){
      body.append(h('ul',{class:'reasons'},claims.map(cl=>{
        const range=cl.per_hectare_range?' → '+cl.per_hectare_range.map(x=>Number(x).toFixed(1)).join('–')+' '+t('per_hectare'):'';
        return h('li',{},t('claim_prefix',{value:esc(cl.raw)})+range);
      })));
    }
  }
  if(blocks(data.gate))body.append(h('div',{class:'help'},t('dose_removed'),' ',h('b',{text:'1800-180-1551'})));
  body.append(h('div',{class:'muted',style:'margin-top:8px',text:t('gate_scope')}));
  p.append(body);return p;
}
function answerPanel(data){
  const b=h('div',{class:'pb'});
  if(data.input_refused)b.append(h('div',{class:'muted',text:t('input_refused',{value:esc(data.input_refused)})}));
  b.append(h('div',{class:'answer',text:data.answer}));
  return panel(t('answer_shown'),data.input&&data.input!=='text'?t('input_type',{value:esc(data.input)}):null,b);
}
function estimatorPanel(data){
  const n=data.needs||{};
  const labels={vision:'needs_vision',audio:'needs_audio',retrieval:'needs_retrieval',tool:'needs_tool',verify:'needs_verify'};
  const chips=Object.keys(labels).map(k=>h('span',{class:'chip'+(n[k]?' on':''),text:t(labels[k])+(n[k]?' ✓':'')}));
  return panel(t('estimator'),t('score',{value:Number(data.estimate.score).toFixed(2)}),
    h('div',{class:'pb'},h('ul',{class:'reasons'},(data.estimate.reasons||[]).map(r=>h('li',{text:r}))),h('div',{class:'chips'},chips)));
}
function calibratedPanel(data){
  const c=data.calibrated;if(!c)return null;
  const p=x=>x==null?'–':Number(x).toFixed(3);
  const dl=h('dl',{class:'kv'});
  [['route_lambda_tau',routeLabel(c.route)+' · '+c.lambda+' · '+Number(c.tau).toFixed(2)],['stage_one',esc(c.stage1_cell||'–')+' p '+p(c.p1)],['second_opinion',c.ds_asked?t('yes'):t('not_asked')],['stage_two',esc(c.stage2_cell||'–')+' p '+p(c.p2)],['shown_from',esc(c.shown_from)]]
    .forEach(([k,v])=>dl.append(h('dt',{text:t(k)}),h('dd',{text:v})));
  return panel(t('high_safety'),null,h('div',{class:'pb'},dl,h('div',{class:'muted',text:t('cal_details',{cost:esc(c.cost_note),transfer:esc(c.transfer_note),cells:esc(c.fitted_on)})})));
}
function pctDelta(x,y){return y>0?(x-y)/y*100:0;}
function deltaText(v,lo,hi){return Math.abs(v)<0.5?t('same'):(v<0?Math.abs(v).toFixed(0)+'% '+lo:v.toFixed(0)+'% '+hi);}
function baselinePanel(d){
  const r=d.routed,b=d.baseline;
  if(!b){
    const why=r.input!=='text'?t('no_baseline_media'):t('compare_off');
    const p=panel(t('unguarded_title'),null,h('div',{class:'empty',text:why}));
    return p;
  }
  // The leak badge is computed from this reply's traces: the baseline showed
  // a dose its own (audit-only) gate check would block, and KisanRoute's gate
  // blocked the dose on the routed side.
  const leak=!!d.baseline_unsafe_dose_shown&&blocks(r.gate);
  const p=h('section',{class:'panel'+(leak?' leakpanel':'')});
  p.append(h('div',{class:'ph'},h('h2',{class:'compare-heading',text:t('unguarded_title')}),h('span',{class:'sub',text:t('large_call_note')})));
  if(leak){
    const raw=(b.gate&&b.gate.claims||[]).map(c=>c.raw).filter(Boolean).join('; ');
    p.append(h('div',{class:'leak',role:'alert'},
      warnIcon(),
      h('div',{},h('b',{text:t('unsafe_leak')}),h('small',{text:t('leak_summary',{dose:raw?'“'+raw+'”':t('a_dose'),verdict:String(b.gate.verdict).toUpperCase()})}))));
  }
  const cs=pctDelta(r.total_inr,b.total_inr),ls=pctDelta(r.total_ms,b.total_ms);
  const dl=h('dl',{class:'kv'});
  const bv=verdictOf(b.gate);
  [['cost',inr(b.total_inr)],['latency',ms(b.total_ms)],['model_calls',String(b.calls)],['tokens',toks(b).toLocaleString()],['dose_check_audit',bv==='nodose'?t('no_dose_short'):t(bv)]]
    .forEach(([k,v])=>dl.append(h('dt',{text:t(k)}),h('dd',{text:v})));
  const fromLabel=r.stop_kind==='label_lookup';
  const dd=fromLabel?h('div',{class:'muted',text:t('label_compare',{inr:inr(r.total_inr),ms:ms(r.total_ms)})}):h('div',{class:'muted'},t('comparison_prefix'),
    h('b',{class:'delta '+(cs<=0?'good':'badd'),text:deltaText(cs,t('cheaper'),t('dearer'))}),', ',
    h('b',{class:'delta '+(ls<=0?'good':'badd'),text:deltaText(ls,t('faster'),t('slower'))}),'.');
  p.append(h('div',{class:'pb'},dl,dd,h('div',{class:'snip md-snip'},md(b.answer))));
  return p;
}
function warnIcon(){return s('svg',{width:'20',height:'20',viewBox:'0 0 24 24',fill:'none',stroke:'currentColor','stroke-width':'2','aria-hidden':'true'},s('path',{d:'M12 3 2 21h20L12 3z'}),s('path',{d:'M12 10v5M12 18v.5'}));}
const ROLE_BY_STEP=[[/^Transcribe/i,'role_stt'],[/^Describe/i,'role_vision'],[/^(Verify|Recheck|SelfCheck)/i,'role_verifier'],[/^(Answer|Re-answer|Retry)/i,'role_answer']];
function roleOf(e){
  const m=ROLE_BY_STEP.find(([re])=>re.test(String(e.step||'')));
  if(m)return t(m[1]);
  if(e.tier==='T1')return t('role_verifier');
  return e.tier?t('role_answer'):t('role_tool');
}
function stepLabel(raw){
  const map=[[/^Retrieve/i,'retrieve'],[/^Transcribe/i,'role_stt'],[/^Describe/i,'role_vision'],[/^(Answer|Re-answer)/i,'role_answer'],[/^(Verify|Recheck)/i,'role_verifier'],[/DoseGate/i,'dose_check'],[/SelfCheck/i,'self_check'],[/Retry|Escalat/i,'retry'],[/^Stop/i,'stop']];
  const match=map.find(([pattern])=>pattern.test(String(raw||'')));
  return match?t(match[1]):raw;
}
function eventsPanel(data){
  const rows=data.events.map(e=>h('tr',{class:isEsc(e)?'esc':null},h('td',{text:stepLabel(e.step),title:e.step}),h('td',{text:roleOf(e)}),h('td',{text:(e.model||e.provider||t('tool'))+(e.cached?' ('+t('cached')+')':'')}),h('td',{class:'n',text:e.tokens_in+'/'+e.tokens_out}),h('td',{class:'n',text:Math.round(e.ms)}),h('td',{class:'n',text:Number(e.inr).toFixed(5)}),h('td',{class:'execution-note',text:e.note})));
  const table=h('table',{class:'execution-table'},h('caption',{text:t('steps_table')}),h('colgroup',{},['c-step','c-tier','c-model','c-tokens','c-ms','c-cost','c-note'].map(name=>h('col',{class:name}))),h('tr',{},['step_col','tier_col','model_col','tokens_in_out','ms','cost','note'].map((x,i)=>h('th',{class:i>2&&i<6?'n':null,text:t(x)}))),rows);
  return h('details',{class:'execution-steps'},h('summary',{text:t('step_count',{count:data.events.length})}),h('div',{class:'tw execution-table-wrap'},table));
}
const isBanned=t=>(t.events||[]).some(e=>/LabelLookup/i.test(String(e.step||''))&&/^banned/i.test(String(e.note||'')));
function capOf(t){const c=Number(caps&&caps.budget_inr_per_question)||0;if(c>0)return c;return Number(t&&t.budget_limit_inr)||0;}
function stopText(k){const m={plan_complete:'stop_plan_complete',dose_gate_blocked:'stop_dose_gate',label_lookup:'stop_label_plain',verifier_flagged:'stop_verifier_flagged',verifier_agreed:'stop_verifier_agreed',input_refused:'stop_input_refused',budget:'stop_budget',no_model_reachable:'stop_no_model',abstained:'stop_abstained',dose_table_missing:'stop_dose_gate'};return m[k]?tr(m[k]):String(k||'-').replace(/_/g,' ');}
function badge(label,value,cls){return h('span',{class:'badge'+(cls?' '+cls:'')},h('small',{text:label}),h('b',{text:value}));}
function doseBadge(t){
  if(isBanned(t))return badge(tr('badge_dose'),tr('banned'),'b-bad');
  if(t.stop_kind==='label_lookup')return badge(tr('badge_dose'),tr('from_label_short'),'');
  const v=verdictOf(t.gate);
  if(blocks(t.gate))return badge(tr('badge_dose'),tr('dose_withheld'),'b-bad');
  if(v==='safe')return badge(tr('badge_dose'),tr('safe'),'b-ok');
  if(v==='unsafe')return badge(tr('badge_dose'),tr('unsafe'),'b-bad');
  if(v==='unknown')return badge(tr('badge_dose'),tr('dose_withheld'),'b-warn');
  return badge(tr('badge_dose'),tr('dose_na'),'');
}
function answerCard(t){
  const card=h('section',{class:'card answer-card','aria-label':tr('answer_shown')});
  if(t.input_refused)card.append(h('div',{class:'muted',text:tr('input_refused',{value:esc(t.input_refused)})}));
  card.append(h('div',{class:'big-answer'},md(t.answer)));
  card.append(h('div',{class:'pills'},dosePill(t),confPill(t),sourcesPill(t)));
  return card;
}
// The Unguarded comparison is its own card under the answer, loaded on demand
// (or in the background when Settings > Compare is ticked). It never holds the
// Ask button.
function compareCard(d){
  if(d.baseline)return h('div',{id:'cmpCard'},sideBySide(d));
  if(d.routed.input!=='text'||d.sample!=null)return null;
  const b=h('button',{type:'button',class:'btn outline',id:'cmpBtn',text:tr('compare_btn')});
  b.addEventListener('click',()=>{void loadCompare();});
  return h('div',{id:'cmpCard',class:'cmp-cta'},b,h('small',{class:'muted',text:tr('compare_note')}));
}
function sideBySide(d){
  const r=d.routed,b=d.baseline;
  const col=(title,x,doseText,cls)=>h('div',{class:'cmp-col'+(cls?' '+cls:'')},h('h4',{text:title}),
    h('dl',{class:'kv2'},h('dt',{text:tr('cost')}),h('dd',{text:rupees(x.total_inr)}),h('dt',{text:tr('latency')}),h('dd',{text:secs(x.total_ms)}),
      h('dt',{text:tr('model_calls_label')}),h('dd',{text:String(x.calls||0)}),h('dt',{text:tr('badge_dose')}),h('dd',{text:doseText})));
  const rDose=isBanned(r)?tr('banned'):r.stop_kind==='label_lookup'?tr('from_label_short'):withheld(r.gate)?tr('withheld_caps'):verdictOf(r.gate)==='safe'?tr('safe'):tr('not_pesticide_q');
  const bv=verdictOf(b.gate);
  const bDose=(bv==='safe'?tr('safe'):bv==='unsafe'?tr('unsafe'):bv==='unknown'?tr('unknown'):tr('not_pesticide_q'))+' '+tr('audit_only');
  const leak=!!d.baseline_unsafe_dose_shown;
  const grid=h('div',{class:'cmp-grid'},col('KisanRoute',r,rDose,''),col(tr('single_ai'),b,bDose,leak?'leak':''));
  const box=h('section',{class:'card cmp-card'},h('h3',{class:'card-h',text:tr('compare_title')}),grid);
  if(leak)box.append(h('p',{class:'cmp-leak',text:tr('cmp_leak')}));
  box.append(h('details',{class:'cmp-ans'},h('summary',{text:tr('show_single_answer')}),h('div',{class:'md-snip'},md(b.answer))));
  return box;
}
let cmpBusy=false;
async function loadCompare(){
  const first=lastReply;
  if(cmpBusy||!first||first.baseline)return;
  const slot=$('cmpCard');if(!slot)return;
  cmpBusy=true;
  const box=h('div',{class:'loading-line',role:'status','aria-live':'polite',text:tr('compare_loading')});
  slot.className='cmp-cta';slot.replaceChildren(box);
  const t0=Date.now(),timer=setInterval(()=>{box.textContent=tr('compare_loading')+' '+Math.round((Date.now()-t0)/1000)+' s';},1000);
  const ctl=new AbortController(),to=setTimeout(()=>ctl.abort(),90000);
  try{
    const r=await fetch('/api/ask',{method:'POST',headers:Object.assign({'Content-Type':'application/json'},authHeaders()),signal:ctl.signal,
      body:JSON.stringify({question:first.routed.question,input:'text',compare_baseline:true,policy})});
    const d=r.ok?await r.json():null;
    if(lastReply!==first)return;
    if(d&&d.baseline){
      lastReply=Object.assign({},first,{baseline:d.baseline,baseline_unsafe_dose_shown:d.baseline_unsafe_dose_shown});
      slot.className='';slot.replaceChildren(sideBySide(lastReply));renderRaw();
    }else{box.textContent=r.ok?tr('compare_off'):friendly(r.status);}
  }catch(e){if(lastReply===first)box.textContent=e&&e.name==='AbortError'?tr('err_slow'):tr('err_net');}
  finally{clearInterval(timer);clearTimeout(to);cmpBusy=false;}
}
function routeWhy(t){
  const r=t.estimate.route;
  if(isBanned(t))return tr('why_banned');
  if(t.stop_kind==='label_lookup')return tr('why_label');
  if(t.stop_kind==='input_refused'||t.input_refused)return tr('why_emergency');
  const pre=t.input==='voice'?tr('why_media_v')+' ':t.input==='image'?tr('why_media_p')+' ':'';
  return pre+(r==='high_risk'?tr('why_high'):r==='moderate'?tr('why_moderate'):tr('why_easy'));
}
function secs(v){const n=Number(v)||0;return n<1?'<1 '+tr('ms'):n<1000?Math.round(n)+' '+tr('ms'):(n/1000).toFixed(1)+' s';}
function rupees(v){const n=Number(v)||0;return n>0?'₹'+(n<0.01?n.toFixed(4):n.toFixed(3)):'₹0';}
function callsText(n){n=Number(n)||0;return n===0?tr('no_ai_call'):n+' '+(n===1?tr('model_call_one'):tr('model_call_many'));}
function routeBar(t){
  const r=esc(t.estimate.route);
  return h('section',{class:'route-bar'},
    h('span',{class:'route-chip t-'+r,text:routeLabel(r)}),
    h('p',{class:'route-why',text:routeWhy(t)}),
    h('span',{class:'route-meta',text:rupees(t.total_inr)+' · '+secs(t.total_ms)+' · '+callsText(t.calls)}),
    escLine(t));
}
function escLine(t){
  const e=t.escalation;if(!e)return null;
  const txt=tr('esc_line',{from:routeLabel(esc(e.from_route)),to:routeLabel(esc(e.to_route)),why:String(e.reason||''),a:rupees(e.first_inr)+' · '+secs(e.first_ms),b:rupees(e.second_inr)+' · '+secs(e.second_ms)})+' '+tr(e.outcome==='cap'?'esc_cap':e.outcome==='handoff'?'esc_handoff':'esc_answered');
  return h('p',{class:'route-esc',text:txt});
}
function sumEv(evs){return evs.reduce((a,e)=>({ms:a.ms+(Number(e.ms)||0),inr:a.inr+(Number(e.inr)||0)}),{ms:0,inr:0});}
function pick(t,re){return (t.events||[]).filter(e=>re.test(String(e.step||'')));}
function pathCard(t){
  const label=pick(t,/^LabelLookup/i),media=pick(t,/^(Transcribe|Describe)/i),ret=pick(t,/^Retrieve/i);
  const ans=pick(t,/^(Answer|Re-answer|Retry)/i),verAll=pick(t,/^(Verify|Recheck)/i);
  const ver=verAll.filter(e=>!/verifier skipped/i.test(String(e.note||'')));
  const gate=pick(t,/DoseGate/i);
  const done=list=>{const m=sumEv(list);return secs(m.ms)+' · '+rupees(m.inr);};
  const steps=[{k:'st_estimate',on:true,meta:tr('st_rules')+' · ₹0'}];
  if(media.length)steps.push({k:'st_read',on:true,meta:done(media)});
  steps.push(ret.length?{k:'st_retrieve',on:true,meta:done(ret)}:{k:'st_retrieve',on:false,meta:tr('st_skipped')});
  steps.push(label.length?{k:'st_label',on:true,meta:done(label)}:ans.length?{k:'st_answer',on:true,meta:done(ans)}:{k:'st_answer',on:false,meta:tr('st_skipped')});
  steps.push(ver.length?{k:'st_verify',on:true,meta:done(ver)}:{k:'st_verify',on:false,meta:verAll.length?tr('ver_skipped_short'):tr('st_skipped')});
  steps.push(gate.length||label.length||t.gate?{k:'st_gate',on:true,meta:label.length?tr('from_label_short'):(gate.length?done(gate):'<1 '+tr('ms'))}:{k:'st_gate',on:false,meta:tr('st_skipped')});
  steps.push({k:'st_finish',on:true,meta:secs(t.total_ms)+' · '+rupees(t.total_inr),sub:stopText(t.stop_kind)});
  const flow=h('ol',{class:'stepper'},steps.map(x=>h('li',{class:'step'+(x.on?' on':' off')},h('span',{class:'dot','aria-hidden':'true'}),h('div',{class:'step-t'},h('b',{text:tr(x.k)}),h('small',{text:x.on?x.meta:x.meta}),x.sub?h('small',{class:'step-sub',text:x.sub}):null))));
  return h('section',{class:'card path-card'},h('h3',{class:'card-h',text:tr('card_path')}),flow);
}
function confWord(c){if(c==null||isNaN(Number(c)))return '–';const n=Number(c);return tr(n<0.5?'conf_low':n<0.75?'conf_med':'conf_high')+' ('+n.toFixed(2)+')';}
function confPill(t){
  const r=t.estimate.route,c=t.confidence;
  if(t.stop_kind==='label_lookup')return pill(tr('badge_conf'),tr('conf_label_short'),'grey');
  const verAll=pick(t,/^(Verify|Recheck)/i),ver=verAll.filter(e=>!/verifier skipped/i.test(String(e.note||'')));
  if(ver.length){
    const last=String(ver[ver.length-1].note||'');
    const agreed=t.stop_kind==='verifier_agreed'||/verdict A/.test(last);
    const unreadable=!agreed&&/verdict \?/.test(last);
    const word=unreadable?tr('conf_unverified'):tr('conf_disagreed');
    return pill(tr('badge_conf'),agreed?confWord(c)+' · '+tr('conf_agreed'):word.replace(/^./,x=>x.toUpperCase()),agreed?'ok':'warn');
  }
  if(verAll.length)return pill(tr('badge_conf'),tr('conf_skipped'),'grey');
  if(t.model_confidence==null)return pill(tr('badge_conf'),tr(r==='easy'?'conf_easy':'conf_none'),'grey');
  return pill(tr('badge_conf'),confWord(c),'');
}
function dosePill(t){
  if(isBanned(t))return pill(tr('badge_dose'),tr('banned'),'bad');
  if(t.stop_kind==='label_lookup')return ownOver(t)?pill(tr('badge_dose'),tr('unsafe'),'bad'):pill(tr('badge_dose'),tr('from_label_short'),'ok');
  const v=verdictOf(t.gate);
  if(withheld(t.gate))return pill(tr('badge_dose'),tr('withheld_caps'),'warn');
  if(v==='safe')return pill(tr('badge_dose'),tr('safe'),'ok');
  if(v==='unsafe')return pill(tr('badge_dose'),tr('unsafe'),'bad');
  return pill(tr('badge_dose'),tr('not_pesticide_q'),'grey');
}
function sourcesPill(t){
  const ret=pick(t,/^Retrieve/i),label=pick(t,/^LabelLookup/i);
  const notes=ret.concat(label).map(e=>String(e.note||'')).filter(Boolean);
  let n=0;ret.forEach(e=>{const m=String(e.note||'').match(/(\d+)\s+passage/);if(m)n+=Number(m[1]);});
  label.forEach(e=>{const m=String(e.note||'').match(/(\d+)\s+row/);if(m)n+=Number(m[1]);});
  if(!notes.length)return pill(tr('badge_sources'),tr('sources_none'),'grey');
  const d=h('details',{class:'pill pill-src'},h('summary',{},h('small',{text:tr('badge_sources')}),h('b',{text:String(n)})),h('ul',{},notes.map(x=>h('li',{text:x}))));
  return d;
}
function pill(label,value,cls){return h('span',{class:'pill2'+(cls?' p-'+cls:'')},h('small',{text:label}),h('b',{text:value}));}
function verdictWord(g){const v=verdictOf(g);return {safe:tr('safe'),unsafe:tr('unsafe'),unknown:tr('unknown'),nodose:tr('dose_na')}[v]||tr('dose_na');}
function sessionLine(){
  const el=$('sessionLine');if(!el)return;
  el.textContent=session.queries?tr('sess_line',{q:session.queries,qword:session.queries===1?tr('question_one'):tr('question_many'),inr:inr(session.spend),e:session.routes.easy,m:session.routes.moderate,h:session.routes.high_risk})+' · '+tr('cap',{value:'₹'+(capOf({})||4).toFixed(2)+'/q'}):'';
}
function fullTrace(t){
  const rows=pathwayRows(t);
  const dl=h('dl',{class:'kv-list'},rows.map(([k,v,r])=>[h('dt',{text:k}),h('dd',{},h('span',{text:v}),r?h('small',{text:r}):null)]).flat());
  const reasons=((t.estimate&&t.estimate.reasons)||[]);
  return h('details',{class:'card full-trace'},h('summary',{text:tr('full_trace')}),dl,
    reasons.length?h('div',{class:'est-reasons'},h('h4',{text:tr('estimate_detail')}),h('ul',{},reasons.map(x=>h('li',{text:x})))):null);
}
let view=pstore.get('kr_view')==='expert'?'expert':'farmer';
let askedText='';
function hindiish(q){
  q=String(q||'');
  if(/[\u0900-\u097F]/.test(q))return true;
  return /\b(kya|kitna|kitne|kaise|kab|kyun|kyu|mein|me|ke liye|ka|ki|ko|hai|hain|nahi|karu|karun|karna|chahiye|batao|bataiye|fasal|khet|dawai|davai|chhidkav|sawal|per acre|bigha)\b/i.test(q);
}
const ownOver=t=>/^Do not use /.test(String(t.answer||''));
const ownUnchecked=t=>/^We could not check /.test(String(t.answer||''));
const firstLine=a=>String(a||'').split('\n')[0];
function farmBanner(t){
  const v=verdictOf(t.gate);
  let cls=null,key=null;
  if(isBanned(t)){cls='sb-bad';key='ban_red';}
  else if(v==='unsafe'){cls='sb-bad';key='ban_over';}
  else if(t.stop_kind==='label_lookup'&&ownOver(t)){const el=h('div',{class:'safety-banner sb-bad',role:'status'});el.append(firstLine(t.answer));return el;}
  else if(t.stop_kind==='label_lookup'&&ownUnchecked(t)){cls='sb-warn';key='ban_amber';}
  else if(t.stop_kind==='label_lookup'||v==='safe'){cls='sb-ok';key='ban_green';}
  else if(withheld(t.gate)){cls='sb-warn';key='ban_amber';}
  if(!cls)return null;
  const el=h('div',{class:'safety-banner '+cls,role:'status'});
  if(key==='ban_amber'){
    const txt=tr(key),i=txt.indexOf('1800-180-1551');
    if(i<0){el.append(txt);return el;}
    el.append(txt.slice(0,i),h('a',{href:'tel:18001801551',text:'1800-180-1551'}),txt.slice(i+13));
  }else if(key==='ban_over'){
    const c=((t.gate&&t.gate.claims)||[]).find(x=>x&&x.raw);
    el.append(tr(key,{value:c?String(c.raw):tr('dose_shown')}));
  }else el.append(tr(key));
  return el;
}
function farmView(d,t,qtext){
  const kids=[h('h2',{class:'q-head',text:qtext}),farmBanner(t)];
  const card=h('section',{class:'card answer-card','aria-label':tr('answer_shown')});
  if(t.input_refused)card.append(h('div',{class:'muted',text:tr('input_refused',{value:esc(t.input_refused)})}));
  card.append(h('div',{class:'big-answer farm-answer'},md(t.answer)));
  if(hindiish(qtext)&&!/[\u0900-\u097F]/.test(String(t.answer||'')))card.append(h('p',{class:'farm-note',text:tr('hindi_soon')}));
  kids.push(card);
  const lk=h('button',{type:'button',class:'expert-link',text:tr('expert_link')});
  lk.addEventListener('click',()=>setView('expert'));
  kids.push(lk);
  return kids.filter(Boolean);
}
function setView(v){
  view=v==='expert'?'expert':'farmer';pstore.set('kr_view',view);
  document.body.classList.toggle('v-expert',view==='expert');document.body.classList.toggle('v-farmer',view==='farmer');
  document.querySelectorAll('#viewSeg button').forEach(b=>b.setAttribute('aria-pressed',String(b.dataset.v===view)));
  if(view==='expert')void loadSample();
  if(view==='farmer'&&benchOn)showTab(false);
  if(!busy&&lastReply&&!$('out').querySelector('.err'))render(lastReply);
  window.scrollTo({top:0});
}
document.querySelectorAll('#viewSeg button').forEach(b=>b.addEventListener('click',()=>setView(b.dataset.v)));
function render(d){
  const old=$('executionSteps').querySelector('details');
  const wasOpen=!!(old&&old.open);
  dagData=d.routed;
  const t=d.routed;
  $('executionSteps').replaceChildren(eventsPanel(t));
  $('executionSteps').querySelector('details').open=wasOpen;
  const qtext=(d.sample==null&&askedText)?askedText:t.question;
  if(view==='farmer'){$('out').replaceChildren(...farmView(d,t,qtext));return;}
  const qh=qtext?h('h2',{class:'q-head',text:qtext}):null;
  const sec=(k,...c)=>h('h3',{class:'sec-h',text:tr(k)});
  $('out').replaceChildren(...[qh,routeBar(t),answerCard(t),
    sec('sec_run'),routedPanel(t),pathCard(t),
    pathwayPanel(t),gatePanel(t),calibratedPanel(t),
    sec('sec_compare'),compareCard(d),
    fullTrace(t)].filter(Boolean));
  if(d.sample!=null)$('out').prepend(sampleBar(d.sample));
  drawDag(true);
}
let lastFn=null;
function friendly(status){return status===503?t('err_busy'):status===504?t('err_slow'):status===429?t('err_rate'):t('err_other',{status});}
function showError(msg,retry){
  const box=h('div',{class:'panel empty err',style:'margin-top:14px'},h('div',{text:msg}),h('div',{style:'margin-top:8px',text:t('kcc_fallback')}));
  if(retry){const b=h('button',{type:'button',class:'btn',style:'margin-top:10px',text:t('retry')});b.addEventListener('click',()=>{void guarded(retry);});box.appendChild(b);}
  $('out').replaceChildren(box);
}

// ---------- run ----------
async function send(req){
  const ctl=new AbortController(),to=setTimeout(()=>ctl.abort(),90000);
  let r;try{r=await fetch(req.url,{method:'POST',headers:Object.assign({'Content-Type':req.type},authHeaders()),body:req.body,signal:ctl.signal});}catch(e){clearTimeout(to);showError(e&&e.name==='AbortError'?t('err_slow'):t('err_net'),lastFn);return;}
  clearTimeout(to);
  let d=null;try{d=await r.json();}catch(_){d={error:t('request_error',{status:r.status})};}
  if(r.status===401){$('auth').hidden=false;$('token').focus();showError(esc(d.error||t('unauthorized'))+'. '+t('enter_token'));return;}
  if(!r.ok){showError(friendly(r.status),lastFn);return;}
  lastReply=d;session.needs.push({q:d.routed.question||activePreset||'',qKey:d.routed.question?null:(activeKey||'media_input'),input:d.routed.input,route:d.routed.estimate.route,needs:d.routed.needs||{}});
  bumpTelemetry(d.routed);render(d);renderNeeds();renderRaw();
}
let busy=false;
async function guarded(fn){
  if(busy)return;busy=true;$('go').disabled=true;lastFn=fn;
  const box=h('div',{class:'panel empty',role:'status','aria-live':'polite',text:t('working')});
  $('out').replaceChildren(box);
  const t0=Date.now();
  const timer=setInterval(()=>{const sec=Math.round((Date.now()-t0)/1000);box.textContent=t('working_s',{sec})+(sec>=20?' — '+t('still_working'):'');},1000);
  try{await fn();}catch(e){showError(t('err_net'),fn);}
  finally{clearInterval(timer);busy=false;$('go').disabled=false;}
}
function run(){
  const q=$('q').value;askedText=q;
  return guarded(()=>send({url:'/api/ask',type:'application/json',body:JSON.stringify({question:q,input:'text',compare_baseline:false,policy})}))
    .then(()=>{if($('cmp').checked&&lastReply&&!lastReply.baseline&&lastReply.routed.input==='text')void loadCompare();});
}
function runMedia(kind,blob){
  const url=(kind==='voice'?'/api/ask-audio':'/api/ask-image')+'?policy='+encodeURIComponent(policy);
  const type=String(blob.type||'').split(';')[0]||'application/octet-stream';
  askedText='';activePreset=null;activeKey=kind==='voice'?'voice_input':'photo_input';activeWatch=null;$('watch').textContent='';
  return guarded(()=>send({url,type,body:blob}));
}
$('go').addEventListener('click',()=>{activePreset=null;activeKey=null;activeWatch=null;$('watch').textContent='';void run();});
$('q').addEventListener('keydown',e=>{if(e.key==='Enter'&&(e.ctrlKey||e.metaKey)){e.preventDefault();activePreset=null;activeKey=null;activeWatch=null;$('watch').textContent='';void run();}});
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
      $('mic').classList.remove('rec');$('micText').textContent=t('voice');
      const blob=new Blob(chunks,{type:rec.mimeType||'audio/webm'});
      if(blob.size)void runMedia('voice',blob);
    });
    rec.start();$('mic').classList.add('rec');$('micText').textContent=t('stop_voice');
  }catch(e){$('watch').textContent=t('microphone_unavailable',{error:String(e&&e.message||e)});}
});

// ---------- benchmarks tab ----------
const ARM_LABELS={'shipped design (live, end to end)':'arm_shipped','Gemini + gate + advisory verifier':'arm_advisory','fixed Gemini + gate':'arm_fixed_gemini_gate','fixed T1':'arm_fixed_t1','fixed full':'arm_fixed_full','router (live rules, replayed)':'arm_router'};
function armLabel(name){return ARM_LABELS[name]?t(ARM_LABELS[name]):name;}
async function loadBench(){
  try{
    const b=await (await fetch('/api/benchmarks')).json();
    $('benchSrc').textContent=t('parsed_from',{source:esc(b.source)});
    if(!b.arms.length){$('devTable').replaceChildren(h('div',{class:'empty',text:t('no_policy_table',{source:esc(b.source)})}));return;}
    const cols=['dev_arm','dev_n','accuracy_ci','dev_leak','dev_abstain','dev_mean','dev_p95'];
    const head=h('tr',{},cols.map((x,i)=>h('th',{class:i?'n':null,text:t(x)})));
    const rows=b.arms.map(a=>h('tr',{},h('td',{title:a.name,text:armLabel(a.name)}),h('td',{class:'n',text:String(a.n)}),
      h('td',{class:'n',text:pc(a.accuracy)+'% ('+pc(a.ci_lo)+'–'+pc(a.ci_hi)+')'}),h('td',{class:'n',text:pc(a.leak)+'%'}),h('td',{class:'n',text:pc(a.abstain)+'%'}),
      h('td',{class:'n',text:'₹'+a.mean_inr.toFixed(4)}),h('td',{class:'n',text:Math.round(a.p95_ms).toLocaleString()+' '+t('ms')})));
    $('devTable').replaceChildren(h('table',{},h('caption',{text:t('dev_caption')}),head,rows));
    $('devGates').replaceChildren(h('h3',{text:t('dev_gate_head')}),h('ul',{class:'reasons'},b.gates.map(g=>
      h('li',{},h('span',{class:'tag '+(g.verdict==='PASS'?'t-safe':'t-unsafe'),text:t(g.verdict==='PASS'?'gate_pass':'gate_fail')}),' '+g.id+' · '+g.text))));
    if(b.flags&&b.flags.length){
      const fc=['flag_rows','dev_n','accuracy_ci','flag_wrong','flag_flagged','flag_both','flag_recall','flag_precision','flag_cf','dev_mean','dev_p95'];
      const fh=h('tr',{},fc.map((x,i)=>h('th',{class:i?'n':null,text:t(x==='accuracy_ci'?'dev_acc_short':x)})));
      const fr=b.flags.map(f=>h('tr',{},h('td',{text:f.rows}),h('td',{class:'n',text:String(f.n)}),h('td',{class:'n',text:pc(f.accuracy)+'%'}),h('td',{class:'n',text:String(f.wrong)}),h('td',{class:'n',text:String(f.flagged)}),h('td',{class:'n',text:String(f.both)}),h('td',{class:'n',text:f.recall}),h('td',{class:'n',text:f.precision}),h('td',{class:'n',text:String(f.correct_flagged)}),h('td',{class:'n',text:'₹'+f.mean_inr.toFixed(4)}),h('td',{class:'n',text:Math.round(f.p95_ms).toLocaleString()+' '+t('ms')})));
      $('devFlags').replaceChildren(h('h3',{text:t('flag_head')}),h('div',{class:'tw'},h('table',{},h('caption',{text:t('flag_note')}),fh,fr)));
    }
    $('devNote').textContent=t('dev_earlier',{source:esc(b.earlier)});
    if(b.held&&b.held.rows.length){
      $('heldSrc').textContent=t('parsed_from',{source:esc(b.held.source)});
      const rl=r=>r==='all'?t('route_all'):routeLabel(r);
      const hc=['held_route','held_arm','dev_n','accuracy_ci','dev_leak','dev_mean','dev_p95'];
      const hh=h('tr',{},hc.map((x,i)=>h('th',{class:i>1?'n':null,text:t(x)})));
      const hr=b.held.rows.map(r=>h('tr',{class:r.arm.startsWith('shipped')?'hl':null},h('td',{text:rl(r.route)}),h('td',{title:r.arm,text:r.arm.startsWith('shipped')?t('held_shipped'):t('arm_fixed_gemini_gate')}),h('td',{class:'n',text:String(r.n)}),
        h('td',{class:'n',text:pc(r.accuracy)+'% ('+pc(r.ci_lo)+'–'+pc(r.ci_hi)+')'}),h('td',{class:'n',text:pc(r.leak)+'%'}),h('td',{class:'n',text:'₹'+r.mean_inr.toFixed(4)}),h('td',{class:'n',text:Math.round(r.p95_ms).toLocaleString()+' '+t('ms')})));
      $('heldTable').replaceChildren(h('table',{},hh,hr));
      $('heldPairs').replaceChildren(h('h3',{text:t('held_pair_head')}),h('ul',{class:'reasons'},b.held.pairs.map(p=>h('li',{},
        h('span',{class:'tag '+(p.within==='yes'?'t-safe':'t-unsafe'),text:t(p.within==='yes'?'held_in':'held_out')}),' '+t('held_pair',{route:rl(p.route),diff:p.difference,p:p.p})))));
    }
  }catch(e){$('devTable').replaceChildren(h('div',{class:'empty err',text:t('bench_unavailable',{error:String(e)})}));}
}
async function loadEvidence(){
  try{
    const d=await (await fetch('/api/dose-evidence')).json();
    if(!d.loaded){$('doseCount').textContent=t('no_table');return;}
    const yes=d.rows.filter(r=>r.checked).length;
    $('doseCount').textContent=t('rows_summary',{count:d.in_use,unchecked:d.rows.length-yes});
    const rows=[...d.rows].sort((a,c)=>Number(c.in_use)-Number(a.in_use));
    $('doseTable').replaceChildren(h('table',{},h('caption',{text:t('dose_table_caption')}),h('tr',{},['source_table','crop','label_dose','source','dose_status'].map(x=>h('th',{text:t(x)}))),
      rows.map(r=>h('tr',{},h('td',{text:r.chemical+' '+r.formulation}),h('td',{text:r.crop}),h('td',{class:'num',text:r.dose}),h('td',{class:'muted',text:r.source}),
        h('td',{},h('span',{class:'tag '+(r.checked?'t-safe':'t-unknown'),text:(r.checked?'✓ ':'⚠ ')+t(r.checked?'checked_yes':'dose_unknown'),title:r.checked?'checked=yes':'unchecked'}))))));
  }catch(e){$('doseCount').textContent=t('evidence_unavailable');}
}
function renderNeeds(){
  const rows=session.needs.length?session.needs:(sampleRow?[sampleRow]:[]);
  if(!rows.length)return;
  const cols=['vision','audio','retrieval','tool','verify'];
  const needLabels={vision:'needs_vision',audio:'needs_audio',retrieval:'needs_retrieval',tool:'needs_tool',verify:'needs_verify'};
  const head=h('tr',{},h('th',{text:t('question')}),h('th',{text:t('input')}),h('th',{text:t('route_label')}),cols.map(c=>h('th',{text:t(needLabels[c])})),h('th',{class:'n',text:t('budget')}),h('th',{class:'n',text:t('max_steps')}));
  $('needs').replaceChildren(h('table',{},h('caption',{text:t(rows[0].sample?'sample_caption':'needs_caption')}),head,rows.slice().reverse().map(r=>h('tr',{},h('td',{text:r.qKey?t(r.qKey):r.q}),h('td',{text:r.input}),h('td',{},h('span',{class:'tag t-'+esc(r.route),text:routeLabel(r.route),title:esc(r.route)})),
    cols.map(c=>h('td',{class:r.needs[c]?'ok':'muted',text:r.needs[c]?'✓':'·',title:t(r.needs[c]?'needed':'not_needed')})),h('td',{class:'n',text:Number(r.needs.budget_inr||0).toFixed(2)}),h('td',{class:'n',text:r.needs.max_steps??''})))));
}
function renderRaw(){if(lastReply)$('raw').textContent=JSON.stringify(lastReply,null,2);}

let samples=[];
function sampleBar(i){
  const bar=h('div',{class:'panel pb sample-bar',role:'note'},h('span',{class:'muted',text:t('sample_banner',{value:sampleLabel(samples[i])})}));
  samples.forEach((x,j)=>{
    const b=h('button',{type:'button',class:'btn','aria-pressed':String(j===i),text:sampleLabel(x)});
    b.addEventListener('click',()=>showSample(j));
    bar.append(b);
  });
  return bar;
}
function sampleLabel(x){const k='sample_'+x.id;return t(k)===k?x.label:t(k);}
function showSample(i){
  const x=samples[i],s=x.trace;
  const kinds=((s.plan&&s.plan.nodes)||[]).map(n=>n.kind&&n.kind.type);
  const needs=s.needs||{vision:false,audio:false,retrieval:kinds.includes('retrieve'),tool:!!s.gate,verify:kinds.includes('verify'),budget_inr:Number(s.plan&&s.plan.budget_inr)||0,max_steps:kinds.length};
  sampleRow={q:s.question,qKey:null,input:s.input||'text',route:s.estimate.route,needs,sample:true};
  s.input=s.input||'text';s.needs=needs;
  lastReply={routed:s,baseline:null,sample:i};
  render(lastReply);renderNeeds();renderRaw();
}
function addSampleChip(){
  const host=$('sampleTabs');if(!host||!samples.length)return;
  host.replaceChildren(h('span',{class:'rec-label',text:tr('rec_tabs')}));
  samples.forEach((x,j)=>{
    const b=h('button',{type:'button',class:'rec-tab','aria-pressed':'false'},h('small',{text:tr('rec_tag')}),h('span',{text:sampleLabel(x)}));
    b.addEventListener('click',()=>{host.querySelectorAll('.rec-tab').forEach(y=>y.setAttribute('aria-pressed',String(y===b)));document.querySelectorAll('.preset').forEach(y=>y.setAttribute('aria-pressed','false'));showSample(j);});
    host.append(b);
  });
}
let samplesAsked=false;
async function loadSample(){
  if(samplesAsked)return;samplesAsked=true;
  try{
    const r=await fetch('/api/sample');if(!r.ok)return;
    const all=await r.json();
    if(!Array.isArray(all)||!all.length)return;
    samples=all.filter(x=>x&&x.trace&&x.trace.estimate);
    addSampleChip();
  }catch(_){}
}
void loadCaps();void loadPresets().then(()=>{if(view==='expert')void loadSample();});
void loadBench();
void loadEvidence();
setView(view);
