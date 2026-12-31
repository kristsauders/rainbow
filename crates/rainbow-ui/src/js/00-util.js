// Shared helpers: escaping, toasts, POSTs, URL linking, focus management.

// One in-flight ask and one research poll at a time. A new question, a new
// research run or a closed sheet aborts the previous client-side fetch, so
// stale answers never land after the reader moved on. The server's bounded
// work is unchanged; this only stops the client waiting for or rendering it.
var rbAskAc = null;
var rbResAc = null;
function rbAbortAsk(){ if(rbAskAc){ rbAskAc.abort(); rbAskAc = null; } }
function rbAbortRes(){ if(rbResAc){ rbResAc.abort(); rbResAc = null; } }
function rbAborted(e){ return e && e.name === 'AbortError'; }

function esc(s){return String(s==null?'':s).replace(/&/g,'&amp;').replace(/</g,'&lt;')
  .replace(/>/g,'&gt;').replace(/"/g,'&quot;').replace(/'/g,'&#39;');}
// Only http(s) URLs are safe to render as a clickable link. Mirrors the
// server-side is_linkable_url: feed item URLs can carry any scheme
// (javascript:, data:, ...), and CSP script-src 'self' blocks execution
// from those, but they should not be links at all.
function isLinkableUrl(u){var s=String(u==null?'':u).toLowerCase();
  return s.indexOf('http://')===0||s.indexOf('https://')===0;}
function toast(msg){
  var t=document.getElementById('toast');
  if(!t){t=document.createElement('div');t.id='toast';t.setAttribute('role','status');document.body.appendChild(t);}
  t.textContent=msg;t.classList.add('show');clearTimeout(t.__t);
  t.__t=setTimeout(function(){t.classList.remove('show');},1600);
}
async function postJson(url,body){
  var r=await fetch(url,{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(body)});
  return r.ok;
}
function storyIdFromPath(){var m=location.pathname.match(/^\/story\/(\d+)/);return m?parseInt(m[1],10):null;}
function linkify(t){return t.replace(/https?:\/\/[^\s]+/g,function(u){return '<a href="'+u+'">'+u+'</a>';});}
function blocks(paras){
  return (paras||[]).map(function(p){
    return p.indexOf('# ')===0?'<h2>'+esc(p.slice(2))+'</h2>':'<p>'+linkify(esc(p))+'</p>';
  }).join('');
}
var __opener=null,__helpOpener=null;
function restoreOpener(){if(__opener&&document.contains(__opener))__opener.focus();}
function focusables(root){
  return [].slice.call(root.querySelectorAll('a[href],button:not([disabled]),input,select,textarea,[tabindex]:not([tabindex="-1"])'))
    .filter(function(x){return x.offsetParent!==null;});
}
function trapFocus(e,root){
  var f=focusables(root);if(!f.length)return;
  var first=f[0],last=f[f.length-1];
  if(e.shiftKey&&(document.activeElement===first||!root.contains(document.activeElement))){e.preventDefault();last.focus();}
  else if(!e.shiftKey&&(document.activeElement===last||!root.contains(document.activeElement))){e.preventDefault();first.focus();}
}
function closeHelp(){
  var h=document.getElementById('sheet-help');if(!h)return;h.remove();
  var o=__helpOpener;__helpOpener=null;if(o&&document.contains(o))o.focus();
}