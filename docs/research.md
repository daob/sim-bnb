# SimBnB research: running a bed & breakfast from home

Research for a SimCity-style game in which the player runs a B&B from their own house. The anchor setting is **Diemen**, a small municipality bordering Amsterdam (Netherlands). Other contexts and fantasy twists are noted where they could help the game.

Research date: 2 December 2026. Rules change often, so treat numbers as a snapshot. Each section ends with **Game hooks**: ideas for variables, trade-offs and events. Section 10 collects them into a mechanics sketch.

Confidence markers: **[official]** = government or legal source; **[secondary]** = industry, news or vendor source; **[anecdotal]** = owner stories or forums; **[unverified]** = only one weak source, or the source could not be read in full.

---

## Contents

1. [What a B&B is (and is not)](#1-what-a-bb-is-and-is-not)
2. [Municipal and national rules](#2-municipal-and-national-rules)
3. [Taxes and administration](#3-taxes-and-administration)
4. [Business economics](#4-business-economics)
5. [Rooms, amenities and the house](#5-rooms-amenities-and-the-house)
6. [Guests and the social side](#6-guests-and-the-social-side)
7. [Home and family impact](#7-home-and-family-impact)
8. [Daily organisation and operations](#8-daily-organisation-and-operations)
9. [Location and tourism context](#9-location-and-tourism-context)
10. [Game design synthesis](#10-game-design-synthesis)
11. [Other contexts and fantasy twists](#11-other-contexts-and-fantasy-twists)
12. [Open questions and gaps](#12-open-questions-and-gaps)
13. [Sources](#13-sources)

---

## 1. What a B&B is (and is not)

- In Dutch rules a B&B is **part of a home that is still lived in**. The main resident rents out some rooms for short stays, with or without breakfast. Diemen's ordinance defines it as partial use of a self-contained dwelling for short stays *with the main resident present* [official, Diemen ordinance art. 1].
- **Holiday rental (vakantieverhuur)** is different: the whole home is let while the household is away. Amsterdam allows it with a cap on nights. Diemen does not allow it at all (see 2.3).
- **Breakfast only.** If you also serve other meals or drinks on site, you become a guesthouse or hotel, with other rules [official, KvK].
- **Short stay** (letting to one household for months) is yet another category, and Diemen refuses it outside a few designated complexes [official].

**Game hooks:** The legal category is a core identity choice. "Upgrading" from B&B to guesthouse unlocks dinners and a bar, but triggers new licences (alcohol, hygiene, zoning). Renting the whole house while the family is on holiday is illegal in Diemen: a tempting shortcut with a fine risk.

---

## 2. Municipal and national rules

### 2.1 National and EU layer

| Rule | What it says | Source |
|---|---|---|
| EU Regulation 2024/1028 | Hosts register and get a unique registration number. Platforms (Airbnb, Booking.com, Vrbo) must show it and remove non-compliant listings. Authorities get booking data. Applies from 20 May 2026. | [official, EU explainer; date from Minut, secondary] |
| Dutch registration obligation | Municipalities can require a one-time registration for tourist rental. The number must appear in every listing. | [official, BZK overview] |
| Visitor register (nachtregister) | Required by the Criminal Code. Record name and address of main booker, number of guests, arrival and departure dates, type of ID shown. Do **not** copy IDs or store BSN numbers (GDPR). | [official, business.gov.nl] |
| Zoning (omgevingsplan) | The local zoning plan must allow a B&B at that address. A building permit is needed for any conversion. | [official] |
| Fire safety | Smoke detectors and extinguishers. A fire-safety notification (gebruiksmelding) is required at least 4 weeks before first use if **more than 10 people** will sleep there. | [official, business.gov.nl step plan] |
| Food safety | Register with the NVWA if you prepare food. Follow a HACCP-based hygiene plan, e.g. the KHN hygiene code. | [official] |
| Legionella | Mandatory legionella measures for the water system. | [official] |
| Alcohol | Serving alcohol needs a municipal licence. Owners must be 21+ with a Social Hygiene certificate. | [official] |
| Music / TV | Music in breakfast room or bedrooms needs a Buma/Stemra (and Sena) licence. TV or film needs a Videma licence. | [official] |
| Landlord / owners' association | If you rent, or live in an apartment, you need written consent from the landlord or VvE (from 's-Hertogenbosch rules; common elsewhere). | [official, 's-Hertogenbosch] |

### 2.2 Amsterdam (the big neighbour)

Amsterdam is the strictest regime around, and is the "hard mode" reference.

| Topic | Holiday rental (whole home) | B&B |
|---|---|---|
| Permit | Yes, per person and address. €76 (2026). Valid to 1 April next year. | Yes, **quota per neighbourhood**. Current permits valid to 1 July 2028. |
| Max guests | 4 (children count) | 4 |
| Max nights | 30 per year; **15** in 8 central areas since 1 April 2026 | No night cap |
| Space | Whole home | Max 40% of floor area, max 61 m² |
| Must live there | Yes, main residence registered in BRP | Yes, host must sleep there every night guests stay |
| Notify each stay | Yes, online before every stay | No |
| Both at once? | Cannot hold both permits at one address | |

The 15-night areas are Burgwallen-Nieuwe Zijde, De Weteringschans, Grachtengordel-West, Grachtengordel-Zuid, Haarlemmerbuurt, Jordaan, Nieuwmarkt/Lastage and Oude Pijp. Helmersbuurt was proposed for 2027 [secondary, HostPro Academy, Minut, CMS].

The city's **escalation ladder**: a 15-night cap first, then a possible temporary ban in a neighbourhood for about three years [secondary].

**Fines (Amsterdam, private host / business)** [secondary, HostPro citing the 2024 ordinance]:

| Offence | Private | Business |
|---|---|---|
| No registration number, permit, notification or BRP registration | €1,500 | €3,000 |
| Up to 5 nights over the cap | €2,500 | €5,000 |
| 5+ nights over | €5,000 | €10,000 |
| One guest too many | €2,500 | €5,000 |
| Two or more guests too many | €5,000 | €10,000 |
| Nobody actually lives there | €9,000 | €18,000 |

Repeat offence within four years: 150% of the fine. Platforms can be fined €5,000 per listing without a number [secondary, Minut].

### 2.3 Diemen (the anchor setting)

Diemen's policy rules for B&Bs (Beleidsregels Huisvestingsverordening Diemen 2020, in force since 23 April 2021) say [official]:

- **Permit required**, applied for via the municipality.
- **Max 4 guests** at a time (art. 2.2d).
- **Max 30% of the home's floor area** for the B&B, and **max 50 m²** in total (art. 2.3). Shared spaces such as a bathroom the family also uses count for half.
- The operator must be **registered (BRP) and live at the address**, or have an employee living there, whenever guests stay (art. 2.2b–c).
- The B&B must be inside the main dwelling on the same plot. A separate garden house is judged by the zoning plan only.
- Service is limited to lodging, with or without breakfast.
- **No night cap**, but keep a nachtregister the municipality can ask for at any time.
- **Whole-home holiday rental is not allowed** in Diemen at all, to protect housing stock and liveability. Holiday letting is only possible as a B&B with a responsible resident present (Section 9).
- **Good landlordship**: house rules, a 24-hour contact for complaints, and cooperation on nuisance. The permit can be withdrawn if you fail these.
- Parking: the Diemen parking-norm policy applies when a zoning deviation is needed.
- Hardship clause: the municipality may deviate where the rules would be disproportionate.

A new **Huisvestingsverordening Diemen 2026** has been in force since 1 July 2026. It keeps the B&B definition (run by at least one resident) and has a section on tourist rental and an annex of administrative fines. I could not read the full text of that section, so the details above come from the 2021 policy rules and may have been updated [unverified for 2026].

### 2.4 Comparison: 's-Hertogenbosch

An example of a mid-size Dutch city [official]: B&B max 35% of floor area, max 6 sleeping places, no separate entrance, no own kitchen, no paid alcohol, parking on own land if needed, a cap on total B&B permits in the city. Holiday rental max 30 nights. On farms: up to 250 m² and 10 sleeping places in 5 rooms.

**Game hooks (rules):**
- **Hard caps as level constraints:** guests (4), floor share (30%), area (50 m²). Building a fifth bed is possible but risks a fine.
- **Permit as an unlock**, with a waiting list or quota in Amsterdam-like zones (a lottery mechanic would be a fun twist).
- **Municipality "mood" meter:** more nuisance complaints raise inspection odds and push the town toward stricter rules (the escalation ladder).
- **Inspection event:** checks smoke detectors, nachtregister, guest count, hygiene. Missing items give fines that scale with severity and repetition.
- **Map zones with different rule sets:** Diemen (moderate), Amsterdam centre (strict, quotas), farm countryside (generous).
- **Paperwork as a resource:** registration number, permit renewal dates, tourist tax returns.

---

## 3. Taxes and administration

### 3.1 Tourist tax

| Place | 2026 rate | Notes |
|---|---|---|
| **Diemen** | **€3.39 per person per night** (2025: €3.32; 2024: €3.25) | Collected by Gemeentebelastingen Amstelland [official] |
| Amsterdam | **12.5% of the room price** excl. VAT | 16% decided for 2027, per industry body KHN [secondary]. Airbnb collects it on its bookings. |

You may pass tourist tax on to guests. File quarterly or yearly. Residents of the municipality are exempt [official].

### 3.2 VAT

- Dutch rates: 21% standard, 9% reduced (food, among others), 0% [official].
- VAT on **hotel accommodation rose from 9% to 21% on 1 January 2026**, according to law firm CMS [secondary]. Combined with Amsterdam's 12.5% tourist tax, that is about 33.5% on a hotel night. Breakfast as food would normally stay at 9% [unverified for B&Bs specifically].
- **Small business scheme (KOR):** with turnover under **€20,000 a year** you can opt out of VAT. You charge none and file no VAT returns, but you cannot reclaim VAT on costs [official]. A small B&B often stays under this line, which is a real strategic choice.
- From about 2028, platforms may become liable for VAT on stays under 30 days [official, not final].

### 3.3 KvK and income tax

- Register with the **Chamber of Commerce (KvK)** if you are running a business. Most B&Bs do; a sole proprietorship (eenmanszaak) is common. KvK passes your details to the tax office. Platforms usually ask for a KvK and VAT number [official].
- Occasional room letting that is not a business counts as "income from other work" [official].
- If you are an **entrepreneur for income tax** (2026) [official, KvK]:
  - Brackets: 35.75% up to €38,883; 37.56% up to €78,426; 49.50% above.
  - **Self-employed deduction** €1,200 (2026; €900 in 2027) if you work **at least 1,225 hours a year** in the business.
  - **Starter's deduction** €2,123, three times in the first five years.
  - **SME profit exemption** 12.7% of profit.
  - Health insurance contribution (Zvw) 4.85% of profit.
- Keep separate business accounts. Insurance to consider: liability, business interruption, contents, buildings. Your **mortgage lender and home insurer** may need to agree [general knowledge, not checked against a source].

**Game hooks (tax):**
- **The 1,225-hour threshold** is a great mechanic: work enough hours to count as a "real" entrepreneur and get a deduction, at the cost of time and family.
- **The €20,000 KOR cliff:** stay small and simple, or grow and handle VAT.
- **Tax season events:** a quarterly tourist tax return, a yearly income tax return, a possible audit if records are messy.
- **Policy shifts** as random/scripted events: "Council raises tourist tax to 16%", "VAT on lodging goes to 21%".

---

## 4. Business economics

Most hard numbers come from US-centric vendor or business-plan sites. Use them as rough scale, not truth [secondary].

### 4.1 Revenue drivers

- **Price (ADR).** Amsterdam hotels averaged **€205/night** in 2023 (€151 in 2019); Dutch average €166 [secondary, DutchNews citing Horwath HTL]. Small B&Bs typically charge $60–$180 [secondary]. A Diemen B&B is likely to price below Amsterdam hotels and sell on value, homeliness and metro access.
- **Occupancy.** Amsterdam hotels ran at **77.6%** in 2023 [secondary]. Small B&Bs are often 45–70% across the year. Weekdays are weaker, weekends near full [secondary]. Dutch national occupancy (all accommodation types, September) is around 29–32% [official, CBS]. Expect 6–18 months of below-capacity trading after opening [secondary].
- **Seasonality.** Peak May/June–September; quieter December–March [secondary, Expedia]. Events (King's Day, concerts at the Johan Cruijff ArenA and Ziggo Dome near Diemen, ADE, Pride) create spikes.
- **Pricing levers:** seasonal and event surcharges (~+20%), minimum stays on peak nights, discounts for 3+ or 5+ nights, early-bird and last-minute deals, breakfast included or extra [secondary].

### 4.2 Costs

| Cost | Rough range | Source |
|---|---|---|
| Cleaning and laundry per occupied room-night | $7–$42 | secondary |
| Breakfast per guest | $5–$15 | secondary |
| Utilities per room-night | $3–$8 | secondary |
| Toiletries / amenities per night | $1–$10 | secondary |
| OTA commission | 10–20% (15–18% typical) | secondary |
| Payment processing | 2–3% | secondary |
| Marketing | 4–8% of revenue | secondary |
| Maintenance and upgrades | 2–4% of revenue per year | secondary |
| Furnishing a guest room | $2,500–$6,000 | secondary |
| Renovating a guest room | $12,000–$50,000 | secondary |
| Permits, legal, accounting setup | a few thousand | secondary |
| Tap water tax from 2027 | €0.551/m³ | official |

Typical net margin for B&Bs: **20–30%**, top performers 35–40% [secondary].

### 4.3 Channels

- **OTAs** (Booking.com, Airbnb, Expedia): visibility, especially at first, but they take a commission and control the rules.
- **Direct bookings** (own website, repeat guests, word of mouth): better margin. One owner reported a third of business from repeat guests [anecdotal].
- A common target mix is about 60% direct, 40% platform [secondary].
- The Dutch B&B association Stichting Bed & Breakfast Nederland offers a classification [official mention, KvK].

### 4.4 Financial realities from owners [anecdotal]

- "You have to come in capitalized." One couple spent $20k on advice before buying and about $200k on upgrades.
- Keep over a year of living expenses saved, plus a fund for structural repairs.
- A last-minute cancellation without a card on file cost one inn over $1,000.
- Many owners keep a second income. The KvK itself advises considering one [official].

**Game hooks (economy):**
- Core loop: **price × occupancy − variable costs − commissions − tax = profit**, fed by reputation.
- **Channel choice:** list on a platform (many bookings, commission, fixed rules) or build direct bookings (slow, cheaper, needs marketing).
- **Dynamic demand curve** by season, weekday and city events.
- **Cancellation policy** slider: strict (fewer bookings) vs flexible (more no-shows).
- **Cash buffer** matters: a broken boiler or a slow first year can bankrupt you.

---

## 5. Rooms, amenities and the house

### 5.1 Space and layout

- In Diemen at most 30% of the home and 50 m² may be B&B space. With a typical Dutch terraced house of ~100–120 m², that is roughly **one or two guest rooms** [derived from official rules].
- 's-Hertogenbosch forbids a separate entrance and own kitchen for B&B rooms. That keeps the B&B "in the home" rather than a mini-apartment [official].
- Shared bathrooms count half in Diemen's floor-area rule, a subtle design trade-off: sharing with the family saves space but costs privacy and reviews.

### 5.2 What guests value

| Factor | Evidence |
|---|---|
| **Cleanliness** | Nearly 3 in 4 travellers would not return after an unclean stay [secondary, Little Hotelier] |
| **Free Wi-Fi** | Top amenity for 64% (Booking.com survey, 48k people, 2022) [secondary] |
| **Air conditioning** | "Very important" to 62% (more so outside Europe) [secondary] |
| **Breakfast** | Tied third in Booking.com survey; most sought-after hotel amenity per Hotels.com. Local produce is popular in NL [secondary; KvK] |
| **Good beds and bathrooms** | KvK's top tip; reviews depend on it [official] |
| **Parking** | Matters to many; can be a constraint in Diemen/Amsterdam [secondary] |
| **Pet-friendly** | 29% in an Airbnb survey [secondary] |
| **Host warmth** | The B&B differentiator; unfriendly service deters return [secondary] |
| **Self check-in** | Useful for late arrivals [secondary] |

### 5.3 Maintenance [anecdotal]

- "A changed light bulb might be a three- or four-day job" in an old house.
- Owners spend money on "the part of the house that makes money" first, so the family's own space gets neglected.
- Hot-water capacity: too many baths at once and guests complain.

**Game hooks (rooms):**
- **Room builder** with furniture tiers (bed quality, linen, desk, TV, minibar), each with a cost, a comfort score and maintenance needs.
- **House as a grid** with family zones and guest zones. Expanding guest space shrinks family space and must stay under the legal share.
- **Bathroom design:** private en-suite (expensive, high rating) vs shared with family (cheap, counts half, privacy penalty).
- **Systems that degrade:** boiler capacity, Wi-Fi strength, insulation (noise), heating/cooling. Heatwaves make air-conditioning matter.
- **Amenity unlocks:** bikes for rent, a garden, breakfast upgrades, pet-friendly room, EV charger.

---

## 6. Guests and the social side

### 6.1 Who comes

- Amsterdam had **23.7 million** overnight stays in 2025, a record, and 21.9 million tourist day visits [secondary, NOS].
- Diemen is pitched as good for **families and event visitors**, with metro/train to Amsterdam and nearby ArenA concerts, stadium events and parks [secondary, Expedia].
- Guest types worth modelling: city tourists, concert-goers, business travellers (Amsterdam Zuidoost offices), families visiting relatives, students and parents (Amsterdam Science Park is next door), cyclists, couples on anniversaries or babymoons [mix of secondary and anecdotal].

### 6.2 The rewards [anecdotal]

- "You have to love people and love having them in your house."
- Breakfast conversation is the highlight for many hosts. Guests send gifts and return for years.
- Strong solidarity between innkeepers: sharing tips and sending overflow guests.

### 6.3 Difficult guests and incidents [anecdotal]

- Guests who drink the host's wine and skip payment. One couple keeps a "Jerk File".
- A 2 a.m. knock from people with no booking; late-night calls.
- Guests locking themselves out and breaking a window at 23:30.
- Candles setting off the fire alarm.
- A guest asking to bring his own big-screen TV and microwave.
- A single host propositioned by a guest at her door.
- One harsh review repeated to every new arrival, or one terrible TripAdvisor review becoming a months-long reputation battle.
- 95–99.9% of guests are lovely; the rest dominate the memory.

### 6.4 Reviews

- Guests notice small things (how the bed is made, whether flowers are real) and put them in reviews [anecdotal].
- Reviews drive price power; good scores let you charge more [secondary].

### 6.5 Neighbours and community

- Amsterdam residents protest mass tourism and are suing the city for not keeping overnight stays under the 20 million cap [secondary, Time Out, NOS].
- Diemen's rules name noise, pressure on public space and "anonymous" coming and going as harms to prevent [official].
- A 24-hour complaint contact is part of good landlordship [official].

**Game hooks (social):**
- **Guest archetypes** with needs (quiet, breakfast, parking, late check-in, chat vs privacy), budgets and review tendencies.
- **Review system** where small details feed a star rating, which feeds price and demand.
- **Incident cards:** lockout, fire alarm, no-show, broken item, guest romance, lost passport, food allergy, heatwave, power cut.
- **Neighbour relationship meter:** parking, noise, suitcases rolling at 6 a.m. Good relations help; bad relations trigger complaints and inspections.
- **Guest stories:** returning guests who remember you, an anniversary couple, a guest who becomes a friend.
- **Innkeeper network:** refer overflow guests, borrow help, share tips.

---

## 7. Home and family impact

[mostly anecdotal, from owner interviews]

- **Hours:** 14–16 hour days in season, often 6:00 to 22:00. Some owners did not leave the property for two years. One reported four summer months without a day off.
- **Burnout:** "Those first six months, we were just exhausted." Taking holidays is necessary but stressful.
- **Privacy:** Owners hide in a cramped back apartment; guests lounge in the shared room in bathrobes. "Your guests have more access than your own family."
- **Friendships fade;** calls with grown children and grandchildren must be scheduled.
- **Family on call:** everyone who lives there becomes part of the business.
- **Flexibility upside:** a single mother could set her own schedule and attend school events.
- **Changed habits:** shopping, cooking for every dietary need ("I've learned how to cook everything except air").
- **Boundaries that work:** phone off at a set hour, a doorbell that rings in the private apartment, soundproofing, clear house rules, scheduled "you time".
- The KvK warns that a B&B is an intrusion on your privacy and suggests a second income [official].

**Game hooks (family):**
- **Family members as characters** with mood, needs and skills (a teenager who hates sharing the bathroom, a partner who loves cooking, a toddler who wakes guests).
- **Energy / stress meter** for the player character. Overwork leads to mistakes, illness or burnout events.
- **Privacy budget:** guest space vs family space; quiet hours; a "do not disturb" sign.
- **Time allocation:** each day has hours for cleaning, breakfast, admin, marketing, family time and rest.
- **Relationship events:** "Your partner wants a weekend away", "Your child has a school play during check-in".
- **Hire an innsitter or cleaner** to buy time, at a cost.

---

## 8. Daily organisation and operations

### 8.1 A typical day [anecdotal + secondary]

| Time | Task |
|---|---|
| 06:00–07:00 | Shopping, bake, prepare breakfast |
| 07:30–10:00 | Serve breakfast; chat with guests |
| 10:00–11:00 | Check-outs; payments; review requests |
| 11:00–14:00 | Turnover: strip beds, laundry, clean bathrooms, restock |
| 14:00–15:00 | Admin: bookings, messages, nachtregister, accounts |
| 15:00–20:00 | Check-ins; local tips; handle requests |
| Evening | Messages, ironing, next-day prep; late arrivals |

### 8.2 Organisational tasks

- **Bookings and channel manager** (keep calendars in sync to avoid double bookings).
- **Nachtregister** and tourist tax records.
- **Laundry** in-house or outsourced; linen stock levels.
- **Supplies:** breakfast food, toiletries, cleaning products.
- **Maintenance** schedule; safety checks (smoke detectors, gas, electrics).
- **Hygiene plan** for breakfast.
- **Marketing:** photos, listing text, website, social media, replies to reviews.
- **Staffing:** cleaners or innsitters; finding reliable help is a top challenge ("We don't hire; we adopt!").

**Game hooks (operations):**
- **Task queue** like a management sim: each guest generates tasks; the player and family/staff work them.
- **Stocks** of linen, food and toiletries that run out.
- **Automation upgrades:** channel manager, smart lock, robot vacuum, laundry service.
- **Double booking** as a failure event if calendars are not synced.

---

## 9. Location and tourism context

### 9.1 Diemen

- A small municipality (about 30,000 people) between Amsterdam-Oost, Amsterdam Zuidoost and Weesp [general knowledge].
- **Transport:** metro and train stations (Diemen and Diemen-Zuid); quick links to Amsterdam Centraal, Zuidoost (ArenA area) and Schiphol by train [secondary, Expedia; travel times not verified].
- **Nearby draws:** Amsterdam museums and canals, concerts at AFAS Live, Ziggo Dome and Johan Cruijff ArenA, Park Frankendael, Diemerpark and the IJmeer shore, Muiden castle, cycling routes [secondary].
- **Positioning:** cheaper and quieter than Amsterdam, close to it; a natural "overflow" location while Amsterdam restricts hotels and rentals.

### 9.2 Amsterdam's tourism pressure

- 2021 bylaw: the council must act when overnight stays reach 18 million, to stay under **20 million**. Stays were 23.7 million in 2025 [secondary]. Note: one 2023 figure excluded B&B and holiday rental nights.
- **New hotels banned** since April 2024 (a new one only if another closes); extra beds in existing hotels banned since December 2024 [secondary].
- Fewer river cruises; the cruise terminal is moving out of the centre by 2035 [secondary].
- **"Stay Away" campaigns** aimed at party tourists; cannabis smoking banned in the Red Light District [secondary].
- Short-term rental listings fell about 30% after rules arrived [secondary].
- Tourist tax 12.5% now; 16% decided for 2027 [secondary].

### 9.3 Why location matters for a game

- Distance and transport time to attractions change demand and price.
- Big events next door (concerts, football) create sharp demand spikes plus noise and parking stress.
- Regional politics: when the big city squeezes tourism, demand spills into neighbouring towns, which may then tighten their own rules.

**Game hooks (location):**
- **Map with districts** that have different demand, prices, rules and neighbour tolerance.
- **Infrastructure events:** metro line closed, new bike path, construction next door, a new park.
- **City-politics layer:** tourist counts rise → council adds restrictions → demand shifts to suburbs → suburb council reacts.
- **Event calendar** that shapes demand.

---

## 10. Game design synthesis

### 10.1 Core variables

| Category | Variables |
|---|---|
| Money | Cash, debt/mortgage, revenue, costs, taxes, savings buffer |
| Demand | Season, weekday, events, location score, price, review score, channel mix |
| Rooms | Number, size, comfort tier, cleanliness, bathroom type, amenities |
| House systems | Boiler, Wi-Fi, insulation, heating/cooling, safety equipment |
| People | Player energy/stress, family mood per member, staff skill/reliability |
| Reputation | Star rating, review count, repeat guests, word of mouth |
| Community | Neighbour relations, municipality attitude, inspection risk |
| Compliance | Permit, registration number, guest/space caps, nachtregister, hygiene, fire safety |
| Time | Hours per day allocated to tasks; hours per year worked (1,225-hour threshold) |

### 10.2 Key trade-offs

1. **Money vs family:** more rooms and nights earn more but cost privacy, time and moods.
2. **Platform vs direct:** reach vs commission and dependence.
3. **Comply vs cut corners:** a fifth guest or whole-home rental earns more but risks big fines and permit loss.
4. **Small vs scaled:** stay under the €20k KOR line and simple, or grow and take on VAT, staff, and maybe a guesthouse licence.
5. **Price vs occupancy vs reviews:** high price needs top quality; low price fills rooms but attracts more demanding guests.
6. **Do it yourself vs hire help:** save money or save energy.
7. **Invest vs keep a buffer:** renovate for higher ratings, or keep cash for the boiler that will break.

### 10.3 Event deck (examples)

- Regulatory: new tourist tax rate; night cap added; permit quota; registration crackdown; surprise inspection.
- Market: concert week; heatwave; storm; airline strike; pandemic-style shock; a famous influencer stays.
- House: boiler failure; leak; power cut; mice; renovation next door.
- Guests: no-show; lockout; fire alarm; allergy; lost luggage; marriage proposal at breakfast; bad review war.
- Family: illness; school play; partner burnout; teenager wants their room back; grandparent moves in.
- Community: neighbour complains about parking; neighbour sends overflow guests; street festival.

### 10.4 Progression ideas

- Start: one spare room, no permit, a small savings buffer.
- Early goals: get the permit and registration number, first 10 reviews, survive the first winter.
- Mid game: second room, en-suite bathroom, direct website, hire a cleaner.
- Late game choices: become a guesthouse (new rules), move to a canal house in Amsterdam (strict regime), buy a farm B&B (more space, fewer guests nearby), or keep a cosy two-room home business with a happy family.
- Scenario mode: "Amsterdam 2027" (16% tax, 15-night areas), "Diemen start", "Farm B&B", fantasy scenarios below.

---

## 11. Other contexts and fantasy twists

### 11.1 Real-world variants

- **Rural farm B&B** (e.g. 's-Hertogenbosch rules: up to 10 sleeping places on farms): more space, guests want nature, bikes and animals; fewer neighbours, longer drives.
- **Historic city centre** (Amsterdam canal house): huge demand and prices, strict caps and quotas, steep stairs, no parking.
- **Seaside / island** (Wadden islands): very seasonal; ferry schedules; weather.
- **US/UK country inn:** owner apartment at the back, multi-course breakfasts, larger room counts, fewer rules on nights.
- **Houseboat B&B:** water tourist tax category exists in NL; mooring rules.

### 11.2 Fantasy and playful twists

- **Magical inn:** guests are travellers between worlds; rooms need different "elemental" amenities (a fireproof room for a dragon-kin guest).
- **Haunted house B&B:** a ghost family member who can help with cleaning or scare off bad guests, but spooks the good ones too.
- **Time-travel guests:** visitors from 1650 Amsterdam or 2150 who need very different breakfasts.
- **Talking-animal tourists** on migration routes along the Diemerpark meadows (birds in spring, eels in autumn).
- **Gnome bureaucracy:** a comic municipal office where permits are won through riddles or paperwork mini-games.
- **Weather spirits** that create demand events (a festival spirit, a storm spirit).
- **Shrinking/expanding house:** the house grows rooms if the family is happy, shrinks when stressed: a playful way to tie family mood to capacity.

These keep the real tensions (privacy, rules, reputation, money) while letting the game be whimsical.

---

## 12. Open questions and gaps

- **Diemen 2026 ordinance:** the tourist-rental section (Paragraph 3.7) and fines annex of the new Huisvestingsverordening Diemen 2026 could not be read. Numbers for Diemen come from the 2021 policy rules.
- **VAT for B&B rooms and breakfast** after 1 January 2026 was not confirmed on an official page; the 21% figure is from CMS.
- **Amsterdam 2027 tourist tax at 16%** rests on one industry source (KHN).
- Most **cost and occupancy numbers** are US-based vendor estimates; Dutch B&B-specific figures (e.g. from Stichting Bed & Breakfast Nederland) were not found.
- **Mortgage and insurance** requirements were not checked against a source.
- Amstelveen's rules could not be fetched.

---

## 13. Sources

### Official / government
- KvK, Tips for starting a bed & breakfast: https://www.kvk.nl/en/starting/tips-for-starting-a-bed--breakfast/
- KvK, Tax essentials for starters: https://www.kvk.nl/en/starting/tax-essentials-for-starters/
- Business.gov.nl, Starting a B&B step-by-step plan: https://business.gov.nl/starting-your-business/starting-situations/starting-a-bed-and-breakfast-step-by-step-plan/
- Ondernemersplein, Stappenplan B&B starten: https://ondernemersplein.overheid.nl/stappenplan-bed-breakfast-starten/
- Business.gov.nl, Tourist tax: https://business.gov.nl/regulations/tourist-tax/
- Business.gov.nl, Visitor register: https://business.gov.nl/regulations/visitor-register/
- Business.gov.nl, Fire safety: https://business.gov.nl/regulations/fire-safety-measures-for-building/
- Business.gov.nl, Alcohol: https://business.gov.nl/regulations/selling-serving-alcohol/
- Business.gov.nl, VAT: https://business.gov.nl/regulations/vat/
- Business.gov.nl, VAT and income tax for self-employed: https://business.gov.nl/starting-your-business/starting-as-a-self-employed-professional/vat-and-income-tax-for-self-employed-professionals/
- Diemen, Beleidsregels Huisvestingsverordening 2020: https://lokaleregelgeving.overheid.nl/CVDR656902/1 and https://zoek.officielebekendmakingen.nl/gmb-2021-126567.html
- Diemen, Huisvestingsverordening 2022 (expired 30 June 2026): https://lokaleregelgeving.overheid.nl/CVDR678198
- Diemen, Huisvestingsverordening 2026: https://lokaleregelgeving.overheid.nl/CVDR763463/1
- Gemeentebelastingen Amstelland, Diemen rates: https://www.gemeentebelastingenamstelland.nl/tarieven-gemeente-diemen
- Lokale lastenkaart, tourist tax per municipality: https://lokalelastenkaart.nl/heffing/toeristenbelasting
- BZK, registration obligation overview: https://www.volkshuisvestingnederland.nl/onderwerpen/toeristische-verhuur/overzicht-registratieverplichting
- 's-Hertogenbosch, B&B rules: https://www.s-hertogenbosch.nl/regelsbedandbreakfast/
- EU Tourism Platform, why hosts need a registration number: https://transition-pathways.europa.eu/tourism/articles/why-do-short-term-rental-hosts-now-need-registration-number
- CBS, Overnight accommodation key figures: https://www.cbs.nl/en-gb/figures/detail/82058ENG

### Secondary (industry, news, law firms, vendors)
- HostPro Academy, Airbnb rules Amsterdam: https://www.hostproacademy.com/en/guides/airbnb-rules-amsterdam
- Minut, Amsterdam short-term rental laws: https://www.minut.com/blog/amsterdam-short-term-rental-laws
- Hostaway, Airbnb rules Amsterdam 2026: https://www.hostaway.com/blog/airbnb-rules-in-amsterdam-2026/
- CMS, Amsterdam tightens the screw on tourism: https://cms.law/en/nld/legal-updates/amsterdam-tightens-the-screw-on-tourism-a-further-update
- KHN, Tourist tax 2026: https://khn.nl/nieuws/toeristenbelasting-amsterdam-blijft-in-2026-gelijk-12-5
- KHN, Tourist tax 2027 to 16%: https://khn.nl/nieuws/toeristenbelasting-2027-naar-16-amsterdam-jaagt-de-duurzame-bezoeker-weg-en-krijgt-meer-drukte-terug
- NOS, overnight stays 2025: https://nos.nl/l/2616385
- NPR, Amsterdam hotel ban: https://www.npr.org/2024/04/19/1245809974/amsterdam-hotel-ban
- Time Out, locals sue the city: https://www.timeout.com/news/why-amsterdam-locals-are-suing-the-city-over-uncontrolled-mass-tourism-092925
- Skift, Amsterdam vs overtourism: https://skift.com/2024/07/16/amsterdam-vs-overtourism-its-about-bringing-a-balance-back-in-our-city/
- IamExpat, new nuisance measures: https://www.iamexpat.nl/expat-info/dutch-expat-news/amsterdam-introduces-new-measures-further-limit-nuisance-mass-tourism
- DutchNews, hotel prices top €200: https://www.dutchnews.nl/2024/09/amsterdam-hotel-prices-top-e200-a-night-with-more-to-come/
- Expedia, Diemen travel guide: https://www.expedia.com/Diemen.dx178342
- Mews, Starting a B&B: https://www.mews.com/en/blog/starting-a-bed-and-breakfast
- Dojo Business, B&B profit margin / startup costs / pricing: https://dojobusiness.com/blogs/news/bed-and-breakfast-profit-margin , https://dojobusiness.com/blogs/news/how-much-cost-start-a-bed-and-breakfast , https://dojobusiness.com/blogs/news/bed-breakfast-pricing-strategy
- Booking.com Partner Hub, amenities survey: https://partner.booking.com/en-us/click-magazine/trends-insights/what-amenities-travelers-look
- Airbnb, amenities survey: https://news.airbnb.com/amenities-do-matter-airbnb-reveals-which-amenities-guests-search-for-most/
- Little Hotelier, guest service: https://www.littlehotelier.com/r/property-management/3-ways-to-improve-guest-service-at-your-bed-and-breakfasts/

### Owner experiences (anecdotal)
- Yankee, So You Want to Run a B&B? (2013): https://newengland.com/yankee-magazine/living/profiles/so-you-want-to-run-a-bb/
- Yankee, 5 Innkeeper Secrets (2019): https://newengland.com/living/how-to-run-a-bb/
- HuffPost, Confessions of a B&B Owner: https://www.huffpost.com/entry/confessions-of-a-bb-owner_b_8021930
- Ask MetaFilter, How does running a B&B work? (2008): https://ask.metafilter.com/98791/How-does-running-a-BampB-work
- IOL / Washington Post, Joys and challenges of being an innkeeper: https://www.iol.co.za/travel/the-joys-and-challenges-of-being-an-innkeeper-2052384
- Bed, Breakfast & Business podcast ep. 80, boundaries: https://bedbreakfastbusiness.transistor.fm/episodes/how-do-owners-create-b-b-boundaries-without-being-rude-080
