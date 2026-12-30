/* The day as HTML, which the program writes too: tests/day.rs. Classes tell the places: a6 a_30 to b9. */
/** Puts a sheet in its place, as its classes tell. */
const spot = el => { const v = { a: 0, b: 0, i: 0, n: 1 }; for (const [, k, min, n] of el.className.matchAll(/\b([abin])(_?)(\d+)/g)) v[k] = k > "b" ? +n : v[k] + (min ? n / 1440 : n / 24); put(el, v); };
const timeClass = (m, k) => { m = Math.round(m / 5) * 5; return k + Math.floor(m / 60) + (m % 60 ? ` ${k}_${m % 60}` : ""); };
const stretchClass = (from, to) => timeClass(from, "a") + " " + timeClass(to, "b");
/** Each plugin is one link to its hours, with a sheet for each stretch. */
function daySheets(s, day, on) {
  const cut = stretches(s, day);
  let html = cut.filter(x => !x.who.length).map(x => `<span class="empty ${stretchClass(x.from, x.to)}${x.to - x.from < 150 ? " tiny" : ""}"><b>${esc(texts.day.stays)}</b></span>`).join("");
  for (const i of s.turns ? s.list : [...s.list].reverse()) {
    const mine = cut.filter(x => x.who.includes(i)); if (!mine.length) continue;
    const name = `<b>${esc(i.name)}</b>`; let part = "";
    if (s.turns) for (const x of mine) part += `<span class="paper turn ${stretchClass(x.from, x.to)} n${x.who.length} i${x.who.indexOf(i)}${x.to - x.from < 150 ? " tiny" : ""}">${name}</span>`;
    else for (const [from, to] of pieces(i, day)) {
      // The words stand where the sheet is not covered.
      const free = mine.filter(x => x.from >= from && x.to <= to).sort((x, y) => y.to - y.from - x.to + x.from)[0], long = free ? free.to - free.from : 0;
      part += `<span class="paper ${stretchClass(from, to)}"></span>`;
      if (free) part += `<span class="word ${stretchClass(free.from, free.to)}${long < 75 ? " tiny" : ""}"><img src="/tiles/${encodeURIComponent(i.id)}" width="800" height="480" alt=""><span>${name}<small>${esc(always(i) ? texts.day.other : i.from < i.to ? span(i) : from ? say("day.since", { from: hm(from) }) : say("day.till", { to: hm(to) }))}</small></span></span>`;
    }
    html += `<a class="sheet ${i.c}${always(i) && !s.turns ? " base" : ""}${on === i.id ? " on" : ""}" href="#h-${esc(i.id)}" data-id="${esc(i.id)}">${part}</a>`;
  }
  return html;
}
const pickedHTML = (s, i) => i ? `<span><b>${esc(i.name)}</b> <small>${esc(when(i, s))}</small></span> <a class="do" href="#h-${esc(i.id)}">${esc(texts.day.edit)}</a>` : "";
