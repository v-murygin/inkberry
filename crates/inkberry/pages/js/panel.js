/* The panel page. Its forms work alone; this adds holding a button, the flight of the prints, the sun, and what the panel does
   meanwhile. The sentences about now come from the program: the page asks for itself again and takes over what is new. */
import { follow, hold, send } from "/live.js";

const main = $("main"), glass = $(".glass"), pic = $("#pic"), day = $("#day"), range = $("#day input"), hand = $("#day .hand");
const PARTS = ["under", "said", "side", "daywords", "strip", "stays", "shelf", "whys"];
/* `fresh` has the words of now while the page shows another hour, `query` names the last press until the panel shows something else. */
let { status } = data, fresh = $("#now").cloneNode(true), src = pic.getAttribute("src"), { alt } = pic;
let look = null, intro = 0, idle, soon, turn = 0, query = "", pressed, heldAt = -1e4, seen = now(), hangs = src;
const facts = s => JSON.stringify([s.version, s.screen, s.drawing, s.blinks, s.buttons, s.screens]);
const print = id => $$("#shelf [name=show]").find(b => b.value === id)?.querySelector("img");

/* ---- now ---- */
const still = () => glass.classList.remove("drawing");
pic.addEventListener("animationend", still);
/* A new picture blinks for a moment. The panel itself can take longer, and the words say so. */
function hang() {
  if (look != null || flying.has("up")) return;
  if (pic.getAttribute("src") !== src) pic.src = src;
  pic.alt = alt;
  if (hangs !== src) { hangs = src; still(); void pic.offsetWidth; glass.classList.add("drawing"); }
}
function toNow() {
  cancelAnimationFrame(intro); intro = 0; look = null; clearTimeout(idle);
  morph($("#now"), fresh); $$(".again").forEach(b => { b.hidden = true; }); hang(); sunAt(now());
}
async function renew() {
  const mine = ++turn, answer = await fetch("/" + query).catch(() => null);
  if (answer?.status === 401) return location.reload();
  if (!answer?.ok) return;
  const page = new DOMParser().parseFromString(await answer.text(), "text/html"), next = JSON.parse($("#data", page)?.textContent || "{}");
  if (mine !== turn) return;
  if (!next.status || next.today !== data.today || next.lacks_panel !== data.lacks_panel) return location.reload();
  const said = $("#said"), told = said.textContent, turned = ["screen", "drawing", "version"].some(k => status[k] !== next.status[k]), blinked = status.blinks !== next.status.blinks;
  const last = status.screen, is_new = next.status.screen !== last, moves = is_new && look == null, wall = spot(pic), up = moves && print(next.status.screen), from = up && spot(up);
  Object.assign(data, next); ({ status } = next); fresh = $("#now", page); room.tell(page);
  src = $("#pic", page).getAttribute("src"); ({ alt } = $("#pic", page));
  delete main.dataset.state; if (range) range.disabled = false;
  for (const id of PARTS) { const old = $("#" + id), newer = $("#" + id, page); if (old && newer) morph(old, newer); }
  morph($(".nav"), $(".nav", page));
  // What was said of a press is over when the panel goes on.
  if (turned && (told || !said.textContent)) query = said.textContent = "";
  if (blinked && query && said.textContent) pressed.classList.add("twice");
  if (moves) {
    const back = print(last), place = back?.closest("li");
    if (up) { pic.style.opacity = .25; fly("up", up.src, from, wall, () => { pic.style.opacity = ""; hang(); }); }
    if (back) { place.classList.add("gone"); fly("back", back.src, wall, spot(back), () => place.classList.toggle("gone", last === status.screen)); }
  }
  if (look == null) toNow();
}
function offline() {
  if (main.dataset.state) return;
  if (look != null || intro) toNow();
  main.dataset.state = "offline"; still();
  for (const part of $("#offline").content.children) morph($("#" + part.id), part);
  $("#side p").textContent = $("#side p").textContent.replace("{time}", hm(seen));
  $$(".home button:not(.again), #day input").forEach(b => { b.disabled = true; });
  renew(); // perhaps this phone was only signed out
}
follow(1000, its => {
  if (!its) return offline();
  seen = now(); if (main.dataset.state || facts(its) !== facts(status)) renew();
});
/* The end of a choice and a new problem change nothing at the panel. */
setInterval(() => { if (!document.hidden) renew(); }, 60000);
document.addEventListener("visibilitychange", () => { if (!document.hidden) renew(); });

/* ---- what is pressed ---- */
/** Says at once that the panel is going to draw. If nothing comes of it, the page finds out. */
function order(input, is_new, name) {
  send(input).catch(() => {}); // `follow` finds out that nobody answers
  if (is_new) {
    if (!status.drawing) {
      $("#now").firstElementChild.textContent = name ? say("live.draws", { name: q(name) }) : texts.live.draws_some;
      $("#till").textContent = say("live.takes", { seconds: data.press }); $("#till").classList.add("quiet"); $("#back").hidden = true;
    }
    const r = glass.getBoundingClientRect();
    if (r.top < 0 || r.bottom > innerHeight) glass.scrollIntoView({ block: "center", behavior: calm.matches ? "auto" : "smooth" });
  }
  clearTimeout(soon); soon = setTimeout(renew, is_new && !status.drawing ? 8000 : 1000);
}
function press(b, input) {
  heldAt = performance.now(); pressed = b;
  if (!input.button.down) return order(input, !b.matches(".no"));
  if (look != null) toNow();
  b.classList.remove("twice"); $("#said").textContent = ""; query = "?" + new URLSearchParams({ pressed: b.value, blinks: status.blinks });
  send(input).catch(() => {});
}
$$("button.key").forEach((b, place) => hold(b, place, input => press(b, input)));
document.addEventListener("submit", e => {
  const b = e.submitter; if (!b?.name || e.target.getAttribute("action") !== "/input") return;
  e.preventDefault(); b.closest("[popover]")?.hidePopover();
  if (b.name === "button") {
    // A screen reader presses without a finger or a key.
    if (!b.matches(".down") && performance.now() - heldAt > 500) for (const down of [true, false]) press(b, { button: { place: +b.dataset.key, down } });
    return;
  }
  if (look != null) toNow();
  if (b.name === "do") return order({ command: b.value }, b.value !== "list");
  order({ command: { show: b.value } }, b.value !== status.screen, data.list.find(i => i.id === b.value)?.name);
});

/* ---- the day: the sun is a slider ---- */
function handAt(m, says = hm(m)) {
  if (!day) return;
  const out = $("output", hand); out.textContent = says; day.toggleAttribute("data-dark", m < 390 || m >= 1125);
  const w = day.clientWidth, x = m / DAY * w, half = out.offsetWidth / 2, off = Math.max(0, half - x) + Math.min(0, w - half - x);
  put(hand, { a: m / DAY, o: -off + "px" });
  $$(".hour", day).forEach((h, n) => { h.style.visibility = Math.abs(n * w / 4 - x - off) < half + 24 ? "hidden" : ""; });
}
function sunAt(m) { light(m); handAt(m); if (range) { range.value = m; range.setAttribute("aria-valuetext", say("live.now", { time: hm(m) })); } }
/* The light goes to another hour by itself. */
function glide(a, b, ms, done, says) {
  cancelAnimationFrame(intro); if (calm.matches) return done();
  let t0; const step = ts => {
    t0 ??= ts; const k = Math.min(1, (ts - t0) / ms), m = a + (b - a) * (k < .5 ? 2 * k * k : 1 - (2 - 2 * k) ** 2 / 2);
    light(m); handAt(Math.round(m), hm(says ?? Math.round(m)));
    if (k < 1) intro = requestAnimationFrame(step); else done();
  };
  intro = requestAnimationFrame(step);
}
const goHome = () => { if (look != null) glide(look, now(), 700, toNow); };
range?.addEventListener("input", () => {
  cancelAnimationFrame(intro); const m = +range.value;
  if (Math.abs(m - now()) < 3) return toNow();
  // Nobody should take another hour for now: after a while the page returns by itself.
  clearTimeout(idle); idle = setTimeout(goHome, 20000);
  look = m; light(m); still(); query = $("#said").textContent = "";
  const its = lookAt(m), box = $("#now"), says = its.name ? " " + q(its.name) : "";
  box.setAttribute("aria-live", "off"); box.firstElementChild.textContent = its.title; $("#till").textContent = its.line; $("#back").hidden = true;
  $$(".again").forEach(b => { b.hidden = false; });
  handAt(m, hm(m) + says); range.setAttribute("aria-valuetext", hm(m) + says);
  const tile = its.id && print(its.id)?.getAttribute("src") || src; if (pic.getAttribute("src") !== tile) pic.src = tile;
});
document.addEventListener("click", e => { if (e.target.matches(".again")) { range.focus({ preventScroll: true }); goHome(); } });
addEventListener("resize", () => { if (day) handAt(look ?? now(), $("output", hand).textContent); });

/* ---- the beginning ---- */
handAt(now());
// The code that was just asked for: the panel begins in a moment.
if (location.search) { history.replaceState(null, "", "/"); soon = setTimeout(renew, 8000); }
// Who comes from elsewhere sees the light go up.
else if (day && !document.referrer.startsWith(location.origin) && !status.drawing && now() > 480) { const m = now(); glide(m < 1125 ? 390 : 600, m, 1900, toNow, m); }
