// The story sheet: reader markup, open/close, gestures, in-sheet ask/research.

function sheetFeedIds(){
  return [].slice.call(document.querySelectorAll('main .card')).map(function(c){
    return parseInt(c.getAttribute('data-id')||c.id.replace('story-',''),10);
  }).filter(function(n){return n>0;});
}
function attachSheetGestures(sh){
  if(sh.__gestures)return;sh.__gestures=1;
  var sx=0,sy=0,st=0,dragging=false,axis='';
  function resetDrag(){sh.style.transform='';sh.style.transition='';sh.classList.remove('dragging');}
  sh.addEventListener('touchstart',function(e){
    if(e.touches.length!==1)return;
    var t=e.touches[0];sx=t.clientX;sy=t.clientY;st=sh.scrollTop;dragging=false;axis='';
  },{passive:true});
  sh.addEventListener('touchmove',function(e){
    if(e.touches.length!==1)return;
    var t=e.touches[0];var dx=t.clientX-sx,dy=t.clientY-sy;
    if(!axis){if(Math.abs(dx)<8&&Math.abs(dy)<8)return;axis=Math.abs(dx)>Math.abs(dy)?'x':'y';}
    if(axis==='y'&&st<=0&&dy>0){
      if(e.cancelable)e.preventDefault();
      dragging=true;
      if(!matchMedia('(prefers-reduced-motion: reduce)').matches){
        sh.classList.add('dragging');sh.style.transform='translateY('+Math.min(dy*0.8,160)+'px)';
      }
    }
  },{passive:false});
  sh.addEventListener('touchend',function(e){
    var t=e.changedTouches&&e.changedTouches[0];if(!t)return;
    var dx=t.clientX-sx,dy=t.clientY-sy;
    if(dragging){resetDrag();if(dy>80){closeSheet(true);return;}}
    if(axis==='x'&&Math.abs(dx)>80&&Math.abs(dx)>Math.abs(dy)*1.5){
      var ids=sheetFeedIds();
      var cur=parseInt((history.state&&history.state.sheet)||'',10);
      var i=ids.indexOf(cur);
      if(i>=0){var n=i+(dx<0?1:-1);if(n>=0&&n<ids.length){openSheet(null,ids[n],null,true);}}
    }
    axis='';dragging=false;
  });
  sh.addEventListener('touchcancel',function(){resetDrag();axis='';dragging=false;});
  sh.addEventListener('click',function(e){if(e.target===sh)closeSheet(true);});
}
function readerHtml(d){
  var meta=[];
  if(d.published_ago)meta.push(esc(d.published_ago));
  if(d.revision>1||d.corrected)meta.push('revision '+d.revision);
  var badges=d.corrected?'<span class="badge">Corrected</span>':'';
  // T82: two voices. When the API ships a voices map, tag the publisher's
  // containers data-voice="source" and the generated ones "system".
  var dv=function(f){var v=d.voices&&d.voices[f];return v?' data-voice="'+v+'"':'';};
  var others=(d.others&&d.others.length)?'<section class="panel"><h2>Other sources</h2><ul class="others">'+
    d.others.map(function(o){
      return '<li><a href="/story/'+o.id+'" data-action="open-sheet" data-id="'+o.id+'">'+esc(o.title)+'</a>'+
        '<span class="src">'+esc(o.source)+' · revision '+o.revision+(o.corrected?' · corrected':'')+'</span></li>';
    }).join('')+'</ul></section>':'';
  var sugg=(d.suggested_questions&&d.suggested_questions.length)?d.suggested_questions.map(function(q){return '<button type="button" class="ghost" data-action="ask-suggested" data-q="'+esc(q)+'">'+esc(q)+'</button>';}).join(''):'';
  var why=(d.why?'<section class="panel"><h2>Ask about this story</h2><form data-action="ask-sheet" data-id="'+d.id+'" data-ask-stream="'+(d.ask_stream?'on':'off')+'">'+
    '<input id="sheet-q" aria-label="Question about this story" placeholder="What should I know?" required>'+sugg+'<button>Ask</button></form>'+
    '<div id="sheet-ans"'+dv('answer')+'></div></section><section class="panel"><h2>Go deeper</h2>'+
    '<button class="btn" data-action="research-sheet" data-id="'+d.id+'">Gather related evidence</button>'+
    '<div id="sheet-res"></div></section><section class="tool"><h2>Why this story?</h2><p>'+esc(d.why)+'</p></section>':'');
  return '<div class="bar"><a class="brand" href="/feed">Rainbow</a>'+
    '<button class="close" data-action="close-sheet">Close <span aria-hidden="true">✕</span></button></div>'+
    '<div class="reader" role="article"><p class="kicker"><span>'+esc(d.topic)+'</span></p><h1'+dv('title')+'>'+esc(d.title)+'</h1>'+
    (d.summary?'<p class="deck"'+dv('summary')+'>'+esc(d.summary)+'</p>':'')+
    '<div class="byline"><span class="src">'+esc(d.source)+'</span>'+(meta.length?'<span>'+meta.join(' · ')+'</span>':'')+badges+'</div>'+
    (d.notice||'')+(d.assets||'')+(d.gist_html||'')+(d.comparison_html||'')+(d.timeline||'')+
    '<div class="reader-body"'+dv('paragraphs')+'>'+blocks(d.paragraphs)+'</div>'+(d.figures||'')+(d.quotes_html||'')+(d.background_html||'')+
    others+
    '<div class="reader-actions">'+(isLinkableUrl(d.url)?'<a class="btn primary" href="'+esc(d.url)+'" target="_blank" rel="noopener">Open original <span aria-hidden="true">↗</span></a>':'')+
    '<button class="btn" data-action="save" data-id="'+d.id+'">Save</button>'+
    '<button class="btn" data-action="listen" data-id="'+d.id+'">Listen</button>'+
    '<a class="btn" href="/story/'+d.id+'">Full page</a></div>'+
    '<details class="panel tools" open><summary>Reader tools</summary><div class="feedback-row"><span class="fb-label">Was this useful?</span>'+
    '<button class="btn" data-action="feedback" data-id="'+d.id+'" data-kind="useful">More like this</button>'+
    '<button class="btn" data-action="feedback" data-id="'+d.id+'" data-kind="not-useful">Less like this</button></div>'+
    why+'</details></div>';
}
async function openSheet(e,id,el,replace){
  if(e)e.preventDefault();
  var had=document.getElementById('sheet');
  if(!had)__opener=el||document.activeElement;
  var r;
  try{r=await fetch('/api/story/'+id);if(!r.ok)throw 0;}
  catch(err){location.href='/story/'+id;return false;}
  var d=await r.json();
  var sh=document.getElementById('sheet');
  if(!sh){sh=document.createElement('div');sh.id='sheet';document.body.appendChild(sh);attachSheetGestures(sh);}
  sh.setAttribute('role','dialog');sh.setAttribute('aria-modal','true');sh.setAttribute('aria-label',d.title);
  sh.innerHTML=readerHtml(d);
  document.body.style.overflow='hidden';
  if(had||replace)history.replaceState({sheet:id},'','/story/'+id);
  else history.pushState({sheet:id},'','/story/'+id);
  postJson('/api/read',{story_id:id}).catch(function(){});
  var c=sh.querySelector('.close');if(c)c.focus();
  sh.scrollTop=0;
  return false;
}
function closeSheet(viaHistory){
  var sh=document.getElementById('sheet');if(!sh)return;
  rbAbortAsk();rbAbortRes();
  sh.remove();document.body.style.overflow='';
  if(viaHistory&&history.state&&history.state.sheet){history.back();}
  restoreOpener();
}
window.addEventListener('popstate',function(){
  rbAbortAsk();rbAbortRes();
  var sh=document.getElementById('sheet');if(sh){sh.remove();document.body.style.overflow='';}
  restoreOpener();
});
function askSheet(e,id){
  e.preventDefault();
  var form=e.target.closest('form');
  var q=document.getElementById('sheet-q');var a=document.getElementById('sheet-ans');
  // T87: the sheet marks its form when feature.ask_stream is on.
  if(form&&form.getAttribute('data-ask-stream')==='on'){askStreamPost(id,q.value,a);return false;}
  rbAbortAsk();
  rbAskAc=new AbortController();
  fetch('/api/ask',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({story_id:id,question:q.value}),signal:rbAskAc.signal})
    .then(function(r){return r.json();})
    .then(function(d){
      if(!d.answer){a.textContent=d.error||'Could not ask right now.';return;}
      a.textContent=d.answer+(d.citations&&d.citations.length?'\n\nSources: '+
        d.citations.map(function(c){return c.title||c.url||'';}).join('; '):'');
    })
    .catch(function(e){if(!rbAborted(e))a.textContent='Could not ask right now.';});
  return false;
}
async function researchSheet(id){
  var el=document.getElementById('sheet-res');
  rbAbortRes();
  rbResAc=new AbortController();
  el.textContent='Gathering related evidence…';
  try{
    var pr=await fetch('/api/research',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({story_id:id}),signal:rbResAc.signal});
    if(!pr.ok){var pd=await pr.json().catch(function(){return{};});el.textContent=pd.error||'Could not start research.';return;}
    for(var i=0;i<25;i++){
      await new Promise(function(ok){setTimeout(ok,1000);});
      var r=await fetch('/api/research/'+id,{signal:rbResAc.signal});
      var d=await r.json();
      if(d.status==='done'){el.textContent=d.answer;return;}
      if(d.status==='none'){el.textContent='No research result for this story.';return;}
    }
    el.textContent='Still researching; check back shortly.';
  }catch(e){if(!rbAborted(e))el.textContent='Could not start research.';}
}