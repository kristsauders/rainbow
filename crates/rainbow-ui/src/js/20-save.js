// Save/unsave toggles and keeping card save state in sync.

async function save(id,btn){
  try{
    var r=await fetch('/api/save',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({story_id:id})});
    if(!r.ok)throw 0;
    toast('Saved');
    if(btn){btn.textContent='Saved';btn.disabled=true;}
  }catch(e){toast('Could not save');}
};
async function unsave(id,btn){
  try{
    var r=await fetch('/api/unsave',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({story_id:id})});
    if(!r.ok)throw 0;
    toast('Removed');
    var c=document.getElementById('story-'+id);
    if(c&&location.pathname==='/saved'){
      c.remove();
      var n=document.querySelectorAll('.card').length;
      var sc=document.getElementById('saved-count');
      if(sc)sc.textContent=n;
      if(!n){
        var main=document.querySelector('main');
        if(main){
          var p=document.createElement('p');p.className='empty';
          p.innerHTML='Nothing saved yet. Open a story and press Save, or press <kbd>s</kbd> on a card.';
          main.appendChild(p);
        }
      }
    }else if(btn){btn.textContent='Save';btn.disabled=false;}
  }catch(e){toast('Could not remove');}
}
function syncSaved(){
  if(location.pathname==='/saved')return;
  // Self-gate like the topics module: only pages that render save buttons
  // (the local reader's feed, search and saved views) have anything to
  // sync. The cloud surface renders no save buttons and never calls the
  // local-only /api/saved endpoint.
  if(!document.querySelector('button[data-action="save"]'))return;
  fetch('/api/saved').then(function(r){return r.ok?r.json():{ids:[]};}).then(function(d){
    (d.ids||[]).forEach(function(id){
      var c=document.getElementById('story-'+id);if(!c)return;
      var b=c.querySelector('button[data-action="save"]');
      if(b){b.textContent='Saved';b.disabled=true;}
    });
  }).catch(function(){});
}