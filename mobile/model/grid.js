// Sweep the whole (small) policy space and write one row per policy to grid.json.
const fs = require('fs');
const { summarize } = require('./run.js');
const N = +(process.argv[2] || 20);
const T = true, F = false;
const OPEN = { all: [T, T, T, T, T, T, T], 'fri-sat': [F, F, F, F, T, T, F], 'thu-sat': [F, F, F, T, T, T, F], 'sun-thu': [T, T, T, T, F, F, T] };
const mk = (...k) => Object.fromEntries(['party', 'couples', 'tourist', 'business', 'longstay'].map(t => [t, k.includes(t)]));
const ACCEPT = { all: mk('party', 'couples', 'tourist', 'business', 'longstay'), 'no-party': mk('couples', 'tourist', 'business', 'longstay'),
  leisure: mk('couples', 'tourist'), work: mk('business', 'tourist', 'longstay'), 'long-only': mk('longstay'), 'party+tourist': mk('party', 'tourist') };
const rows = [];
for (const [ok, open] of Object.entries(OPEN)) for (const [ak, accept] of Object.entries(ACCEPT))
  for (const minStay of [1, 2, 3, 7]) for (const tier of [0, 1, 2]) for (const rooms of [1, 2])
    for (let price = 40; price <= 200; price += 10) {
      if (minStay === 7 && ok !== 'all') continue;
      const r = summarize({ price, minStay, tier, rooms, open, accept }, N);
      rows.push(Object.assign({ open: ok, accept: ak, minStay, tier, rooms, price }, r));
    }
fs.writeFileSync('grid.json', JSON.stringify(rows));
console.log(rows.length, 'policies');
