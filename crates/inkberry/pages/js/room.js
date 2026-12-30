/* Runs before the page is drawn: the light of the hour. */
(() => {
  const html = document.documentElement, now = () => { const d = new Date(); return window.hour ?? d.getHours() * 60 + d.getMinutes(); }; html.classList.add("js");

  const rise = (from, to, x) => { const k = Math.min(1, Math.max(0, (x - from) / (to - from))); return k * k * (3 - 2 * k); };
  const dim = matchMedia("(prefers-color-scheme: dark)"), night = m => m < 390 || m >= 1125; let last;
  /** Light, shadows and lamp of the room for a minute of the day. In a dark room the page stays dark, whatever hour is looked at. */
  function light(minute) {
    last = minute;
    const h = minute / 60, p = Math.min(1, Math.max(0, (h - 6.5) / 12)), end = Math.abs(2 * p - 1), day = rise(6, 7.6, h) * (1 - rise(17.4, 18.8, h));
    const evening = rise(18.4, 19.1, h) * (1 - rise(22.7, 23.1, h)), dark = night(minute);
    const set = {
      x: p * 72 - 8 + "%", y: 3 + 13 * Math.sin(Math.PI * p) + "%", skew: 26 - 52 * p + "deg", lean: 9 * (2 * p - 1) + "deg", wide: 1 + .4 * end,
      sun: day * (1 - .75 * end * end), gold: day * end * end, lamp: evening, moon: h < 6 || h >= 23 ? 1 : 0,
      cx: dark ? "0px" : (p - .5) * 60 + "px", cy: dark ? 14 + 14 * evening + "px" : 12 + 14 * Math.sin(Math.PI * p) + "px",
    };
    if (h < 6 || h >= 23) Object.assign(set, { x: "30%", y: "8%", skew: "14deg", lean: "-5deg", wide: 1 });
    for (const k in set) html.style.setProperty("--" + k, set[k]);
    html.toggleAttribute("data-night", dark || night(now()) || dim.matches);
  }
  light(now()); dim.addEventListener("change", () => light(last));
  // A fade that is cut short needs no word in the console.
  addEventListener("pagereveal", e => e.viewTransition?.ready.catch(() => {}));
  addEventListener("pageswap", e => e.viewTransition?.ready.catch(() => {}));
  window.room = { now, light, calm: matchMedia("(prefers-reduced-motion: reduce)") };
})();
