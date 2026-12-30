// Design-study tabs (T41): external asset so the strict CSP in T32 holds.
// Buttons carry data-action="pick" data-opt="a|b|c"; the deep link
// /design#b opens that option on load (and keeps screenshots honest).
function pickOpt(k) {
  ['a', 'b', 'c'].forEach(function (x) {
    var on = x === k;
    document.getElementById('p-' + x).classList.toggle('on', on);
    document.getElementById('t-' + x).setAttribute('aria-selected', on ? 'true' : 'false');
  });
}
document.addEventListener('click', function (e) {
  var el = e.target.closest('[data-action="pick"]');
  if (!el) return;
  pickOpt(el.dataset.opt);
});
(function () {
  var h = (location.hash || '').slice(1);
  if (['a', 'b', 'c'].indexOf(h) !== -1) pickOpt(h);
})();