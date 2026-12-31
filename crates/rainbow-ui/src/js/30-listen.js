// Read-aloud: speech synthesis with per-story resume position.

var __speakState={},__speakSeq=0;
function hideListenPanel(){var p=document.getElementById('listen-panel');if(p)p.remove();}
function renderListenPanel(id,st){
  var p=document.getElementById('listen-panel');
  if(!p){
    p=document.createElement('aside');p.id='listen-panel';
    p.setAttribute('role','region');p.setAttribute('aria-label','Listening');
    document.body.appendChild(p);
  }
  var items=st.segs.map(function(seg,i){
    return '<button class="listen-seg'+(i===st.idx?' current':'')+'" data-action="listen-jump" data-id="'+id+'" data-idx="'+i+'"'+
      (i===st.idx?' aria-current="true"':'')+'>'+esc(seg)+'</button>';
  }).join('');
  p.innerHTML='<div class="listen-bar"><strong>Listening</strong><button class="ghost" data-action="listen-stop">Stop</button></div>'+
    '<div class="listen-list">'+items+'</div>';
  var cur=p.querySelector('.listen-seg.current');
  if(cur&&cur.scrollIntoView)cur.scrollIntoView({block:'nearest'});
}
function stopListening(){
  __speakSeq++;
  if('speechSynthesis' in window)speechSynthesis.cancel();
  Object.keys(__speakState).forEach(function(k){localStorage.setItem('rb-listen-'+k,__speakState[k].idx);});
  hideListenPanel();
}
function speakSegment(id,st){
  var key='rb-listen-'+id;
  if(st.idx>=st.segs.length){localStorage.removeItem(key);delete __speakState[id];hideListenPanel();return;}
  var my=++__speakSeq;
  renderListenPanel(id,st);
  var u=new SpeechSynthesisUtterance(st.segs[st.idx]);
  u.onend=function(){
    if(my!==__speakSeq)return;
    st.idx++;
    localStorage.setItem(key,st.idx);
    if(st.idx<st.segs.length)speakSegment(id,st);
    else{localStorage.removeItem(key);delete __speakState[id];hideListenPanel();}
  };
  u.onerror=function(){if(my!==__speakSeq)return;stopListening();};
  speechSynthesis.speak(u);
}
async function speakStory(id,jumpIdx){
  if(!('speechSynthesis' in window)){toast('Listening is not available in this browser');return;}
  var key='rb-listen-'+id;
  if(speechSynthesis.speaking){
    __speakSeq++;speechSynthesis.cancel();
    localStorage.setItem(key,__speakState[id]?__speakState[id].idx:0);
    hideListenPanel();return;
  }
  if(!__speakState[id]){
    var r=await fetch('/api/listen/'+id,{method:'POST',headers:{'Content-Type':'application/json'},body:'{}'});
    var d=await r.json();
    __speakState[id]={segs:d.segments,idx:(typeof jumpIdx==='number'?jumpIdx:parseInt(localStorage.getItem(key)||'0',10)||0)};
  }else if(typeof jumpIdx==='number'){__speakState[id].idx=jumpIdx;}
  var st=__speakState[id];
  if(st.idx>=st.segs.length){localStorage.removeItem(key);delete __speakState[id];hideListenPanel();return;}
  speakSegment(id,st);
}
function jumpListen(id,idx){
  var st=__speakState[id];
  if(!st){speakStory(id,idx);return;}
  __speakSeq++;speechSynthesis.cancel();
  st.idx=idx;localStorage.setItem('rb-listen-'+id,idx);
  speakSegment(id,st);
}