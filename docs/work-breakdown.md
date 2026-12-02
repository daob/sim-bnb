# SimBnB work breakdown

Status: phase 1 plan, December 2026. Companion to [gdd.md](gdd.md), [architecture.md](architecture.md)
and [CONTRIBUTING.md](../CONTRIBUTING.md).

Each ticket below is one pull request. A ticket names its owning crate and files, what it
depends on, the interfaces it must use or provide, and acceptance criteria. Tickets in the same
wave can run in parallel: they touch different crates or different files.

The foundation PR (FND-0) already provides the workspace, all shared types in
`sim-core/src/domain/`, the `Subsystem` trait, the engine loop, the command log and replay,
a headless runner, a template-only narrator and an egui shell. Most tickets therefore *fill in*
a crate whose interfaces already exist, instead of inventing them.

## Waves at a glance

```mermaid
flowchart LR
  FND0[FND-0 foundation] --> CAL1[CAL-1 calendar]
  FND0 --> HOU1[HOU-1 house]
  FND0 --> HHD1[HHD-1 household]
  FND0 --> DEM1[DEM-1 requests]
  FND0 --> RUL2[RUL-2 money and tax]
  FND0 --> EVT1[EVT-1 event deck]
  FND0 --> NAR1[NAR-1 narrator quality]
  DEM1 --> DEM2[DEM-2 booking lifecycle]
  DEM2 --> OPS1[OPS-1 task board]
  HHD1 --> OPS1
  HOU1 --> OPS1
  DEM2 --> STY1[STY-1 stays and reviews]
  HOU1 --> STY1
  CAL1 --> STY1
  RUL2 --> RUL1[RUL-1 regulation]
  DEM1 --> UI1[UI-1 management panels]
  HOU1 --> UI1
  NAR1 --> NAR2[NAR-2 WebLLM backend]
  OPS1 --> PRG1[PRG-1 progression]
  STY1 --> PRG1
  RUL1 --> PRG1
  OPS1 --> BOT1[BOT-1 bots and balance report]
  STY1 --> BOT1
  STY1 --> UI2[UI-2 cards, reviews, tasks UI]
  EVT1 --> UI2
  UI1 --> UI3[UI-3 house view]
  PRG1 --> SAV1[SAV-1 saves]
  NAR2 --> SAV1
  BOT1 --> BAL1[BAL-1 balance pass]
  PRG1 --> BAL1
```

| Wave | Tickets (parallel within a wave) | Goal |
|---|---|---|
| 1 | CAL-1, HOU-1, HHD-1, DEM-1, RUL-2, EVT-1, NAR-1 (+ CLN-1 cleanup) | Each subsystem works on its own, with unit tests |
| 2 | DEM-2, OPS-1, STY-1, RUL-1, UI-1, NAR-2 | The core loop: a guest books, stays, is served, scores, pays |
| 3 | PRG-1, BOT-1, UI-2, UI-3, SAV-1 | Playable first slice with goals, bots, saves |
| 4 | BAL-1 | Hit the GDD balance targets |

Within wave 2, OPS-1 and STY-1 both need DEM-2's arrival/departure states; they can start in
parallel with DEM-2 by coding against the `BookingStatus` contract below and testing with
hand-built bookings.

## Who writes what

Each feature owns its `World` field. Cross-feature writes are allowed only here:

| Write | Who may do it | How |
|---|---|---|
| Ledger lines | Any subsystem, for its own income and costs | `world.post(Account, Cents, memo)` |
| Stay samples and notes | Any subsystem, for open stays | `world.stay.sample(..)`, `world.stay.note(..)` |
| Host energy, stress, hours | OPS-1 (tasks), EVT-1 (effects), and the subsystem handling a player command, for that command's own time (RUL-1 paperwork and TalkToNeighbour, STY-1 review reply, DEM-2 message replies and ticket tips) | `HostState::log_work`, direct field for effects |
| Member harmony and needs | HHD-1; EVT-1 (effects) | direct, clamp 0–100 |
| `Booking.status` Confirmed → CheckedIn | OPS-1 when the check-in task finishes; DEM-2 as fallback at 23:00 on arrival day (adds `CheckInWait`) | direct |
| `Booking.status` CheckedIn → CheckedOut | DEM-2 at 11:00 on departure day | direct |
| `Room.cleanliness`, `nights_since_turnover` | OPS-1 (turnover, refresh), HOU-1 (nightly decay) | direct |
| `Room.closed_until` | HOU-1, EVT-1 | direct |
| System condition | HOU-1; OPS-1 after a maintenance task; EVT-1 | direct, clamp 0–100 |
| Goodwill, municipality, complaints | RUL-1; EVT-1; DEM-2 (noisy guests) | direct / `Complaint` push |
| `rules.nachtregister_gaps` +1 | DEM-2 at the 23:00 fallback check-in (OPS-1 for a check-in done without the register) | `RulesState::record_nachtregister_gap()` once RUL-1 adds it; direct until then |
| `demand.channels[].listed = false` | RUL-1 (delisting without a registration number) | direct |
| `events.demand_mods` | EVT-1 | DEM-1 reads it |
| Narration requests | Anyone | `world.request_narration(..)` |

Everything else: emit an event or add a helper on the owning state type, and say so in the PR.

## Shared contracts (already in FND-0)

- **Time:** 144 ticks per day. Day phases: Breakfast 06–10, Turnover 10–15, Arrivals 15–20,
  Evening 20–23, Night 23–06. `Booking::covers_night(day)` is true for nights `arrival ..
  arrival+nights`. Check-out is the morning of `departure()`.
- **Booking lifecycle:** `Confirmed` → (arrival day) `CheckedIn` → (departure day 11:00)
  `CheckedOut`. Side exits: `Cancelled{late}`, `NoShow`, `HostCancelled`.
- **Stay records:** STY-1 opens `world.stay.open[booking]` when a booking becomes `CheckedIn`
  and scores it when it becomes `CheckedOut`.
- **Room quality:** `Room::quality()` (GDD q formula) and `Room::bookable_on(day)`.
- **Demand inputs:** `world.calendar.event_mult(day)`, `world.stay.rating`,
  `world.events.demand_mods`, `Room::quality()`.
- **Host work:** `HostState::log_work(minutes, WorkKind, &tuning.household)`.
- **Hook order** inside a tick: Calendar, House, Household, Demand, Ops, Stay, Rules, Events,
  Progress. Day start before ticks; day/week/month/quarter/year end after the last tick.

## Definition of done (every ticket)

- CI green: fmt, clippy `-D warnings`, tests, docs, determinism check, wasm build.
- Tunable numbers in the feature's `…Tuning` with GDD defaults; no magic numbers in rules.
- Unit tests for every rule; GDD worked examples as tests where the GDD gives them.
- `sim-engine/tests/replay.rs` still passes; if it needed changing, the PR says why.
- No edits to other teams' files beyond the table above (or flagged in the PR).
- PR description follows the template.

---

## Wave 1

### CAL-1: Weather, seasons and the market calendar

- **Crate:** `sim-calendar` (and `sim-core/src/domain/calendar.rs` if fields are needed).
- **Depends on:** FND-0.
- **Scope:**
  - Daily weather from `CalendarTuning` monthly normals on `StreamId::Calendar`: max temperature,
    rain, wind; heatwave flag when 3+ consecutive days are over 27 °C. Keep a 7-day forecast that
    is already rolled (forecast and actual are the same numbers).
  - Market calendar: on new game and on each year start, fill `calendar.market` for the year with
    the fixed-date events from tuning plus seeded concert nights per month.
  - Emit `WeatherToday`, `HeatwaveStarted`, `MarketEventToday`, `SeasonChanged`.
- **Interfaces:** provides `world.calendar.today`, `forecast`, `market`; `CalendarState::event_mult`.
- **Acceptance:**
  - Over 50 seeded years, mean July max temperature within ±1 °C of tuning; 1–2 heatwaves per
    summer on average.
  - King's Day 2027 (27 April) has E = 2.0; ADE nights in October have 1.8.
  - Same seed gives the same weather; different seeds differ.

### HOU-1: House, rooms and systems

- **Crate:** `sim-house`, `sim-core/src/domain/house.rs`.
- **Depends on:** FND-0.
- **Scope:**
  - Floor-area budget: guest rooms count fully, shared spaces half, family zero; cap
    `min(30% × total, 50 m²)`. `SetRole` to Guest/Shared is refused over the cap unless
    `risky_build` is on (emit `AreaCapExceeded`).
  - Furnishing and upgrades: costs from tuning, posted to the ledger (`Account::Upgrades`);
    refuse when cash would go below the overdraft limit. Per-room upgrades set room flags;
    en-suite adds `en_suite_area_m2` to the room's counted area.
  - Systems: daily wear, failure roll `p_fail = p0 · (1 + 3(1 − c/100)²)` on `StreamId::House`.
    A failure sets `broken_since`, emits `SystemFailed`, and for Plumbing closes a guest room
    1–3 days. Repair/replace commands restore condition (cost to ledger). `Maintain` restores
    condition directly for now (OPS-1 later turns it into a task).
  - Nightly cleanliness decay and bed wear (−1 condition per 10 occupied nights).
  - Fact-tag notes for open stays: `ColdShower` (boiler broken), `WeakWifi` (attic without mesh).
- **Interfaces:** adds `HouseState::area_used()` and `area_cap(&HouseTuning)` (new helpers in
  `domain/house.rs`); `Room::quality()` stays the q formula.
- **Acceptance:** 124 m² house → cap 37.2 m²; converting attic (15) + small bedroom (11) with a
  shared bathroom (3 counted) fits, a third room does not. With monthly maintenance, boiler
  failures ≈ 1 per 3 years over 200 seeds; without ≈ 1 per year (±30%). Property test:
  condition always in 0–100.
- **As built:** system wear rates are 0.15–0.2 condition per day (`HouseTuning::systems`;
  boiler and heating 0.2), tuned to hit the boiler failure targets above.

### HHD-1: Household, needs and host stress

- **Crate:** `sim-household`, `sim-core/src/domain/household.rs`.
- **Depends on:** FND-0.
- **Scope:**
  - Needs and harmony for each member per the GDD table (privacy per guest night, teen shared
    bathroom −2/night, attention from host hours over 45/week, sleep from early breakfasts and
    late arrivals, space −30 once when a room is given up then +2/week back, pride from reviews).
  - Harmony thresholds (70, 40, 25, 10) with events; crisis counter (`crisis_days`).
  - Host: nightly sleep restores energy (9/h, sleep window 23–07 shortened by late events);
    stress rules; burnout at ≥90 for 3 days for 5–10 days; weekly reset of `hours_week`.
  - Commands: opening choice (sets host availability; income lines are RUL-2's), family time,
    day off, quiet hours, teen deal, courses (cost + hours + skill level).
  - Refine `HostState::log_work` if needed (keep its signature).
- **Acceptance:** default family starts at harmony 70; a 60-hour week with no family time
  drops partner attention; household harmony uses partner 0.4 / children 0.3. Burnout triggers
  after exactly 3 days at ≥90 in a unit test. Property: all needs and harmony in 0–100.

### DEM-1: Booking requests and acceptance

- **Crate:** `sim-demand` (modules `rate`, `guests`, `wtp`, `requests`),
  `sim-core/src/domain/guests.rs`.
- **Depends on:** FND-0. Reads calendar/stay/events state but does not need their crates.
- **Scope:**
  - Daily Λ(d) = 1.1 · S_month · W_weekday · E_event · V_channels · (1 + 0.12 (r − 8)) per open,
    bookable room; r clamped 6–10; V = 1 − ∏(1 − V_i) over listed channels, platform A new
    listing boost ×1.3 for 30 days; × `events.demand_mods`. Poisson draw on `StreamId::Demand`.
  - Each request: archetype by share (event-goers weighted up on event nights), party, nights,
    lead time → arrival, segment, traits, special need, 1–3 wishlist items (Keukenhof only
    mid-March–mid-May), name from `sim_content::names`, guest on `StreamId::Guests`.
  - WTP ~ LogNormal(ln(P_ref · q · (1 + 0.06 (r − 8)) · E^0.5), 0.2); request books only if price
    ≤ WTP × policy acceptance × channel acceptance. Quote one price per night
    (`BookingRequest::prices`: weekend price on Fri/Sat nights) and compare the average to WTP. Party > `max_guests` or a night over the cap
    or blocked/closed → no request.
  - Inbox: requests that pass go to `demand.requests` with a 24 h TTL; commands Accept, Decline,
    CounterOffer (accepted if ≤ WTP). Accept creates a `Booking` (status Confirmed), checks the
    guest cap and overlapping bookings again.
  - Price/calendar/channel commands from `DemandCommand`; registration-number check for listing
    is RUL-1's (leave a hook comment).
- **Acceptance:** with one good room at €105/€125, rating 8.0, platform A only, 365-day mean
  requests that would book give 40–55% occupancy if all accepted (report the number in the PR).
  July gets ≈2.4× January requests. Unit tests for Λ, V combination, WTP median, cap refusal.

### RUL-2: Money flows, KOR, VAT and tax

- **Crate:** `sim-rules` module `money` (+ `tax`), `sim-core/src/domain/rules.rs` and
  `finance.rs`. RUL-1 later adds `permit`/`inspection` modules in the same crate; keep
  `lib.rs` hooks thin and delegate to modules so both tickets touch different files.
- **Depends on:** FND-0.
- **Scope:**
  - Household flows on month end: partner income, household costs, host part-time income
    (opening choice), fixed business costs, channel manager fee.
  - Nightly revenue: for each booking checked in for tonight post `Booking::price_on(today)` as room revenue
    (`RoomRevenue`), platform/payment fee by channel, tourist tax collected (guests × €3.39 as a
    liability, posted as `TouristTaxCollected`), utilities (€4, €6 Nov–Mar). Cancellation payouts
    and no-show charges post here too when DEM-2 sets those statuses.
  - KOR: track `turnover_ytd`; warn at €16,000; the night that crosses €20,000 ends KOR from that
    moment. Off KOR: prices are VAT-inclusive; accrue output VAT (21% rooms, 9% breakfast share)
    and input VAT on costs; quarterly return posts `Vat` and pays tourist tax.
  - Year end: income tax on business profit with MKB exemption, self-employed deduction at
    ≥1,225 hours (`host.hours_year`), starter deduction year 1, brackets, health contribution,
    simplified credit. RUL-2 then resets `host.hours_year` (Household runs before Rules in the
    hook order, so HHD-1 must not reset it).
  - Overdraft: below zero accrues 1%/month interest; below −€2,500 or 60 days overdrawn emits
    `BankMeeting`. `TakeLoan` command at 7%.
- **Acceptance:** money is conserved (property test: balance = opening + entries). GDD benchmark
  check in a unit test: 168 nights at €115 + extras on KOR → no VAT lines; 201 nights off KOR →
  net VAT ≈ €3,250 (±10%). Tax on €12,620 profit computed by hand in a test.

### EVT-1: Event deck and storyteller

- **Crate:** `sim-events`, `sim-content/data/events.ron`, `sim-core/src/domain/events.rs`.
- **Depends on:** FND-0 (effects write fields that already exist).
- **Scope:**
  - Write 20 cards across all seven decks (GDD "Event cards") in `events.ron`.
  - Daily draw on `StreamId::Events`: rate × difficulty; filter by conditions and cooldowns;
    weights × season; storyteller rules (after 2 bad events in 7 days bad cards get ½ weight for
    a week; low cash → costly house failures ×0.7; quiet stretches raise social cards); at most
    one decision card per day.
  - Card instances with a deadline; `EventsCommand::Choose` applies effects and the seeded risk;
    unanswered cards auto-resolve with option 0 at the deadline.
  - Effect application for every `Effect` variant (cross-writes per the table).
  - Narration: request `EventFlavour` on draw, `Letter` for regulatory cards.
- **Acceptance:** 5–7 notable events per game month on Normal over 100 seeds (report); never two
  decision cards on one day; cooldowns respected (property test); every card in the RON file
  parses and every option's effects apply without panic (test that applies all).
- **As built:** `Effect::StayDelta` is now `StayDelta(f64, FactTag)` (the tag goes on the stay
  note), and `Effect::Fine(Cents)` was added (posted to `Account::Fines`, scaled by the
  difficulty's fine multiplier, always a cost). Since CLN-1, `Effect::Harmony` also shifts the
  members' recovering needs so it lasts weeks instead of fading in days.

### NAR-1: Narrator templates and validator

- **Crate:** `narrator`.
- **Depends on:** FND-0.
- **Scope:**
  - Templates: at least 3 variants per kind, chosen by `variant`; review templates combine a
    highlight phrase and a complaint phrase and match the score band's tone.
  - Validator: complaint tag must be reflected (keyword list per negative `FactTag`); sentiment
    word-list check against the band; names only from the card plus a landmark whitelist; no
    repeated sentences; profanity list; no digits except the letter fine.
  - Prompts: tune system/user messages to the spike's findings (no tone leakage, facts only).
  - An eval fixture set (`narrator/tests/fixtures/*.json`): 30 cards + known good/bad outputs;
    a test asserts the validator accepts the good and rejects the bad ones.
- **Acceptance:** all fixtures classified correctly; every `NarrationCard` variant renders a
  non-empty template that itself passes the validator (test over all variants and tags).

### CLN-1: Wave-1 cleanup

- **Crate:** `sim-events`, `sim-runner` (`bots.rs`), shared helpers in `sim-core` (`math.rs`,
  `world.rs`), call sites in `sim-calendar`, `sim-house`, `sim-household`.
- **Depends on:** all of wave 1.
- **Scope:** EVT-1 harmony effects act through the needs (`HouseholdState::adjust_need`) so
  HHD-1's nightly pull does not erase them; `Effect::Fine` always posts as a cost; the starter
  bot furnishes its room (bed, linen, decor) so it gets bookings; one shared
  `sim_core::math::clamp_finite` and `World::can_afford` replace local copies in the crates
  above. Copies left in `sim-demand` (`rate::clamp_rating`, `wtp`) for DEM-2 to switch.
- **Acceptance:** an event's harmony effect is still about half its size after two weeks
  (engine test); the starter bot books guests in a 120-day run.

---

## Wave 2

### DEM-2: Booking lifecycle and guest messages

- **Crate:** `sim-demand` (modules `lifecycle`, `messages`).
- **Depends on:** DEM-1.
- **Scope:** cancellations by policy rates (with late payouts posted via the ledger), no-shows
  (2%; card on file pays the night), `ArrivalDue`/`DepartureDue` events, fallback check-in at
  23:00 and check-out at 11:00 per the contract; pre-arrival messages (0–4 by chattiness) with
  reply effects (cancel ×0.6/×0.8/×1.3; host +0.3/+0.1/−0.3 as stay notes at check-in; wishlist
  revealed); ticket warnings with the miss-out table; double bookings without a channel
  manager; repeat guests (score ≥9 → 15% rebook within 18 months, direct, +0.01 website V);
  guest-noise complaints to goodwill.
- **Acceptance:** cancel rates within ±2 points of the policy table over 10k bookings; a guest
  warned 4+ weeks before arrival misses out 5% of the time; replay test still passes.
- **Follow-ups from wave 1 (assigned here):** the 23:00 fallback check-in (until it lands no
  booking ever becomes `CheckedIn`, so there is no revenue or stay); one shared "guest in the
  house tonight" definition used by every crate; decide what happens to bookings in a room
  that gets closed (`closed_until`); deduplicate the `events.demand_mods` multiplier
  (`EventsState::demand_mult` vs DEM-1's own fold in `rate.rs`); switch `sim-demand`'s local
  float clamps to `sim_core::math::clamp_finite`.

### OPS-1: Task board and paid help

- **Crate:** `sim-ops`.
- **Depends on:** DEM-2 (contract), HHD-1 (`log_work`), HOU-1 (cleanliness).
- **Scope:** create tasks from bookings (breakfast per morning with guests, check-in in the
  arrival window, turnover after checkout, laundry loads, mid-stay refresh for 3+ nights,
  shopping twice a week or delivery), messages/admin; auto-assign by priority to host, partner
  (mood), teen (deal, 0.85), staff; progress per tick with skill speed-up (8%/level) and energy;
  mistakes (2% + 0.3%/energy point under 50) lower quality; quality → stay samples
  (Cleanliness at check-in 1.5×, Breakfast, Host); check-in sets `CheckedIn`; costs to ledger
  (breakfast, toiletries, laundry, staff, delivery); stock and stock-outs; hire/fire with a
  seeded staff pool; burnout means staff or cancellations.
- **Acceptance:** one busy room costs the host 15–20 h/week (report from a 4-week run); two full
  rooms in summer reach 55–60 h without help; a task done late lowers its stay factor (test).

### STY-1: Stay score, reviews and rating

- **Crate:** `sim-stay`.
- **Depends on:** DEM-2 (contract), HOU-1, CAL-1 (weather for comfort).
- **Scope:** open/close stay records; nightly samples for Comfort (bed/linen tier, temperature
  vs weather, AC), Quiet (noise, insulation, kids, other guests), Amenities, Location (7.5 +
  tips), Value (`clamp(8 + 6 (P_fair − P)/P_fair, 0, 10)`); score = Σ w·q + delights − incidents
  + ε with ε ~ N(0, 0.3 + 0.4·pickiness), peak-end 1.5×; review chance (40% +25 extreme +10
  asked); publish 1–5 days later; Bayesian rating (prior by difficulty, 8.0 on Normal, × 5 reviews, >24 months half
  weight); tiers; review replies; `Review` narration request with 1–3 tags (top highlight, top
  complaint).
- **Acceptance:** pricing 20% above fair costs 0.15–0.4 points on average (test); careless vs
  good play fixtures give ratings in 7.0–7.8 vs 8.6–9.2 (report); rating maths unit-tested.

### RUL-1: Permit, inspections and neighbours

- **Crate:** `sim-rules` modules `permit`, `inspection`, `neighbours`.
- **Depends on:** RUL-2 (same crate; separate modules).
- **Scope:** permit application (paperwork task via ops when OPS-1 exists, otherwise direct),
  decision after ~8 weeks; registration number gate for platform listing (delist within 3 days);
  compliance items; weekly inspection roll `0.004 + 0.01·C_open + 0.03·F_platform + 0.02·(60−M)/60`;
  rule checks (guest cap, area cap, resident present, nachtregister gaps, fire safety, hygiene,
  legionella, music, whole-home rental); fines with repeat ×1.5, third serious violation
  withdraws the permit; municipality attitude and goodwill dynamics; tourism-pressure policy
  cards announced a season ahead.
- **Acceptance:** a clean player sees ~1 inspection per 4–5 years over 500 seeds; a careless one
  several a year; paid stays without a permit are flagged; permit withdrawal on the third serious
  violation (test).
- **Follow-ups from wave 1 (assigned here):** honour `events.inspection_due` (EVT-1's
  `Effect::Inspection` sets it; nothing reads it yet); late-cancellation payouts indexed by the
  booking's policy; fines (`Account::Fines`) are not deductible in RUL-2's income tax.

### UI-1: Management panels

- **Crate:** `game` (`src/ui/bookings.rs`, `pricing.rs`, `house.rs`, `money.rs`; register in
  `ui/mod.rs`).
- **Depends on:** DEM-1, HOU-1 merged (types exist already, so work can start in wave 1's tail).
- **Scope:** new-game screen (seed, difficulty, opening choice); inbox with accept/decline/counter;
  pricing and calendar (block nights, min stay, channels, policy); house panel (roles, area
  budget meter, furnish, upgrades, systems with condition bars, repair); money panel (cash,
  this month's lines by account, KOR meter). Every action is a `PlayerCommand`; show the
  expected effect before commit where the GDD asks for it.
- **Acceptance:** wasm build size reported in the PR; a manual play script in the PR (screens
  captured with the native build or headless screenshot) shows converting the attic, pricing it
  and accepting a booking.

### NAR-2: WebLLM backend in a Web Worker

- **Crate:** `narrator-webllm`, `web/narrator-worker.js`.
- **Depends on:** NAR-1.
- **Scope:** worker script loading WebLLM 0.2.89 (pinned CDN URL as in the spike), model tiers
  (Qwen3 1.7B default, 0.6B small), JSON-schema mode, `<think>` stripping, progress reporting;
  Rust side with `wasm-bindgen`/`web-sys` posting jobs and buffering results; WebGPU feature
  detection → tier; "AI guests" toggle and download progress in the top bar; GPU-sharing pause
  when frame time is over budget.
- **Acceptance:** native build unaffected (cfg-gated); wasm build passes CI; manual test notes
  in the PR from a WebGPU browser (time per review, fallback rate over 20 reviews).

---

## Wave 3

### PRG-1: Campaign, Life score and fail states

- **Crate:** `sim-engine/src/progress.rs`, `sim-core/src/domain/progress.rs`.
- **Depends on:** OPS-1, STY-1, RUL-1.
- **Scope:** Life score parts (money vs no-B&B baseline net worth, family, reputation, community,
  compliance) daily; chapter goals; fail states with two weeks' warning; endings by profile.
- **Acceptance:** idle bot Life score is stable; a fail state is always preceded by a warning at
  least 14 days earlier (property test over seeds).

### BOT-1: Bots and balance report

- **Crate:** `sim-runner`; CI job (report-only) in `.github/workflows/balance.yml`.
- **Depends on:** OPS-1, STY-1 (RUL-1, PRG-1 for full reports).
- **Scope:** Balanced, Greedy, Cosy, Rule-breaker and Lazy strategies; a yearly summary per run;
  `--report` that prints the GDD targets table with actual values over N seeds; nightly/workflow
  dispatch job uploading the CSV.
- **Acceptance:** 1,000 seeds × 5 bots × 1 year finishes in under 10 minutes in CI.
- **Note:** the starter bot already furnishes its room (done in CLN-1); new bots must furnish
  a bed too, or the room is never bookable.

### UI-2: Decision cards, reviews, family and tasks

- **Crate:** `game` (`src/ui/cards.rs`, `reviews.rs`, `family.rs`, `tasks.rs`).
- **Depends on:** STY-1, EVT-1, OPS-1, HHD-1.
- **Scope:** decision-card modal with risk levels (auto-pause), reviews feed with narrated text
  (mark seen), reply buttons, family panel with needs bars and family-time actions, task board
  with drag-to-assign.

### UI-3: House view

- **Crate:** `game` (`src/house_view/`).
- **Depends on:** UI-1.
- **Scope:** Bevy 2D cutaway of the three floors; rooms coloured by role; guests and family as
  sprites moving between rooms by phase; day/night tint; click a room to open its panel.

### SAV-1: Saves

- **Crate:** `sim-engine/src/save.rs`, `game` (`src/persist.rs`).
- **Depends on:** PRG-1, NAR-2.
- **Scope:** save = world + command log + narrator `TextStore`, compressed; IndexedDB on wasm,
  file on native; export/import; version field and a migration test.

---

## Wave 4

### BAL-1: Balance pass

- **Crate:** `sim-content/data/tuning.ron` (data only), plus tests.
- **Depends on:** BOT-1, PRG-1.
- **Scope:** run the bots, adjust tuning until the GDD "Targets for playtests and bots" table is
  met, and pin a golden-seed test (365-day run, fixed bot) with the resulting end state.
