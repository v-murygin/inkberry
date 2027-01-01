/* The line that appears after a change, and times that are typed. */
/* A tick at a task is saved at once and is no open change. Rows can move, so the names are sorted. */
const listOf = form => JSON.stringify([...new FormData(form)].filter(x => !/^input\.(done|seen)/.test(x[0])).map(([k, v]) => [k, v.name ?? v]).sort(([a], [b]) => a.localeCompare(b)));
/** Minutes from what people type, like `time_of` in form.rs. Undefined: not a time. */
const plain = s => s.toLowerCase().replace(/[\s.]/g, "");
const minutes = v => {
  const [, a = "?", h, m = 0, z] = /^(\D*)(\d\d?)(?:\s*[:：.,\s]?\s*(\d\d))?(\D*)$/.exec(v) || [], [, , sign, am, pm] = CLOCK.map(plain);
  const word = plain(a + z).replace(sign, ""), n = ["a", "am", am, "p", "pm", pm].indexOf(word), all = (!word ? h : n < 0 || h < 1 || h > 12 ? NaN : h % 12 + (n > 2 && 12)) * 60 + +m;
  if (m < 60 && all <= 1440) return all % 1440;
};
document.addEventListener("change", e => { if (e.target.matches(".clock")) { const m = minutes(e.target.value); if (m != null) e.target.value = hm(m); } }, true);
document.addEventListener("focusin", e => { if (e.target.matches(".clock")) e.target.select(); });
/* `opens` say if something would be lost. An iPhone has no `beforeunload`, so links ask. */
let leaving, busy; const opens = [], isOpen = () => !leaving && opens.some(is => is());
{
  const ask = $("#leave"), lines = $$(".save"), size = new ResizeObserver(() => put(document.documentElement, { bar: Math.max(...lines.map(x => x.offsetHeight)) + "px" }));
  lines.forEach(x => size.observe(x));
  onpageshow = () => { leaving = busy = 0; };
  onsubmit = e => { leaving = !e.defaultPrevented; };
  onbeforeunload = e => { if (isOpen()) e.preventDefault(); };
  onclick = e => {
    const a = e.target.closest("a:not([href^='#'], .alarm .do)");
    if (ask?.contains(a)) leaving = 1;
    else if (a && ask && isOpen() && !(e.metaKey || e.ctrlKey || e.shiftKey)) { e.preventDefault(); $("a", ask).href = a.href; ask.showPopover(); }
  };
}
/** Watches a form with a line `.save`. `undo` puts back what is not a field; then the form sends "shown". */
function watch(form, undo) {
  const line = $(".save", form), text = $("p", line), first = text.textContent; let was = listOf(form), timer;
  line.classList.add("live"); line.hidden = true;
  const check = () => { clearTimeout(timer); line.classList.remove("said"); text.textContent = first; line.hidden = listOf(form) === was; };
  form.addEventListener("input", check); form.addEventListener("change", check);
  form.addEventListener("reset", () => setTimeout(() => { undo?.(); check(); form.dispatchEvent(new Event("shown")); }));
  form.fix = () => { was = listOf(form); };
  form.tell = words => { clearTimeout(timer); line.classList.add("said"); line.hidden = false; text.textContent = words; timer = setTimeout(check, 7000); };
  opens.push(() => listOf(form) !== was);
  addEventListener("pageshow", e => { if (e.persisted) if ($(".alarm:not([hidden])")) form.reset(); else { leaving = 1; history.replaceState(0, "", location.href.replace(/saved=\w+/, "")); location.reload(); } });
  return check;
}
$$("form[data-watch]").forEach(f => watch(f));
/* Without an answer nothing is sent, and what was typed stays. */
{
  const silent = $("#silent"); let last, goes;
  document.addEventListener("submit", e => {
    if (goes || e.defaultPrevented || e.target.method !== "post") return;
    e.preventDefault(); if (busy) return;
    busy = true; last = [e.target, e.submitter];
    fetch("/status", { signal: AbortSignal.timeout(4000) }).then(() => { silent.hidden = goes = true; last[0].requestSubmit(last[1]); goes = false; }, () => { silent.hidden = busy = false; silent.scrollIntoView({ block: "center" }); });
  });
  $("button", silent).addEventListener("click", () => last[0].requestSubmit(last[1]));
}
