// What only a virtual panel shows: its picture, its light and its buttons.
import { fill, hold, setText } from "/live.js";

// A button for each of the panel's, with its name and what it does now.
export function showButtons(parent, buttons, send) {
  const make = (place) => {
    const button = document.createElement("button");
    button.type = "button";
    button.append(document.createElement("b"), document.createElement("span"));
    hold(button, place, send);
    return button;
  };
  fill(parent, buttons, make, (button, [name, label]) => {
    setText(button.firstChild, name);
    setText(button.lastChild, label);
  });
}

// `before` is the last status, here and below; null after a time without one.
export function showPicture(picture, status, before) {
  const draws = status.drawing !== null;
  // The board has the new picture before the panel shows it.
  if (!before || !draws && picture.dataset.version !== `${status.version}`) {
    picture.dataset.version = status.version;
    picture.src = `/picture?${Date.now()}`;
  }
  picture.classList.toggle("drawing", draws);
}

// The page gives the colours `--light-on` and `--light-off`.
export function showLight(light, status, before) {
  if (before && status.lights > before.lights) flash(light);
  if (before && status.blinks > before.blinks) blink(light, status.blink === "failed" ? 3 : 2);
  light.classList.toggle("on", status.light);
}

// Long enough to be seen, even if the light is out again already.
function flash(light) {
  light.animate({ background: ["var(--light-on)", "var(--light-on)"] }, 300);
}

function blink(light, times) {
  const [on, off] = ["var(--light-on)", "var(--light-off)"];
  const frames = [on, on, off, off].map((background, i) => ({ background, offset: [0, 0.5, 0.5, 1][i] }));
  light.getAnimations().forEach((animation) => animation.cancel());
  light.animate(frames, { duration: 300, iterations: times });
}
