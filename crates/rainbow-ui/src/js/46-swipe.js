// C20 follow-up (owner 2027-01-02): swipe left / right on a cloud story
// page goes to the next / previous story in the feed order. The cloud
// story page carries data-prev / data-next (the neighbour ids in the
// active visit list); nothing else does, so the local build (its reader
// sheet has its own gestures) is untouched. Same thresholds as the local
// sheet swipe: 80px horizontal, clearly more horizontal than vertical.
(function(){
  var a=document.querySelector('.article[data-prev],.article[data-next]');
  if(!a)return;
  var sx=0,sy=0,tracking=false;
  document.addEventListener('touchstart',function(e){
    if(e.touches.length!==1)return;
    var t=e.touches[0];sx=t.clientX;sy=t.clientY;tracking=true;
  },{passive:true});
  document.addEventListener('touchend',function(e){
    if(!tracking)return;tracking=false;
    var t=e.changedTouches&&e.changedTouches[0];
    if(!t)return;
    var dx=t.clientX-sx,dy=t.clientY-sy;
    if(Math.abs(dx)<80||Math.abs(dx)<=Math.abs(dy)*1.5)return;
    var id=parseInt(a.getAttribute(dx<0?'data-next':'data-prev')||'',10);
    if(id>0)location.href='/story/'+id;
  },{passive:true});
  document.addEventListener('touchcancel',function(){tracking=false;},{passive:true});
})();
