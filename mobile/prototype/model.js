// SimBnB Pocket: the simplified mobile model.
// One file, no dependencies. Runs in Node (analysis) and in the browser (prototype).
// Time: days, grouped into weekly turns. The player sets 5 levers; the model returns
// 4 outcomes: money, stars, stress, harmony (family + neighbours).
(function (root) {
  'use strict';

  // ---------- tuning (every number the game uses lives here) ----------
  const T = {
    weeks: 52,
    startCash: 3000,
    commission: 0.15,
    // Quality tiers: 0 Basic, 1 Cosy, 2 Boutique
    tierName: ['Basic', 'Cosy', 'Boutique'],
    upgradeCost: [0, 1500, 5000],        // one-off, per room, from Basic
    secondRoomCost: 1500,                // plus a one-off harmony hit
    secondRoomHarmonyHit: 15,
    costTurnover: [12, 28, 45]          /* Basic = you clean yourself: cheap in money, costly in stress */,          // cleaning + laundry, per checkout
    costNight: [7, 20, 40],              // breakfast, utilities, toiletries, per room-night
    costFixedWeek: [15, 35, 85],         // insurance, wear, per room per week
    damage: [30, 90, 180],              // average damage cost per problem
    baseScore: [3.2, 4.0, 4.55],        // stay score before price, type and stress
    // Stress (0-100)
    stressKeep: 0.7,                     // share of last week's stress that stays
    stressCheckin: 5,                  // per arrival (turnover, check-in, messages)
    stressNight: [0.9, 1.1, 1.5],       // per occupied room-night (more care at higher tiers)
    stressProblem: 7,
    stressRestDay: 2.5,                  // per day with the house empty of guests
    stressServiceFrom: 60,               // above this, service slips
    burnoutWeeks: 2,
    // Harmony (0-100): family and neighbours together
    harmRecover: 0.07,                   // share of the gap to 100 regained each week
    harmRecoverRestDay: 0.025,           // extra share per guest-free day; Fri and Sat nights count double (family weekend)
    harmNight: 0.4,                     // per occupied room-night (strangers at home)
    harmCheckin: 0.7,                   // per arrival (doorbell, suitcases, keys)
    harmProblem: 6,
    harmStress: 0.06,                    // per stress point above 50 (grumpy host)
    priorStars: 3.8, priorWeight: 4, reviewDecay: 0.985, reviewChance: 0.6,
    season: [0.55, 0.6, 0.85, 1.15, 1.2, 1.2, 1.3, 1.3, 1.15, 1.0, 0.7, 0.8],
    eventWeekends: 8,                    // concerts, King's Day, ADE ...
  };

  // Four guest types. rate = requests per day at 4 stars in an average month.
  const TYPES = {
    party:    { name: 'Party crowd',  icon: '🎉', rate: 4.5, starK: 0.15, lead: [0, 5],  len: [[1, .55], [2, .35], [3, .10]],
                ref: 76, qMult: [1.0, 1.08, 1.15], problem: 0.3, home: 1.5, adj: [0.5, 0.25, 0.0],
                wd: [.4, .3, .3, .5, 1.6, 2.0, .6], seasonPow: 0.5, eventMult: 3 },
    tourist:  { name: 'Sightseers',   icon: '📸', rate: 0.8, starK: 0.6, lead: [3, 28], len: [[2, .3], [3, .4], [4, .2], [5, .1]],
                ref: 88, qMult: [0.8, 1.0, 1.3], problem: 0.05, home: 1.0, adj: [0, 0, 0],
                wd: [.8, .8, .8, 1, 1.3, 1.2, .7], seasonPow: 1.0, eventMult: 1.3 },
    couples:  { name: 'Couples',      icon: '💞', rate: 1.3, starK: 1.0, lead: [2, 30], len: [[1, .35], [2, .5], [3, .15]],
                ref: 105, qMult: [0.7, 1.0, 1.45], problem: 0.02, home: 0.8, adj: [-0.4, 0, 0.2],
                wd: [.3, .3, .4, .8, 2.2, 1.6, .4], seasonPow: 0.7, eventMult: 1 },
    business: { name: 'Business',     icon: '💼', rate: 1.1, starK: 0.9, lead: [1, 12], len: [[1, .25], [2, .35], [3, .25], [4, .15]],
                ref: 110, qMult: [0.75, 1.0, 1.3], problem: 0.02, home: 0.7, adj: [-0.3, 0, 0.1],
                wd: [1.6, 1.4, 1.2, .8, .1, .1, 1.2], seasonPow: 0, summerDip: 0.5, eventMult: 1 },
    longstay: { name: 'Long stay',    icon: '🧳', rate: 0.22, starK: 0.45, lead: [7, 40], len: [[7, .3], [14, .35], [21, .15], [28, .2]],
                ref: 58, qMult: [0.8, 1.0, 1.4], problem: 0.03 /* per week */, home: 0.6, adj: [0.1, 0.1, 0.1],
                care: 0.4 /* no daily breakfast or cleaning: cost and work per night x0.4 */,
                wd: [1, 1, 1, 1, 1, 1, 1], seasonPow: 0, eventMult: 1 },
  };
  const TYPE_KEYS = Object.keys(TYPES);

  // ---------- small helpers ----------
  function rng(seed) { // mulberry32
    let a = seed >>> 0;
    return function () {
      a = (a + 0x6D2B79F5) >>> 0; let t = a;
      t = Math.imul(t ^ (t >>> 15), t | 1); t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
      return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
    };
  }
  const clamp = (x, a, b) => Math.max(a, Math.min(b, x));
  function poisson(r, l) { let L = Math.exp(-l), k = 0, p = 1; do { k++; p *= r(); } while (p > L); return k - 1; }
  function normal(r) { return Math.sqrt(-2 * Math.log(r() + 1e-12)) * Math.cos(2 * Math.PI * r()); }
  function pick(r, pairs) { let u = r(), s = 0; for (const [v, w] of pairs) { s += w; if (u <= s) return v; } return pairs[pairs.length - 1][0]; }

  // ---------- the game state ----------
  // policy: { price, minStay (1|2|3|7), tier (0-2), rooms (1|2), open: [7 bools, Mon..Sun], accept: {party,tourist,business,longstay} }
  function newGame(seed, policy) {
    const r = rng(seed);
    // policy.start (optional) = the price, minStay, accept and open days used while saving up for the target build
    const target = { price: policy.price, minStay: policy.minStay, accept: policy.accept, open: policy.open };
    policy = Object.assign({}, policy, { target });
    if (!policy.buildNow && policy.start && (policy.tier > 0 || policy.rooms > 1)) Object.assign(policy, policy.start);
    const days = T.weeks * 7;
    const events = new Set();
    while (events.size < T.eventWeekends) events.add(4 + 7 * Math.floor(r() * T.weeks)); // a Friday
    const g = {
      r, day: 0, days, events, policy: Object.assign({}, policy),
      cash: T.startCash, stars: T.priorStars, revW: 0, revSum: 0, reviews: 0,
      stress: 20, harmony: 80, burnout: 0, over: null,
      rooms: [], tier: 0, nRooms: 0,
      week: emptyWeek(), log: [], totals: { revenue: 0, costs: 0, stays: 0, nights: 0, problems: 0, byType: {} },
      pendingRequests: [], // shown as swipe cards in the app
    };
    TYPE_KEYS.forEach(k => g.totals.byType[k] = { stays: 0, nights: 0, revenue: 0 });
    if (policy.buildNow) applyBuild(g, policy.tier || 0, policy.rooms || 1);
    else applyBuild(g, 0, 1); // start small: buy the target tier and rooms once the cash allows (see autoBuild)
    if (policy.startStars != null) { g.stars = policy.startStars; g.revSum = policy.startStars * 6; g.revW = 6; }
    return g;
  }
  function emptyWeek() { return { revenue: 0, costs: 0, checkins: 0, nights: 0, careNights: 0, homeNights: 0, familyNights: 0, problems: 0, restDays: 0, stays: [], probText: [] }; }

  function applyBuild(g, tier, rooms) {
    while (g.nRooms < rooms) {
      g.rooms.push(new Array(g.days + 60).fill(null));
      if (g.nRooms > 0) { g.cash -= T.secondRoomCost; g.harmony -= T.secondRoomHarmonyHit; }
      g.cash -= T.upgradeCost[g.tier]; // bring the new room up to the current tier
      g.nRooms++;
    }
    if (tier > g.tier) { g.cash -= (T.upgradeCost[tier] - T.upgradeCost[g.tier]) * g.nRooms; g.tier = tier; }
  }

  function seasonOf(type, day) {
    const m = Math.min(11, Math.floor((day % 364) / 30.34));
    let s = Math.pow(T.season[m], type.seasonPow);
    if (type.summerDip && (m === 6 || m === 7)) s *= type.summerDip;
    return s;
  }
  function isEvent(g, day) { return g.events.has(day) || g.events.has(day - 1); }
  function fairPrice(type, tier, stars) { return type.ref * type.qMult[tier] * (1 + 0.08 * (stars - 4)); }

  // Generate today's booking requests (they arrive now for a later date).
  function requestsToday(g) {
    const out = [], r = g.r, d = g.day;
    for (const k of TYPE_KEYS) {
      const ty = TYPES[k];
      const wdMean = ty.wd.reduce((a, b) => a + b, 0) / 7;
      const M = Math.max(...ty.wd) / wdMean * Math.pow(1.3, ty.seasonPow) * ty.eventMult; // envelope for thinning
      const n = poisson(r, ty.rate * Math.exp(ty.starK * (g.stars - 4)) * M);
      for (let i = 0; i < n; i++) {
        const lead = ty.lead[0] + Math.floor(r() * (ty.lead[1] - ty.lead[0] + 1));
        const arr = d + lead;
        if (arr >= g.days) continue;
        const w = ty.wd[arr % 7] / wdMean * seasonOf(ty, arr) * (isEvent(g, arr) ? ty.eventMult : 1);
        if (r() * M > w) continue; // thinning: arrivals follow weekday, season and events
        const len = pick(r, ty.len);
        const wtp = fairPrice(ty, g.tier, g.stars) * Math.exp(0.22 * normal(r)) * (isEvent(g, arr) ? 1.3 : 1);
        out.push({ type: k, arrive: arr, len, wtp, noisy: r() < (k === 'party' ? 0.5 : 0.1) });
      }
    }
    return out;
  }

  function roomFree(g, req) {
    const p = g.policy;
    for (let i = 0; i < req.len; i++) {
      const n = req.arrive + i;
      if (n >= g.days) return -1;
      if (!p.open[n % 7]) return -1;
    }
    for (let ri = 0; ri < g.nRooms; ri++) {
      let ok = true;
      for (let i = 0; i < req.len; i++) if (g.rooms[ri][req.arrive + i]) { ok = false; break; }
      if (ok) return ri;
    }
    return -1;
  }

  // Would this request book under the current settings? (guest side: price; host side: rules)
  function feasible(g, req) {
    const p = g.policy;
    if (req.len < p.minStay) return -1;
    if (p.price > req.wtp) return -1;
    return roomFree(g, req);
  }
  function book(g, req, ri) {
    const stay = { type: req.type, arrive: req.arrive, len: req.len, price: g.policy.price, room: ri, noisy: req.noisy };
    for (let i = 0; i < req.len; i++) g.rooms[ri][req.arrive + i] = stay;
    return stay;
  }

  // One day of simulation. decide(req) -> true/false lets the app ask the player (swipe);
  // without it the policy's accept list decides (auto rules).
  function stepDay(g, decide) {
    if (g.over) return;
    const d = g.day, p = g.policy, w = g.week, r = g.r;
    if (g.burnout > 0) { // closed: cancel anything that starts today
      for (const room of g.rooms) if (room[d] && room[d].arrive === d) { const s = room[d]; for (let i = 0; i < s.len; i++) room[d + i] = null; }
    } else {
      for (const req of requestsToday(g)) {
        const ri = feasible(g, req);
        if (ri < 0) continue;
        const yes = decide ? decide(req, g) : p.accept[req.type];
        if (yes) book(g, req, ri);
      }
    }
    // Tonight
    let occupied = 0;
    for (const room of g.rooms) {
      const s = room[d];
      if (!s) continue;
      occupied++;
      const ty = TYPES[s.type];
      if (s.arrive === d) { w.checkins++; }
      w.nights++; w.careNights += (ty.care || 1); w.homeNights += ty.home;
      w.revenue += s.price * (1 - T.commission);
      w.costs += T.costNight[g.tier] * (ty.care || 1);
      g.totals.byType[s.type].nights++;
      g.totals.byType[s.type].revenue += s.price * (1 - T.commission);
      // problems: party per stay (rolled on arrival), long stays per week
      const pr = s.type === 'longstay' ? ty.problem / 7 : (s.arrive === d ? ty.problem : 0);
      if (r() < pr) { s.problem = true; w.problems++; w.costs += T.damage[g.tier] * (0.4 + 1.2 * r()); w.probText.push(s.type); }
      if (s.arrive + s.len - 1 === d) checkout(g, s);
    }
    if (occupied === 0) { w.restDays++; if (d % 7 === 4 || d % 7 === 5) w.familyNights++; }
    g.day++;
    if (g.day % 7 === 0) endWeek(g);
    if (g.day >= g.days && !g.over) g.over = 'year';
  }

  function checkout(g, s) {
    const w = g.week, ty = TYPES[s.type], r = g.r;
    w.costs += T.costTurnover[g.tier];
    const fair = fairPrice(ty, g.tier, 4);
    let score = T.baseScore[g.tier] + ty.adj[g.tier]
      + 1.6 * clamp((fair - s.price) / fair, -0.6, 0.35)
      - 1.3 * Math.max(0, g.stress - T.stressServiceFrom) / 40
      + 0.35 * normal(r);
    // a noisy guest in the other room spoils it for this one
    for (const room of g.rooms) { const o = room[s.arrive]; if (o && o !== s && o.noisy && o.type === 'party') score -= 0.5; }
    if (s.problem && s.type !== 'party') score -= 0.4;
    score = clamp(score, 1, 5);
    s.score = score;
    if (r() < T.reviewChance) { g.revW = g.revW * 1 + 1; g.revSum += score; g.reviews++; }
    g.totals.stays++; g.totals.byType[s.type].stays++;
    w.stays.push(s);
  }

  function endWeek(g) {
    const w = g.week;
    w.costs += T.costFixedWeek[g.tier] * g.nRooms;
    // Stress
    const work = T.stressCheckin * w.checkins + T.stressNight[g.tier] * w.careNights + T.stressProblem * w.problems;
    g.stress = clamp(g.stress * T.stressKeep + work - T.stressRestDay * w.restDays, 0, 100);
    // Harmony
    const rec = (T.harmRecover + T.harmRecoverRestDay * (w.restDays + w.familyNights)) * (100 - g.harmony);
    const dmg = T.harmNight * w.homeNights + T.harmCheckin * w.checkins + T.harmProblem * w.problems + T.harmStress * Math.max(0, g.stress - 50);
    g.harmony = clamp(g.harmony + rec - dmg, 0, 100);
    // Stars: Bayesian mean with decaying weight
    g.revW *= T.reviewDecay; g.revSum *= T.reviewDecay;
    g.stars = (T.priorStars * T.priorWeight + g.revSum) / (T.priorWeight + g.revW);
    // Money
    g.cash += w.revenue - w.costs;
    g.totals.revenue += w.revenue; g.totals.costs += w.costs; g.totals.nights += w.nights; g.totals.problems += w.problems;
    g.log.push({ week: g.day / 7, cash: g.cash, stars: g.stars, stress: g.stress, harmony: g.harmony,
                 revenue: w.revenue, costs: w.costs, nights: w.nights, checkins: w.checkins, problems: w.problems });
    // Burnout and endings
    if (g.burnout > 0) g.burnout--;
    else if (g.stress >= 100) { g.burnout = T.burnoutWeeks; g.harmony = Math.max(0, g.harmony - 10); g.stress = 60; g.burnouts = (g.burnouts || 0) + 1; }
    if (g.harmony <= 0) g.over = 'harmony';
    if (g.cash < -5000) g.over = 'broke';
    g.lastWeek = w;
    g.week = emptyWeek();
    if (!g.policy.manual) autoBuild(g);
  }

  // Bots (and the app's "save up for it" goal) buy the target tier and rooms once cash
  // allows, keeping a buffer. Until then they charge the starter price.
  function autoBuild(g) {
    const p = g.policy, buffer = 750;
    const wantTier = p.tier || 0, wantRooms = p.rooms || 1;
    if (g.tier < wantTier) {
      const cost = (T.upgradeCost[wantTier] - T.upgradeCost[g.tier]) * g.nRooms;
      if (g.cash - cost >= buffer) applyBuild(g, wantTier, g.nRooms);
    } else if (g.nRooms < wantRooms && g.cash - T.secondRoomCost - T.upgradeCost[g.tier] >= buffer) applyBuild(g, g.tier, wantRooms);
    const saving = (g.tier < wantTier || g.nRooms < wantRooms) && p.start;
    const s = saving ? p.start : p.target;
    g.policy.price = s.price; g.policy.minStay = s.minStay; g.policy.accept = s.accept; g.policy.open = s.open;
  }

  function runYear(seed, policy) {
    const g = newGame(seed, policy);
    while (!g.over) stepDay(g);
    return g;
  }

  const api = { T, TYPES, TYPE_KEYS, newGame, stepDay, runYear, applyBuild, fairPrice, feasible, book };
  if (typeof module !== 'undefined' && module.exports) module.exports = api; else root.BnbModel = api;
})(this);
