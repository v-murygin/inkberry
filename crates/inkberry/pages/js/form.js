/* The line that appears after a change, and times that are typed. */
/* A tick at a task is saved at once and is no open change. Rows can move, so the names are sorted. */
const listOf = form => JSON.stringify([...new FormData(form)].filter(x => !/^(done|finished)$/.test(x[0])).map(([k, v]) => [k, v.name ?? v]).sort(([a], [b]) => a.localeCompare(b)));
/** Minutes from what people type: 6:30, 6.30, 0630, 6. Undefined: not a time. */
const minutes = v => { const x = /^\s*(\d\d?)\s*[:.,\s]?\s*(\d\d)?\s*$/.exec(v), m = x && x[1] * 60 + +(x[2] || 0); if (x && m <= 1440 && !(x[2] > 59)) return m % 1440; };
document.addEventListener("change", e => { if (e.target.matches(".clock")) { const m = minutes(e.target.value); if (m != null) e.target.value = hm(m); } }, true);
document.addEventListener("focusin", e => { if (e.target.matches(".clock")) e.target.select(); });
/** Watches a form with a line `.save`. `undo` puts back what is not a field; then the form sends "shown". */
function watch(form, undo) {
  const line = $(".save", form), text = $("p", line), first = text.textContent; let was = listOf(form), timer, leaving;
  line.classList.add("live"); line.hidden = true;
  let last; const check = () => { const a = document.activeElement; if (!line.contains(a)) last = a; clearTimeout(timer); line.classList.remove("said"); text.textContent = first; line.hidden = listOf(form) === was; };
  form.addEventListener("input", check); form.addEventListener("change", check);
  let still; form.back = () => { still = 1; form.reset(); still = 0; };
  form.addEventListener("reset", () => still || setTimeout(() => { undo?.(); check(); form.dispatchEvent(new Event("shown")); }));
  /** From now on "Undo" leads back to this. */
  form.fix = () => {
    for (const f of form.elements) { if (/radio|checkbox/.test(f.type)) f.defaultChecked = f.checked; else if (f.options) for (const o of f.options) o.defaultSelected = o.selected; else if ("defaultValue" in f) f.defaultValue = f.value; }
    was = listOf(form);
  };
  form.kept = words => {
    // The keyboard goes on where the last change was.
    if ($(":focus-visible", line) && last?.isConnected) last.focus({ preventScroll: true });
    form.fix(); form.tell(words);
  };
  form.tell = words => { clearTimeout(timer); line.classList.add("said"); line.hidden = false; text.textContent = words; timer = setTimeout(check, 7000); };
  addEventListener("submit", e => { leaving = !e.defaultPrevented; });
  addEventListener("beforeunload", e => { if (!leaving && listOf(form) !== was) e.preventDefault(); });
  return check;
}
$$("form[data-watch]").forEach(f => watch(f));
/* Without an answer of the board nothing is sent, and what was typed stays. */
{
  const silent = $("#silent"); let last, busy, goes;
  document.addEventListener("submit", e => {
    if (goes || e.defaultPrevented || e.target.method !== "post") return;
    e.preventDefault(); if (busy) return;
    busy = true; last = [e.target, e.submitter];
    fetch("/status", { signal: AbortSignal.timeout(4000) }).then(() => { silent.hidden = goes = true; last[0].requestSubmit(last[1]); goes = false; }, () => { silent.hidden = busy = false; silent.scrollIntoView({ block: "center" }); });
  });
  $("button", silent).addEventListener("click", () => last[0].requestSubmit(last[1]));
  addEventListener("pageshow", () => { busy = false; });
}
