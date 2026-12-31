(function(){
var lay=document.getElementById('layout'),thm=document.getElementById('theme');
if(lay){lay.value=document.documentElement.dataset.layout||'reading';lay.addEventListener('change',function(){var v=lay.value;localStorage.setItem('rainbow-layout',v);document.documentElement.dataset.layout=v;var u=new URL(location.href);u.searchParams.set('layout',v);history.replaceState(null,'',u.toString());});}
if(thm){thm.value=localStorage.getItem('rainbow-theme')||(window.__rbConfig&&window.__rbConfig.theme)||'system';thm.addEventListener('change',function(){var t=thm.value;localStorage.setItem('rainbow-theme',t);document.documentElement.dataset.theme=(t==='dark'||(t==='system'&&matchMedia('(prefers-color-scheme: dark)').matches))?'dark':'light';});}
if(location.hash){var el=document.getElementById(location.hash.slice(1));if(el){el.setAttribute('tabindex','-1');el.focus();}}
matchMedia('(prefers-color-scheme: dark)').addEventListener('change',function(){if((localStorage.getItem('rainbow-theme')||'system')==='system')document.documentElement.dataset.theme=matchMedia('(prefers-color-scheme: dark)').matches?'dark':'light';});
function esc(s){return String(s==null?'':s).replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;').replace(/"/g,'&quot;').replace(/'/g,'&#39;');}
function toast(msg){var t=document.getElementById('toast');if(!t){t=document.createElement('div');t.id='toast';t.setAttribute('role','status');document.body.appendChild(t);}t.textContent=msg;t.classList.add('show');clearTimeout(t.__t);t.__t=setTimeout(function(){t.classList.remove('show');},1600);}
async function save(id,btn){try{var r=await fetch('/api/save',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({story_id:id})});if(!r.ok)throw 0;toast('Saved');if(btn){btn.textContent='Saved';btn.disabled=true;}}catch(e){toast('Could not save');}};
async function unsave(id,btn){try{var r=await fetch('/api/unsave',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({story_id:id})});if(!r.ok)throw 0;toast('Removed');var c=document.getElementById('story-'+id);if(c&&location.pathname==='/saved'){c.remove();var n=document.querySelectorAll('.card').length;var sc=document.getElementById('saved-count');if(sc)sc.textContent=n;if(!n){var main=document.querySelector('main');if(main){var p=document.createElement('p');p.className='empty';p.innerHTML='Nothing saved yet. Open a story and press Save, or press <kbd>s</kbd> on a card.';main.appendChild(p);}}}else if(btn){btn.textContent='Save';btn.disabled=false;}}catch(e){toast('Could not remove');}}
var __speakState={},__speakSeq=0;
function hideListenPanel(){var p=document.getElementById('listen-panel');if(p)p.remove();}
function renderListenPanel(id,st){var p=document.getElementById('listen-panel');if(!p){p=document.createElement('aside');p.id='listen-panel';p.setAttribute('role','region');p.setAttribute('aria-label','Listening');document.body.appendChild(p);}var items=st.segs.map(function(seg,i){return '<button class="listen-seg'+(i===st.idx?' current':'')+'" data-action="listen-jump" data-id="'+id+'" data-idx="'+i+'"'+(i===st.idx?' aria-current="true"':'')+'>'+esc(seg)+'</button>';}).join('');p.innerHTML='<div class="listen-bar"><strong>Listening</strong><button class="ghost" data-action="listen-stop">Stop</button></div><div class="listen-list">'+items+'</div>';var cur=p.querySelector('.listen-seg.current');if(cur&&cur.scrollIntoView)cur.scrollIntoView({block:'nearest'});}
function stopListening(){__speakSeq++;if('speechSynthesis' in window)speechSynthesis.cancel();Object.keys(__speakState).forEach(function(k){localStorage.setItem('rb-listen-'+k,__speakState[k].idx);});hideListenPanel();}
function speakSegment(id,st){var key='rb-listen-'+id;if(st.idx>=st.segs.length){localStorage.removeItem(key);delete __speakState[id];hideListenPanel();return;}var my=++__speakSeq;renderListenPanel(id,st);var u=new SpeechSynthesisUtterance(st.segs[st.idx]);u.onend=function(){if(my!==__speakSeq)return;st.idx++;localStorage.setItem(key,st.idx);if(st.idx<st.segs.length)speakSegment(id,st);else{localStorage.removeItem(key);delete __speakState[id];hideListenPanel();}};u.onerror=function(){if(my!==__speakSeq)return;stopListening();};speechSynthesis.speak(u);}
async function speakStory(id,jumpIdx){if(!('speechSynthesis' in window)){toast('Listening is not available in this browser');return;}var key='rb-listen-'+id;if(speechSynthesis.speaking){__speakSeq++;speechSynthesis.cancel();localStorage.setItem(key,__speakState[id]?__speakState[id].idx:0);hideListenPanel();return;}if(!__speakState[id]){var r=await fetch('/api/listen/'+id,{method:'POST',headers:{'Content-Type':'application/json'},body:'{}'});var d=await r.json();__speakState[id]={segs:d.segments,idx:(typeof jumpIdx==='number'?jumpIdx:parseInt(localStorage.getItem(key)||'0',10)||0)};}else if(typeof jumpIdx==='number'){__speakState[id].idx=jumpIdx;}var st=__speakState[id];if(st.idx>=st.segs.length){localStorage.removeItem(key);delete __speakState[id];hideListenPanel();return;}speakSegment(id,st);}
function jumpListen(id,idx){var st=__speakState[id];if(!st){speakStory(id,idx);return;}__speakSeq++;speechSynthesis.cancel();st.idx=idx;localStorage.setItem('rb-listen-'+id,idx);speakSegment(id,st);}
function linkify(t){return t.replace(/https?:\/\/[^\s]+/g,function(u){return '<a href="'+u+'">'+u+'</a>';});}
function blocks(paras){return (paras||[]).map(function(p){return p.indexOf('# ')===0?'<h2>'+esc(p.slice(2))+'</h2>':'<p>'+linkify(esc(p))+'</p>';}).join('');}
function readerHtml(d){var meta=[];if(d.published_ago)meta.push(esc(d.published_ago));if(d.revision>1||d.corrected)meta.push('revision '+d.revision);var badges=d.corrected?'<span class="badge">Corrected</span>':'';return '<div class="bar"><a class="brand" href="/feed">Rainbow</a><button class="close" data-action="close-sheet">Close <span aria-hidden="true">✕</span></button></div><div class="reader" role="article"><p class="kicker"><span>'+esc(d.topic)+'</span></p><h1>'+esc(d.title)+'</h1>'+(d.summary?'<p class="deck">'+esc(d.summary)+'</p>':'')+'<div class="byline"><span class="src">'+esc(d.source)+'</span>'+(meta.length?'<span>'+meta.join(' · ')+'</span>':'')+badges+'</div>'+(d.notice||'')+(d.assets||'')+(d.gist_html||'')+(d.comparison_html||'')+(d.timeline||'')+'<div class="reader-body">'+blocks(d.paragraphs)+'</div>'+(d.figures||'')+'<div class="feedback-row"><span class="fb-label">Was this useful?</span><button class="btn" data-action="feedback" data-id="'+d.id+'" data-kind="useful">More like this</button><button class="btn" data-action="feedback" data-id="'+d.id+'" data-kind="not-useful">Less like this</button></div><div class="reader-actions"><a class="btn primary" href="'+esc(d.url)+'" target="_blank" rel="noopener">Open original <span aria-hidden="true">↗</span></a><button class="btn" data-action="save" data-id="'+d.id+'">Save</button><button class="btn" data-action="listen" data-id="'+d.id+'">Listen</button><a class="btn" href="/story/'+d.id+'">Full page</a></div>'+(d.others&&d.others.length?'<section class="panel"><h2>Other sources</h2><ul class="others">'+d.others.map(function(o){return '<li><a href="/story/'+o.id+'" data-action="open-sheet" data-id="'+o.id+'">'+esc(o.title)+'</a><span class="src">'+esc(o.source)+' · revision '+o.revision+(o.corrected?' · corrected':'')+'</span></li>';}).join('')+'</ul></section>':'')+(d.why?'<section class="panel"><h2>Ask about this story</h2><form data-action="ask-sheet" data-id="'+d.id+'"><input id="sheet-q" aria-label="Question about this story" placeholder="What should I know?" required><button>Ask</button></form><div id="sheet-ans"></div></section><section class="panel"><h2>Go deeper</h2><button class="btn" data-action="research-sheet" data-id="'+d.id+'">Gather related evidence</button><div id="sheet-res"></div></section><details class="panel"><summary>Why this story?</summary><p>'+esc(d.why)+'</p></details>':'')+'</div>';}
var __opener=null,__helpOpener=null;
function restoreOpener(){if(__opener&&document.contains(__opener))__opener.focus();}
function focusables(root){return [].slice.call(root.querySelectorAll('a[href],button:not([disabled]),input,select,textarea,[tabindex]:not([tabindex="-1"])')).filter(function(x){return x.offsetParent!==null;});}
function trapFocus(e,root){var f=focusables(root);if(!f.length)return;var first=f[0],last=f[f.length-1];if(e.shiftKey&&(document.activeElement===first||!root.contains(document.activeElement))){e.preventDefault();last.focus();}else if(!e.shiftKey&&(document.activeElement===last||!root.contains(document.activeElement))){e.preventDefault();first.focus();}}
function closeHelp(){var h=document.getElementById('sheet-help');if(!h)return;h.remove();var o=__helpOpener;__helpOpener=null;if(o&&document.contains(o))o.focus();}
function sheetFeedIds(){return [].slice.call(document.querySelectorAll('main .card')).map(function(c){return parseInt(c.getAttribute('data-id')||c.id.replace('story-',''),10);}).filter(function(n){return n>0;});}
function attachSheetGestures(sh){
 if(sh.__gestures)return;sh.__gestures=1;
 var sx=0,sy=0,st=0,dragging=false,axis='';
 function resetDrag(){sh.style.transform='';sh.style.transition='';sh.classList.remove('dragging');}
 sh.addEventListener('touchstart',function(e){if(e.touches.length!==1)return;var t=e.touches[0];sx=t.clientX;sy=t.clientY;st=sh.scrollTop;dragging=false;axis='';},{passive:true});
 sh.addEventListener('touchmove',function(e){if(e.touches.length!==1)return;var t=e.touches[0];var dx=t.clientX-sx,dy=t.clientY-sy;if(!axis){if(Math.abs(dx)<8&&Math.abs(dy)<8)return;axis=Math.abs(dx)>Math.abs(dy)?'x':'y';}if(axis==='y'&&st<=0&&dy>0){if(e.cancelable)e.preventDefault();dragging=true;if(!matchMedia('(prefers-reduced-motion: reduce)').matches){sh.classList.add('dragging');sh.style.transform='translateY('+Math.min(dy*0.8,160)+'px)';}}},{passive:false});
 sh.addEventListener('touchend',function(e){var t=e.changedTouches&&e.changedTouches[0];if(!t)return;var dx=t.clientX-sx,dy=t.clientY-sy;if(dragging){resetDrag();if(dy>80){closeSheet(true);return;}}if(axis==='x'&&Math.abs(dx)>80&&Math.abs(dx)>Math.abs(dy)*1.5){var ids=sheetFeedIds();var cur=parseInt((history.state&&history.state.sheet)||'',10);var i=ids.indexOf(cur);if(i>=0){var n=i+(dx<0?1:-1);if(n>=0&&n<ids.length){openSheet(null,ids[n],null,true);}}}axis='';dragging=false;});
 sh.addEventListener('touchcancel',function(){resetDrag();axis='';dragging=false;});
 sh.addEventListener('click',function(e){if(e.target===sh)closeSheet(true);});
}
async function openSheet(e,id,el,replace){if(e)e.preventDefault();var had=document.getElementById('sheet');if(!had)__opener=el||document.activeElement;var r;try{r=await fetch('/api/story/'+id);if(!r.ok)throw 0;}catch(err){location.href='/story/'+id;return false;}var d=await r.json();var sh=document.getElementById('sheet');if(!sh){sh=document.createElement('div');sh.id='sheet';document.body.appendChild(sh);attachSheetGestures(sh);}sh.setAttribute('role','dialog');sh.setAttribute('aria-modal','true');sh.setAttribute('aria-label',d.title);sh.innerHTML=readerHtml(d);document.body.style.overflow='hidden';if(had||replace)history.replaceState({sheet:id},'','/story/'+id);else history.pushState({sheet:id},'','/story/'+id);postJson('/api/read',{story_id:id}).catch(function(){});var c=sh.querySelector('.close');if(c)c.focus();sh.scrollTop=0;return false;}
function closeSheet(viaHistory){var sh=document.getElementById('sheet');if(!sh)return;sh.remove();document.body.style.overflow='';if(viaHistory&&history.state&&history.state.sheet){history.back();}restoreOpener();}
window.addEventListener('popstate',function(){var sh=document.getElementById('sheet');if(sh){sh.remove();document.body.style.overflow='';}restoreOpener();});
async function postJson(url,body){var r=await fetch(url,{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(body)});return r.ok;}
function askSheet(e,id){e.preventDefault();var q=document.getElementById('sheet-q');var a=document.getElementById('sheet-ans');fetch('/api/ask',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({story_id:id,question:q.value})}).then(function(r){return r.json();}).then(function(d){a.textContent=d.answer+(d.citations&&d.citations.length?'\n\nSources: '+d.citations.map(function(c){return c.title||c.url||'';}).join('; '):'');}).catch(function(){a.textContent='Could not ask right now.';});return false;}
async function researchSheet(id){var el=document.getElementById('sheet-res');el.textContent='Gathering related evidence…';try{await fetch('/api/research',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({story_id:id})});for(var i=0;i<25;i++){await new Promise(function(ok){setTimeout(ok,1000);});var r=await fetch('/api/research/'+id);var d=await r.json();if(d.status==='done'){el.textContent=d.answer;return;}}el.textContent='Still researching; check back shortly.';}catch(e){el.textContent='Could not start research.';}}
async function feedback(id,kind,btn){if(await postJson('/api/feedback',{story_id:id,kind:kind})){toast('Thanks, noted');if(btn){btn.textContent='Noted';btn.disabled=true;}}else toast('Could not send feedback');}
async function topicWeight(topic,delta){if(await postJson('/api/topic/adjust',{topic:topic,delta:delta}))toast('Topic weight updated');else toast('Could not update weight');}
async function undoDiary(id){if(await postJson('/api/diary/undo',{id:id}))location.reload();else toast('Nothing to undo');}
async function resetLearning(){if(!confirm('Reset learned feedback state? Explicit topic weights stay.'))return;if(await postJson('/api/learning/reset',{})){toast('Learned state reset');location.reload();}else toast('Could not reset');}
async function resetReading(){if(!confirm('Clear reading history? Stories you opened will appear in fresh heads again.'))return;if(await postJson('/api/reading/reset',{})){toast('Reading history cleared');location.href='/feed';}else toast('Could not reset');}
async function catchupSeen(btn){var ids=(btn.getAttribute('data-ids')||'').split(',').map(function(s){return parseInt(s,10);}).filter(function(n){return n>0;});if(!ids.length)return;if(await postJson('/api/seen',{ids:ids})){var sec=btn.closest('.catchup');if(sec)sec.remove();toast('Marked as seen');}else toast('Could not mark as seen');}
async function pairDevice(e){e.preventDefault();var r=await fetch('/api/pair',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({code:document.getElementById('pair-code').value.trim()})});var el=document.getElementById('pair-ans');if(r.ok){el.textContent='Paired. This browser can load media on the LAN for 30 days.';toast('Paired');}else{el.textContent='That code is expired or revoked. Generate a new one with: rainbow pair phone';}}
async function addSource(e){e.preventDefault();try{var r=await fetch('/api/sources/add',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({name:document.getElementById('src-name').value,url:document.getElementById('src-url').value,topic:document.getElementById('src-topic').value})});var d=await r.json().catch(function(){return {};});if(!r.ok){toast(d.error||'Could not add source');return false;}location.reload();return false;}catch(err){toast('Could not add source');return false;}}
async function toggleSource(id){if(await postJson('/api/sources/toggle',{id:id}))location.reload();else toast('Could not update');}
async function deleteSource(id){if(!confirm('Remove this source? Stories already stored stay.'))return;if(await postJson('/api/sources/delete',{id:id}))location.reload();else toast('Could not remove');}
async function importOpml(input){var f=input.files&&input.files[0];if(!f)return;var text=await f.text();try{var r=await fetch('/api/sources/import',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({opml:text})});var d=await r.json().catch(function(){return {};});if(!r.ok){toast(d.error||'Could not import');}else if(!d.added&&(!d.rejected||!d.rejected.length)){toast('No new sources found in that file');}else{var msg='Imported '+d.added+' source(s)';var rej=d.rejected||[];if(rej.length){msg+='; '+rej.length+' rejected ('+rej.slice(0,3).join('; ')+(rej.length>3?' …':'')+')';}if(d.capped){msg+='; import capped at 500, re-run for the rest';}toast(msg);location.reload();}}catch(err){toast('Could not import');}input.value='';}
async function addPreference(e){e.preventDefault();var ok=await postJson('/api/prefer',{topic:document.getElementById('pref-topic').value.trim(),weight:parseInt(document.getElementById('pref-weight').value,10)});if(ok)location.reload();else toast('Could not save');return false;}
async function removePreference(topic){if(await postJson('/api/preference/remove',{topic:topic}))location.reload();else toast('Could not remove');}
function syncSaved(){if(location.pathname==='/saved')return;fetch('/api/saved').then(function(r){return r.ok?r.json():{ids:[]};}).then(function(d){(d.ids||[]).forEach(function(id){var c=document.getElementById('story-'+id);if(!c)return;var b=c.querySelector('button[data-action="save"]');if(b){b.textContent='Saved';b.disabled=true;}});}).catch(function(){});}
function initInfiniteFeed(){
 if(location.pathname!=='/'&&location.pathname!=='/feed')return;
 if(new URLSearchParams(location.search).get('topic'))return;
 var main=document.querySelector('main');if(!main)return;
 var pager=main.querySelector('.pager');if(!pager)return;
 var next=pager.querySelector('a.next');if(!next)return;
 var nextUrl=next.getAttribute('href');pager.remove();
 var loading=false,done=false,failures=0,retryBtn=null;
 var sentinel=document.createElement('div');sentinel.id='feed-sentinel';sentinel.setAttribute('aria-hidden','true');main.appendChild(sentinel);
 function cardKey(c){return c.getAttribute('data-id')||c.id.replace('story-','');}
 function showRetry(){
  if(retryBtn)return;
  retryBtn=document.createElement('button');retryBtn.type='button';retryBtn.className='btn ghost';retryBtn.textContent='Retry loading more';
  retryBtn.addEventListener('click',function(){if(retryBtn)retryBtn.remove();retryBtn=null;loadMore();});
  main.insertBefore(retryBtn,sentinel);
 }
 async function loadMore(){
  if(loading||done||!nextUrl)return;loading=true;
  try{
   var r=await fetch(nextUrl);if(!r.ok)throw 0;
   var html=await r.text();var doc=new DOMParser().parseFromString(html,'text/html');
   var cards=[].slice.call(doc.querySelectorAll('main .card'));
   if(!cards.length){done=true;loading=false;return;}
   var seen={};[].slice.call(main.querySelectorAll('.card')).forEach(function(c){seen[cardKey(c)]=1;});
   cards.forEach(function(c){var k=cardKey(c);if(seen[k])return;seen[k]=1;main.insertBefore(document.importNode(c,true),sentinel);});
   failures=0;if(retryBtn){retryBtn.remove();retryBtn=null;}
   syncSaved();observeSeenCards();
   var np=doc.querySelector('main .pager a.next');
   nextUrl=np?np.getAttribute('href'):null;if(!nextUrl)done=true;
  }catch(e){loading=false;failures++;if(failures<=2){setTimeout(loadMore,1500*failures);}else{toast('Could not load more stories');showRetry();}return;}
  loading=false;
 }
 // G17: expose the page loader so position restore can append pages until
 // the reader's saved story is present again, without navigating.
 window.__rbFeed={load:loadMore,isLoading:function(){return loading;},isDone:function(){return done;}};
 if('IntersectionObserver' in window){
  var io=new IntersectionObserver(function(entries){if(entries.some(function(x){return x.isIntersecting;}))loadMore();},{rootMargin:'600px'});
  io.observe(sentinel);
 }else{
  window.addEventListener('scroll',function(){if(window.innerHeight+window.scrollY>=document.documentElement.scrollHeight-800)loadMore();});
 }
}
var __seenObs=null,__seenSent={};
function observeSeenCards(){
 if(!('IntersectionObserver' in window))return;
 if(!__seenObs){
  __seenObs=new IntersectionObserver(function(entries){
   var ids=[],cards=[];
   entries.forEach(function(en){
    if(!en.isIntersecting)return;
    var card=en.target;var id=parseInt(card.getAttribute('data-id')||'',10);
    if(id&&!__seenSent[id]){__seenSent[id]=1;ids.push(id);cards.push(card);}
    __seenObs.unobserve(card);
   });
   if(ids.length)postJson('/api/seen',{ids:ids}).catch(function(){cards.forEach(function(card){var id=parseInt(card.getAttribute('data-id')||'',10);if(!id)return;delete __seenSent[id];card.__seenTries=(card.__seenTries||0)+1;if(card.__seenTries<=2&&document.contains(card)){card.__seenObserved=0;setTimeout(observeSeenCards,2000);}});});
  },{threshold:0.5});
 }
 [].slice.call(document.querySelectorAll('main .card')).forEach(function(c){if(!c.__seenObserved){c.__seenObserved=1;__seenObs.observe(c);}});
}
var __feedPosKey='rainbow-feed-pos';
function __feedOnFeed(){return (location.pathname==='/'||location.pathname==='/feed')&&!new URLSearchParams(location.search).get('topic');}
function firstVisibleCardId(){var cards=document.querySelectorAll('main .card');var vh=window.innerHeight||800;for(var i=0;i<cards.length;i++){var r=cards[i].getBoundingClientRect();if(r.bottom>56&&r.top<vh){return cards[i].getAttribute('data-id')||cards[i].id.replace('story-','');}}return null;}
var __feedPosT=0;
function saveFeedPos(){if(!__feedOnFeed())return;var id=firstVisibleCardId();if(id)sessionStorage.setItem(__feedPosKey,id);}
window.addEventListener('scroll',function(){var n=Date.now();if(n-__feedPosT<120)return;__feedPosT=n;saveFeedPos();},{passive:true});
// G17: reload restores position. The saved first-visible story is scrolled
// back into view; when it sits beyond page 1 the exposed loader appends
// pages (infinite scroll accounted for) until it is present, capped so a
// story that left the visit cannot spin forever.
async function restoreFeedPosition(){
 if(!__feedOnFeed())return;
 var pos=sessionStorage.getItem(__feedPosKey);if(!pos||!/^\d+$/.test(pos))return;
 function cardEl(){return document.querySelector('main .card[data-id="'+pos+'"]');}
 function scrollToIt(){var e=cardEl();if(e){e.scrollIntoView({block:'start'});return true;}return false;}
 if(scrollToIt())return;
 var feed=window.__rbFeed;
 for(var i=0;i<6;i++){
  if(!feed||feed.isDone())return;
  var w=0;while(feed.isLoading()&&w++<40){await new Promise(function(r){setTimeout(r,60);});}
  if(feed.isDone())return;
  await feed.load();
  await new Promise(function(r){setTimeout(r,60);});
  if(scrollToIt())return;
 }
}
syncSaved();
initInfiniteFeed();
observeSeenCards();
restoreFeedPosition();
var __pageStory=storyIdFromPath();if(__pageStory)postJson('/api/read',{story_id:__pageStory}).catch(function(){});
document.addEventListener('keydown',function(e){var t=e.target;var help=document.getElementById('sheet-help'),sh=document.getElementById('sheet'),modal=help||sh;if(e.key==='Tab'&&modal){trapFocus(e,modal);return;}if(e.key==='Escape'&&help){e.preventDefault();closeHelp();return;}if(e.key==='Escape'&&sh){e.preventDefault();closeSheet(true);return;}if(sh||help)return;if(t&&(t.tagName==='INPUT'||t.tagName==='SELECT'||t.tagName==='TEXTAREA'))return;if(e.metaKey||e.ctrlKey||e.altKey)return;var cards=[].slice.call(document.querySelectorAll('.card'));var cur=cards.findIndex(function(c){return c.contains(document.activeElement);});if(e.key==='j'||e.key==='k'){e.preventDefault();var n=e.key==='j'?Math.min(cards.length-1,cur+1):Math.max(0,cur-1);cards.forEach(function(c){c.classList.remove('selected');});if(cards[n]){cards[n].classList.add('selected');var a=cards[n].querySelector('h2 a');if(a)a.focus();}}else if(e.key==='s'&&cur>=0){save(parseInt(cards[cur].id.replace('story-',''),10),cards[cur].querySelector('button'));}else if(e.key==='l'&&cur>=0){speakStory(parseInt(cards[cur].id.replace('story-',''),10));}else if(e.key==='a'){var q=document.getElementById('q');if(q){e.preventDefault();q.focus();}}else if(e.key==='/'){e.preventDefault();location.href='/search';}else if(e.key==='?'){e.preventDefault();if(help){closeHelp();return;}__helpOpener=document.activeElement;var d=document.createElement('div');d.id='sheet-help';d.innerHTML='<div class="box" role="dialog" aria-modal="true" aria-label="Keyboard shortcuts"><h2>Keyboard</h2><p><strong>j / k</strong> move between stories<br><strong>Enter</strong> open<br><strong>Esc</strong> close<br><strong>s</strong> save<br><strong>l</strong> listen<br><strong>a</strong> ask about this story<br><strong>/</strong> search<br><strong>?</strong> this help</p><button data-action="close-help">Close</button></div>';d.addEventListener('click',function(ev){if(ev.target===d)closeHelp();});document.body.appendChild(d);d.querySelector('button').focus();}});
function storyIdFromPath(){var m=location.pathname.match(/^\/story\/(\d+)/);return m?parseInt(m[1],10):null;}
function askPage(form){var id=storyIdFromPath();if(!id)return;var q=form.querySelector('#q');var a=document.getElementById('ans');fetch('/api/ask',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({story_id:id,question:q.value})}).then(function(r){return r.json();}).then(function(d){a.textContent=d.answer+(d.citations&&d.citations.length?'\n\nSources: '+d.citations.map(function(c){return c.title||c.url||'';}).join('; '):'');}).catch(function(){a.textContent='Could not ask right now.';});}
async function researchPage(){var id=storyIdFromPath();if(!id)return;var el=document.getElementById('res');el.textContent='Gathering related evidence…';try{await fetch('/api/research',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({story_id:id})});for(var i=0;i<25;i++){await new Promise(function(ok){setTimeout(ok,1000);});var r=await fetch('/api/research/'+id);var d=await r.json();if(d.status==='done'){el.textContent=d.answer;return;}}el.textContent='Still researching; check back shortly.';}catch(e){el.textContent='Could not start research.';}}
document.addEventListener('click',function(ev){
  var el=ev.target.closest('[data-action]');if(!el)return;var a=el.getAttribute('data-action');var id=parseInt(el.getAttribute('data-id')||'',10);
  if(a==='open-sheet'){ev.preventDefault();openSheet(ev,id,el);}
  else if(a==='save'){save(id,el);} else if(a==='unsave'){unsave(id,el);}
  else if(a==='listen'||a==='story-listen'){speakStory(id);}
  else if(a==='listen-jump'){jumpListen(id,parseInt(el.getAttribute('data-idx')||'0',10));}
  else if(a==='listen-stop'){stopListening();}
  else if(a==='feedback'){feedback(id,el.getAttribute('data-kind'),el);}
  else if(a==='topic-weight'){topicWeight(el.getAttribute('data-topic'),parseInt(el.getAttribute('data-delta'),10));}
  else if(a==='toggle-source'){toggleSource(id);} else if(a==='delete-source'){deleteSource(id);}
  else if(a==='remove-preference'){removePreference(el.getAttribute('data-topic'));}
  else if(a==='reset-learning'){resetLearning();}
  else if(a==='reset-reading'){resetReading();}
  else if(a==='catchup-seen'){catchupSeen(el);}
  else if(a==='undo-diary'){undoDiary(id);}
  else if(a==='research'){researchPage();}
  else if(a==='research-sheet'){researchSheet(id);}
  else if(a==='close-sheet'){closeSheet(true);}
  else if(a==='close-help'){closeHelp();}
});
document.addEventListener('submit',function(ev){
  var f=ev.target.closest('form[data-action]');if(!f)return;ev.preventDefault();var a=f.getAttribute('data-action');
  if(a==='add-source'){addSource(ev);} else if(a==='add-preference'){addPreference(ev);}
  else if(a==='pair'){pairDevice(ev);} else if(a==='ask'){askPage(f);}
  else if(a==='ask-sheet'){askSheet(ev,parseInt(f.getAttribute('data-id'),10));}
});
document.addEventListener('change',function(ev){
  var el=ev.target.closest('[data-action="import-opml"]');if(el)importOpml(el);
});
})();
