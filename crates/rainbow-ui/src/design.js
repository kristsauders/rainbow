// Design-study tabs (T41): external asset so the strict CSP in T32 holds.
// Buttons carry data-action="pick" data-opt="a|b|c".
document.addEventListener('click', function (e) {
  var el = e.target.closest('[data-action="pick"]');
  if (!el) return;
  var k = el.dataset.opt;
  ['a', 'b', 'c'].forEach(function (x) {
    var on = x === k;
    document.getElementById('p-' + x).classList.toggle('on', on);
    document.getElementById('t-' + x).setAttribute('aria-selected', on ? 'true' : 'false');
  });
});
