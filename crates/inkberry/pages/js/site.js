/* What every page needs. */
const { now, light, calm } = room;
const $ = (q, el = document) => el.querySelector(q), $$ = (q, el = document) => [...el.querySelectorAll(q)];
const esc = s => String(s).replace(/[&<>"]/g, c => "&#" + c.charCodeAt() + ";");
const hm = m => String(Math.floor(m / 60)).padStart(2, "0") + ":" + String(m % 60).padStart(2, "0");
const put = (el, vars) => { for (const k in vars) el.style.setProperty("--" + k, vars[k]); };
/* What the page gives its scripts. Its texts: say("day.whole", { begin, name }). */
const data = JSON.parse($("#data")?.textContent || "{}"), { texts } = data;
const insert = (text, vars) => text.replace(/{{(\w+)}}/g, (_, k) => vars[k]);
const say = (key, vars) => insert(key.split(".").reduce((x, k) => x[k], texts), vars);
/* Who leaves a question with the Tab key says no. */
document.addEventListener("focusin", e => { e.target.closest(".ask") || $(".ask:popover-open")?.hidePopover(); });
/* The answer after saving goes soon, or with a new change. */
{ const said = $(".said[data-said]"), gone = () => { said.hidden = true; }; if (said) { setTimeout(gone, 7000); addEventListener("input", gone); } }
/* Else an iPhone swallows the tap after a drag that shows something. */
addEventListener("touchstart", () => {});
/* A board without a clock gets that of the phone. */
if ("clock" in document.body.dataset) fetch("/clock", { method: "POST", body: new URLSearchParams({ now: Date.now() }) }).catch(() => {});
document.addEventListener("submit", e => { if (e.submitter?.name === "now") e.submitter.value = Date.now(); }, true);
/* The board draws one picture at a time and refuses some if too many wait. */
const tries = new Map();
function again(img) {
  img.style.visibility = "hidden"; img.onload = () => { img.style.visibility = ""; };
  const src = img.src, n = tries.get(src) || 0; if (n === 5) return;
  tries.set(src, n + 1); setTimeout(() => { if (img.src === src) img.src = src; }, 3000);
}
document.addEventListener("error", e => { if (e.target.tagName === "IMG") again(e.target); }, true);
for (const img of $$("img[src]")) if (img.complete && !img.naturalWidth) again(img);
