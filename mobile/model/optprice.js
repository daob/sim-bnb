// For each strategy family, find the price that maximises profit, and report outcomes there.
const { summarize } = require('./run.js');
const S = require('./strategies.js');
const N = +(process.argv[2] || 60);
const M = require('./model.js'); if (process.argv[3]) M.T.weeks = +process.argv[3];
for (const [k, p] of Object.entries(S)) {
  let best = null;
  for (let price = 35; price <= 200; price += 5) {
    const r = summarize(Object.assign({}, p, { price }), N);
    const obj = r.profit - 20000 * r.failRate;
    if (!best || obj > best.obj) best = { price, obj, r };
  }
  const r = best.r;
  console.log(k.padEnd(20), ('€' + best.price).padStart(5), String(Math.round(r.profit)).padStart(6), r.stars.toFixed(2).padStart(5), r.stress.toFixed(0).padStart(5), r.harmony.toFixed(0).padStart(5), r.nights.toFixed(0).padStart(6), r.problems.toFixed(0).padStart(4), r.burnouts.toFixed(1).padStart(4), r.failRate.toFixed(2).padStart(5));
}
