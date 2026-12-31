/* Photos from this phone: made smaller here, then sent one after the other. */
import { shrinkPhoto } from "/photo.js";
const form = $("#edit"), { screen, width, height, texts: words, wrong } = data.photos || {};
const wait = ms => new Promise(done => setTimeout(done, ms));
const box = lines => lines.map(line => `<p class="bad">${line}</p>`).join("");
/** Why a photo was not taken, with its name. */
const why = (key, name) => insert(esc(wrong[key]), { name: `<b>${esc(name)}</b>` });
/* After these the others would fare no better. */
const ENDS = ["too_many", "card_full", "gone", "silent"];
let sending = false;

const shrink = file => shrinkPhoto(file, Math.max(width, height));
/** Its `page`, or the key of the reason `why` the board did not take it. */
async function send(photo, screen) {
  for (let tries = 30; ; tries--) {
    let key;
    try {
      const answer = await fetch("/photos/" + encodeURIComponent(screen), { method: "POST", body: photo, signal: AbortSignal.timeout(120000) });
      key = await answer.text(); if (answer.ok) return JSON.parse(key);
    } catch { return { why: "silent" }; }
    if (key !== "busy" || !tries) return { why: key in wrong ? key : "failed" };
    await wait(2000);
  }
}
/** Sends all of `[name, photo or file]`. Gives what to say afterwards. */
async function sendAll(all, screen, sent = () => {}) {
  const out = $("[data-progress]"), lines = []; let added = 0, last; sending = true;
  for (const [n, [name, its]] of all.entries()) {
    out.textContent = insert(words.doing, { number: n + 1, count: all.length });
    const photo = its instanceof File ? await shrink(its).catch(() => {}) : its, { page, why: key } = photo ? await send(photo, screen) : { why: "not_a_picture" };
    if (page) { added++; last = page; await sent(); continue; }
    lines.push(why(key, name));
    if (ENDS.includes(key)) break;
  }
  sending = false;
  if (lines.length) out.innerHTML = box(lines.slice(-1));
  while (!await fetch("/status").catch(() => {})) await wait(3000);
  return { added, missing: all.length - added, lines, last };
}
/* It is said on the page of the plugin, which comes anew. */
const keep = said => sessionStorage.setItem("photos", JSON.stringify(said));
function tell() {
  const said = JSON.parse(sessionStorage.getItem("photos")); sessionStorage.removeItem("photos"); if (!said) return;
  if (!said.lines.length) { $("[data-progress]").innerHTML = `<p>${words.done} <a href="${esc(said.last)}">${words.placed}</a></p>`; return; }
  $(".hangs").insertAdjacentHTML("beforebegin", `<div class="answer no" role="alert"><h2>${insert(words.counts, said)}</h2>${said.lines.map(line => `<p>${line}</p>`).join("")}</div>`);
  $(".answer.no").scrollIntoView({ block: "center" });
}

const address = id => "/plugins/" + encodeURIComponent(id);
const fresh = async () => new DOMParser().parseFromString(await (await fetch(address(screen))).text(), "text/html");
/** The new photo comes to its place on the wall. */
async function hang() {
  const li = await fresh().then(page => $(".wallof li", page), () => {}), wall = $(".wallof"); if (!li) return;
  wall.hidden = false; wall.prepend(li);
  if (!calm.matches) li.animate([{ transform: "translateY(-14px) rotate(2deg)", opacity: 0 }, { transform: "none", opacity: 1 }], { duration: 420, easing: "cubic-bezier(.2,.8,.3,1)" });
}
async function add(files) {
  $(".answer.no")?.remove(); keep(await sendAll(files.map(file => [file.name, file]), screen, hang));
  // With changes that are not saved yet only the photos come anew.
  if ($(".save", form).hidden) return location.replace(address(screen));
  const page = await fresh().catch(() => {});
  for (const part of [".hangs", ".wallof", "header"]) { const its = page && $(part, page); if (its) $(part).replaceWith(its); } // the plugin may have gone
  form.dispatchEvent(new Event("hung")); tell();
}

/* A plugin that is not there yet: the photos wait here until its form is saved. */
const chosen = [];
if (form) opens.push(() => sending || chosen.length);
async function choose(files) {
  const wall = $(".wallof"), nail = $("#print"), lines = [];
  for (const file of files) {
    let photo; try { photo = await shrink(file); } catch { lines.push(why("not_a_picture", file.name)); continue; }
    wall.insertAdjacentHTML("beforeend", `<li><span class="print"><img width="800" height="480" alt="${esc(file.name)}"></span></li>`); wall.hidden = false;
    const img = $("li:last-child img", wall); img.src = URL.createObjectURL(photo); await img.decode();
    // The same rule as in the program: it fills the panel if at most a quarter of it is lost.
    const one = img.naturalWidth * height, other = img.naturalHeight * width; img.classList.toggle("fills", 4 * Math.min(one, other) >= 3 * Math.max(one, other));
    if (!chosen.length) { nail.src = img.src; nail.className = img.className; }
    chosen.push([file.name, photo]);
  }
  if (chosen.length) $("[data-count]").textContent = insert(words.chosen, { count: chosen.length });
  $("[data-progress]").innerHTML = box(lines);
}
async function save() {
  sending = true; const answer = await fetch("/change", { method: "POST", headers: { accept: "application/json" }, body: new URLSearchParams(new FormData(form)) }).catch(() => {});
  if (!answer?.ok) { sending = false; if (answer) { leaving = 1; form.submit(); } else $("[data-progress]").innerHTML = box([why("silent")]); return; }
  const { screen } = await answer.json(), said = await sendAll(chosen, screen);
  if (said.lines.length) keep(said);
  leaving = 1; location.href = address(screen) + (said.lines.length ? "" : "/added");
}
if (data.photos && !screen) form.addEventListener("submit", e => {
  if (e.defaultPrevented || e.submitter?.hasAttribute("formaction") || !chosen.length) return;
  e.preventDefault(); if (!sending) save();
});

document.addEventListener("change", e => {
  if (e.target.id !== "file") return;
  const files = [...e.target.files]; e.target.value = ""; if (files.length && !sending) (screen ? add : choose)(files);
});
if (screen) tell();
