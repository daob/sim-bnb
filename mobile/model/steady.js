// Long-run (steady-state) outcomes: build at once, run two years, measure year two.
const M = require('./model.js');
const S = require('./strategies.js');
function steady(policy, n = 30, opts = {}) {
  const W = M.T.weeks; M.T.weeks = 104;
  const a = { profit: 0, stars: 0, stress: 0, harmony: 0, nights: 0, problems: 0, fail: 0, burn: 0, minH: 0 };
  for (let s = 1; s <= n; s++) {
    const g = M.runYear(s * 104729, Object.assign({ buildNow: true }, policy, opts));
    const y2 = g.log.slice(52);
    if (g.over !== 'year') { a.fail++; }
    const L = y2.length ? y2 : g.log.slice(-4);
    a.profit += L.reduce((x, l) => x + l.revenue - l.costs, 0) * (52 / Math.max(1, L.length));
    a.stars += L.reduce((x, l) => x + l.stars, 0) / L.length;
    a.stress += L.reduce((x, l) => x + l.stress, 0) / L.length;
    a.harmony += L.reduce((x, l) => x + l.harmony, 0) / L.length;
    a.nights += L.reduce((x, l) => x + l.nights, 0) * (52 / Math.max(1, L.length));
    a.problems += L.reduce((x, l) => x + l.problems, 0) * (52 / Math.max(1, L.length));
    a.burn += g.burnouts || 0;
  }
  M.T.weeks = W;
  for (const k in a) a[k] /= n;
  return a;
}
module.exports = { steady };
if (require.main === module) {
  const N = +(process.argv[2] || 30);
  console.log('strategy'.padEnd(20), 'price profit stars stress harm nights probs fail burn');
  for (const [k, p] of Object.entries(S)) {
    let best = null;
    for (let price = 40; price <= 200; price += 5) {
      const r = steady(Object.assign({}, p, { price }), N);
      const obj = r.profit - 30000 * r.fail;
      if (!best || obj > best.obj) best = { price, obj, r };
    }
    const r = best.r;
    console.log(k.padEnd(20), ('€' + best.price).padStart(5), String(Math.round(r.profit)).padStart(6), r.stars.toFixed(2).padStart(5), r.stress.toFixed(0).padStart(5), r.harmony.toFixed(0).padStart(5), r.nights.toFixed(0).padStart(6), r.problems.toFixed(0).padStart(4), r.fail.toFixed(2).padStart(5), r.burn.toFixed(1));
  }
}
