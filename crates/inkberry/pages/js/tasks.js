/* The rows of a list on the page of its plugin: add, put in order with a finger, the mouse or the keyboard, delete. Without this file every button sends the form. */
(() => {
  const form = $("#edit"), box = $("[data-list]"), ol = $(".todo", box), field = $("#new"), empty = $(".nothing", box), tell = $("[data-tell]"), mould = $("template", box).innerHTML;
  /* A deleted row stays, hidden and without its text: that is what the board takes for "delete". */
  const rows = () => $$("li:not([hidden])", ol), line = li => $(".line", li), tick = li => $(".tick input", li);
  /* The board adds new tasks at the end, so until they are saved they change places only among themselves. */
  const isNew = li => line(li).name === "input.new";
  const near = (li, by) => { const all = rows(), its = all[all.indexOf(li) + by]; return its && isNew(its) === isNew(li) ? its : null; };
  const say = text => { tell.textContent = text; }, told = (key, name, place) => say(insert(tell.dataset[key], { name, place }));
  const changed = () => { order(); form.dispatchEvent(new Event("change", { bubbles: true })); };
  function order() {
    const all = rows(); empty.hidden = !!all.length;
    for (const li of all) { $("[name='input.up']", li).disabled = !near(li, -1); $("[name='input.down']", li).disabled = !near(li, 1); }
  }
  const names = li => { for (const [el, key] of [[tick(li), "ticks"], [$("summary", li), "move"]]) el.setAttribute("aria-label", insert(tell.dataset[key], { name: line(li).value })); };
  /** A row for a new task, or for one with this id that is back. */
  function make(text, id = "", seen) {
    ol.insertAdjacentHTML("beforeend", mould.replaceAll("ID", id));
    const li = ol.lastElementChild, its = line(li); its.defaultValue = its.value = text; names(li);
    if (id) { $("[name^='input.seen']", li).value = seen; rows().find(isNew)?.before(li); }
    else { $$("[type=hidden]", li).forEach(x => x.remove()); its.name = "input.new"; tick(li).disabled = true; }
    return li;
  }
  /** Everyone slides to the new place. */
  function settle(act, but) {
    const old = new Map(rows().map(li => [li, li.getBoundingClientRect().top])); act(); order();
    if (!calm.matches) rows().forEach(li => { const d = old.get(li) - li.getBoundingClientRect().top; if (d && li !== but) li.animate([{ transform: `translateY(${d}px)` }, { transform: "none" }], { duration: 220, easing: "cubic-bezier(.2,.8,.3,1)" }); });
  }
  /** What was copied from another list can have its marks. */
  const add = text => { const all = text.split("\n").map(s => [...s.replace(/^[\s•*–-]+/, "").trim()].slice(0, 80).join("")).filter(Boolean); all.forEach(x => make(x)); if (all.length) changed(); };
  field.addEventListener("paste", e => { const text = e.clipboardData.getData("text"); if (/\n/.test(text.trim())) { e.preventDefault(); add(text); } });
  const take = () => { const text = field.value; field.value = ""; field.focus(); add(text); };
  box.addEventListener("keydown", e => {
    if (e.key === "Enter" && e.target === field) { e.preventDefault(); take(); }
    else if (e.key === "Enter" && e.target.classList.contains("line")) { e.preventDefault(); field.focus(); }
    const grip = e.target.closest("summary"), by = { ArrowUp: -1, ArrowDown: 1 }[e.key];
    if (grip && by) { e.preventDefault(); move(grip.closest("li"), by, grip); }
  });
  function move(li, by, back) {
    const other = near(li, by); if (!other) return;
    settle(() => by < 0 ? other.before(li) : other.after(li)); (back.disabled ? $("summary", li) : back).focus();
    told("moved", line(li).value, rows().indexOf(li) + 1); changed();
  }
  box.addEventListener("click", e => {
    const b = e.target.closest("button"); if (!b) return;
    e.preventDefault();
    if (b.name === "add") return take();
    const li = b.closest("li");
    if (b.name !== "input.delete") return move(li, b.name === "input.up" ? -1 : 1, b);
    const all = rows(), n = all.indexOf(li), next = all[n + 1] || all[n - 1];
    told("deleted", line(li).value); settle(() => { if (isNew(li)) li.remove(); else { li.hidden = true; line(li).value = ""; } });
    (next ? $("summary", next) : field).focus(); changed();
  });
  /** From now on "Undo" leads back to this. */
  const fix = () => {
    for (const f of form.elements) { if (/radio|checkbox/.test(f.type)) f.defaultChecked = f.checked; else if (f.options) for (const o of f.options) o.defaultSelected = o.selected; else if ("defaultValue" in f) f.defaultValue = f.value; }
    form.fix();
  };
  /* A tick is saved at once: who ticks milk in the shop puts the phone away. The board gets this one task, not the open changes, and one after the other. */
  let last = Promise.resolve();
  const enter = (id, done, then, back) => { last = last.then(async () => {
    const body = new URLSearchParams({ screen: form.elements.id.value, line: id }); if (done) body.set("done", "on");
    const answer = await fetch("/enter", { method: "POST", body }).catch(() => {});
    if (answer?.ok) return then();
    back(); say(await answer?.text() || $("#silent h2").textContent); form.dispatchEvent(new Event("shown"));
  }); };
  box.addEventListener("change", e => {
    const its = e.target, li = its.closest("li"), done = its.checked; if (its.type !== "checkbox") return;
    enter(its.value, done, () => {
      const seen = $("[name^='input.seen']", li); seen.value = seen.value.replace(/\/.\//, `/${+done}/`);
      its.defaultChecked = done; told(done ? "done" : "undone", line(li).value);
    }, () => { its.checked = !done; });
  });
  /* What was done comes back to the end of the list. These boxes are never sent with the form. */
  const over = $(".finished"), seen = new Map();
  $$(".finished [type=hidden]").forEach(x => { seen.set(x.name, x.value); x.remove(); });
  over?.addEventListener("change", e => {
    const its = e.target, id = its.value, l = its.closest("label"), text = l.textContent.trim();
    enter(id, false, () => {
      const save = $(".save", form), isOpen = !save.hidden && !save.classList.contains("said");
      l.remove(); const li = make(text, id, seen.get("input.seen." + id).replace("/1/", "/0/")); first.push(li); order();
      if (!isOpen) fix();
      const n = $$("label", over).length, s = $("summary", over); s.textContent = s.textContent.replace(/\d+/, n); over.hidden = !n;
      told("undone", text); form.dispatchEvent(new Event("shown"));
    }, () => { its.checked = true; });
  });
  ol.addEventListener("input", e => { if (e.target.classList.contains("line")) names(e.target.closest("li")); });
  /* "Undo" brings back the rows; the browser then their texts. */
  const first = rows().filter(li => !isNew(li));
  form.addEventListener("reset", e => { for (const li of first) li.hidden = false; ol.replaceChildren(...first); setTimeout(() => { first.forEach(names); order(); if (!e.defaultPrevented) fix(); }); });

  /* The grip: a tap opens the tools, a pull moves the line. */
  let dragged = false;
  ol.addEventListener("click", e => { if (dragged && e.target.closest("summary")) { e.preventDefault(); dragged = false; } }, true);
  ol.addEventListener("pointerdown", e => {
    const grip = e.target.closest("summary"); if (!grip || e.button) return;
    const li = grip.closest("li"); let from = e.clientY, on = false; dragged = false; grip.setPointerCapture(e.pointerId);
    const step = ev => {
      let d = ev.clientY - from; if (!on && Math.abs(d) < 6) return;
      if (!on) { on = dragged = true; li.classList.add("held"); document.body.classList.add("dragging"); }
      for (const by of [-1, 1]) { const other = near(li, by); if (other && d * by > other.offsetHeight / 2) {
        const top = li.offsetTop; settle(() => by < 0 ? li.after(other) : li.before(other), li); // moved itself, it would lose the finger
        from += li.offsetTop - top; d = ev.clientY - from; break;
      } }
      li.style.transform = `translateY(${d}px)`;
    };
    const end = () => { grip.removeEventListener("pointermove", step); document.body.classList.remove("dragging"); li.classList.remove("held"); li.style.transform = ""; if (on) changed(); };
    grip.addEventListener("pointermove", step); grip.addEventListener("pointerup", end, { once: true }); grip.addEventListener("pointercancel", end, { once: true });
  });
  order();
})();
