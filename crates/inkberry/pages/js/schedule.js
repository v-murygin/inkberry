/* The schedule: the day follows each change. */
const form = $("form:has(.plan)"), ask = $("#ask"), go = $(".off", ask), who = $(".lists"), wall = $("#wall"), edit = wall.parentNode, picked = $(".picked"), wide = matchMedia("(min-width: 56em)"), still = { preventScroll: true };
const places = $$("[name=order]", form), rows = new Map($$("li", who).map(r => [r.dataset.id, r])), first = places.map(x => x.value);
let work = data, { on } = data, order = first, day = $("#week :checked").value;
const find = id => work.list.find(i => i.id === id), isIn = id => rows.has(id) && !isOut(work, find(id));

/* A ring only for the keyboard. */
onkeydown = onpointerover = e => { still.focusVisible = !!e.key; };
/** Who is out stands below the others and keeps its place in the order. */
function place() {
  const a = document.activeElement, comes = today ? stretches(work, today).flatMap(x => x.who) : [], outs = order.filter(id => rows.has(id) && !isIn(id));
  order.forEach((id, k) => { places[k].value = id; }); $(".outs").hidden = !outs.length;
  [order.filter(isIn), outs].forEach((ids, late) => ids.forEach((id, k) => {
    const r = rows.get(id), to = $$(".who")[late], i = find(id), by = hiddenBy(work, i), lot = i.off ? "back" : late ? "taken" : i.rest && "rest";
    if (to.children[k] !== r) to.insertBefore(r, to.children[k]);
    $$("[data-lot]", r).forEach(e => { e.hidden = e.dataset.lot !== lot; }); if (by) $("[data-lot=taken] p", r).textContent = say("hours.taken", by);
    $(".is", r).textContent = !late ? when(i, work) : always(i) ? "" : hoursOf(i);
    $("[data-hours]", r).hidden = i.off && !i.wrong;
    $("[data-today]", r).hidden = !comes.includes(i);
    $("[name=up]", r).disabled = !k; $("[name=down]", r).disabled = !ids[k + 1];
  }));
  a.focus(still); // a row that moves loses it
}
function draw() {
  const { turns, change_every_minutes: every } = form.elements;
  work = { turns: +turns.value && (+every.value || 30), list: order.map(id => { const old = find(id), r = rows.get(id), { i, wrong } = r ? readHours(r, old) : { i: old }; return { ...i, off: old.off, wrong }; }) };
  place();
  const now = $(`[data-day=${day}]`, wall); now.innerHTML = daySheets(work, day, on); $$("span[class]", now).forEach(spot);
  $$("[data-day]").forEach(e => e.classList.toggle("here", e.dataset.day === day));
  $(".sum .here").textContent = dayWords(work, day, day === today && work.list.some(i => i.rest) ? texts.day.today : texts.day.on[day]);
  const i = find(on), has = i && isIn(on), show = has && !i.empty && !always(i) && !work.turns && !(i.rest && day === today);
  picked.innerHTML = pickedHTML(work, i); picked.hidden = !has;
  $$(".grip").forEach(g => {
    // At night each edge is on a sheet of its own.
    const { end } = g.dataset, m = show ? i[end] : 0, clock = hm(m % DAY); put(g, { a: m / DAY }); $("b", g).textContent = clock;
    Object.assign(g, { hidden: !show || !i.days.includes(end === "from" || i.from < i.to ? day : before(day)), ariaValueNow: m, ariaValueText: clock, ariaLabel: show && say("schedule." + end, i) });
  });
}
function move(end, m) {
  const i = find(on), night = i.from >= i.to, [low, high] = end === "from" ? night ? [i.to + 30, 1425] : [0, i.to - 30] : night ? [15, i.from - 30] : [i.from + 30, DAY];
  m = Math.max(low, Math.min(high, m)); if (m === i[end]) return;
  form.elements[end + "." + on].value = hm(m % DAY); draw(); check();
}
$$(".grip").forEach(g => {
  const { end } = g.dataset;
  g.onpointerdown = e => { e.preventDefault(); g.setPointerCapture(e.pointerId); g.focus(still); };
  g.onpointermove = e => { if (!g.hasPointerCapture(e.pointerId)) return; const r = wall.getBoundingClientRect(); move(end, Math.round((wide.matches ? (e.clientX - r.left) / r.width : (e.clientY - r.top) / r.height) * 96) * 15); };
  g.onkeydown = e => { const step = { ArrowRight: 15, ArrowDown: 15, ArrowLeft: -15, ArrowUp: -15 }[e.key]; if (step) { e.preventDefault(); move(end, find(on)[end] + step); } };
});

const take = id => { const r = rows.get(id); on = id; $("details", r).open = true; draw(); return r; };
const lead = id => { const r = take(id); r.scrollIntoView({ behavior: calm.matches ? "auto" : "smooth" }); $("summary", r).focus(still); };
$("main").onclick = e => {
  const a = e.target.closest("#wall a, .picked a"); if (!a) return; e.preventDefault();
  const { id = on } = a.dataset; if (on === id) lead(id); else { take(id); $(".here .on").focus(still); }
};
who.addEventListener("toggle", e => { const { id } = e.target.closest("li").dataset; if (e.target.open && on !== id) take(id); }, true);
$("#week").onchange = e => { day = e.target.value; draw(); };

/** Above the one that hides it. */
const above = id => { const by = hiddenBy(work, find(id)); if (by) order = order.flatMap(x => x === id ? [] : x === by.id ? [id, x] : x); };
form.onchange = e => { const r = e.target.closest("li"); if (r) { on = r.dataset.id; if (e.target.value === "chosen") above(on); } draw(); check(); };
function press(b, change) {
  change(); draw(); check(); const r = rows.get(b.value);
  if (b.name === "give") lead(b.value); else [b, ...$$("summary, .sq, .lot button", r).reverse()].find(x => r.contains(x) && !x.disabled && x.checkVisibility()).focus({ ...still, preventScroll: /up|down/.test(b.name) });
}
who.onclick = e => {
  const b = e.target.closest("button[name]"); if (!b) return; e.preventDefault();
  const { name, value: id, textContent } = b, words = x => say(`schedule.${name}_${x}`, { name: q(find(id).name) });
  if (/wake|back/.test(name)) send(b);
  else if (/rest|out/.test(name)) {
    $("h2", ask).textContent = words("ask"); $("p", ask).textContent = words("text");
    Object.assign(go, { name, value: id, textContent }); b.focus(); ask.showPopover();
  } else press(b, () => {
    const here = order.filter(isIn), other = here[here.indexOf(id) + (name === "up" ? -1 : 1)];
    if (/up|down/.test(name)) order = order.map(x => x === id ? other : x === other ? id : x);
    else { if (name === "give") form.elements["when." + id].value = "chosen"; above(id); }
  });
};
/* This counts at once and is in no field, so all other changes stay open. */
async function send(b) {
  const body = new URLSearchParams(new FormData(b.form, b)); b.disabled = true;
  const a = await fetch("/change", { method: "POST", headers: { Accept: "application/json" }, body, signal: AbortSignal.timeout(9000) }).catch(() => {}), text = a ? await a.text() : texts.silent.title;
  b.disabled = false; ask.hidePopover(); if (a?.status === 401) return location.reload();
  const i = find(b.value), r = rows.get(i.id), note = $(".bad", r); note.textContent = a?.ok ? "" : text; if (!a?.ok) return note.scrollIntoView({ block: "center" });
  press(b, () => { if (/rest|wake/.test(b.name)) i.rest = b.name === "rest"; else if (i.off = b.name === "out") $("details", r).open = on = false; });
  const { draws } = JSON.parse(text); if ($(".save", form).hidden) form.tell(say("saved." + (draws == null ? "perhaps" : draws ? "draws" : "still"), data));
}
$("form", ask).onsubmit = e => { e.preventDefault(); send(go); };

const check = watch(form, () => { order = first; draw(); });
form.onsubmit = e => {
  draw(); const i = work.list.find(i => i.wrong); if (!i) return;
  e.preventDefault(); toWrong(take(i.id)); form.tell(say("schedule.check", { name: q(i.name) }));
};
const tick = () => {
  const n = now(); light(n);
  put($(".now"), { a: n / DAY }); $(".now time").textContent = hm(n);
  $$(".hours span", edit).forEach((s, k) => { s.hidden = Math.abs(k * 180 - n) < (wide.matches ? (edit.matches(".twelve") ? 13e4 : 95e3) / wall.clientWidth : 45); }); // too narrow for both
};
$$(".hours span, .mini .paper").forEach(spot); edit.classList.add("set"); draw(); tick(); setInterval(tick, 30000);
