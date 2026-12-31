/* The page of one plugin: the picture follows the choice, and hours are checked before they are sent. */
(() => {
  const form = $("#edit"), box = $("#when", form), wrong = () => readHours(box, {}).wrong;
  // That of a plugin with photos is another one after some were added.
  const prints = () => [$("#print"), $(".save .print img")].filter(Boolean);
  // What has come from the search or was refused is an open change from the start, and "Undo" leads back to what is saved.
  const open = "open" in form.dataset, start = listOf(form);
  if (!$(".save", form)) opens.push(() => open || listOf(form) !== start);
  else {
    const kind = form.elements.change;
    kind.disabled = open; const check = watch(form); kind.disabled = false;
    if (open) { check(); form.addEventListener("reset", e => { e.preventDefault(); $("#undo").requestSubmit(); }); }
  }
  /* A message that nobody has written is not sent, so the other settings can be saved without one. */
  form.addEventListener("formdata", ({ formData: all }) => { if (all.has("id") && !all.get("input.seen") && !all.get("input.text")?.trim()) { all.delete("input.text"); all.delete("input.seen"); } });
  /** What a picture depends on. Never a key: it goes nowhere before it is saved. Hours are not part of it, and could be wrong. Where nothing is written it shows an example. A list goes only into the body of a request: an address would be too long. */
  const choice = brief => {
    const all = [...new FormData(form)].filter(([k]) => /^(change|id|plugin|name|theme|view|place|town|units|(settings|input)\..*)$/.test(k) && !(brief && /^input\.(?!text$|seen$)/.test(k)));
    const known = !data.example.length || all.some(([k, v]) => /^input\.(text|new)/.test(k) && /[\p{L}\p{N}]/u.test(v));
    return new URLSearchParams(known ? all : [...all.filter(([k]) => !k.startsWith("input.")), ...data.example]);
  };
  const like = option => { const all = choice(true); all.set(option.name, option.value); return all.toString(); };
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
    for (const img of prints()) img.src = url;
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
  // An address that is typed only in part can be that of another device.
  form.addEventListener("hung", () => show()); form.addEventListener("input", e => { if (e.target.type !== "url") follow(); }); form.addEventListener("shown", () => { wrong(); follow(); });
  form.addEventListener("change", e => {
    wrong(); follow();
    // The new print comes to rest on its nail.
    if (e.target.closest(".looks") && !calm.matches) prints()[0]?.closest(".print")?.animate([0, -1, .7, -.4, .2, 0].map(d => ({ transform: `rotate(${d}deg)`, easing: "ease-in-out" })), { duration: 1300 });
  });
  form.addEventListener("submit", e => {
    if (e.submitter?.hasAttribute("formaction") || !wrong()) return;
    e.preventDefault(); toWrong(box); form.tell?.(data.wrong);
  });
})();
