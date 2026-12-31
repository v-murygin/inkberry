/* The page of one photo: it is moved and scaled in the window of the panel. A place is the point of the photo in the middle of the panel (x, y from 0 to 1) and a size: 1 fills the panel. */
/** The sums of `Fit::frame` in the program, for a photo of w × h on a panel of wide × high. */
function placing(w, h, wide, high) {
  const one = w * high, other = h * wide, least = Math.min(one, other) / Math.max(one, other), fill = Math.max(wide / w, high / h);
  // One dot of the photo may become 1.5 of the panel. More looks coarse.
  const most = Math.max(1, 1.5 / fill), whole = { x: .5, y: .5, size: least }, full = { ...whole, size: 1 };
  const inside = (c, half) => half >= .5 ? .5 : Math.min(1 - half, Math.max(half, c));
  return {
    fill, least, most, ways: { auto: least >= .75 ? full : whole, whole, fill: full },
    /** The nearest place that there is: never beyond the edge of the photo, and in the middle where it is narrower than the window. */
    near({ x, y, size }) {
      size = Math.min(most, Math.max(least, size));
      return { x: inside(x, wide / (2 * size * fill * w)), y: inside(y, high / (2 * size * fill * h)), size };
    },
    /** The size after a step. One that crosses "fills the panel" stops there. */
    step: (size, by) => (size - 1) * (size * by - 1) < 0 ? 1 : size * by,
    /** Its left and upper edge and its scale, in dots of the panel. */
    lies({ x, y, size }) { const k = size * fill; return [wide / 2 - x * w * k, high / 2 - y * h * k, k]; },
  };
}

(() => {
  const form = $("#edit"), fit = form.elements.fit, box = $("[data-plain]", form), win = $(".window", box), print = $("#print"), bar = $("#bar"), told = $("#told"), { w, h, wide, high } = Object.fromEntries(["w", "h", "wide", "high"].map(k => [k, +box.dataset[k]]));
  const { fill, least, most, ways, near, step, lies } = placing(w, h, wide, high);
  const stored = () => near(Object.fromEntries(["x", "y", "size"].map(k => [k, +form.elements[k].value])));
  const read = () => fit.value === "hand" ? stored() : ways[fit.value];
  let place = read(), saved = place, own = fit.value === "hand" ? place : null, plain = [], timer, asked, url, from;
  const fingers = new Map();

  /** The photo in its plain colours, in the window and faintly around it. */
  let u = win.getBoundingClientRect().width / wide;
  function lay() {
    const [left, top, k] = lies(place);
    for (const i of plain) i.style.transform = `translate(${left * u}px, ${top * u}px) scale(${k * u})`;
    bar.value = most > least ? 100 * Math.log(place.size / least) / Math.log(most / least) : 0;
    bar.setAttribute("aria-valuetext", Math.round(place.size * 100) + "%");
    $$("[data-zoom]").forEach(b => b.setAttribute("aria-disabled", b.dataset.zoom > 1 ? place.size > .999 * most : place.size < 1.001 * least));
  }
  /** The place goes with the form only if somebody chose it. */
  const write = () => ["x", "y", "size"].forEach(k => { const f = form.elements[k]; f.disabled = fit.value !== "hand"; if (!f.disabled) f.value = +place[k].toFixed(4); });
  /** Plain colours while it moves. A moment later the board sends the picture in its own. */
  function moved() {
    asked?.abort(); clearTimeout(timer); if (!plain.length) return settle();
    box.classList.add("bare"); if (!fingers.size) timer = setTimeout(settle, 450);
  }
  /** The board draws only the last place, and refuses some while it is busy. */
  async function settle(tries = 5) {
    const mine = asked = new AbortController(); box.classList.remove("shown", "glide");
    const answer = await fetch(form.getAttribute("action") + "?" + new URLSearchParams(new FormData(form)), { signal: mine.signal }).catch(() => {});
    const png = answer?.ok && await answer.blob().catch(() => {});
    if (mine.signal.aborted) return;
    if (answer?.status === 503 && tries) timer = setTimeout(settle, 3000, tries - 1);
    if (!png) return;
    const old = url; print.src = url = URL.createObjectURL(png); await print.decode().catch(() => {});
    if (old) URL.revokeObjectURL(old);
    if (!mine.signal.aborted) box.classList.remove("bare");
  }
  /** To a place by hand. */
  function hand(to) {
    to = near(to); if (Object.keys(to).every(k => Math.abs(to[k] - place[k]) < 1e-6)) return;
    place = own = to; fit.value = "hand"; write(); lay(); box.classList.remove("glide"); box.classList.add("shown"); moved();
    form.dispatchEvent(new Event("input"));
    if (!fingers.size) say();
  }
  const say = () => { clearTimeout(say.t); say.t = setTimeout(() => { told.textContent = insert(told.dataset.told, Object.fromEntries(["size", "x", "y"].map(k => [k, Math.round(place[k] * 100)]))); }, 700); };
  /** Another size; the point of the photo under `at` stays there. `at`: in dots from the middle of the window. */
  const zoom = (size, at = [0, 0], start = place, now = at) => {
    const to = Math.min(most, Math.max(least, size)), k = fill * start.size, n = fill * to;
    hand({ x: start.x + at[0] / (k * w) - now[0] / (n * w), y: start.y + at[1] / (k * h) - now[1] / (n * h), size: to });
  };
  /** Close to "fills the panel" it stops there: no thin white edges by accident. */
  const snap = s => Math.abs(s - 1) < .02 ? 1 : s;
  const point = (X, Y) => { const r = win.getBoundingClientRect(), u = r.width / wide; return [(X - r.left) / u - wide / 2, (Y - r.top) / u - high / 2]; };

  /* fingers and the mouse */
  const held = () => { const p = [...fingers.values()], [a, b = a] = p; return { at: [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2], far: p[1] && Math.hypot(a[0] - b[0], a[1] - b[1]) }; };
  const begin = () => { from = fingers.size ? { ...held(), place } : null; box.classList.toggle("held", !!from); };
  win.addEventListener("pointerdown", e => { if (e.button || fingers.size > 1 || !plain.length) return; win.setPointerCapture(e.pointerId); fingers.set(e.pointerId, point(e.clientX, e.clientY)); clearTimeout(timer); begin(); });
  win.addEventListener("pointermove", e => {
    if (!fingers.has(e.pointerId)) return; fingers.set(e.pointerId, point(e.clientX, e.clientY));
    const now = held(), s = from.place.size; zoom(from.far ? snap(s * now.far / from.far) : s, from.at, from.place, now.at);
  });
  for (const end of ["pointerup", "pointercancel", "lostpointercapture"]) win.addEventListener(end, e => { if (!fingers.delete(e.pointerId)) return; begin(); if (!from && box.classList.contains("bare")) { moved(); say(); } });
  /* A wheel that is scrolling the page goes on doing so when the window comes under it. */
  let rolled = 0;
  addEventListener("wheel", e => { if (!win.contains(e.target)) rolled = e.timeStamp; }, { passive: true });
  win.addEventListener("wheel", e => {
    if (e.timeStamp - rolled < 250) { rolled = e.timeStamp; return; } if (!plain.length) return;
    e.preventDefault(); zoom(place.size * Math.exp(-Math.max(-60, Math.min(60, e.deltaY * (e.deltaMode ? 24 : 1))) * (e.ctrlKey ? .012 : .003)), point(e.clientX, e.clientY));
  }, { passive: false });
  /* Safari on a Mac reports two fingers on the trackpad in its own way. */
  let pinch; for (const n of ["gesturestart", "gesturechange"]) win.addEventListener(n, e => { e.preventDefault(); if (fingers.size || !plain.length) return; if (n === "gesturestart") pinch = place.size; else zoom(snap(pinch * e.scale), point(e.clientX, e.clientY)); });

  /* keys, the bar and the choices */
  win.addEventListener("keydown", e => {
    if (e.ctrlKey || e.metaKey || e.altKey || !plain.length) return;
    const far = (e.shiftKey ? .1 : .02) / (place.size * fill), d = { ArrowLeft: [1, 0], ArrowRight: [-1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] }[e.key], k = { "+": 1.05, "=": 1.05, "-": 1 / 1.05, "_": 1 / 1.05 }[e.key];
    if (!d && !k) return; e.preventDefault();
    if (d) hand({ x: place.x + d[0] * far * wide / w, y: place.y + d[1] * far * high / h, size: place.size }); else zoom(step(place.size, k));
  });
  let before; bar.addEventListener("pointerdown", () => { before = [fit.value, place, own]; });
  // The finger scrolls the page: it did not want to touch the bar.
  bar.addEventListener("pointercancel", () => { [fit.value, place, own] = before; go(place); form.dispatchEvent(new Event("input")); });
  bar.addEventListener("input", e => { e.stopPropagation(); zoom(snap(least * (most / least) ** (bar.value / 100))); });
  document.addEventListener("click", e => { const b = e.target.closest("[data-zoom]"); if (b) zoom(step(place.size, b.dataset.zoom)); });
  const go = to => { place = to; write(); lay(); box.classList.remove("shown"); box.classList.toggle("glide", !calm.matches); moved(); };
  form.addEventListener("change", e => { if (e.target.name === "fit") go(fit.value === "hand" ? own ||= place : ways[fit.value]); });

  write(); watch(form, () => { if (fit.value === "hand") own = saved; go(fit.value === "hand" ? saved : read()); });
  new ResizeObserver(() => { u = win.getBoundingClientRect().width / wide; lay(); }).observe(win);
  (async () => {
    const i = new Image(); i.src = box.dataset.plain; i.alt = ""; i.draggable = false; i.width = w; i.height = h;
    try { await i.decode(); } catch { return; } // The choices still work.
    plain = [i, i.cloneNode()]; win.append(i); $(".beyond", box).append(plain[1]); lay();
    for (const b of $$(".size [disabled]", form)) b.disabled = false; win.tabIndex = 0;
    if ("open" in form.dataset) moved();
  })();
})();
