// Feed behaviour: infinite scroll, seen tracking, reading-position restore.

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
      // T57/F25: select cards AND day markers so pages 2+ keep their day
      // dividers instead of dropping them. Cards dedupe by data-id as
      // before; a day marker carries no id and is kept even when its
      // adjacent card is already present. Nodes go in before the sentinel
      // in document order.
      var nodes=[].slice.call(doc.querySelectorAll('main .card, main .day-marker'));
      if(!nodes.length){done=true;loading=false;return;}
      var seen={};[].slice.call(main.querySelectorAll('.card')).forEach(function(c){seen[cardKey(c)]=1;});
      nodes.forEach(function(c){
        if(c.classList&&c.classList.contains('day-marker')){main.insertBefore(document.importNode(c,true),sentinel);return;}
        var k=cardKey(c);if(seen[k])return;seen[k]=1;main.insertBefore(document.importNode(c,true),sentinel);
      });
      failures=0;if(retryBtn){retryBtn.remove();retryBtn=null;}
      syncSaved();observeSeenCards();
      var np=doc.querySelector('main .pager a.next');
      nextUrl=np?np.getAttribute('href'):null;if(!nextUrl)done=true;
      // T91: keep the head prefetch link pointing one page ahead of the
      // reader; drop it on the last page so nothing stale stays cached.
      var pf=document.head.querySelector('link[rel="prefetch"]');
      if(pf){if(nextUrl){pf.setAttribute('href',nextUrl);}else{pf.remove();}}
    }catch(e){
      loading=false;failures++;
      if(failures<=2){setTimeout(loadMore,1500*failures);}else{toast('Could not load more stories');showRetry();}
      return;
    }
    loading=false;
  }
  // G17: expose the page loader so position restore can append pages until
  // the reader's saved story is present again, without navigating.
  window.__rbFeed={load:loadMore,isLoading:function(){return loading;},isDone:function(){return done;}};
  if('IntersectionObserver' in window){
    var io=new IntersectionObserver(function(entries){
      if(entries.some(function(x){return x.isIntersecting;}))loadMore();
    },{rootMargin:'600px'});
    io.observe(sentinel);
  }else{
    window.addEventListener('scroll',function(){
      if(window.innerHeight+window.scrollY>=document.documentElement.scrollHeight-800)loadMore();
    });
  }
}
// T92: header auto-hide. On feed paths the sticky header slides away while
// scrolling down past the top zone and returns when scrolling up or back at
// the top; story pages keep it fixed (the listener never installs there).
// Opening a sheet resets it. Keyboard focus inside the header forces it back
// via CSS :focus-within; reduced motion drops the transition (CSS). The
// listener is passive and only toggles a class: transform-only, no layout
// shift, no focus trap.
function initAutoHide(){
  if(!document.body.classList.contains('rb-autohide'))return;
  var header=document.querySelector('header');if(!header)return;
  if(location.pathname!=='/'&&location.pathname!=='/feed')return;
  function reset(){header.classList.remove('rb-hidden');}
  var last=window.scrollY;
  function apply(y){
    if(y<=120||y<last){reset();}
    else if(y>last){header.classList.add('rb-hidden');}
    last=y;
  }
  window.addEventListener('scroll',function(){apply(window.scrollY);},{passive:true});
  // When focus leaves the header, re-evaluate so a header shown only by
  // :focus-within hides again on the next state change.
  header.addEventListener('focusout',function(){apply(window.scrollY);});
  // A sheet (modal) opening puts the header back; it must never stay hidden
  // while a modal is open.
  var mo=new MutationObserver(function(){
    if(document.getElementById('sheet'))reset();
  });
  mo.observe(document.body,{childList:true});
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
      if(ids.length)postJson('/api/seen',{ids:ids}).catch(function(){
        cards.forEach(function(card){
          var id=parseInt(card.getAttribute('data-id')||'',10);if(!id)return;
          delete __seenSent[id];card.__seenTries=(card.__seenTries||0)+1;
          if(card.__seenTries<=2&&document.contains(card)){card.__seenObserved=0;setTimeout(observeSeenCards,2000);}
        });
      });
    },{threshold:0.5});
  }
  [].slice.call(document.querySelectorAll('main .card')).forEach(function(c){
    if(!c.__seenObserved){c.__seenObserved=1;__seenObs.observe(c);}
  });
}
var __feedPosKey='rainbow-feed-pos';
function __feedOnFeed(){return (location.pathname==='/'||location.pathname==='/feed')&&!new URLSearchParams(location.search).get('topic');}
function firstVisibleCardId(){
  var cards=document.querySelectorAll('main .card');var vh=window.innerHeight||800;
  for(var i=0;i<cards.length;i++){
    var r=cards[i].getBoundingClientRect();
    if(r.bottom>56&&r.top<vh){return cards[i].getAttribute('data-id')||cards[i].id.replace('story-','');}
  }
  return null;
}
var __feedPosT=0;
function saveFeedPos(){if(!__feedOnFeed())return;var id=firstVisibleCardId();if(id)sessionStorage.setItem(__feedPosKey,id);}
window.addEventListener('scroll',function(){
  var n=Date.now();if(n-__feedPosT<120)return;__feedPosT=n;saveFeedPos();
},{passive:true});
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