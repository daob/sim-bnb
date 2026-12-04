// Named strategies used in the design doc.
const ALL = [true, true, true, true, true, true, true];
const acc = (...k) => ({ party: k.includes('party'), couples: k.includes('couples'), tourist: k.includes('tourist'), business: k.includes('business'), longstay: k.includes('longstay') });
const base = {
  'Party machine':     { price: 50,  minStay: 1, tier: 0, rooms: 2, open: ALL, accept: acc('party', 'couples', 'tourist', 'business', 'longstay') },
  'Volume, 1 room':    { price: 55,  minStay: 1, tier: 0, rooms: 1, open: ALL, accept: acc('party', 'couples', 'tourist', 'business', 'longstay') },
  'Mid-market':        { price: 90,  minStay: 2, tier: 1, rooms: 1, open: ALL, accept: acc('couples', 'tourist', 'business', 'longstay') },
  'Boutique':          { price: 135, minStay: 2, tier: 2, rooms: 1, open: ALL, accept: acc('couples', 'tourist', 'business', 'longstay') },
  'Premium long stay': { price: 95,  minStay: 7, tier: 2, rooms: 1, open: ALL, accept: acc('longstay') },
  'Lodger':            { price: 65,  minStay: 7, tier: 0, rooms: 1, open: ALL, accept: acc('longstay') },
  'Weekday business':  { price: 105, minStay: 1, tier: 1, rooms: 1, open: [true, true, true, true, false, false, true], accept: acc('business', 'tourist') },
  'Quiet premium':     { price: 120, minStay: 3, tier: 1, rooms: 1, open: ALL, accept: acc('couples', 'tourist', 'business', 'longstay') },
  'Two-room tycoon':   { price: 90,  minStay: 3, tier: 1, rooms: 2, open: ALL, accept: acc('couples', 'tourist', 'business', 'longstay') },
};
// Everyone starts with one Basic room and €3,000.
// The default opening for everyone: cheap volume in the Basic room until the upgrade is paid for.
const OPENING = { price: 75, minStay: 1, accept: acc('party', 'couples', 'tourist', 'business', 'longstay'), open: ALL };
for (const p of Object.values(base)) if (p.tier > 0 || p.rooms > 1) p.start = OPENING;
module.exports = base;
