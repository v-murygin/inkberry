/* Hours and days of a plugin: what the fields say, and what is wrong with them. */
const nightNote = i => i.from === i.to % 1440 ? texts.hours.same : i.from > i.to ? say("hours.next_day", { to: hm(i.to) }) : "";
/** Reads the fields in `box` over the settings `old`. A wrong entry is named there, and the last right one counts. */
function readHours(box, old) {
  const f = n => $$(`[name^="${n}"]`, box), kind = f("when").find(x => x.checked).value, own = kind === "chosen", i = { ...old }; let bad = false;
  // Out of the schedule a plugin keeps its hours.
  if (kind === "off") i.off = 1; else for (const k of ["from", "to", "days", "off"]) delete i[k];
  if (own) {
    for (const k of ["from", "to"]) { const x = f(k)[0], m = minutes(x.value); x.setAttribute("aria-invalid", m == null); if (m == null) bad = true; i[k] = m == null ? old[k] ?? 720 : k === "to" ? m || 1440 : m; }
    i.days = f("day").filter(x => x.checked).map(x => x.value);
  }
  const none = own && !i.days.length;
  $(".time-wrong", box).hidden = !bad;
  $(".days-wrong", box).hidden = !none;
  $(".night", box).textContent = own ? nightNote(i) : "";
  return { i, wrong: bad || none };
}
/** Leads to the first wrong entry. */
const toWrong = box => $("[aria-invalid=true], .wdays input", box).focus();
