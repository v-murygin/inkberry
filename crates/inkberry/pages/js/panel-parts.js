/* What the panel page shows at another hour of today, and how it takes over a newer page. */
/** Title and line for a minute, with the plugin whose picture stands for it. While they take turns nobody knows whose minute it is. */
function lookAt(minute) {
  const { who } = at(data, minute), [first] = who, time = hm(minute), turns = who.length > 1;
  if (!first) return { title: say("live.look_none", { time }), line: texts.live.look_stays };
  const line = turns ? say("live.turns", { minutes: data.turns }) : always(first) || whole(first) ? texts.live.look_always : say("live.look_hours", { from: hm(first.from), to: hm(first.to % DAY) });
  return { id: first.id, name: turns ? "" : first.name, title: say("live.look", { time, name: names(who) }), line };
}
/** Makes an element like a newer one, and leaves alone what is the same: the focus, a held button and an open note stay. */
function morph(old, newer) {
  if (old.isEqualNode(newer) || old.nodeType === 1 && old.matches(".down")) return;
  if (old.nodeName !== newer.nodeName || old.nodeType !== 1) return old.replaceWith(newer.cloneNode(true));
  for (const { name } of [...old.attributes]) if (name !== "style" && !newer.hasAttribute(name)) old.removeAttribute(name);
  for (const { name, value } of newer.attributes) if (old.getAttribute(name) !== value) old.setAttribute(name, value);
  const mine = [...old.childNodes];
  newer.childNodes.forEach((child, n) => { mine[n] ? morph(mine[n], child) : old.append(child.cloneNode(true)); });
  mine.slice(newer.childNodes.length).forEach(child => child.remove());
}
