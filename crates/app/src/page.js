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
const ms=v=>Math.round(Number(v)||0).toLocaleString()+' '+t('ms');
const toks=t=>t.events.reduce((a,e)=>a+e.tokens_in+e.tokens_out,0);
const verdictOf=g=>g?String(g.verdict).toLowerCase():'nodose';
const blocks=g=>/^(unsafe|unknown)$/.test(verdictOf(g));
const store={get(k){try{return sessionStorage.getItem(k);}catch(_){return null;}},set(k,v){try{sessionStorage.setItem(k,v);}catch(_){}},del(k){try{sessionStorage.removeItem(k);}catch(_){}}};

// ---------- language and display ----------
const EN={
  brand:'KisanRoute',skip_main:'Skip to main content',connecting:'Connecting…',no_reply:'No reply yet.',nav_sections:'KisanRoute sections',mode_help:'How this service answers',
  policy_label:'Policy',standard_mode:'Auto-route',standard_help:'The router picks the route for each question, with a dose safety check',
  dual_check:'Force dual-check (override)',dual_help:'Override: always adds a second-family opinion and abstains below a per-route threshold; costs about 4 times more',avg_ms:'Avg server time',escalations:'Escalations',route_mix:'Routes: simple / local / higher risk',sample_banner:'Recorded example from the live deployment, 6 Dec 2026 (not a new call). Ask your own question below.',sample_caption:'Recorded example: what each question type needs',
  text_size:'Text size',smaller_text:'Smaller text',default_text:'Default text size',larger_text:'Larger text',
  switch_language:'Switch language',language_help:'Switch between English and Hindi',lang_toggle:'हिन्दी',
  auth_required:'This service needs an API token.',token_placeholder:'Bearer token (kept in this tab only)',token_label:'API token',
  save_tab:'Save for this tab',forget:'Forget',hero_eyebrow:'CIB&RC MUP 30.09.2026 - ONLY 12 OF 33 ROWS HUMAN-VERIFIED -',
  hero_title:'Check the spray dose before you spray',
  hero_copy:'Ask a farm question and see how KisanRoute chooses a response. For pesticide doses, the label table is checked and unknown doses are withheld.',
  ask_route:'Ask KisanRoute →',see_how:'See how it works',session_meter:'Session meter',total_spend:'Total spend',
  queries:'Questions',doses_blocked:'Doses withheld',per_question_cap:'Limit per question',workbench:'Workbench',
  benchmarks:'Benchmarks & Proofs',question_placeholder:'Ask a farm question, or pick a preset below',question_label:'Question',
  record_voice:'Record a voice note',voice:'Voice',stop_voice:'Stop',upload_photo:'Upload a leaf photo',leaf_photo:'Leaf photo',
  choose_photo:'Choose a leaf photo',compare_help:'Compare with one large-model call that has no dose check',
  compare_unguarded:'Compare vs Unguarded AI',input_helper:'Type a question or choose a plain-language example.',presets:'Question examples',
  getting_started:'How to get started',step_ask:'Ask by text, voice or photo',step_route:'We pick the cheapest safe route',
  step_dose:'Every spray dose is checked against the label table',technical_drawer:'Technical Audit & Trace',
  fixed_definition:'The comparison uses one call to a large model, without retrieved references, a second opinion or a dose check.',
  needs_matrix:'Needs matrix (this session)',run_first:'Run a question first.',raw_trace:'Raw JSON trace (last reply)',
  chart_title:'Cost vs accuracy, test_v2',loading:'Loading…',dose_evidence:'CIB&RC dose evidence',
  dose_explainer:'Only rows a person checked against the MUP PDF are trusted. A dose for any other row is unknown and is not shown.',
  all_policies:'All policies',graded_questions:'180 graded questions, scored once',why_title:'Why use KisanRoute?',
  why_intro:'KisanRoute is a hackathon prototype that routes farm questions and checks pesticide doses against a label table. It explains what it checked, and when it cannot check a dose it withholds it.',
  why_truth:'On test_v2, KisanRoute’s live routing did not perform better than one large-model call on accuracy or cost. Its added feature is the label-based dose check.',
  faq_label:'Frequently asked questions',faq_what_q:'What is KisanRoute?',
  faq_what_a:'It is a hackathon prototype that routes farm questions through a selected response path and shows the steps taken.',
  faq_dose_q:'How does the spray dose check work?',
  faq_dose_a:'It trusts only 12 of 33 rows human-verified from the CIB&RC MUP dated 30.09.2026. Other doses are withheld as unknown, and the Kisan Call Centre helpline 1800-180-1551 is shown.',
  faq_results_q:'What did test_v2 show?',
  faq_results_a:'On the 180-question test_v2 set, KisanRoute’s live routing did not perform better than one large-model call on accuracy or cost. It adds a dose check; the test does not measure dosing safety.',
  faq_offline_q:'Can I try it without internet keys?',
  faq_offline_a:'Yes. Offline demo mode uses canned model replies and needs no API keys. It is for trying the interface, not for real advice.',
  faq_advice_q:'Is this official or a substitute for an agriculture officer?',
  faq_advice_a:'No. This is a hackathon prototype, not an official government service and not a substitute for an agriculture officer. Follow the product label and ask a qualified local expert.',
  footer_note:'Information only, not agronomy advice. Hackathon prototype, not an official government service.',
  demo_mode:'Demo mode, no internet needed',demo_short:'demo',live:'live',live_groq:'Live with Groq',live_groq_deepseek:'Live with Groq and DeepSeek',
  unavailable:'Unavailable',cap:'Limit: {value}',policy_shipped:'Auto-route',policy_calibrated:'Force dual-check (override)',
  preset_simple:'Simple Crop Care',preset_local:'Local Farm Advice',preset_safe:'Safe Spray Dose',
  preset_overdose:'Overdose Block Demo',preset_banned:'Banned Chemical Demo',preset_hinglish:'Hinglish Question',
  watch_prefix:'Watch: {value}',presets_unavailable:'Examples unavailable',capabilities_unavailable:'Service details unavailable',
  no_mic_api:'microphone unavailable',microphone_unavailable:'Microphone unavailable: {error}',offline:'off',
  voice_input:'(voice note)',photo_input:'(leaf photo)',media_input:'(media)',parsed_from:'parsed from {source}',
  input_output:'input + output',tool:'tool',cached:'cached',request_error:'Request failed (status {status})',
  simple_route:'Simple route',retrieve:'Find local guidance',answer:'Prepare an answer',verify:'Second opinion',
  self_check:'Answer review',dose_check:'Dose check',stop:'Finish',cheap_model:'low-cost model',strong_model:'large model',
  unknown_step:'Step',route:'route',rules_cost:'rules, ₹0',not_run:'not run',tokens_short:'tokens',retry:'retry',blocked:'BLOCKED',
  execution_chart_title:'Steps used to answer',execution_chart_desc:'The diagram shows which response steps ran, their duration, token count and cost.',
  route_easy:'simple',route_moderate:'needs local detail',route_high_risk:'higher risk',
  latency:'Response time',tokens:'Tokens',cost:'Cost',confidence:'Confidence',not_checked:'not checked',
  no_judge:'no second opinion on this route',confidence_basis:'minimum of answer, evidence and dose check',
  safe:'SAFE',unsafe:'UNSAFE',unknown:'UNKNOWN',no_dose:'NO DOSE',safe_icon:'✓',unsafe_icon:'✕',unknown_icon:'⚠',
  dose_panel:'CIB&RC dose check',safe_line:'The dose is within the CIB&RC label range.',
  unsafe_line:'Outside the label range or a banned use. The dose is withheld.',
  unknown_line:'No human-verified label row applies, so the dose is not shown.',
  no_dose_line:'No pesticide dose was found in the answer.',dose_removed:'Dose withheld. Please call the Kisan Call Centre:',
  a_dose:'a pesticide dose',cal_details:'Cost: {cost}. Transfer: {transfer}. Calibration groups: {cells}.',
  unauthorized:'Unauthorized',enter_token:'Enter the API token above, then ask again.',working:'Working…',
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
  yes:'yes',no:'no',policy:'approach',bench_caption:'Measured results from the test_v2 set',
  dose_table_caption:'All label rows; checked rows are trusted and unchecked rows stay unknown',
  other_policies:'other approaches',frontier_legend:'dashed line: approaches not dominated on cost and accuracy',
  chart_title_accessible:'Test_v2 cost and accuracy',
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
  tier_col:'model type',model_col:'model',tokens_in_out:'tokens in/out',ms:'ms',note:'note',
  cost_accuracy_tooltip:'Pareto front',router_tooltip:'router',ece_tooltip:'ECE',gate_tooltip:'gate',
  tier_tooltip:'T1 / T3',kcc_tooltip:'KCC',pareto_tooltip:'Pareto',fixed_definition_tooltip:'Fixed T3',
};
const HI={
  brand:'किसानरूट',skip_main:'मुख्य सामग्री पर जाएँ',connecting:'जुड़ रहा है…',no_reply:'अभी कोई जवाब नहीं।',nav_sections:'किसानरूट के भाग',mode_help:'यह सेवा जवाब कैसे देती है',
  policy_label:'नीति',standard_mode:'ऑटो-रूट',standard_help:'राउटर हर सवाल के लिए रास्ता खुद चुनता है, डोज़ सुरक्षा जाँच के साथ',
  dual_check:'दोहरी जाँच ज़बरदस्ती (ओवरराइड)',dual_help:'ओवरराइड: हमेशा दूसरे मॉडल परिवार की राय जोड़ता है और सीमा से कम भरोसे पर जवाब रोकता है; खर्च लगभग 4 गुना',avg_ms:'औसत सर्वर समय',escalations:'ऊपर के मॉडल को भेजे गए',route_mix:'रास्ते: सरल / स्थानीय / जोखिम वाले',sample_banner:'यह 6 दिसंबर 2026 को लाइव सेवा से रिकॉर्ड किया हुआ उदाहरण है (नया कॉल नहीं)। नीचे अपना सवाल पूछें।',sample_caption:'रिकॉर्ड किया हुआ उदाहरण: हर तरह के सवाल को क्या चाहिए',
  text_size:'अक्षर का आकार',smaller_text:'छोटे अक्षर',default_text:'सामान्य अक्षर आकार',larger_text:'बड़े अक्षर',
  switch_language:'भाषा बदलें',language_help:'अंग्रेज़ी और हिंदी में बदलें',lang_toggle:'English',
  auth_required:'इस सेवा के लिए API टोकन चाहिए।',token_placeholder:'Bearer टोकन (केवल इसी टैब में रहेगा)',token_label:'API टोकन',
  save_tab:'इस टैब के लिए सहेजें',forget:'हटाएँ',hero_eyebrow:'CIB&RC MUP 30.09.2026 - 33 में से केवल 12 पंक्तियाँ जाँची गईं -',
  hero_title:'छिड़काव से पहले डोज़ जाँचें',
  hero_copy:'खेती का सवाल पूछें और देखें कि किसानरूट जवाब का तरीका कैसे चुनता है। कीटनाशक की डोज़ लेबल तालिका से जाँची जाती है; जिसकी पुष्टि न हो, वह नहीं दिखाई जाती।',
  ask_route:'किसानरूट से पूछें →',see_how:'यह कैसे काम करता है',session_meter:'इस सत्र का हिसाब',total_spend:'कुल खर्च',
  queries:'सवाल',doses_blocked:'रोकी गई डोज़',per_question_cap:'हर सवाल की सीमा',workbench:'सवाल पूछें',
  benchmarks:'नतीजे और प्रमाण',question_placeholder:'खेती का सवाल लिखें या नीचे दिया उदाहरण चुनें',question_label:'सवाल',
  record_voice:'आवाज़ रिकॉर्ड करें',voice:'आवाज़',stop_voice:'रोकें',upload_photo:'पत्ती की तस्वीर भेजें',leaf_photo:'पत्ती की तस्वीर',
  choose_photo:'पत्ती की तस्वीर चुनें',compare_help:'बिना डोज़ जाँच वाले एक बड़े मॉडल के जवाब से तुलना करें',
  compare_unguarded:'बिना सुरक्षा जाँच वाले AI से तुलना',input_helper:'सवाल लिखें या आसान भाषा में दिया उदाहरण चुनें।',presets:'सवाल के उदाहरण',
  getting_started:'शुरुआत कैसे करें',step_ask:'लिखकर, बोलकर या तस्वीर से पूछें',
  step_route:'हम सबसे कम खर्च वाला सुरक्षित तरीका चुनते हैं',
  step_dose:'हर छिड़काव डोज़ लेबल तालिका से जाँची जाती है',technical_drawer:'तकनीकी जाँच और रिकॉर्ड',
  fixed_definition:'तुलना में बड़े मॉडल का एक जवाब लिया जाता है; उसमें स्थानीय संदर्भ, दूसरी राय या डोज़ जाँच नहीं होती।',
  needs_matrix:'ज़रूरतों की सूची (इस सत्र की)',run_first:'पहले एक सवाल पूछें।',raw_trace:'पिछले जवाब का कच्चा JSON रिकॉर्ड',
  chart_title:'test_v2: खर्च और सही जवाब',loading:'लोड हो रहा है…',dose_evidence:'CIB&RC डोज़ के प्रमाण',
  dose_explainer:'सिर्फ वे पंक्तियाँ भरोसेमंद मानी जाती हैं जिन्हें किसी व्यक्ति ने MUP PDF से जाँचा है। दूसरी डोज़ की पुष्टि नहीं होती, इसलिए वह दिखाई नहीं जाती।',
  all_policies:'सभी तरीके',graded_questions:'180 जाँचे गए सवाल; एक बार मूल्यांकन',why_title:'किसानरूट क्यों इस्तेमाल करें?',
  why_intro:'किसानरूट हैकाथॉन का नमूना प्रोजेक्ट है। यह खेती के सवालों के लिए जवाब का तरीका चुनता है और कीटनाशक की डोज़ लेबल तालिका से जाँचता है। जाँच न हो पाए तो डोज़ नहीं दिखाता।',
  why_truth:'test_v2 में किसानरूट का लाइव तरीका एक बड़े मॉडल के जवाब से न सही जवाबों में बेहतर रहा, न खर्च में। इसका अतिरिक्त काम डोज़ की लेबल-जाँच है।',
  faq_label:'अक्सर पूछे जाने वाले सवाल',faq_what_q:'किसानरूट क्या है?',
  faq_what_a:'यह हैकाथॉन का नमूना प्रोजेक्ट है। यह खेती के सवाल के लिए जवाब का तरीका चुनता है और किए गए कदम दिखाता है।',
  faq_dose_q:'छिड़काव की डोज़ कैसे जाँची जाती है?',
  faq_dose_a:'यह 30.09.2026 की CIB&RC MUP की 33 में से केवल 12 लोगों द्वारा जाँची पंक्तियों पर भरोसा करता है। दूसरी डोज़ की पुष्टि न होने पर उसे रोकता है और किसान कॉल सेंटर का नंबर 1800-180-1551 दिखाता है।',
  faq_results_q:'test_v2 में क्या पता चला?',
  faq_results_a:'180 सवालों वाले test_v2 में किसानरूट का लाइव तरीका एक बड़े मॉडल के जवाब से न सही जवाबों में बेहतर रहा, न खर्च में। इसमें डोज़ जाँच है; यह परीक्षण डोज़ की सुरक्षा नहीं मापता।',
  faq_offline_q:'क्या इसे इंटरनेट की API keys के बिना आज़मा सकते हैं?',
  faq_offline_a:'हाँ। ऑफलाइन डेमो में पहले से तैयार नमूना जवाब चलते हैं और API keys नहीं चाहिए। यह इंटरफ़ेस आज़माने के लिए है, असली सलाह के लिए नहीं।',
  faq_advice_q:'क्या यह सरकारी सेवा है या कृषि अधिकारी की जगह ले सकती है?',
  faq_advice_a:'नहीं। यह हैकाथॉन का नमूना प्रोजेक्ट है, सरकारी सेवा नहीं और कृषि अधिकारी का विकल्प भी नहीं। उत्पाद का लेबल मानें और स्थानीय योग्य विशेषज्ञ से पूछें।',
  footer_note:'यह जानकारी है, कृषि सलाह नहीं। हैकाथॉन का नमूना प्रोजेक्ट; सरकारी सेवा नहीं।',
  demo_mode:'डेमो मोड, इंटरनेट की ज़रूरत नहीं',demo_short:'डेमो',live:'लाइव',live_groq:'Groq से लाइव',live_groq_deepseek:'Groq और DeepSeek से लाइव',
  unavailable:'उपलब्ध नहीं',cap:'सीमा: {value}',policy_shipped:'ऑटो-रूट',policy_calibrated:'दोहरी जाँच ज़बरदस्ती (ओवरराइड)',
  preset_simple:'फसल की आसान देखभाल',preset_local:'स्थानीय खेती की सलाह',preset_safe:'सुरक्षित छिड़काव डोज़',
  preset_overdose:'ज़्यादा डोज़ रोकने का डेमो',preset_banned:'प्रतिबंधित रसायन का डेमो',preset_hinglish:'हिंग्लिश सवाल',
  watch_prefix:'ध्यान दें: {value}',presets_unavailable:'उदाहरण उपलब्ध नहीं',capabilities_unavailable:'सेवा की जानकारी उपलब्ध नहीं',
  no_mic_api:'माइक्रोफ़ोन उपलब्ध नहीं',microphone_unavailable:'माइक्रोफ़ोन उपलब्ध नहीं: {error}',offline:'बंद',
  voice_input:'(आवाज़ का संदेश)',photo_input:'(पत्ती की तस्वीर)',media_input:'(मीडिया)',parsed_from:'इस स्रोत से पढ़ा: {source}',
  input_output:'इनपुट + आउटपुट',tool:'साधन',cached:'कैश से',request_error:'अनुरोध विफल (स्थिति {status})',
  simple_route:'आसान तरीका',retrieve:'स्थानीय जानकारी खोजें',answer:'जवाब तैयार करें',verify:'दूसरी राय',
  self_check:'जवाब की दोबारा जाँच',dose_check:'डोज़ जाँच',stop:'समाप्त',cheap_model:'कम खर्च वाला मॉडल',strong_model:'बड़ा मॉडल',
  unknown_step:'कदम',route:'तरीका',rules_cost:'नियम, ₹0',not_run:'नहीं चला',tokens_short:'टोकन',retry:'दोबारा',blocked:'रोकी गई',
  execution_chart_title:'जवाब देने में लगे कदम',execution_chart_desc:'चित्र में चले हुए कदम, उनका समय, टोकन और खर्च दिखता है।',
  route_easy:'आसान',route_moderate:'स्थानीय जानकारी चाहिए',route_high_risk:'ज़्यादा जोखिम',
  latency:'जवाब का समय',tokens:'टोकन',cost:'खर्च',confidence:'भरोसे का स्तर',not_checked:'जाँच नहीं हुई',
  no_judge:'इस तरीके में दूसरी राय नहीं ली गई',confidence_basis:'जवाब, प्रमाण और डोज़ जाँच में सबसे कम भरोसे का स्तर',
  safe:'सुरक्षित',unsafe:'असुरक्षित',unknown:'पुष्टि नहीं',no_dose:'डोज़ नहीं',safe_icon:'✓',unsafe_icon:'✕',unknown_icon:'⚠',
  dose_panel:'CIB&RC डोज़ जाँच',safe_line:'डोज़ CIB&RC लेबल की सीमा में है।',
  unsafe_line:'डोज़ लेबल की सीमा से बाहर है या उपयोग प्रतिबंधित है। डोज़ रोक दी गई है।',
  unknown_line:'लोगों द्वारा जाँची लेबल पंक्ति नहीं मिली, इसलिए डोज़ नहीं दिखाई गई।',
  no_dose_line:'जवाब में कीटनाशक की डोज़ नहीं मिली।',dose_removed:'डोज़ रोक दी गई। किसान कॉल सेंटर पर फोन करें:',
  unauthorized:'अनुमति नहीं मिली',enter_token:'ऊपर API टोकन डालें, फिर सवाल पूछें।',working:'काम हो रहा है…',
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
  yes:'हाँ',no:'नहीं',policy:'तरीका',bench_caption:'test_v2 सवालों के मापे गए नतीजे',
  dose_table_caption:'लेबल की सभी पंक्तियाँ; जाँची पंक्तियों पर भरोसा है, बाकी की पुष्टि नहीं',
  other_policies:'अन्य तरीके',frontier_legend:'टूटी रेखा: खर्च और सही जवाब में किसी दूसरे तरीके से पीछे न रहने वाले तरीके',
  chart_title_accessible:'test_v2 में खर्च और सही जवाब',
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
  tier_col:'मॉडल का प्रकार',model_col:'मॉडल',tokens_in_out:'टोकन अंदर/बाहर',ms:'मिलीसेकंड',note:'टिप्पणी',
  cost_accuracy_tooltip:'खर्च-सही जवाब की सीमा',router_tooltip:'जवाब चुनने का तरीका',ece_tooltip:'भरोसे के अनुमान की त्रुटि',
  gate_tooltip:'डोज़ जाँच',tier_tooltip:'मॉडल का स्तर',kcc_tooltip:'KCC',pareto_tooltip:'खर्च और सही जवाबों का बेहतर संतुलन',
  fixed_definition_tooltip:'Fixed T3'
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
  if(!busy&&lastReply&&$('out').querySelector('.split'))render(lastReply);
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
$('heroAsk').addEventListener('click',()=>{$('q').focus();$('q').scrollIntoView({behavior:matchMedia('(prefers-reduced-motion: reduce)').matches?'auto':'smooth',block:'center'});});
$('heroWhy').addEventListener('click',()=>{$('whyPanel').hidden=false;$('whyBtn').setAttribute('aria-expanded','true');$('whyPanel').scrollIntoView({behavior:matchMedia('(prefers-reduced-motion: reduce)').matches?'auto':'smooth',block:'start'});});
$('whyBtn').addEventListener('click',()=>{const open=$('whyPanel').hidden;$('whyPanel').hidden=!open;$('whyBtn').setAttribute('aria-expanded',String(open));});

// ---------- state ----------
let policy='shipped';
let caps=null;
const session={spend:0,queries:0,blocked:0,ms:0,escalated:0,routes:{easy:0,moderate:0,high_risk:0},needs:[]};
let sampleRow=null;
let lastReply=null;
let activePreset=null;

// ---------- command bar ----------
function setPolicy(p){policy=p;document.querySelectorAll('#policySeg button').forEach(b=>b.setAttribute('aria-pressed',String(b.dataset.p===p)));}
function policyLabel(p){return p==='shipped'?t('policy_shipped'):p==='calibrated'?t('policy_calibrated'):p;}
document.querySelectorAll('#policySeg button').forEach(b=>b.addEventListener('click',()=>{if(!b.disabled)setPolicy(b.dataset.p);}));
function setMode(c){
  const pill=$('mode'),txt=$('modeText');
  const shipped=c.shipped||{},cal=c.calibrated||{};
  pill.classList.remove('live','mock');
  if(shipped.mode==='live'){pill.classList.add('live');txt.textContent=cal.available&&cal.mode==='live'?t('live_groq_deepseek'):t('live_groq');}
  else if(shipped.mode==='mock'){pill.classList.add('mock');txt.textContent=t('demo_mode');}
  else txt.textContent=t('unavailable');
  pill.title=esc(shipped.detail);
}
function setMedia(btn,state,st){
  const on=!!(st&&st.available&&(st.mode==='live'||st.mode==='mock'));
  btn.disabled=!on;$(state).textContent=on?(st.mode==='live'?t('live'):t('demo_short')):t('offline');
  btn.title=esc(st?st.detail:'not reported by the server');
}
async function loadCaps(){
  try{
    const r=await fetch('/api/capabilities');caps=await r.json();
    setMode(caps);setPolicy(caps.default_policy||'shipped');
    const cb=document.querySelector('#policySeg button[data-p=calibrated]');
    cb.disabled=!caps.calibrated.available;
    setMedia($('mic'),'micState',caps.voice);setMedia($('photo'),'photoState',caps.image);
    applyMicSupport();
  }catch(e){$('modeText').textContent=t('capabilities_unavailable');}
  $('heroCap').textContent=$('cap').textContent;
}
function bumpTelemetry(t){
  session.queries+=1;session.spend+=Number(t.total_inr)||0;if(blocks(t.gate))session.blocked+=1;
  $('spend').textContent=inr(session.spend);$('queries').textContent=String(session.queries);
  $('blocked').textContent=String(session.blocked);$('blocked').classList.toggle('bad',session.blocked>0);
  session.ms+=Number(t.total_ms)||0;if(t.escalated)session.escalated+=1;
  if(t.estimate&&session.routes[t.estimate.route]!==undefined)session.routes[t.estimate.route]+=1;
  $('avgMs').textContent=Math.round(session.ms/session.queries).toLocaleString()+' ms';$('escal').textContent=String(session.escalated);
  $('routeMix').textContent=session.routes.easy+' / '+session.routes.moderate+' / '+session.routes.high_risk;
  if(t.budget_limit_inr!=null)$('cap').textContent='₹'+Number(t.budget_limit_inr).toFixed(2)+'/q';
  $('heroCap').textContent=$('cap').textContent;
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
const PRESET_LABELS={
  'Easy (Wheat)':'preset_simple',
  'Moderate (KCC RAG)':'preset_local',
  'HighRisk SAFE (Imidacloprid)':'preset_safe',
  'HighRisk OVERDOSE (Blocked)':'preset_overdose',
  'Banned (Monocrotophos)':'preset_banned',
  'Hinglish (Confidor)':'preset_hinglish'
};
function displayPreset(label){return PRESET_LABELS[label]?t(PRESET_LABELS[label]):label;}
async function loadPresets(){
  try{
    const list=await (await fetch('/api/presets')).json();
    $('presets').replaceChildren();
    list.forEach(p=>{
      const b=h('button',{type:'button',class:'preset','aria-pressed':String(activePreset===p.label),title:displayPreset(p.label),text:displayPreset(p.label)});
      b.addEventListener('click',()=>{
        document.querySelectorAll('.preset').forEach(x=>x.setAttribute('aria-pressed',String(x===b)));
        activePreset=p.label;activeKey=null;activeWatch=p.watch||null;$('q').value=p.question;
        $('watch').textContent=activeWatch?t('watch_prefix',{value:esc(activeWatch)}):'';void run();
      });
      $('presets').append(b);
    });
  }catch(e){$('watch').textContent=t('presets_unavailable');}
}

// ---------- DAG (pure SVG) ----------
function kindLabel(k){
  if(!k)return'?';
  const n={retrieve:t('retrieve'),answer:t('answer'),verify:t('verify'),self_check:t('self_check'),dose_gate:t('dose_check'),stop:t('stop')}[k.type]||t('unknown_step');
  const tier=k.tier==='T1'?t('cheap_model'):k.tier==='T3'?t('strong_model'):'';
  return n+(tier?' · '+tier:'')+(k.k?' · '+k.k:'');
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
  const svg=s('svg',{viewBox:'0 0 '+width+' '+height,width:'100%',height:'auto',preserveAspectRatio:'xMidYMid meet',role:'img','aria-label':nodes.map(n=>n.label).join(' → ')});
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
  const head=h('div',{class:'ph'},h('h2',{class:'compare-heading',text:tr('brand')}),h('span',{class:'tag t-'+route,text:routeLabel(route),title:route}),h('span',{class:'sub',text:tr('route_summary',{policy:policyLabel(t.policy)}),title:esc(t.stop_reason)}));
  const c=t.confidence;
  // Easy route: no judge ran, so the final 1.00 was never measured.
  const conf=(t.model_confidence==null&&!blocks(t.gate))
    ?metric(tr('confidence'),language==='en'?'not checked':tr('not_checked'),tr('no_judge'))
    :metric(tr('confidence'),c==null?'–':Number(c).toFixed(2),tr('confidence_basis'),[c||0,c>=0.8?'var(--ok)':c>=0.5?'var(--warn)':'var(--bad)']);
  const budget=Number(t.budget_limit_inr)||0;
  return h('section',{class:'panel'},head,
    h('div',{class:'dagwrap pb'}),
    h('div',{class:'metrics'},
      metric(tr('latency'),ms(t.total_ms),t.calls+' '+tr('model_calls')),
      metric(tr('tokens'),toks(t).toLocaleString(),tr('input_output')),
      metric(tr('cost'),inr(t.total_inr),tr('cap',{value:'₹'+budget.toFixed(2)+'/q'}),[budget?t.total_inr/budget:0,'var(--blue)']),
      conf));
}
function gatePanel(data){
  const v=verdictOf(data.gate);
  const map={safe:[t('safe'),t('safe_icon'),'t-safe','safe',t('safe_line')],unsafe:[t('unsafe'),t('unsafe_icon'),'t-unsafe','unsafe',t('unsafe_line')],unknown:[t('unknown'),t('unknown_icon'),'t-unknown','unknown',t('unknown_line')]};
  const [txt,icon,tcls,pcls,line]=map[v]||[t('no_dose'),'•','t-none','',t('no_dose_line')];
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
  dl.title=t('tier_tooltip');
  return panel(t('high_safety'),null,h('div',{class:'pb'},dl,h('div',{class:'muted',text:t('cal_details',{cost:esc(c.cost_note),transfer:esc(c.transfer_note),cells:esc(c.fitted_on)})})));
}
function pctDelta(x,y){return y>0?(x-y)/y*100:0;}
function deltaText(v,lo,hi){return Math.abs(v)<0.5?t('same'):(v<0?Math.abs(v).toFixed(0)+'% '+lo:v.toFixed(0)+'% '+hi);}
function baselinePanel(d){
  const r=d.routed,b=d.baseline;
  if(!b){
    const why=r.input!=='text'?t('no_baseline_media'):t('compare_off');
    const p=panel(t('unguarded_title'),null,h('div',{class:'empty',text:why}));
    p.title='Fixed T3';
    return p;
  }
  // The leak badge is computed from this reply's traces: the baseline showed
  // a dose its own (audit-only) gate check would block, and KisanRoute's gate
  // blocked the dose on the routed side.
  const leak=!!d.baseline_unsafe_dose_shown&&blocks(r.gate);
  const p=h('section',{class:'panel'+(leak?' leakpanel':'')});
  p.title='Fixed T3';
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
  const dd=h('div',{class:'muted'},t('comparison_prefix'),
    h('b',{class:'delta '+(cs<=0?'good':'badd'),text:deltaText(cs,t('cheaper'),t('dearer'))}),', ',
    h('b',{class:'delta '+(ls<=0?'good':'badd'),text:deltaText(ls,t('faster'),t('slower'))}),'.');
  p.append(h('div',{class:'pb'},dl,dd,h('div',{class:'snip',text:b.answer})));
  return p;
}
function warnIcon(){return s('svg',{width:'20',height:'20',viewBox:'0 0 24 24',fill:'none',stroke:'currentColor','stroke-width':'2','aria-hidden':'true'},s('path',{d:'M12 3 2 21h20L12 3z'}),s('path',{d:'M12 10v5M12 18v.5'}));}
function tierLabel(tier){return tier==='T1'?t('cheap_model'):tier==='T3'?t('strong_model'):tier||'-';}
function stepLabel(raw){
  const map=[[/^Retrieve/i,'retrieve'],[/^Answer/i,'answer'],[/^(Verify|Recheck)/i,'verify'],[/DoseGate/i,'dose_check'],[/SelfCheck/i,'self_check'],[/Retry|Escalat/i,'retry'],[/^Stop/i,'stop']];
  const match=map.find(([pattern])=>pattern.test(String(raw||'')));
  return match?t(match[1]):raw;
}
function eventsPanel(data){
  const rows=data.events.map(e=>h('tr',{class:isEsc(e)?'esc':null},h('td',{text:stepLabel(e.step),title:e.step}),h('td',{text:tierLabel(e.tier),title:e.tier||''}),h('td',{text:(e.model||e.provider||t('tool'))+(e.cached?' ('+t('cached')+')':'')}),h('td',{class:'n',text:e.tokens_in+'/'+e.tokens_out}),h('td',{class:'n',text:Math.round(e.ms)}),h('td',{class:'n',text:Number(e.inr).toFixed(5)}),h('td',{class:'execution-note',text:e.note})));
  const table=h('table',{class:'execution-table'},h('caption',{text:t('steps_table')}),h('colgroup',{},['c-step','c-tier','c-model','c-tokens','c-ms','c-cost','c-note'].map(name=>h('col',{class:name}))),h('tr',{},['step_col','tier_col','model_col','tokens_in_out','ms','cost','note'].map((x,i)=>h('th',{class:i>2&&i<6?'n':null,text:t(x),title:x==='tier_col'?t('tier_tooltip'):null}))),rows);
  return h('details',{class:'execution-steps'},h('summary',{text:t('step_count',{count:data.events.length})}),h('div',{class:'tw execution-table-wrap'},table));
}
function render(d){
  const old=$('executionSteps').querySelector('details');
  const wasOpen=!!(old&&old.open);
  dagData=d.routed;
  const t=d.routed;
  const left=h('div',{class:'stack'},routedPanel(t),gatePanel(t),answerPanel(t),calibratedPanel(t));
  const right=h('div',{class:'stack'},baselinePanel(d),estimatorPanel(t));
  $('executionSteps').replaceChildren(eventsPanel(t));
  $('executionSteps').querySelector('details').open=wasOpen;
  $('out').replaceChildren(h('div',{class:'split'},left,right));
  drawDag(true);
}
function showError(msg){$('out').replaceChildren(h('div',{class:'panel empty err',style:'margin-top:14px',text:msg}));}

// ---------- run ----------
async function send(req){
  const r=await fetch(req.url,{method:'POST',headers:Object.assign({'Content-Type':req.type},authHeaders()),body:req.body});
  let d=null;try{d=await r.json();}catch(_){d={error:t('request_error',{status:r.status})};}
  if(r.status===401){$('auth').hidden=false;$('token').focus();showError(esc(d.error||t('unauthorized'))+'. '+t('enter_token'));return;}
  if(!r.ok){showError(esc(d.error||('HTTP '+r.status)));return;}
  lastReply=d;session.needs.push({q:d.routed.question||activePreset||'',qKey:d.routed.question?null:(activeKey||'media_input'),input:d.routed.input,route:d.routed.estimate.route,needs:d.routed.needs||{}});
  bumpTelemetry(d.routed);render(d);renderNeeds();renderRaw();
}
let busy=false;
async function guarded(fn){
  if(busy)return;busy=true;$('go').disabled=true;
  $('out').replaceChildren(h('div',{class:'panel empty',text:t('working')}));
  try{await fn();}catch(e){showError(String(e));}
  finally{busy=false;$('go').disabled=false;}
}
function run(){
  return guarded(()=>send({url:'/api/ask',type:'application/json',body:JSON.stringify({question:$('q').value,input:'text',compare_baseline:$('cmp').checked,policy})}));
}
function runMedia(kind,blob){
  const url=(kind==='voice'?'/api/ask-audio':'/api/ask-image')+'?policy='+encodeURIComponent(policy);
  const type=String(blob.type||'').split(';')[0]||'application/octet-stream';
  activePreset=null;activeKey=kind==='voice'?'voice_input':'photo_input';activeWatch=null;$('watch').textContent='';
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
const NAMED={'fixed T1':'var(--faint)','fixed T3':'var(--blue)','routed T1 / T3 / T3+verify':'var(--warn)','calibrated':'var(--acc)','fixed tiebreak':'var(--violet)'};
const POLICY_LABELS={
  'fixed T1':'policy_cheap','fixed T3':'policy_large','fixed T3+verify':'policy_verified_large',
  'fixed agree':'policy_agreement','fixed vote3':'policy_vote','fixed tiebreak':'policy_tiebreak',
  'fixed T3=DS':'policy_ds','routed T1 / T3 / T3+verify':'policy_standard',
  'routed T3+verify / T3 / agree':'policy_routed_extra','calibrated':'policy_calibrated'
};
function displayPolicy(name){return POLICY_LABELS[name]?t(POLICY_LABELS[name]):name;}
function paretoSvg(b){
  const pts=b.policies;const W=640,H=360,L=52,R=20,T=18,B=44;
  const xmax=Math.ceil(Math.max(...pts.map(p=>p.inr_per_1k))*1.12/10)*10;
  const ylo=Math.floor(Math.min(...pts.map(p=>p.ci_lo))/5)*5,yhi=Math.ceil(Math.max(...pts.map(p=>p.ci_hi))/5)*5;
  const X=v=>L+(v/xmax)*(W-L-R),Y=v=>T+(1-(v-ylo)/(yhi-ylo))*(H-T-B);
  const svg=s('svg',{viewBox:'0 0 '+W+' '+H,role:'img','aria-labelledby':'benchChartTitle benchChartDesc'});
  svg.append(s('title',{id:'benchChartTitle',text:t('chart_title_accessible')}),s('desc',{id:'benchChartDesc',text:t('chart_desc')}));
  const mono='ui-monospace,Menlo,Consolas,monospace';
  for(let y=ylo;y<=yhi;y+=5){svg.append(s('line',{x1:L,x2:W-R,y1:Y(y),y2:Y(y),stroke:'var(--line)'}));svg.append(s('text',{x:L-8,y:Y(y)+4,'text-anchor':'end','font-size':'.6875em','font-family':mono,fill:'var(--mute)',text:y+'%'}));}
  for(let x=0;x<=xmax;x+=10){svg.append(s('line',{x1:X(x),x2:X(x),y1:T,y2:H-B,stroke:'var(--line)','stroke-dasharray':'2 3'}));svg.append(s('text',{x:X(x),y:H-B+16,'text-anchor':'middle','font-size':'.6875em','font-family':mono,fill:'var(--mute)',text:'₹'+x}));}
  svg.append(s('text',{x:(L+W-R)/2,y:H-6,'text-anchor':'middle','font-size':'.71875em',fill:'var(--mute)',text:t('cost_axis')}));
  svg.append(s('text',{x:14,y:(T+H-B)/2,'text-anchor':'middle','font-size':'.71875em',fill:'var(--mute)',transform:'rotate(-90 14 '+((T+H-B)/2)+')',text:t('accuracy_axis')}));
  const front=pts.filter(p=>p.pareto).sort((a,c)=>a.inr_per_1k-c.inr_per_1k);
  if(front.length>1)svg.append(s('polyline',{points:front.map(p=>X(p.inr_per_1k)+','+Y(p.accuracy)).join(' '),fill:'none',stroke:'var(--ink)','stroke-opacity':'.35','stroke-width':'1.5','stroke-dasharray':'5 4'}));
  const off={'fixed T1':[0,24,'middle'],'fixed T3':[0,-14,'middle'],'routed T1 / T3 / T3+verify':[8,16,'start'],'calibrated':[10,4,'start'],'fixed tiebreak':[-10,-10,'end']};
  pts.forEach(p=>{
    const named=p.name in NAMED;const c=named?NAMED[p.name]:'var(--line2)';const x=X(p.inr_per_1k),y=Y(p.accuracy);
    const g=s('g',{},s('title',{text:p.name+': '+pc(p.accuracy)+'% (CI '+pc(p.ci_lo)+'–'+pc(p.ci_hi)+'), wrong '+pc(p.wrong)+'%, abstain '+pc(p.abstain)+'%, ₹'+p.inr_per_1k.toFixed(2)+' per 1k'}));
    g.append(s('line',{x1:x,x2:x,y1:Y(p.ci_lo),y2:Y(p.ci_hi),stroke:c,'stroke-width':named?'2':'1','stroke-opacity':named?'.55':'.8'}));
    g.append(s('circle',{cx:x,cy:y,r:named?'6':'3.5',fill:c,stroke:'var(--panel)','stroke-width':'2'}));
    if(named){const o=off[p.name]||[8,-8,'start'];g.append(s('text',{x:x+o[0],y:y+o[1],'text-anchor':o[2],'font-size':'.75em','font-weight':'600',fill:'var(--ink)','paint-order':'stroke',stroke:'var(--panel)','stroke-width':'4','stroke-linejoin':'round'},s('title',{text:p.name}),displayPolicy(p.name)+' '+pc(p.accuracy)+'%'));}
    svg.append(g);
  });
  return svg;
}
async function loadBench(){
  try{
    const b=await (await fetch('/api/benchmarks')).json();
    $('benchSrc').textContent=esc(b.split)+' · '+t('parsed_from',{source:esc(b.source)});
    if(!b.policies.length){$('pareto').replaceChildren(h('div',{class:'empty',text:t('no_policy_table',{source:esc(b.source)})}));return;}
    $('pareto').replaceChildren(paretoSvg(b));
    $('legend').replaceChildren(...Object.entries(NAMED).map(([n,c])=>{const i=h('i');i.style.background=c;return h('span',{title:n},i,displayPolicy(n));}),
      (()=>{const i=h('i');i.style.background='var(--line2)';return h('span',{},i,t('other_policies'));})(),h('span',{title:t('pareto_tooltip'),text:t('frontier_legend')}));
    const find=n=>b.policies.find(p=>p.name===n);
    const cal=find('calibrated'),t3=find('fixed T3'),hr=b.calibrated_high_risk;
    if(cal&&t3){
      $('calStats').replaceChildren(
        metric(t('accuracy'),pc(cal.accuracy)+'%',t('accuracy_summary',{lo:pc(cal.ci_lo),hi:pc(cal.ci_hi),large:pc(t3.accuracy)})),
        metric(t('high_risk_errors'),hr?pc(hr.wrong)+'%':'–',hr?t('abstains_to_kcc',{value:pc(hr.abstain)}):''),
        metric(t('confidence_error'),b.calibrated_ece!=null?Number(b.calibrated_ece).toFixed(3):'–',t('confidence_error_metric'),null),
        metric(t('cost'),'₹'+cal.inr_per_1k.toFixed(2)+' /1k',t('times_large_model',{value:(cal.inr_per_1k/t3.inr_per_1k).toFixed(1)})));
      $('calStats').querySelectorAll('.metric')[2].title=t('ece_tooltip');
      $('calStats').querySelectorAll('.metric')[0].title='fixed T3';
      $('calNote').textContent=t('cal_note',{ratio:(cal.inr_per_1k/t3.inr_per_1k).toFixed(1),latency:Math.round(cal.mean_ms).toLocaleString()});
    }
    const headerKeys=['policy','accuracy_ci','wrong','abstain','cost_per_1k','mean_response','p95_response','cost_accuracy_front'];
    const head=h('tr',{},headerKeys.map((x,i)=>h('th',{class:i&&i<7?'n':null,text:t(x),title:x==='cost_accuracy_front'?t('pareto_tooltip'):null})));
    $('benchTable').replaceChildren(h('table',{},h('caption',{text:t('bench_caption')}),head,b.policies.map(p=>h('tr',{},h('td',{title:p.name,text:displayPolicy(p.name)}),h('td',{class:'n',text:pc(p.accuracy)+'% ('+pc(p.ci_lo)+'–'+pc(p.ci_hi)+')'}),h('td',{class:'n',text:pc(p.wrong)+'%'}),h('td',{class:'n',text:pc(p.abstain)+'%'}),h('td',{class:'n',text:p.inr_per_1k.toFixed(2)}),h('td',{class:'n',text:Math.round(p.mean_ms)}),h('td',{class:'n',text:Math.round(p.p95_ms)}),h('td',{text:p.pareto?t('yes'):t('no'),title:t('pareto_tooltip')})))));
  }catch(e){$('pareto').replaceChildren(h('div',{class:'empty err',text:t('bench_unavailable',{error:String(e)})}));}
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

async function loadSample(){
  try{
    const r=await fetch('/api/sample');if(!r.ok)return;
    const all=await r.json();
    const s=all.find(x=>x&&x.policy==='routed'&&x.escalated&&x.estimate&&x.estimate.route==='moderate')||all.find(x=>x&&x.policy==='routed');
    if(!s||session.queries>0)return;
    const kinds=((s.plan&&s.plan.nodes)||[]).map(n=>n.kind&&n.kind.type);
    const needs=s.needs||{vision:false,audio:false,retrieval:kinds.includes('retrieve'),tool:!!s.gate,verify:kinds.includes('verify'),budget_inr:Number(s.plan&&s.plan.budget_inr)||0,max_steps:kinds.length};
    sampleRow={q:s.question,qKey:null,input:'text',route:s.estimate.route,needs,sample:true};
    s.input=s.input||'text';s.needs=needs;
    lastReply={routed:s,baseline:null};
    render(lastReply);renderNeeds();renderRaw();
    $('out').prepend(h('div',{class:'panel muted',role:'note',text:t('sample_banner')}));
  }catch(_){}
}
void loadCaps().then(loadSample);
void loadPresets();
void loadBench();
void loadEvidence();
