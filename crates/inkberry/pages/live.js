// The panel as a page follows it and sends to it.

// The functions below change an element only if they have to, so that a selection, a scroll
// position and a button that is held stay as they are.

export function setText(element, text) {
  if (element.textContent !== text) element.textContent = text;
}

export function fill(parent, values, make, update) {
  while (parent.children.length > values.length) parent.lastElementChild.remove();
  while (parent.children.length < values.length) parent.append(make(parent.children.length));
  values.forEach((value, i) => update(parent.children[i], value));
}

// One after another: the browser could otherwise deliver a release before its press.
let queue = Promise.resolve();

// Gives null, or why the input was refused. Fails if it did not arrive.
export function send(input) {
  const sent = queue.then(async () => {
    // `keepalive` lets the release of a button arrive although the page is being closed.
    const answer = await fetch("/input", { method: "POST", body: JSON.stringify(input), keepalive: true });
    return answer.ok ? null : await answer.text();
  });
  queue = sent.catch(() => {});
  return sent;
}

// Makes `button` press and release the panel's button at this place in the row.
export function hold(button, place, send) {
  let pressed = false;
  const press = (down) => {
    if (down === pressed) return;
    pressed = down;
    button.classList.toggle("down", down);
    send({ button: { place, down } });
  };
  button.addEventListener("pointerdown", (event) => {
    if (event.button !== 0) return;
    button.setPointerCapture(event.pointerId); // so that a release beside the button counts
    press(true);
  });
  button.addEventListener("keydown", (event) => {
    if (event.key === " " || event.key === "Enter") press(true);
  });
  for (const end of ["pointerup", "pointercancel", "keyup", "blur"]) {
    button.addEventListener(end, () => press(false));
  }
  addEventListener("pagehide", () => press(false));
  button.addEventListener("contextmenu", (event) => event.preventDefault());
}

// Asks for the status while the page is visible, with a pause of so many milliseconds. Calls `show`
// with each new one and the one before, or with null when there is no connection. The function that
// it returns has the present status shown once more.
export function follow(pause, show) {
  let last = "";
  let before = null;
  const forget = () => {
    last = "";
    before = null;
  };
  const look = async () => {
    try {
      const answer = await fetch("/status", { signal: AbortSignal.timeout(5000) });
      if (!answer.ok) throw new Error(answer.statusText);
      const text = await answer.text();
      if (text === last) return;
      const status = JSON.parse(text);
      show(status, before);
      before = status;
      last = text;
    } catch (error) {
      console.error(error);
      forget();
      show(null, null);
    }
  };
  const again = async () => {
    if (document.hidden) forget(); // or old blinks would be played later
    else await look();
    setTimeout(again, pause);
  };
  again();
  return () => { last = ""; };
}
