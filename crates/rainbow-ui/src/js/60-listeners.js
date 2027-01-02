// Global event delegation: keyboard shortcuts, clicks, form submits, file pickers.

document.addEventListener('keydown',function(e){
  var t=e.target;
  var help=document.getElementById('sheet-help'),sh=document.getElementById('sheet'),modal=help||sh;
  if(e.key==='Tab'&&modal){trapFocus(e,modal);return;}
  if(e.key==='Escape'&&help){e.preventDefault();closeHelp();return;}
  if(e.key==='Escape'&&sh){e.preventDefault();closeSheet(true);return;}if(sh||help)return;
  if(t&&(t.tagName==='INPUT'||t.tagName==='SELECT'||t.tagName==='TEXTAREA'))return;
  if(e.metaKey||e.ctrlKey||e.altKey)return;
  var cards=[].slice.call(document.querySelectorAll('.card'));
  var cur=cards.findIndex(function(c){return c.contains(document.activeElement);});
  if(e.key==='j'||e.key==='k'){
    e.preventDefault();
    var n=e.key==='j'?Math.min(cards.length-1,cur+1):Math.max(0,cur-1);
    cards.forEach(function(c){c.classList.remove('selected');});
    if(cards[n]){cards[n].classList.add('selected');var a=cards[n].querySelector('h2 a');if(a)a.focus();}
  }else if(e.key==='s'&&cur>=0){
    save(parseInt(cards[cur].id.replace('story-',''),10),cards[cur].querySelector('button'));
  }else if(e.key==='l'&&cur>=0){
    speakStory(parseInt(cards[cur].id.replace('story-',''),10));
  }else if(e.key==='x'&&cur>=0){
    hideStory(parseInt(cards[cur].id.replace('story-',''),10),cards[cur].querySelector('button'));
  }else if(e.key==='a'){
    var q=document.getElementById('q');if(q){e.preventDefault();q.focus();}
  }else if(e.key==='/'){
    e.preventDefault();location.href='/search';
  }else if(e.key==='?'){
    e.preventDefault();
    if(help){closeHelp();return;}
    __helpOpener=document.activeElement;
    var d=document.createElement('div');d.id='sheet-help';
    d.innerHTML='<div class="box" role="dialog" aria-modal="true" aria-label="Keyboard shortcuts"><h2>Keyboard</h2>'+
      '<p><strong>j / k</strong> move between stories<br><strong>Enter</strong> open<br><strong>Esc</strong> close<br>'+
      '<strong>s</strong> save<br><strong>l</strong> listen<br><strong>x</strong> mark as read<br><strong>a</strong> ask about this story<br>'+
      '<strong>/</strong> search<br><strong>?</strong> this help</p>'+
      '<button data-action="close-help">Close</button></div>';
    d.addEventListener('click',function(ev){if(ev.target===d)closeHelp();});
    document.body.appendChild(d);d.querySelector('button').focus();
  }
});
document.addEventListener('click',function(ev){
  var el=ev.target.closest('[data-action]');if(!el)return;
  var a=el.getAttribute('data-action');var id=parseInt(el.getAttribute('data-id')||'',10);
  if(a==='open-sheet'){ev.preventDefault();openSheet(ev,id,el);}
  else if(a==='open-story'){if(!ev.target.closest('a'))location.href='/story/'+id;}
  else if(a==='save'){save(id,el);} else if(a==='unsave'){unsave(id,el);}
  else if(a==='listen'||a==='story-listen'){speakStory(id);}
  else if(a==='listen-jump'){jumpListen(id,parseInt(el.getAttribute('data-idx')||'0',10));}
  else if(a==='listen-stop'){stopListening();}
  else if(a==='feedback'){feedback(id,el.getAttribute('data-kind'),el);}
  else if(a==='topic-weight'){topicWeight(el.getAttribute('data-topic'),parseInt(el.getAttribute('data-delta'),10));}
  else if(a==='hide'){hideStory(id,el);}
  else if(a==='toggle-source'){toggleSource(id);} else if(a==='delete-source'){deleteSource(id);}
  else if(a==='retry-source'){retrySource(id);}
  else if(a==='discover-feeds'){discoverFeeds(el);}
  else if(a==='use-discovered'){
    document.getElementById('src-url').value=el.getAttribute('data-url')||'';
    var t=el.getAttribute('data-title')||'';
    var name=document.getElementById('src-name');
    if(t&&!name.value)name.value=t;
    toast('Feed URL filled in');
  }
  else if(a==='remove-preference'){removePreference(el.getAttribute('data-topic'));}
  else if(a==='reset-learning'){resetLearning();}
  else if(a==='reset-reading'){resetReading();}
  else if(a==='undo-diary'){undoDiary(id);}
  else if(a==='research'){researchPage();}
  else if(a==='research-sheet'){researchSheet(id);}
  else if(a==='ask-suggested'){askSuggested(el);}
  else if(a==='close-sheet'){closeSheet(true);}
  else if(a==='close-help'){closeHelp();}
});
document.addEventListener('submit',function(ev){
  var f=ev.target.closest('form[data-action]');if(!f)return;ev.preventDefault();
  var a=f.getAttribute('data-action');
  if(a==='add-source'){addSource(ev);} else if(a==='add-preference'){addPreference(ev);}
  else if(a==='add-pack'){addPacks(f);}
  else if(a==='pair'){pairDevice(ev);} else if(a==='ask'){askPage(f);}
  else if(a==='ask-sheet'){askSheet(ev,parseInt(f.getAttribute('data-id'),10));}
});
document.addEventListener('change',function(ev){
  var el=ev.target.closest('[data-action="import-opml"]');if(el)importOpml(el);
});