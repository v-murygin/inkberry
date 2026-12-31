/* Runs before the page is drawn: the light of the hour. */
(() => {
  let ahead, last; const html = document.documentElement, now = () => window.hour ?? Math.floor(ahead + Date.now() / 6e4) % 1440; html.classList.add("js");
  /** A page has the time of the panel, but not in the setup. */
  const tell = page => { ahead = page.querySelector("[name=minute]")?.content - Date.now() / 6e4 || -new Date().getTimezoneOffset(); }; tell(document);
  const rise = (from, to, x) => { const k = Math.min(1, Math.max(0, (x - from) / (to - from))); return k * k * (3 - 2 * k); };
  const dim = matchMedia("(prefers-color-scheme: dark)"), night = m => m < 390 || m >= 1125;
  /** The room at a minute of the day. A dark one keeps the page dark at any hour. */
  function light(minute) {
    last = minute;
    const h = minute / 60, p = Math.min(1, Math.max(0, (h - 6.5) / 12)), end = Math.abs(2 * p - 1), day = rise(6, 7.6, h) * (1 - rise(17.4, 18.8, h));
    const evening = rise(18.4, 19.1, h) * (1 - rise(22.7, 23.1, h)), dark = night(minute), late = h < 6 || h >= 23;
    const set = {
      x: p * 72 - 8 + "%", y: 3 + 13 * Math.sin(Math.PI * p) + "%", skew: 26 - 52 * p + "deg", lean: 9 * (2 * p - 1) + "deg", wide: 1 + .4 * end,
      sun: day * (1 - .75 * end * end), gold: day * end * end, lamp: evening, moon: +late,
      cx: dark ? "0px" : (p - .5) * 60 + "px", cy: dark ? 14 + 14 * evening + "px" : 12 + 14 * Math.sin(Math.PI * p) + "px",
    };
    if (late) Object.assign(set, { x: "30%", y: "8%", skew: "14deg", lean: "-5deg", wide: 1 });
    for (const k in set) html.style.setProperty("--" + k, set[k]);
    html.toggleAttribute("data-night", dark || night(now()) || dim.matches);
  }
  light(now()); dim.addEventListener("change", () => light(last));
  // A fade that is cut short needs no word in the console.
  for (const its of ["pagereveal", "pageswap"]) addEventListener(its, e => e.viewTransition?.ready.catch(() => {}));
  window.room = { now, tell, light, calm: matchMedia("(prefers-reduced-motion: reduce)") };
})();
