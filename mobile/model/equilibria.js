// Equilibrium experiments used in the design doc. Writes equilibria.json.
const fs = require('fs');
const M = require('./model.js');
const S = require('./strategies.js');
const { steady } = require('./steady.js');
const out = {};
const mean = a => a.reduce((x, y) => x + y, 0) / a.length;

// 1. Reputation: does the end rating depend on where you start? (bistability test)
out.reputation = {};
for (const k of ['Volume, 1 room', 'Mid-market', 'Boutique', 'Premium long stay']) {
  out.reputation[k] = [2.0, 3.0, 4.0, 5.0].map(s0 => {
    const W = M.T.weeks; M.T.weeks = 104;
    const traj = [];
    for (let s = 1; s <= 20; s++) traj.push(M.runYear(s * 31, Object.assign({}, S[k], { buildNow: true, startStars: s0 })).log.map(l => l.stars));
    M.T.weeks = W;
    const n = Math.min(...traj.map(t => t.length));
    return { start: s0, path: Array.from({ length: n }, (_, i) => +mean(traj.map(t => t[i])).toFixed(3)) };
  });
}

// 2. Price sweep for the cheapest strategies (the cliff) and the boutique (the hill)
out.sweep = {};
for (const k of ['Volume, 1 room', 'Mid-market', 'Boutique', 'Lodger']) {
  out.sweep[k] = [];
  for (let price = 40; price <= 200; price += 5) {
    const r = steady(Object.assign({}, S[k], { price }), 16);
    out.sweep[k].push({ price, profit: Math.round(r.profit), stars: +r.stars.toFixed(2), stress: Math.round(r.stress), harmony: Math.round(r.harmony), fail: r.fail, nights: Math.round(r.nights) });
  }
}

// 3. Weekly traces: one stable, one burnout cycle, one collapse
out.traces = {};
const W = M.T.weeks; M.T.weeks = 104;
out.traces['Mid-market (stable)'] = M.runYear(7, Object.assign({}, S['Mid-market'], { buildNow: true })).log;
out.traces['Volume at €55 (burnout cycle)'] = M.runYear(7, Object.assign({}, S['Volume, 1 room'], { price: 55, buildNow: true })).log;
out.traces['Party machine at €60 (collapse)'] = M.runYear(7, Object.assign({}, S['Party machine'], { price: 60, buildNow: true })).log;
M.T.weeks = W;

// 4. Year-one race from scratch: cumulative profit by week, mean of 30 seeds, at the strategy's best year-one price
const bestPrice = { 'Party machine': 100, 'Volume, 1 room': 90, 'Mid-market': 110, 'Boutique': 150, 'Premium long stay': 75, 'Lodger': 40, 'Weekday business': 105, 'Quiet premium': 100, 'Two-room tycoon': 100 };
out.race = {};
M.T.weeks = 104;
for (const [k, p] of Object.entries(S)) {
  const runs = []; for (let s = 1; s <= 30; s++) runs.push(M.runYear(s * 13, Object.assign({}, p, { price: bestPrice[k] })).log);
  out.race[k] = Array.from({ length: 104 }, (_, i) => Math.round(mean(runs.map(l => (l[i] || l[l.length - 1]).cash)) - M.T.startCash));
}
M.T.weeks = W;
out.bestPrice = bestPrice;
fs.writeFileSync('equilibria.json', JSON.stringify(out));
console.log('ok');
