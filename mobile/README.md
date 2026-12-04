# SimBnB Pocket (mobile design study)

A simplified, mobile-first version of SimBnB: 5 levers (price, minimum stay, open nights,
room quality, rooms), 5 guest types, 4 outcomes (money, stars, stress, harmony), weekly turns.
It is separate from the desktop game and shares no code with it.

- Design doc: https://claude.ai/artifact/HW1izaBbr41J6Q2e46R3Nr
- Playable prototype: https://claude.ai/artifact/NsqagUjz84ZmxHvgMkyasr (or open `prototype/index.html`)

| Path | What |
|---|---|
| `model/model.js` | The whole game model. Runs in Node and the browser. All tuning numbers are in `T` and `TYPES` |
| `model/strategies.js` | The nine named strategies from the design doc |
| `model/run.js` | `node model/run.js 100`: outcomes of each strategy at its listed price |
| `model/optprice.js` | `node model/optprice.js 40 52`: each strategy at its most profitable price, over 52 (or 104) weeks |
| `model/steady.js` | Long-run (year two, fully built) outcomes per strategy |
| `model/grid.js` | Sweeps about 8,000 policies to `grid.json` (about 6 minutes); `pareto.py` summarises it |
| `model/equilibria.js` | Price sweeps, reputation convergence, stress and harmony traces, the profit race (`equilibria.json`) |
| `model/results/` | Outputs used in the design doc |
| `prototype/` | Single-page mobile prototype; `prototype/model.js` is a copy of `model/model.js` |
