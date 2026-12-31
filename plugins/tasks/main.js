// A plugin needs a script only if its buttons do something of their own. This one is the example: it
// runs for each new picture (`event.type` is "draw") and for each press of its buttons ("action").

// `state.tasks` is what people wrote in the browser: [{ id, text, done }], where `done` is a time or null.
export function run(event, { state, now }) {
  const tasks = state.tasks ?? [];
  const isOpen = (task) => !task.done;

  // `event.item` is the task that the panel showed when the button was pressed. It may be gone or done by
  // now, and then nothing happens.
  if (event.type === "action") {
    const pressed = tasks.findIndex((task) => task.id === event.item && isOpen(task));
    if (pressed >= 0 && event.id === "done") tasks[pressed].done = now;
    if (pressed >= 0 && event.id === "later") {
      const last = tasks.findLastIndex(isOpen);
      tasks.splice(last, 0, ...tasks.splice(pressed, 1));
    }
  }

  const [first, second] = tasks.filter(isOpen);
  return {
    // What is kept until the next time. The template reads it too, so this plugin needs no `view`.
    state,
    // What each button is about from now on. With null there is nothing to press it for.
    items: { done: first?.id ?? null, later: second ? first.id : null },
  };
}
