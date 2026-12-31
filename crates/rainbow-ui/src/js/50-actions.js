// One-shot actions behind data-action buttons and form submits.

async function feedback(id,kind,btn){
  if(await postJson('/api/feedback',{story_id:id,kind:kind})){
    toast('Thanks, noted');
    if(btn){btn.textContent='Noted';btn.disabled=true;}
  }else toast('Could not send feedback');
}
async function topicWeight(topic,delta){
  if(await postJson('/api/topic/adjust',{topic:topic,delta:delta}))toast('Topic weight updated');
  else toast('Could not update weight');
}
async function undoDiary(id){
  if(await postJson('/api/diary/undo',{id:id}))location.reload();else toast('Nothing to undo');
}
async function resetLearning(){
  if(!confirm('Reset learned feedback state? Explicit topic weights stay.'))return;
  if(await postJson('/api/learning/reset',{})){toast('Learned state reset');location.reload();}else toast('Could not reset');
}
async function resetReading(){
  if(!confirm('Clear reading history? Stories you opened will appear in fresh heads again.'))return;
  if(await postJson('/api/reading/reset',{})){toast('Reading history cleared');location.href='/feed';}else toast('Could not reset');
}
async function catchupSeen(btn){
  var ids=(btn.getAttribute('data-ids')||'').split(',').map(function(s){return parseInt(s,10);}).filter(function(n){return n>0;});
  if(!ids.length)return;
  if(await postJson('/api/seen',{ids:ids})){
    var sec=btn.closest('.catchup');if(sec)sec.remove();toast('Marked as seen');
  }else toast('Could not mark as seen');
}
async function pairDevice(e){
  e.preventDefault();
  var r=await fetch('/api/pair',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({code:document.getElementById('pair-code').value.trim()})});
  var el=document.getElementById('pair-ans');
  if(r.ok){el.textContent='Paired. This browser can load media on the LAN for 30 days.';toast('Paired');}
  else{el.textContent='That code is expired or revoked. Generate a new one with: rainbow pair phone';}
}
async function addSource(e){
  e.preventDefault();
  try{
    var r=await fetch('/api/sources/add',{method:'POST',headers:{'Content-Type':'application/json'},
      body:JSON.stringify({name:document.getElementById('src-name').value,url:document.getElementById('src-url').value,topic:document.getElementById('src-topic').value})});
    var d=await r.json().catch(function(){return {};});
    if(!r.ok){toast(d.error||'Could not add source');return false;}
    location.reload();return false;
  }catch(err){toast('Could not add source');return false;}
}
async function toggleSource(id){if(await postJson('/api/sources/toggle',{id:id}))location.reload();else toast('Could not update');}
// G30: mark as read without opening; the card leaves the page now and the
// story leaves the fresh head like an opened one.
async function hideStory(id,el){
  if(await postJson('/api/read',{story_id:id})){
    var card=el&&el.closest?el.closest('.card'):null;
    if(card)card.remove();
    toast('Marked as read');
  }else toast('Could not mark as read');
}
// G26: first-run welcome: add the checked topic packs, then reload (the
// welcome panel disappears once the store has sources).
async function addPacks(form){
  var packs=[].slice.call(form.querySelectorAll('input[name="pack"]:checked')).map(function(c){return c.value;});
  if(!packs.length){toast('Pick at least one topic');return;}
  var r=await fetch('/api/sources/pack',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({packs:packs})}).catch(function(){return null;});
  if(!r||!r.ok){toast('Could not add those packs');return;}
  var d=await r.json().catch(function(){return {};});
  toast(d.added?d.added+' sources added':'Nothing new to add');
  location.reload();
}
// G25: suggest feeds a site declares; fills the form, never subscribes.
async function discoverFeeds(btn){
  var url=document.getElementById('src-url').value.trim();
  if(!url){toast('Enter a site URL first');return;}
  btn.disabled=true;btn.textContent='Looking…';
  var out=document.getElementById('discover-out');
  try{
    var r=await fetch('/api/sources/discover',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({url:url})});
    var d=await r.json().catch(function(){return {};});
    if(!r.ok){out.innerHTML='';toast(d.error||'Could not look for feeds');return;}
    if(!d.feeds||!d.feeds.length){out.innerHTML='<p class="note">No feed links found on that page.</p>';return;}
    out.innerHTML=d.feeds.map(function(f){
      return '<button type="button" class="btn ghost" data-action="use-discovered" data-url="'+esc(f.url)+'" data-title="'+esc(f.title||'')+'">'+esc(f.title||f.url)+' <span class="src-url">'+esc(f.url)+'</span></button>';
    }).join(' ');
  }catch(e){out.innerHTML='';toast('Could not look for feeds');}
  finally{btn.disabled=false;btn.textContent='Find feeds';}
}
async function retrySource(id){
  if(await postJson('/api/sources/retry',{id:id})){toast('Will retry on the next check');location.reload();}
  else toast('Could not retry');
}
async function deleteSource(id){
  if(!confirm('Remove this source? Stories already stored stay.'))return;
  if(await postJson('/api/sources/delete',{id:id}))location.reload();else toast('Could not remove');
}
async function importOpml(input){
  var f=input.files&&input.files[0];if(!f)return;
  var text=await f.text();
  try{
    var r=await fetch('/api/sources/import',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({opml:text})});
    var d=await r.json().catch(function(){return {};});
    if(!r.ok){toast(d.error||'Could not import');}
    else if(!d.added&&(!d.rejected||!d.rejected.length)){toast('No new sources found in that file');}
    else{
      var msg='Imported '+d.added+' source(s)';
      var rej=d.rejected||[];
      if(rej.length){msg+='; '+rej.length+' rejected ('+rej.slice(0,3).join('; ')+(rej.length>3?' …':'')+')';}
      if(d.capped){msg+='; import capped at 500, re-run for the rest';}
      toast(msg);location.reload();
    }
  }catch(err){toast('Could not import');}
  input.value='';
}
async function addPreference(e){
  e.preventDefault();
  var ok=await postJson('/api/prefer',{topic:document.getElementById('pref-topic').value.trim(),weight:parseInt(document.getElementById('pref-weight').value,10)});
  if(ok)location.reload();else toast('Could not save');
  return false;
}
async function removePreference(topic){
  if(await postJson('/api/preference/remove',{topic:topic}))location.reload();else toast('Could not remove');
}
// T87: streamed Ask. Reads /api/ask/stream with a ReadableStream and
// appends each delta with textContent (never innerHTML, so the stream can
// only ever add plain text). Aborting the controller closes the stream.
function askStreamPost(id,q,a){
  rbAbortAsk();
  rbAskAc=new AbortController();
  fetch('/api/ask/stream',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({story_id:id,question:q}),signal:rbAskAc.signal})
    .then(function(r){
      if(!r.ok||!r.body)throw new Error('stream not available');
      var reader=r.body.getReader();var dec=new TextDecoder();var buf='';
      function handle(line){
        var d;try{d=JSON.parse(line);}catch(e){return;}
        if(d.delta){a.textContent+=d.delta;}
        if(d.done&&d.citations&&d.citations.length){
          a.textContent+='\n\nSources: '+
            d.citations.map(function(c){return c.title||c.url||'';}).join('; ');
        }
      }
      function pump(){
        return reader.read().then(function(res){
          if(res.done)return;
          buf+=dec.decode(res.value,{stream:true});
          var parts=buf.split('\n\n');buf=parts.pop();
          parts.forEach(function(evt){
            evt.split('\n').forEach(function(l){
              if(l.indexOf('data:')===0)handle(l.slice(5).trim());
            });
          });
          return pump();
        });
      }
      return pump();
    })
    .catch(function(e){if(!rbAborted(e))a.textContent='Could not ask right now.';});
}
function askPage(form){
  var id=storyIdFromPath();if(!id)return;
  var q=form.querySelector('#q');var a=document.getElementById('ans');
  // T87: the server marks the form when feature.ask_stream is on; then
  // the answer streams token by token instead of arriving in one JSON.
  if(form.getAttribute('data-ask-stream')==='on'){askStreamPost(id,q.value,a);return;}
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
}
// T86: a suggested question fills the nearest ask form's input and
// submits it, so it goes through the exact same validated path as typing
// the question by hand (page form or sheet form).
function askSuggested(el){
  var q=el.getAttribute('data-q')||'';
  var form=el.closest('form[data-action]');if(!form)return;
  var input=form.querySelector('input');if(!input)return;
  input.value=q;
  if(form.requestSubmit)form.requestSubmit();
}
async function researchPage(){
  var id=storyIdFromPath();if(!id)return;
  var el=document.getElementById('res');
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