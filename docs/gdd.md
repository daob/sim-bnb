# SimBnB game design document

Proposal · 2 December 2026 · Living version: https://claude.ai/artifact/UaCHvzF6fC2MtnEucJxFXH

SimBnB is a cosy-but-honest management sim: you turn spare rooms in your Diemen family home into a legal B&B, and you win by building a business that pays without breaking your household. This proposal fixes the full mechanic set, with starting numbers grounded in the Diemen research (2 December 2026 snapshot). Every number is a tuning default, meant to be changed in playtests.

## Vision and design principles

**Player fantasy.** "I opened my home to strangers, and it became a small, good business and a better home." The player is host, cleaner, cook, bookkeeper and parent at once.

**Four pillars**

1. **Home first.** The house is a family home that also hosts guests, never a hotel. Every guest-side gain costs something on the family side: space, time, quiet or privacy.
2. **Real rules, playful tone.** Dutch and Diemen rules (4 guests, 30% and 50 m², permit, nachtregister, tourist tax, KOR) are the level design. The game explains them in plain words and never lectures.
3. **Small numbers that matter.** One or two rooms, four guests, a few hundred euros a week. Each booking, review and broken boiler is felt.
4. **Stories from systems.** Guests, family and neighbours generate stories from the simulation state, and the language model only puts words to them.

**Design principles**

- **The simulation decides, the model narrates.** All numbers (bookings, prices, scores, stars, fines, moods) come from deterministic Rust rules with a seeded random generator. The in-browser language model only writes text around facts the engine has already fixed. A replay with the same seed gives the same game, with or without the model.
- **Realism within reason.** Use real rule values and real cost scales. Compress time and admin where realism stops being fun. A rule that exists is modelled; a rule that only adds forms is abstracted into one click.
- **Every trade-off is visible.** Before the player commits, the UI shows the expected effect on money, time, family and risk.
- **No dead ends without warning.** Fail states are telegraphed for at least two in-game weeks.
- **Short sessions, long arcs.** A game day takes about a minute at normal speed; quiet stretches skip by in seconds, so a full game year takes about 3–5 hours.

## Setting: the Diemen house

The default game starts in a terraced family house in Diemen-Noord: 124 m² over three floors, a small back garden, street parking, and 10 minutes' walk to Diemen station. The Diemen rules give a B&B cap of min(30% × 124, 50) = **37.2 m²**, which fits one guest room comfortably and two only with a shared bathroom.

**The starting house**

| Space | Floor | Size | Starts as | Can become |
| --- | --- | --- | --- | --- |
| Attic room | 2nd | 15 m² | Storage | Guest room 1 (en-suite possible, +4 m²) |
| Small bedroom | 1st | 11 m² | Child's room | Guest room 2, if the kids share |
| Study | 1st | 8 m² | Partner's home office | Single guest room, or linen room |
| Family bathroom | 1st | 6 m² | Family only | Shared with guests (counts 3 m²) |
| Living and kitchen | Ground | 42 m² | Family | Breakfast corner (counts half if shared) |
| Garden | Ground | 30 m² (outside) | Family | Terrace, bike shed, guest seating |

The floor-area budget is a live counter in the UI: guest rooms count fully, shared spaces count half, family-only spaces count zero.

**The household (default)**

- **You**, the host. Leaving a job to start the B&B is the opening choice (see Progression).
- **Partner**, works four days a week, net €3,100 a month. Helps with breakfast if their mood is good.
- **Teen (14)**, values bathroom time, privacy and Wi-Fi. Can earn pocket money doing turnovers.
- **Child (8)**, wakes early, loud on weekends, loves chatty guests.
- **Cat**, a mild bonus with most guests and an allergy risk with some.

Other starts (solo host, retired couple, young couple with a baby) change the household and the starting money. They use the same rules.

**The neighbourhood map** is a stylised Diemen with the real anchors guests ask about: Diemen station and Diemen-Zuid metro, Diemerpark and the IJmeer shore, the shopping centre, Amsterdam centre (about 20 minutes by train), the ArenA, Ziggo Dome and AFAS Live cluster (about 15 minutes), Science Park (about 10 minutes by bike) and Muiden castle. Travel times are approximate and should be checked before release. The map is mostly for flavour and demand; the player builds only inside their house and garden.

**Starting money (default)**

| Item | Amount |
| --- | --- |
| Savings | €9,000 |
| Partner income | +€3,100 / month |
| Mortgage, energy, insurance, groceries, school | −€2,650 / month |
| Household margin before the B&B | +€450 / month |

The B&B has to beat that thin margin and pay back the setup costs, while the household keeps working.

## Time model and core loop

The game runs on a fixed 10-minute tick (144 ticks per game day) on a real 2027 calendar with Dutch holidays and the event calendar. The player plans weekly, works daily, and watches money, reputation and the household react.

**Time**

| Unit | Length | What happens |
| --- | --- | --- |
| Tick | 10 game minutes | Tasks progress, guests move, needs decay, incidents roll |
| Day | 144 ticks, 1 real minute at 1× | Five phases: Breakfast 06–10, Turnover 10–15, Arrivals 15–20, Evening 20–23, Night 23–06 |
| Week | 7 days | Sunday-evening planning screen; neighbour and family check-in |
| Month | Calendar month | Bills, partner salary, household costs, platform payouts |
| Quarter | 3 months | Tourist tax return; VAT return if not on KOR |
| Year | 365 days | Income tax, permit and insurance renewals, yearly report card |

Speeds are pause, 1× (a day per minute), 2× (30 s) and 4× (15 s). The game auto-pauses on any decision card, and on a new booking request unless the player turns that off. A **skip** button (⏩) runs about two days per second until something needs the player: a decision card, a booking request, or a task running late. A quiet February then costs seconds. This keeps a full calendar year honest without making it slow.

**Pacing: rules, not clicks.** The player acts at three time scales: bookings arrive days apart, guest messages need an answer within 12–24 game hours, and tasks finish within a game hour. One clock speed cannot suit all three, so, as with zoning in SimCity, the fast things are standing rules the player sets once: who usually does each kind of task, which booking requests are accepted automatically (instant book), and how guest messages are answered (reply policy). Single tasks, requests and messages can still be handled by hand as an override. Only real decisions stop the clock.

**The core loop**

1. **Plan** (weekly): set prices and minimum stays, open or block nights, pick channels, agree family rules, book help.
2. **Fill**: the demand model turns the plan into booking requests. The player accepts, declines or counter-offers.
3. **Host**: each stay creates tasks (check-in, breakfast, turnover, messages). The player, family and staff do them with limited time and energy.
4. **Judge**: at checkout the engine scores the stay and decides if a review is written, and its score.
5. **Grow**: reviews move the rating, which moves demand and price power. Money funds upgrades, which raise quality.
6. **Cope**: every loop drains energy, family harmony and neighbour goodwill. The player spends time and money to restore them, or pays later in events.

The tension sits between loops 5 and 6: the growth loop rewards more nights and more rooms, and the coping loop punishes them.

```mermaid
flowchart LR
  Plan["Plan: prices, calendar"] --> Fill["Fill: booking requests"] --> Host["Host: tasks, breakfast"] --> Judge["Judge: stay score, review"] --> Grow["Grow: rating, upgrades"]
  Grow -- "more demand and price power" --> Plan
  Host -- drains --> Cope["Cope: energy, family, neighbours"]
  Cope -- "limits quality" --> Host
  Grow -- "more rooms, more strain" --> Cope
```

The blue Cope box is the brake: it is fed by every stay and by every growth step, and when it runs low it lowers the quality of the hosting itself.

**Player verbs**

| Area | Actions |
| --- | --- |
| House | Convert rooms, furnish, repair, upgrade systems (boiler, Wi-Fi, insulation) |
| Calendar | Prices per night, minimum stay, discounts, block dates, cancellation policy |
| Channels | List on platforms, build own website, answer messages, reply to reviews |
| Daily work | Assign tasks to self, family or staff; set breakfast menu; restock |
| Household | Family time, house rules, quiet hours, chores, pocket-money deals |
| Admin | Permit, registration number, nachtregister, tax returns, insurance |
| People | Hire a cleaner or innsitter, talk to neighbours, join the host network |

## Rules and regulation

The rules are the level design: they set hard caps, create paperwork tasks, and make cutting corners a real gamble. The game models each rule as a check the engine can run, with a cost to comply and a risk if you don't.

**Rule set: Diemen (default)**

| Rule | Game check | Cost to comply | If broken |
| --- | --- | --- | --- |
| B&B permit | Needed before any paid stay | Application task (2 h) + fee; about 8 weeks to decide | Unpermitted stays: fine + permit refused for 1 year |
| Registration number | Needed to list on platforms | 15 min online, free | Platforms delist within 3 days; direct bookings still possible but illegal |
| Max 4 guests at once | Sum of guests in the house | None | Fine per extra guest; neighbour goodwill −10 |
| Max 30% and 50 m² | Floor-area counter (shared space counts half) | Limits building | Build blocked by default; a "risky build" toggle allows it and raises inspection odds |
| Resident present | Host, partner or a live-in innsitter sleeps at home each guest night | Blocks family trips, or costs an innsitter | Serious violation |
| Nachtregister | One entry per booking at check-in | Part of check-in (5 min) | Missing entries found at inspection: fine per gap |
| Fire safety | Smoke detector per floor, extinguisher, fire blanket | About €140 once | Fine; incident damage doubles in a fire event |
| Food hygiene | NVWA registration + hygiene plan; hygiene stat on the kitchen | Weekly 30-min clean task | Fine; guest illness event |
| Legionella | Flush taps in unused rooms monthly | 15 min per month | Rare illness event, fine |
| Breakfast music | Licence if music plays in shared rooms | Yearly fee | Small fine |
| Lodging + breakfast only | No dinners, no paid alcohol | None | Fine; repeated: permit at risk |
| Good landlordship | House rules posted, 24-hour contact set | One-time setup | Complaints count double |
| Whole-home holiday rental | Not allowed in Diemen | None | The biggest fine; permit withdrawn on repeat |

The fine amounts in Diemen's 2026 fines annex could not be read. Until they are, the game uses the Amsterdam private-host fines from the research (€1,500 to €9,000), with ×1.5 for a repeat within four years. A third serious violation withdraws the permit.

**Inspections**

The engine rolls an inspection once per week:

```latex
p_{\text{inspect}} = 0.004 + 0.01 \cdot C_{\text{open}} + 0.03 \cdot F_{\text{platform}} + 0.02 \cdot \frac{60 - M}{60}
```

Here C\_open is the number of open neighbour complaints, F\_platform is 1 when platform data shows a breach (for example a 5-guest booking), and M is the municipality attitude (0–100, start 60; the last term is zero when M ≥ 60). A clean player sees about one inspection every four to five years; a careless one sees several a year. Inspections are announced for most checks and unannounced after complaints.

**Municipality attitude** (0–100) drops with complaints and violations, and rises slowly with clean inspections, local suppliers and community events. It sets inspection odds and how lenient the hardship clause is.

**Regional policy track.** A hidden "tourism pressure" value for the Amsterdam region rises each year. Past thresholds, scripted policy cards fire: a tourist tax rise, a permit quota for new hosts, or a night cap. Each card is announced one season ahead, so players can adapt. This models the research's escalation ladder without making it random.

**Abstractions.** KvK registration, insurance and lender consent are one "set up the business" checklist with a fee each. Tax returns are a short review screen, not a form. Paperwork costs time (hours), not clicks.

## Economy

One well-run guest room in Diemen earns about €23,000 a year in room revenue and about €12,000 before income tax, which lands it just above the €20,000 KOR line. That cliff is deliberate: it is the first big strategic choice of the game.

**Money flows**

```latex
\text{Profit} = \sum_{\text{stays}} \big(P \cdot n + E\big) - \sum_{\text{stays}} \big(c_{\text{turn}} + n \cdot (c_{\text{util}} + g \cdot (c_{\text{bfast}} + c_{\text{toil}}))\big) - \text{fees} - \text{fixed} - \text{VAT}
```

P is the nightly price, n the nights, g the guests, E extras (bike hire, late checkout). Fees are channel commission and payment costs. Tourist tax (€3.39 per guest per night) is collected from guests and paid on, so it only touches profit when the player includes it in the price.

**Default cost table**

| Cost | Basic | Good | Premium | Basis |
| --- | --- | --- | --- | --- |
| Breakfast | €4 | €6 | €9 | per guest per morning |
| Toiletries | €1.50 | €2.50 | €4 | per guest per night |
| Utilities | €4 (€6 Nov–Mar) |  |  | per occupied room-night |
| Laundry and supplies, DIY | €9 |  |  | per turnover |
| Laundry service | €16 |  |  | per turnover, saves 1 h |
| Cleaner | €22 per hour |  |  | about 2 h per turnover |
| Platform commission | 15% |  |  | of booking value |
| Payment processing (direct) | 2.5% |  |  | of booking value |
| Fixed (insurance, software, website, music licence) | €80 |  |  | per month |
| Maintenance reserve | 3% |  |  | of revenue, spent through wear events |

**Setup costs**

| Item | Cost |
| --- | --- |
| Furnish a guest room (basic / good / premium) | €2,500 / €4,000 / €6,000 |
| Add an en-suite shower room | €12,000 |
| Fire-safety kit | €140 |
| Permit, KvK and setup checklist | €400 (placeholder) |
| Photos and listing | €0 DIY or €250 photographer (+0.3 listing quality) |

**VAT and the KOR cliff**

- On KOR (the default): no VAT charged, none reclaimed, no VAT returns. Allowed while turnover stays under €20,000 per calendar year.
- The engine tracks year-to-date turnover. At €16,000 it warns. The booking that crosses €20,000 ends KOR from that moment.
- Without KOR, prices are VAT-inclusive: rooms at 21% (research says lodging VAT rose to 21% in 2026; not confirmed for B&Bs) and breakfast at 9%. VAT on costs can be reclaimed. A quarterly return takes 1 hour.
- Effect: leaving KOR costs about 15% of room revenue net of reclaimed VAT. It only pays once revenue is well above the line, at about €26,000 or more. So the player either caps nights and prices to stay small, or commits to a second room.

**Income tax (yearly)**

```latex
\text{Taxable} = (1 - 0.127) \cdot \big(\text{Profit} - 1200 \cdot [h \ge 1225] - 2123 \cdot [\text{starter}]\big)
```

The 2026 brackets (35.75% / 37.56% / 49.50%) and the 4.85% health contribution apply to the host's taxable profit. The general tax credit is simplified to one approximate allowance, which the team should check. Hours h are logged automatically from tasks, so the 1,225-hour test shows up as a yearly progress bar: about 24 hours a week, which one room rarely reaches and two rooms usually do.

**Cash and failure.** Bills are due monthly. Cash may go to −€2,500 (overdraft, 1% interest per month). Below that, or overdrawn for 60 days in a row, the bank calls a meeting: sell an upgrade, take a loan at 7%, or the partner takes extra hours (family harmony −15).

## Demand and booking model

Bookings come from a seeded stream of booking requests whose rate depends on season, weekday, events, visibility and rating, and whose acceptance depends on price against each guest's willingness to pay. Tuned defaults give 40–50% occupancy in year one and 60–72% for a mature, well-rated room, in line with the 45–70% small-B&B range in the research.

**Request rate**, per open room, per day:

```latex
\Lambda(d) = 1.1 \cdot S_{\text{month}} \cdot W_{\text{weekday}} \cdot E_{\text{event}} \cdot V_{\text{channels}} \cdot (1 + 0.12\,(r - 8))
```

r is the rating on a 10-point scale (Booking-style), clamped to 6–10. Each request carries a guest segment, party size, arrival date (drawn from a lead-time curve per segment), length of stay and willingness to pay.

| Month | Jan | Feb | Mar | Apr | May | Jun | Jul | Aug | Sep | Oct | Nov | Dec |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| S_month | 0.55 | 0.60 | 0.85 | 1.15 | 1.20 | 1.20 | 1.30 | 1.30 | 1.15 | 1.00 | 0.70 | 0.80 |

The monthly multipliers average about 0.98. Keukenhof season (mid-March to mid-May) lifts spring to nearly summer levels, and July and August get 2.4 times the requests of January.

- **Weekday W**: Mon–Thu 0.8, Fri 1.25, Sat 1.35, Sun 0.7. Business travellers flatten this curve.
- **Events E**: ArenA or Ziggo Dome concert night ×2.5, King's Day ×2.0, ADE (5 nights in October) ×1.8, Pride week ×1.5, New Year's Eve ×2.0, Christmas markets ×1.2. The event calendar is data, so new events need no code.

**Will they book?** A request books if price ≤ willingness to pay:

```latex
\text{WTP} \sim \text{LogNormal}\big(\ln(P_{\text{ref,seg}} \cdot q \cdot (1 + 0.06\,(r - 8)) \cdot E^{0.5}),\ 0.2\big)
```

P\_ref per segment is €75 (budget), €105 (standard) or €140 (comfort). The room quality factor q runs 0.8–1.3 (see House). Events raise what guests will pay by the square root of the event multiplier, so a ×2.5 concert night supports about +58% on price. Party size is checked against the 4-guest cap before price.

**Channels**

| Channel | Visibility V | Fee | Notes |
| --- | --- | --- | --- |
| Big platform A | 1.0 | 15% | New-listing boost ×1.3 for the first 30 days |
| Big platform B | 0.7 | 3% host + guest fee | Guest fee lowers acceptance by 10% |
| Own website | 0.05 at start, up to 0.6 | 2.5% payment | Grows with website level, repeat guests and word of mouth |
| Host network referrals | event-driven | 0% | Overflow guests from befriended hosts |

V for several channels is 1 − ∏(1 − V\_i), so a second platform adds less than the first. A shared calendar (channel manager, €15/month) prevents double bookings; without it, each extra channel adds a 2% chance per booking of a double-booking event.

**Repeat guests and word of mouth.** A guest who gives 9 or more has a 15% chance to rebook within 18 months, always direct, and adds +0.01 to own-website visibility. This is the slow path to the 60/40 direct/platform mix the research names as a target.

**Cancellation policy**

| Policy | Acceptance | Cancel rate | Late-cancel payout |
| --- | --- | --- | --- |
| Flexible | ×1.10 | 12% | 0% |
| Moderate | ×1.00 | 7% | 50% within 5 days |
| Strict | ×0.85 | 3% | 100% within 14 days |

No-shows happen on 2% of bookings; a card on file turns a no-show into a paid night.

**Pricing tools** unlock over time: a fixed price, then weekday/weekend prices, minimum stays for peak nights, length-of-stay discounts, and late in the game an "auto-price" helper that suggests a price from the same model the engine uses.

## Guests, satisfaction and reviews

Nine guest archetypes, each with its own needs weights, stay pattern and quirks, drive both demand and review scores. A stay's score is a weighted sum of what the engine measured during the stay, adjusted for incidents, delights and price; the review the guest writes is decided entirely by that score.

**Archetypes (Diemen mix)**

| Archetype | Share | Party | Stay | Lead time | Weights most | Quirks |
| --- | --- | --- | --- | --- | --- | --- |
| City sightseers | 28% | 2 | 2–4 nights | 3–8 weeks | Location tips, clean, breakfast | Ask about museums and transit |
| Event-goers | 14% (spikes) | 2–4 | 1 night | 1–12 weeks | Value, late checkout | Return at 1 a.m.; noise risk |
| Business travellers | 12% | 1 | 1–3 weekdays | 3–14 days | Wi-Fi, desk, quiet, early breakfast | Need an invoice; rarely chat |
| Visiting family | 10% | 2–4 with kids | 3–7 nights | 4–12 weeks | Parking, flexibility, space | Kids play with your kids |
| Science Park visitors | 8% | 1–2 | 2–7 nights | 2–6 weeks | Desk, quiet, conversation | Long breakfast talks |
| Romantic getaways | 8% | 2 | 2 nights | 2–8 weeks | Privacy, en-suite, small extras | Anniversary or babymoon request |
| Cyclists and nature | 7% | 2 | 1–2 nights | 0–7 days | Bike storage, big breakfast | Arrive wet; leave at 7 a.m. |
| Budget travellers | 8% | 1–2 | 2–3 nights | 0–14 days | Value | Haggle; chatty |
| Long-stay movers | 5% | 1 | 7–28 nights | 1–4 weeks | Value, laundry, kitchen access | Push the "breakfast only" rule |

Every guest also gets hidden traits (0–1): chattiness, tidiness, noise, pickiness, review habit, and a chance of a special need (diet, allergy, mobility, pet). About 3% are "difficult" guests, drawn from the incident deck. The seed fixes all of this at booking time, so a guest is the same guest on every replay.

**Why they come: attraction wishlists.** Every guest arrives with one to three must-see places, drawn from their archetype and the season. Most are the classic Amsterdam-area sights, and Diemen's job is to get guests there easily.

| Attraction | Who wants it most | When | Game effect |
| --- | --- | --- | --- |
| Amsterdam centre and canals | Almost everyone, sightseers and budget travellers most | All year | Baseline reason to visit; Location factor depends on the train or metro tip |
| Rijksmuseum | Sightseers, Science Park visitors, couples | All year | Rainy-day favourite; weather shifts wishes toward museums |
| Van Gogh Museum | Sightseers, couples, international first-timers | All year | Timed tickets: advising guests to book ahead is a delight (+0.3) |
| Anne Frank House | Sightseers, families, international first-timers | All year | In peak season, tickets must be booked 4–6 weeks ahead; see the warning mechanic below |
| Keukenhof | Sightseers, couples, older guests, Asian and American tourists | Only mid-March to mid-May | Drives the spring peak; guests need a bus or tour tip |
| Zaanse Schans | Sightseers, families, first-timers | All year, best spring to autumn | Day trip; early breakfast request |
| ArenA, Ziggo Dome, AFAS Live | Event-goers | Event nights | Event multiplier; late return |
| Diemerpark, IJmeer, Muiden castle | Cyclists, families, repeat guests | Spring to autumn | Bike hire; local-tip delights |

A wish that the guest fulfils with the host's help adds a delight; a wish that fails (sold-out tickets, wrong bus, Keukenhof closed) is a small incident. Guests who get good tips mention them in reviews, which the model writes from a fact tag such as "great\_keukenhof\_tip".

**Pre-arrival messaging.** Most guests send messages between booking and arrival: questions, plans, small talk. The number depends on chattiness (0–4 messages), and each reply takes the host 5–10 minutes. Replying is a real time cost, but it pays back:

| Host behaviour | Time | Cancel rate | At check-in | Other effects |
| --- | --- | --- | --- | --- |
| Replies personally, within 12 hours | 5–10 min per message | ×0.6 | Host +0.3 ("felt like visiting a friend") | Reveals the guest's wishlist early; breakfast chat more likely |
| Saved replies (unlocked after 20 stays) | 2 min per message | ×0.8 | Host +0.1 | Reveals the wishlist |
| Slow (over 24 hours) or no reply | 0 | ×1.3 | Host −0.3 | Wishlist stays hidden until check-in |

The model writes the guest's messages and the host's chosen reply; the engine fixes which reply type was picked and its effects.

**Warn about big attractions.** In peak season (Keukenhof season, summer and holidays), tickets for the Anne Frank House, the Van Gogh Museum and the Keukenhof must be reserved 4–6 weeks ahead. Once a guest's wishlist is known, the host can send a booking tip (2 minutes):

| Situation | Chance the guest misses out | Effect on score |
| --- | --- | --- |
| Warned, 4+ weeks before arrival | 5% | +0.2 delight ("thoughtful host") |
| Warned, under 4 weeks before arrival | 25% | No delight |
| Not warned, peak season | 50% | −0.5 if they miss out (a bit disappointed) |
| Not warned, off-peak | 15% | −0.5 if they miss out |

This ties messaging, attractions and lead time together: early, personal contact lets the host warn guests in time.

**Stay score.** During a stay the engine samples eight factors, each 0–10:

| Factor | Measured from |
| --- | --- |
| Cleanliness | Room and bathroom state at check-in and each morning |
| Comfort | Bed, linen and furniture tier; temperature vs weather |
| Breakfast | Menu tier, freshness, on time, diet needs met |
| Host | Check-in done well, time spent chatting, messages answered fast |
| Quiet | Noise events at night (other guests, kids, street, events) |
| Amenities | Wi-Fi, desk, parking, bikes, en-suite vs shared bathroom |
| Location | Fixed by the house (Diemen-Noord: 7.5), plus good local tips |
| Value | Price against a fair price for this room |

```latex
\text{Score} = \sum_f w_f\, q_f \;+\; \sum \text{delights} \;-\; \sum \text{incidents} \;+\; \varepsilon,\quad \varepsilon \sim N(0,\ 0.3 + 0.4\,\text{pickiness})
```

Weights w\_f come from the archetype and sum to 1. The value factor is q\_value = clamp(8 + 6 × (P\_fair − P) / P\_fair, 0, 10), so pricing 20% above fair costs about 0.15 to 0.4 points overall. Check-in and the last breakfast count 1.5× (the peak-end effect). Incidents subtract 0.5–3 points, and a well-handled incident gives half of it back. Delights (a birthday cake, a perfect tip, the cat) add 0.3–1.

**Reviews**

- A guest writes a review with probability 40%, +25 points if the score is ≤ 5 or ≥ 9.5, +10 points if the host asked politely at checkout.
- The engine fixes the score, the sub-scores and one to three fact tags ("great breakfast", "thin walls", "cat!"). The language model turns those into text, and never changes them.
- The displayed rating is a Bayesian mean with a prior of 8.0 worth 5 reviews. Reviews older than 24 months count half. Stars on platform B are the score divided by two.
- The host can reply to a review (15 minutes). A calm reply to a bad review recovers 2% acceptance for 90 days. A defensive reply costs 3%.

**Social play.** Breakfast talk costs host time and raises the Host factor. Guests who chat with a good host reveal more of their story, may leave a gift or return, and sometimes become "friends of the house" who send referrals. Guests with a high noise trait can lower other guests' Quiet score and the neighbours' goodwill.

## House, rooms and upgrades

The house is an isometric cutaway on a 0.5 m grid, where every room has a size, a role (guest, family or shared) and a quality, and every house system wears down. Building happens only inside the existing walls and garden, so the floor-area budget is the main constraint on growth.

**Room quality q** (0.8–1.3) feeds willingness to pay and the Comfort and Amenities factors:

```latex
q = 0.8 + 0.1\,t_{\text{bed}} + 0.1\,[\text{en-suite}] + 0.05\,t_{\text{decor}} + 0.05\,[\text{size} \ge 14\,\text{m}^2] + 0.05\,[\text{desk or AC}]
```

The tiers t\_bed and t\_decor run 0–2. A basic room with a shared bathroom scores 0.8; a premium en-suite attic scores 1.3.

**Furnishing tiers**

| Item | Basic | Good | Premium | Wear |
| --- | --- | --- | --- | --- |
| Bed and mattress | €600 | €1,400 | €2,600 | −1 condition per 10 nights |
| Linen sets (need 3 per room) | €60 | €110 | €200 | Replace after about 150 washes |
| Decor and furniture | €800 | €1,500 | €2,400 | Slow; damage events |
| Breakfast set-up | €300 | €700 | €1,500 | Sets the breakfast tier ceiling |

**House systems** each have a condition from 0 to 100. Daily failure odds rise steeply as condition drops:

```latex
p_{\text{fail}} = p_0 \cdot \big(1 + 3\,(1 - c/100)^2\big)
```

| System | p₀ per day | What it does | Failure event |
| --- | --- | --- | --- |
| Boiler | 0.0008 | Hot-water capacity: showers per hour | Cold showers, €350 repair or €2,800 new |
| Wi-Fi | 0.002 | Signal per floor (attic is weak at start) | Business guests lose 2 points |
| Plumbing | 0.0005 | Bathrooms usable | Leak: room closed 1–3 days |
| Heating and cooling | 0.0006 | Room temperature vs weather | Heatwave without AC: Comfort −2 |
| Insulation | none | Noise passing between rooms | (No failure; sets the Quiet factor) |
| Smoke detectors | 0.001 | Fire-safety check | Beeping battery at 3 a.m.; inspection fine |

A maintenance task (0.5–2 h, small cost) restores condition. With a monthly maintenance routine, the default house sees about one boiler failure in three years; without it, about one a year.

**Upgrades**

| Upgrade | Cost | Effect | Trade-off |
| --- | --- | --- | --- |
| En-suite shower room | €12,000 | q +0.1, family bathroom freed | Uses 4 m² of the budget |
| Soundproofing | €1,800 per room | Quiet +2, fewer family–guest clashes | None besides cost |
| Smart lock and self check-in | €250 | Late arrivals without waiting up; saves 30 min | Host factor −0.3; nachtregister needs a remote ID step |
| Air conditioning | €1,200 per room | Comfort holds in heatwaves | Energy cost +€2 per hot night |
| Guest bikes | €300 each | Rent at €12 per day; cyclists love it | Needs a shed (€900) |
| Washer-dryer upgrade | €900 | Laundry time −30% | None |
| Mesh Wi-Fi | €250 | Attic signal fixed | None |
| Private family doorbell | €150 | Guests ring the right door; family privacy +5 | None |
| Garden terrace | €2,000 | Breakfast outside in summer, delights +0.3 | Garden becomes shared space |
| Channel manager | €15 per month | No double bookings | Monthly cost |

Family-side upgrades (a teen room makeover, a quiet family lounge, a home office for the partner) cost money and earn harmony instead of revenue. They are the counterweight that keeps the house a home.

## Operations: tasks, time and energy

Every stay generates timed tasks that someone in the household (or paid help) must do, and the host's energy and stress decide how well they get done. One busy room costs the host about 15–20 hours a week; two full rooms in summer reach the 55–60 hours the research describes as typical for owners in season.

**Task list**

| Task | Time | When | Who can do it |
| --- | --- | --- | --- |
| Breakfast | 45 min + 15 min per guest | 07:30–10:00 | Host, partner, staff |
| Breakfast chat | 0–30 min (player's choice) | During breakfast | Host, partner |
| Check-in and nachtregister | 20 min | Guest's arrival window | Host, partner, innsitter; smart lock with remote ID |
| Turnover | 90 min (+20 en-suite) | Between 11:00 and the next arrival | Host, partner, teen, cleaner |
| Laundry | 20 min hands-on per load; 2 loads per turnover | Any time | Host, teen; laundry service |
| Mid-stay refresh | 20 min | Stays of 3+ nights | Host, cleaner |
| Shopping | 60 min | Twice a week, or delivery for €7 | Host, partner |
| Messages and admin | 10 min per booking + 20 min per day | Any time; slow answers cost Host score | Host |
| Maintenance | 0.5–2 h | Scheduled or after failure | Host (DIY skill), contractor |

Tasks sit on a task board with deadlines. The game auto-assigns by priority, and the player can drag a task to another person or time slot. A task done late or badly lowers the matching stay factor.

**Skills.** The host has five skills (cooking, cleaning, hospitality, admin, DIY) from 1 to 5. Each level cuts the task's time by 8% and raises its quality. Skills rise with practice and from short courses (for example a hospitality course, €250 and 8 hours).

**Energy and stress (host)**

- **Energy** (0–100) drops 10 per hour of physical work, 6 per hour of guest contact and 5 per hour of admin. Sleep restores 9 per hour. A late arrival after 22:00 or a night incident cuts sleep.
- **Stress** (0–100) rises 2 per hour worked while energy is under 30, 5 per overdue task and 3–15 per incident. It falls with days off (−20), family time (−5 per hour) and a hobby slot (−8).
- **Mistakes**: each task has a 2% error chance, plus 0.3% per energy point under 50. Errors show up as a missed spot, burnt toast or a forgotten towel, and lower one factor.
- **Burnout**: stress at 90 or more for 3 days takes the host out for 5–10 days. Bookings must be covered by staff or cancelled.

**Help**

| Help | Cost | Reliability | Notes |
| --- | --- | --- | --- |
| Partner | Free | Depends on mood | Each hour costs partner harmony unless they enjoy the task |
| Teen | €8 per turnover | 0.85 | Harmony up if the deal is fair; skipped jobs during exams |
| Cleaner | €22 per hour | 0.90–0.98 | Hired from a pool with skill and reliability stats |
| Laundry service | €16 per turnover | 0.97 | Saves about 1 hour per turnover |
| Innsitter | €180 per day | 0.95 | Counts as the resident; lets the family take a trip |

**Stock.** Linen sets, breakfast food (perishable after 3 days) and toiletries are tracked. Running out lowers the matching factor and creates a rush task.

## Family and household

Each household member has a harmony score (0–100, start 70) driven by five needs, and the household's average harmony is the game's second scoreboard next to money. The family is not only a cost: members can help, enjoy guests, and take pride in the business, if the host keeps the balance.

**Needs and what moves them**

| Need | Drained by | Restored by |
| --- | --- | --- |
| Privacy | Guests in shared spaces (−1 per guest night), shared bathroom (−2 per night for the teen) | Family doorbell, quiet hours, en-suite, family lounge |
| Attention | Host weeks over 45 hours (−5 per extra 5 hours) | Family dinner (+3 each), family day (+10), trips (+25) |
| Sleep | Early breakfasts, late arrivals, noisy guests | Soundproofing, smart lock, guest house rules |
| Space | Giving up a room (−30 once, then +2 per week back to baseline) | Room makeover, garden time |
| Pride | Bad reviews, inspections, fights with neighbours | Good reviews (+1 per 9+ review), guest gifts, a milestone party |

Household harmony weights the partner at 0.4 and each child at 0.3.

**Traits** make each family different. Partner: Cook (enjoys breakfast duty), Introvert (guest contact costs double), Handy (cheap repairs), Worrier (stress spreads). Teen: Gamer (needs strong Wi-Fi), Entrepreneur (wants a cut, great helper), Private (hates sharing the bathroom). Child: Early riser (noise before 7), Chatterbox (guests love it, some don't), Shy.

**Thresholds**

| Harmony | Effect |
| --- | --- |
| 70 and up | Members volunteer for tasks; guests see a warm family (Host +0.3) |
| 40–69 | Normal; help needs asking |
| 25–39 | Members refuse tasks; visible grumpiness (Host −0.5) |
| Under 25 | Family crisis card: an ultimatum such as closing a room for a month or taking a trip |
| Under 10 for 14 days | The family votes to close the B&B: the scenario ends (sandbox continues with a penalty) |

**Family events** are tied to the calendar and traits: a school play during check-in time, exam month, the partner's job offer, a birthday that clashes with King's Day, a grandparent who needs care (and maybe a room), the partner wanting to go part-time and join the business.

**The cat** gives a +0.3 delight to about 60% of guests and an allergy incident (−2) to about 4%, unless the listing says "cat in the house", which drops those guests at the booking step instead.

## Events, seasons and variation

Variation comes from four layers: the real calendar, seeded weather, a deck of event cards picked by a pacing "storyteller", and per-run differences in family, house and guest mix. The target is one notable event every 4–6 game days on average, and never more than one decision card per day.

**Event cards.** Each card is data: trigger conditions, a base weight, season modifiers, a cooldown, and two to four choices. Each choice has fixed effects and, where risky, a seeded chance that is shown to the player as a risk level. Cards are written in a data file, so designers can add cards without code.

| Deck | Example cards | Typical stakes |
| --- | --- | --- |
| Guests | Lockout at 23:30, candle sets off the fire alarm, lost passport, food allergy, proposal at breakfast, influencer stay, guest asks to add a fifth person | −3 to +1 score; €0–400 |
| House | Boiler dies, leak, power cut, mice, renovation next door | Room closed 1–3 days; €150–2,800 |
| Family | School play at check-in time, exam month, grandparent needs care, partner job offer | Harmony ±10–30 |
| Community | Parking complaint, street festival, neighbour asks you to host their visitors, new neighbour | Goodwill ±10; inspection odds |
| Market | Concert week, heatwave, storm, train strike, metro works, airline disruption | Demand ×0.5 to ×2.5 for days |
| Regulatory | Policy cards from the regional track, inspection, tax letter, registration crackdown | Rules change; fines |
| Temptations | Rent the whole house while on holiday, take a fifth guest for €80, a cash booking off the books | Big gain against a shown fine risk |

**The storyteller** keeps pacing fair. After two bad events in seven days, bad cards get half weight for a week. When cash is low, costly house failures drop to 70% weight (never zero). Quiet stretches raise the weight of social and story cards. Three difficulty settings tune it:

| Setting | Event rate | Bad-event share | Fines | Rating prior |
| --- | --- | --- | --- | --- |
| Cosy | ×0.7 | 30% | ×0.5, warnings first | 8.5 |
| Normal | ×1.0 | 45% | ×1.0 | 8.0 |
| Realistic | ×1.2 | 55% | ×1.0, no warnings | 7.5 |

**Seasons**

| Season | Demand | Key dates | Mechanics in play |
| --- | --- | --- | --- |
| Winter (Dec–Feb) | Low, with a Christmas and New Year's Eve bump | Christmas markets, New Year's Eve | Heating costs +50%; storms; time for renovations; quiet hours easier |
| Spring (Mar–May) | High: a second peak | Keukenhof season (mid-March to mid-May), King's Day (27 April), Liberation Day | Garden opens; cyclists arrive; first permit renewals |
| Summer (Jun–Aug) | Peak | Concert season at the ArenA, Pride | Heatwaves (AC matters), school holidays (family wants a trip), burnout risk |
| Autumn (Sep–Nov) | Mid, falling | ADE in October | Rain (wet cyclists), Science Park visitors, maintenance before winter |

**Weather** is seeded per day from approximate monthly climate normals for the Amsterdam area: temperature, rain and wind, with heatwaves (3+ days over 27 °C) at about 1–2 per summer. Weather changes demand a little, comfort a lot, and gives the language model something to talk about.

**Run-to-run variation**

- Seed: guest stream, weather, events and neighbour personalities.
- Family traits and household type.
- House variant (terraced house, corner house with a side entrance, apartment with an owners' association that must agree).
- A yearly "trend" card that shifts the guest mix, such as a cycling boom, a remote-work wave or a big new office in Zuidoost.

## Progression, goals and endings

The main mode is a three-year Diemen campaign in five chapters, scored by a "Life score" that weighs money, family, reputation, community and compliance. There is no single winning strategy: a small, happy one-room B&B and a busy two-room business can both end well.

**Opening choice** (day 1)

| Choice | Host hours free for the B&B | Income | Risk |
| --- | --- | --- | --- |
| Quit your job | All | B&B only | Money pressure in the slow first winter |
| Keep a part-time job | About 25 per week | +€1,400 per month | Time crunch; the partner must help more |
| Partner goes part-time instead | All, plus a partner who helps | Partner income −40% | Partner harmony depends on their traits |

**Campaign chapters**

1. **Spare room** (months 1–3): get the permit and registration number, furnish the attic, earn the first 3 reviews.
2. **First season** (to the end of summer): 10 reviews, rating 8.5 or higher, no burnout.
3. **The KOR decision** (end of year one): stay under €20,000 and keep it simple, or commit to growth.
4. **Second room** (year two): re-plan the house, decide on the en-suite, hire help, reach 25% direct bookings.
5. **A home that works** (year three): the final year is scored.

**Reputation tiers** unlock content: New (0–9 reviews), Trusted (10+, rating 8.0+), Favourite (40+, 8.8+), Local institution (100+, 9.2+). Higher tiers bring comfort-segment guests, press and influencer cards, and host-network referrals.

**Life score** (0–100), shown live and at each year end:

```latex
L = 0.30\,\text{Money} + 0.30\,\text{Family} + 0.20\,\text{Reputation} + 0.10\,\text{Community} + 0.10\,\text{Compliance}
```

Each part is scaled 0–100: Money from net-worth growth against the no-B&B baseline, Family from average harmony, Reputation from rating and repeat guests, Community from neighbour goodwill and municipality attitude, Compliance from a clean record.

**Endings** are named by the profile, not just the total: "The cosy two-room B&B", "The tireless entrepreneur" (rich, tired family), "Friends all over the world" (social, modest money), "We got our house back" (closed well, no shame). Each ending gets a short illustrated epilogue.

**Fail states** (each warned at least two weeks ahead)

| Fail state | Trigger | Way out |
| --- | --- | --- |
| Bankruptcy | Bank meeting fails twice in 6 months | Sell upgrades, loan, partner works more |
| Permit withdrawn | Third serious violation | One appeal, needing a clean 90 days |
| Family closes the B&B | Harmony under 10 for 14 days | Crisis card choices before it hits |
| Doctor's orders | Two burnouts in 6 months | Closed for one season, not game over |

**Other modes (later):** Sandbox (no chapters, all toggles), Amsterdam canal house (strict caps, quotas, 12.5% tourist tax, no parking), Farm B&B (more space, up to 10 sleeping places, fewer guests nearby), and playful variants from the research, such as a haunted house whose ghost helps clean.

## The language-model flavour layer

The in-browser model writes words only: reviews, guest chatter, life stories, local tips, family lines and letters. The engine first fixes every fact and number in a small "card", and the model turns the card into text. If the model is slow, off or fails validation, a template writes the same card, so the game plays the same either way.

**What it writes**

| Output | Engine fixes | Model adds | Limit |
| --- | --- | --- | --- |
| Review | Score, sub-scores, 1–3 fact tags, archetype, language | Wording, tone, a detail from the tags | 60 words |
| Guest message before arrival | Question type (parking, late arrival, diet) | Phrasing in the guest's voice | 40 words |
| Breakfast chat | Story beat from the guest's seeded backstory, mood | Two or three lines of talk | 50 words |
| Life story (revealed over a stay) | Backstory beats: why they came, job, family, one secret | The connecting prose | 3 × 40 words |
| Local tip answer | The tip card chosen by the player (facts about a Diemen place) | A friendly answer using only those facts | 50 words |
| Family and neighbour lines | Member, need, mood, event | One line of dialogue | 25 words |
| Event and letter flavour | Card outcome; for letters, the rule and the fine | Short description; official-but-funny tone | 60 words |
| Year-end epilogue | Life score parts, highlights | A short story of the year | 120 words |

**Local tips are a mechanic, not chat.** A guest asks a question tagged with interests (for example museums, nature, concert, kids). The player picks a tip card from a fact base about the area (getting to the centre, Rijksmuseum, Van Gogh Museum, Anne Frank House tickets, the Keukenhof bus, Zaanse Schans, Diemerpark). The engine scores the match between tags; the model only phrases the answer from the card's facts.

**Example card (review)**

```json
{"kind":"review","guest":{"archetype":"business","first_name":"Ilse","lang":"en"},"stay":{"nights":2,"room":"attic"},"score":7.4,"band":"good","tags":["fast_wifi","early_breakfast","thin_walls"],"length":"short"}
```

**Guardrails**

1. **Short context.** A card is at most about 300 tokens; output at most about 120 tokens. No conversation history is sent.
2. **Structured output.** Grammar-constrained JSON with one text field per output.
3. **Validation.** No digits in the text unless they appear in the card. Sentiment must match the score band (a simple word-list check). Names must come from the card. Real businesses are not named, apart from a whitelist of public landmarks. Length must be within the limit. A blocklist removes unsafe words.
4. **Fallback.** Every output kind has a set of templates with slots. A failed or late output uses the template.
5. **Ahead of time.** Text is generated in idle moments into a queue keyed by the card hash, usually one game day ahead. Gameplay never waits for the model.
6. **Saved text.** Generated text is stored in the save file, so a reloaded game shows the same words.
7. **Tone rules.** Stories stay family-friendly. Difficult guests are rude, not hateful. No real people, politics or medical advice.

**Optional experiment: typed replies.** The player may type a reply to a guest message. The model only classifies it into one of the engine's reply intents (warm, apologetic, firm, offer a discount, ask a question). The engine scores the chosen intent. If classification is unsure, the game shows the intent buttons instead.

## Balance targets

With the defaults above, a single room makes about €12,000–13,000 a year before income tax whether or not it stays on KOR, and a second room nearly doubles that but costs the family a bedroom and the host about 26 hours a week. That is the intended shape: growth pays, but not for free and not right away.

**Benchmark years (Normal difficulty, good play)**

| Line | One room, stays on KOR | One room, leaves KOR | Two rooms, year two |
| --- | --- | --- | --- |
| Nights sold (occupancy) | 168 (46%) | 201 (55%) | 438 (60%) |
| Average price | €115 | €115 | €110 |
| Turnover incl. extras | €19,820 | €23,715 | €49,680 |
| Running costs and fees | −€7,200 | −€8,420 | −€21,010 (half the cleaning outsourced) |
| Net VAT | €0 | −€3,250 | −€7,065 |
| Profit before income tax | **€12,620** | **€12,040** | **€21,605** |
| Host hours per week | about 15 | about 17 | about 26 (passes 1,225 h) |

The middle column is the lesson of year one: 33 extra nights earn less than staying under the line. Household costs (mortgage, food) are outside these figures, so the margins look higher than the 20–30% net margins the research quotes for B&B businesses that pay for their own building.

**Targets for playtests and bots**

| Metric | Target |
| --- | --- |
| Year-one occupancy, balanced play | 40–50% |
| Mature occupancy, good play | 60–72% |
| Rating, good play / careless play | 8.6–9.2 / 7.0–7.8 |
| Payback of a €4,000 room fit-out | 4–7 months in season |
| Burnout with two rooms and no help, by end of summer | More than 50% of runs |
| Burnout with two rooms and a cleaner | Under 10% of runs |
| Rule-breaker strategy | More money in most years, but Life score at least 10 points lower on average; permit lost in about 25% of three-year runs |
| Bankruptcy, balanced play / reckless upgrades in year one | Under 2% / about 30% of runs |
| Notable events per game month | 5–7 |
| Real time per game year at normal speed with skips | 3–5 hours |

**How to tune.** The simulation is deterministic Rust, so it can run headless with no graphics and no model. The plan is to run 1,000 seeds for each of five scripted strategies (Balanced, Greedy, Cosy, Rule-breaker, Lazy) and export yearly results to CSV. A strategy that beats all others on Life score in most seeds means the balance is broken. Every tunable number in this document lives in one data file, so a tuning pass changes data, not code.

## Open questions and next steps

The design is complete enough to build a first playable slice; six questions need an answer or a check before numbers are final.

**Open questions**

- [ ] Diemen 2026 ordinance: read the tourist-rental section and the fines annex, and replace the Amsterdam placeholder fines.
- [ ] Diemen B&B permit fee and decision time: confirm or keep the placeholders (€400 setup, about 8 weeks).
- [ ] VAT rate for B&B rooms and breakfast after 1 January 2026: confirm the 21% / 9% split on an official page.
- [ ] Income tax: decide how far to model tax credits, or keep one simplified allowance.
- [ ] Travel times from Diemen to the centre, the ArenA area and Science Park: check before they appear in tip cards.
- [ ] Tone: how cosy versus how sharp? This sets the bad-event share on Normal and the voice of the model's text.

**Suggested first playable slice** (about 6–8 weeks of work):

1. One house, one guest room, the default family, Normal difficulty.
2. Demand model, booking accept/decline, one platform and the own website.
3. Task board with breakfast, check-in, turnover; host energy and stress.
4. Stay score, reviews with template text, rating.
5. Permit, registration number, KOR tracking, tourist tax.
6. Twenty event cards and the storyteller.
7. Headless simulation runner with two bots, to check the one-room benchmark above.
8. Then plug in the language model for reviews and breakfast chat only.

**Source.** All real-world figures come from the project's research file ([docs/research.md](research.md), snapshot of 2 December 2026), which lists its own sources and confidence levels. Climate, travel-time and tax-credit figures here are approximate and not sourced.
