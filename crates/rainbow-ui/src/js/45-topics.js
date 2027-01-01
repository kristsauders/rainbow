// C03: client-side topic filter for the cloud /topics page. The selection
// lives only in localStorage["rainbow-topics"]: it is never sent to the
// server and no cookie is involved, so the server HTML stays byte-identical
// for every visitor in the window. Without JS every story stays visible
// (the page is server-rendered; each card also links to its topic feed),
// so this module is pure enhancement. The chip region is pre-rendered by
// the server, so updating it never shifts the page, and the native
// checkboxes and buttons keep the whole control keyboard accessible.

var RB_TOPIC_KEY='rainbow-topics';

// Pure core, unit-tested against a fake DOM in scripts/topics_filter_check.mjs.
function rbTopicParse(raw){
  if(!raw)return [];
  var v;
  try{v=JSON.parse(raw);}catch(e){return [];}
  if(!Array.isArray(v))return [];
  var out=[];
  for(var i=0;i<v.length;i++){
    if(typeof v[i]==='string'&&v[i]&&out.indexOf(v[i])===-1)out.push(v[i]);
  }
  return out;
}
function rbTopicSave(selected){
  if(selected&&selected.length)localStorage.setItem(RB_TOPIC_KEY,JSON.stringify(selected));
  else localStorage.removeItem(RB_TOPIC_KEY);
}
function rbTopicVisible(topic,selected){
  return !selected||!selected.length||selected.indexOf(topic)!==-1;
}
function rbTopicChipText(selected){
  if(!selected||!selected.length)return 'Showing all stories';
  return 'Showing: '+selected.join(', ');
}

// Wiring: runs only where the cloud /topics picker exists. Every other
// page, and the local build's topics page, has no such element, so this
// is a no-op there and local behaviour is unchanged.
var rbTopicPicker=document.getElementById('topic-picker');
if(rbTopicPicker){
  var rbTopicBoxes=[].slice.call(rbTopicPicker.querySelectorAll('input[type="checkbox"]'));
  var rbTopicCards=[].slice.call(document.querySelectorAll('main .card[data-topic]'));
  var rbTopicLabel=document.getElementById('topic-chip-label');
  var rbTopicEdit=document.getElementById('topic-edit');
  var rbTopicShowAll=document.getElementById('topic-show-all');
  function rbTopicSelected(){
    var sel=[];
    rbTopicBoxes.forEach(function(b){if(b.checked)sel.push(b.value);});
    return sel;
  }
  function rbTopicRender(){
    var sel=rbTopicSelected();
    rbTopicCards.forEach(function(c){c.hidden=!rbTopicVisible(c.getAttribute('data-topic'),sel);});
    if(rbTopicLabel)rbTopicLabel.textContent=rbTopicChipText(sel);
    if(rbTopicEdit)rbTopicEdit.disabled=!sel.length;
    if(rbTopicShowAll)rbTopicShowAll.disabled=!sel.length;
  }
  rbTopicBoxes.forEach(function(b){
    b.addEventListener('change',function(){rbTopicSave(rbTopicSelected());rbTopicRender();});
  });
  if(rbTopicShowAll)rbTopicShowAll.addEventListener('click',function(){
    rbTopicBoxes.forEach(function(b){b.checked=false;});
    rbTopicSave([]);
    rbTopicRender();
  });
  if(rbTopicEdit)rbTopicEdit.addEventListener('click',function(){
    if(rbTopicBoxes[0])rbTopicBoxes[0].focus();
  });
  // Restore the stored selection; topics that no longer have a picker row
  // (no stories left in them) are dropped, so storage matches the picker.
  var stored=rbTopicParse(localStorage.getItem(RB_TOPIC_KEY));
  var have=Object.create(null);
  rbTopicBoxes.forEach(function(b){have[b.value]=1;});
  var kept=stored.filter(function(t){return have[t];});
  rbTopicBoxes.forEach(function(b){b.checked=kept.indexOf(b.value)!==-1;});
  if(kept.length!==stored.length)rbTopicSave(kept);
  rbTopicRender();
}