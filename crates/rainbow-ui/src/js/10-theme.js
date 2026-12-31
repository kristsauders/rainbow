// Layout/theme selects, deep-link focus, and the system dark-mode listener.

var lay=document.getElementById('layout'),thm=document.getElementById('theme');
if(lay){
  lay.value=document.documentElement.dataset.layout||'reading';
  lay.addEventListener('change',function(){
    var v=lay.value;
    localStorage.setItem('rainbow-layout',v);
    document.documentElement.dataset.layout=v;
    var u=new URL(location.href);
    u.searchParams.set('layout',v);
    history.replaceState(null,'',u.toString());
  });
}
if(thm){
  thm.value=localStorage.getItem('rainbow-theme')||(window.__rbConfig&&window.__rbConfig.theme)||'system';
  thm.addEventListener('change',function(){
    var t=thm.value;
    localStorage.setItem('rainbow-theme',t);
    document.documentElement.dataset.theme=(t==='dark'||(t==='system'&&matchMedia('(prefers-color-scheme: dark)').matches))?'dark':'light';
  });
}
if(location.hash){var el=document.getElementById(location.hash.slice(1));if(el){el.setAttribute('tabindex','-1');el.focus();}}
matchMedia('(prefers-color-scheme: dark)').addEventListener('change',function(){
  if((localStorage.getItem('rainbow-theme')||'system')==='system')
    document.documentElement.dataset.theme=matchMedia('(prefers-color-scheme: dark)').matches?'dark':'light';
});