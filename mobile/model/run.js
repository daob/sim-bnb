const M = require('./model.js');
const S = require('./strategies.js');
const N = +(process.argv[2] || 100);
function summarize(policy, n = N) {
  const acc = { profit: [], stars: [], stress: [], harmony: [], nights: [], problems: [], burnouts: 0, fails: 0, stressAvg: [], harmAvg: [] };
  for (let s = 1; s <= n; s++) {
    const g = M.runYear(s * 7919, policy);
    acc.profit.push(g.cash - M.T.startCash); acc.stars.push(g.stars); acc.stress.push(g.stress); acc.harmony.push(g.harmony);
    acc.nights.push(g.totals.nights); acc.problems.push(g.totals.problems); acc.burnouts += g.burnouts || 0; if (g.over !== 'year') acc.fails++;
    acc.stressAvg.push(g.log.reduce((a, l) => a + l.stress, 0) / g.log.length); acc.harmAvg.push(g.log.reduce((a, l) => a + l.harmony, 0) / g.log.length);
  }
  const m = a => a.reduce((x, y) => x + y, 0) / a.length;
  return { profit: m(acc.profit), stars: m(acc.stars), stress: m(acc.stressAvg), harmony: m(acc.harmAvg), harmEnd: m(acc.harmony), nights: m(acc.nights), problems: m(acc.problems), burnouts: acc.burnouts / n, failRate: acc.fails / n };
}
module.exports = { summarize };
if (require.main === module) {
  console.log('strategy'.padEnd(20), 'profit  stars stress harm  hEnd nights probs burn fail');
  for (const [k, p] of Object.entries(S)) {
    const r = summarize(p);
    console.log(k.padEnd(20), String(Math.round(r.profit)).padStart(6), r.stars.toFixed(2).padStart(5), r.stress.toFixed(0).padStart(5), r.harmony.toFixed(0).padStart(5), r.harmEnd.toFixed(0).padStart(5), r.nights.toFixed(0).padStart(6), r.problems.toFixed(0).padStart(5), r.burnouts.toFixed(1).padStart(4), r.failRate.toFixed(2).padStart(5));
  }
}
