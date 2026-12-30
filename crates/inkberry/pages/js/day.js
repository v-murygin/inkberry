/* What is on the panel when, by the rules of the design, and the same in words. The program says the same: tests/day.rs. */
/* The page gives the plugins as {id, name, c, from, to, days}, with `rest`, `off` or `empty`. One without `from` is always there. */
const { today } = data;
const EVERY = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"], WORK = EVERY.slice(0, 5), DAY = 1440;
const q = name => say("quoted", { name }), names = l => l.map(i => q(i.name)).join(", ");
const before = day => EVERY[(EVERY.indexOf(day) + 6) % 7];
const always = i => i.from == null, whole = i => i.from === i.to % DAY;
/** The stretches of a plugin on a weekday. Hours past midnight make two. */
function pieces(i, day) {
  if (always(i)) return [[0, DAY]];
  const on = d => i.days.includes(d);
  if (i.from < i.to) return on(day) ? [[i.from, i.to]] : [];
  return [...(on(day) ? [[i.from, DAY]] : []), ...(on(before(day)) ? [[0, i.to]] : [])];
}
/** The day in stretches: from, to, and who is there. The first in the order wins, or all take turns. */
function stretches(s, day) {
  const all = s.list.filter(i => !i.empty && !i.off && !(i.rest && day === today)).map(i => [i, pieces(i, day)]), cuts = [...new Set([0, DAY, ...all.flatMap(a => a[1].flat())])].sort((a, b) => a - b), out = [];
  for (let n = 0; n + 1 < cuts.length; n++) {
    let who = all.filter(a => a[1].some(p => p[0] <= cuts[n] && cuts[n] < p[1])).map(a => a[0]);
    if (!s.turns) who = who.slice(0, 1);
    const last = out.at(-1), ids = who.map(i => i.id).join();
    if (last && last.ids === ids) last.to = cuts[n + 1]; else out.push({ from: cuts[n], to: cuts[n + 1], who, ids });
  }
  return out;
}
const at = (s, minute, day = today) => stretches(s, day).find(x => x.from <= minute && minute < x.to);
const fills = i => always(i) || whole(i) && i.days.length === 7;
const hiddenBy = (s, i) => s.turns ? null : s.list.slice(0, s.list.indexOf(i)).find(x => fills(x) && !x.empty && !x.off);
/** Not in the schedule: taken out by hand, or never reached. For people both are the same. */
const isOut = (s, i) => !!(i.off || hiddenBy(s, i));
const span = i => say("hours.span", { from: hm(i.from), to: hm(i.to % DAY) });
function hoursOf(i) {
  const h = texts.hours, d = i.days.length, days = !d ? h.no_day : d === 7 ? h.every_day : d === 5 && WORK.every(x => i.days.includes(x)) ? h.weekdays : EVERY.filter(x => i.days.includes(x)).map(x => texts.week[x]).join(", ");
  return say("hours.both", { hours: whole(i) ? h.all_day : span(i), days });
}
const when = (i, s) => isOut(s, i) ? texts.hours.out : i.rest ? texts.hours.rests : always(i) ? texts.hours[s.turns ? "in_turn" : "always"] : hoursOf(i);
/** One day in one sentence, which begins with "On Tuesdays" or "Today". */
function dayWords(s, day, begin) {
  const cut = stretches(s, day), here = s.list.filter(i => cut.some(x => x.who.includes(i)));
  if (!here.length) return say("day.nobody", { begin });
  if (s.turns && here.length > 1) return say("day.turns", { begin, minutes: s.turns, names: names(here) }) + (here.every(always) ? "" : " " + texts.day.joins);
  const own = cut.filter(x => x.who[0] && !always(x.who[0])).map(x => ({ ...x })), base = here.find(always), z = own.at(-1);
  if (!own.length) return say("day.whole", { begin, name: q(base.name) });
  // A night is said once: from 22:00 to 06:30.
  if (own[1] && !own[0].from && z.to === DAY && z.ids === own[0].ids) { z.to = own[0].to; own.shift(); }
  const parts = own.map(x => say("day." + (x.from ? x.to < DAY ? "from_to" : "from" : x.to < DAY ? "until" : "alone"), { name: q(x.who[0].name), from: hm(x.from), to: hm(x.to % DAY) })).join(", ");
  return say("day." + (base ? "rest" : cut.some(x => !x.who.length) ? "gap" : "full"), { begin, parts, name: base && q(base.name) });
}
