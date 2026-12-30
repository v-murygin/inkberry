/* ---- one print flies from one place to another ---- */
const spot = el => { const r = el.getBoundingClientRect(); return { x: r.left + scrollX, y: r.top + scrollY, w: r.width, h: r.height }; };
const flying = new Map();
function fly(key, src, from, to, end) {
  flying.get(key)?.cancel();
  if (calm.matches || !to.w || !from.w) return void end?.();
  const el = document.createElement("div");
  el.className = "fly"; el.innerHTML = `<img src="${src}" alt="">`;
  Object.assign(el.style, { left: to.x + "px", top: to.y + "px", width: to.w + "px", height: to.h + "px" });
  document.body.append(el);
  const k = from.w / to.w, dx = from.x - to.x, dy = from.y - to.y, up = Math.min(90, 24 + Math.abs(dy) * .12);
  const a = el.animate([
    { transform: `translate(${dx}px, ${dy}px) scale(${k})`, easing: "cubic-bezier(.3, 0, .6, 1)" },
    { transform: `translate(${dx * .93}px, ${dy * .93 - up}px) rotate(${dx > 0 ? 3 : -3}deg) scale(${k * 1.12})`, offset: .28, easing: "cubic-bezier(.4, 0, .15, 1)" },
    { transform: `translate(0, -6px) rotate(${dx > 0 ? -.8 : .8}deg) scale(1.02)`, offset: .86, easing: "ease-out" },
    { transform: "none" },
  ], { duration: 820, fill: "both" });
  const done = () => { el.remove(); if (flying.get(key) === a) flying.delete(key); end?.(); };
  a.onfinish = done; a.oncancel = done; flying.set(key, a);
}
