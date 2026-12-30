/* The page of one plugin: the picture follows the choice, and hours are checked before they are sent. */
(() => {
  const form = $("#edit"), box = $("#when", form), wrong = () => readHours(box, {}).wrong;
  const prints = [$("#print"), $(".save .print img")].filter(Boolean);
  if ($(".save", form)) {
    // What has come from the search or was refused is an open change from the start, and "Undo" leads back to what is saved.
    const kind = form.elements.change, open = "open" in form.dataset;
    kind.disabled = open; const check = watch(form); kind.disabled = false;
    if (open) { check(); form.addEventListener("reset", e => { e.preventDefault(); $("#undo").requestSubmit(); }); }
  }
  /** What a picture depends on. Hours are not part of it, and could be wrong. */
  const choice = () => new URLSearchParams([...new FormData(form)].filter(([k]) => /^(change|id|plugin|name|theme|view|place|town|settings\..*)$/.test(k)));
  const like = option => { const all = choice(); all.set(option.name, option.value); return all.toString(); };
  const options = $$(".looks input", form).filter(x => $("img", x.parentElement)).map(option => ({ option, was: like(option) }));
  let was = choice().toString(), timer, asked, url;
  /** Asks for the picture. The board refuses some while it is busy, and an older answer never replaces a newer one. */
  async function show(tries = 5) {
    asked?.abort(); const mine = asked = new AbortController();
    const answer = await fetch("/preview", { method: "POST", body: choice(), signal: mine.signal }).catch(() => {});
    const png = answer?.status === 200 && await answer.blob().catch(() => {});
    if (mine.signal.aborted) return;
    if (answer?.status === 503 && tries) timer = setTimeout(show, 3000, tries - 1);
    if (!png) return;
    const old = url; url = URL.createObjectURL(png);
    for (const img of prints) img.src = url;
    if (old) URL.revokeObjectURL(old);
  }
  const follow = () => {
    const now = choice().toString(); if (now === was) return;
    was = now; clearTimeout(timer); asked?.abort();
    timer = setTimeout(() => {
      show();
      for (const x of options) { const its = like(x.option); if (its !== x.was) { x.was = its; $("img", x.option.parentElement).src = "/preview?" + its; } }
    }, 400);
  };
  form.addEventListener("input", follow); form.addEventListener("shown", () => { wrong(); follow(); });
  form.addEventListener("change", e => {
    wrong(); follow();
    // The new print comes to rest on its nail.
    if (e.target.closest(".looks") && !calm.matches) prints[0]?.closest(".print").animate([0, -1, .7, -.4, .2, 0].map(d => ({ transform: `rotate(${d}deg)`, easing: "ease-in-out" })), { duration: 1300 });
  });
  form.addEventListener("submit", e => {
    if (e.submitter?.hasAttribute("formaction") || !wrong()) return;
    e.preventDefault(); toWrong(box); form.tell?.(data.wrong);
  });
})();
