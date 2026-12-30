// What the pages do with script. All of them work without it, except what needs time to pass. They
// say what they need with these attributes:
//
// body[data-clock]        the board has no time and gets that of the phone
// input[data-zone]        gets the phone's time zone
// form[data-save]         is saved without leaving the page; its line .save appears after a change
// img[data-preview]       in such a form: shows what it would change
// [data-when]             the part of a form that counts only if `when` is `chosen`
// [data-hours]            says what `from` and `to` mean, with its data-all-day and data-past-midnight
// .order                  a list whose rows have buttons called `up` and `down`; data-moved is the
//                         sentence about it, with {{name}} and {{place}}
// #content[data-follow]   is kept as the board has it: asks for the status every second; the
//                         value is the version of the picture that the page shows
// [data-live]             in such a page, with an id: is taken from the page as it is then
// img[data-panel]         the picture on the panel
// [data-key]              a button of the panel, by its place in the row
// [data-command]          a button that sends this command, as JSON
// .bar[data-seconds]      how long the panel draws
import { follow, hold, send } from "/live.js";

const $ = (selector, at = document) => at.querySelector(selector);
const $$ = (selector, at = document) => [...at.querySelectorAll(selector)];
const pause = (time) => new Promise((done) => setTimeout(done, time));
const fields = (form, button) => new URLSearchParams(new FormData(form, button));
const post = (address, body) => fetch(address, { method: "POST", body });
const parse = async (answer) => new DOMParser().parseFromString(await answer.text(), "text/html");
const lost = (is) => { $("#lost").hidden = !is; };

// Tries until the board answers.
async function insist(ask) {
  for (;;) {
    try {
      const answer = await ask();
      lost(false);
      return answer;
    } catch {
      lost(true);
      await pause(2000);
    }
  }
}

// Forms.

async function save(form, button) {
  const body = fields(form, button);
  // Not only the buttons: what is typed now would be lost when the answer comes.
  const all = [...form.elements].filter((element) => !element.disabled);
  const enable = (is) => all.forEach((element) => { element.disabled = !is; });
  enable(false);
  const ask = () => post("/change", body);
  // Everything else can be sent twice, but this would add two screens.
  const isNew = body.get("change") === "screen" && !body.has("id");
  const answer = await (isNew ? ask().catch(() => null) : insist(ask));
  lost(!answer);
  if (!answer) return enable(true);
  const page = await parse(answer);
  if (!$("#content", page)) return location.reload(); // signed out meanwhile
  $("#content").replaceWith($("#content", page));
  document.title = page.title;
  if (answer.redirected) history.replaceState(null, "", answer.url.replace(/\?saved(=\w+)?$/, ""));
  start();
  scrollTo(0, 0);
  const content = $("#content");
  const first = $("[role=alert], :scope > [role=status]", content) ?? $("h1", content);
  first.tabIndex = -1;
  first.focus({ preventScroll: true });
}

function startForm(form) {
  const line = $(".save", form);
  // A form that comes again has entries that are not saved.
  if (line) line.hidden = !$("[role=alert]", $("#content"));
  form.addEventListener("input", () => { if (line) line.hidden = false; });
  form.addEventListener("reset", () => setTimeout(() => {
    if (line) line.hidden = true;
    form.dispatchEvent(new Event("change"));
  }));
  form.addEventListener("submit", (event) => {
    event.preventDefault();
    save(form, event.submitter);
  });
  const picture = $("img[data-preview]", form);
  if (picture) startPreview(form, picture);
}

// One picture at a time, and always one of the last entries.
function startPreview(form, picture) {
  let shown = fields(form).toString();
  let busy = false;
  const draw = async () => {
    const body = fields(form);
    if (busy || body.toString() === shown) return;
    busy = true;
    try {
      const answer = await post("/preview", body);
      if (answer.status === 200) {
        URL.revokeObjectURL(picture.src);
        picture.src = URL.createObjectURL(await answer.blob());
        await picture.decode();
        [picture.width, picture.height] = [picture.naturalWidth, picture.naturalHeight];
        picture.parentElement.classList.toggle("tall", picture.width < picture.height);
      }
    } catch (error) {
      console.error(error);
    }
    shown = body.toString();
    busy = false;
    draw();
  };
  let soon;
  const later = () => {
    clearTimeout(soon);
    soon = setTimeout(draw, 400);
  };
  form.addEventListener("input", later);
  form.addEventListener("change", later);
}

function startHours(part) {
  const form = part.closest("form");
  const says = $("[data-hours]", part);
  const show = () => {
    const entries = new FormData(form);
    const [from, to] = [entries.get("from"), entries.get("to")];
    part.hidden = entries.get("when") !== "chosen";
    if (!says) return;
    const { allDay, pastMidnight } = says.dataset;
    says.textContent = from === to ? allDay : to < from ? pastMidnight.replace("{{to}}", to) : "";
  };
  form.addEventListener("input", show);
  form.addEventListener("change", show);
  show();
}

function startOrder(list) {
  const form = list.closest("form");
  const start = [...list.children];
  const show = () => $$("li", list).forEach((row, place, rows) => {
    $("[name=up]", row).disabled = place === 0;
    $("[name=down]", row).disabled = place === rows.length - 1;
  });
  list.addEventListener("click", (event) => {
    const button = event.target.closest("[name=up], [name=down]");
    if (!button) return;
    event.preventDefault();
    const row = button.closest("li");
    if (button.name === "up") row.previousElementSibling?.before(row);
    else row.nextElementSibling?.after(row);
    show();
    (button.disabled ? $(button.name === "up" ? "[name=down]" : "[name=up]", row) : button).focus();
    form.dispatchEvent(new Event("input"));
    const place = [...list.children].indexOf(row) + 1;
    const says = $(".save [role=status]", form);
    if (says) says.textContent = list.dataset.moved.replace("{{name}}", $("b", row).textContent).replace("{{place}}", place);
  });
  form.addEventListener("reset", () => {
    list.append(...start);
    show();
  });
  show();
}

// Pages that follow the panel.

let isStale = false;
let version; // of the picture

async function renew() {
  if ($(".down")) return; // a key that is held would lose its release
  isStale = false;
  const page = await parse(await fetch(location.href));
  const had = document.activeElement?.id;
  for (const part of $$("[data-live]")) {
    const now = page.getElementById(part.id);
    if (!now) return location.reload();
    if (part.isEqualNode(now)) continue;
    part.replaceWith(now);
    startLive(now);
  }
  if (had && document.activeElement?.id !== had) document.getElementById(had)?.focus();
}

function showStatus(status) {
  lost(!status);
  if (!status) return;
  const isFirst = version === undefined;
  if (isFirst) version = Number($("#content").dataset.follow);
  const picture = $("img[data-panel]");
  const isNew = status.version !== version;
  if (picture && isNew) picture.src = `/picture?${status.version}`;
  picture?.parentElement.classList.toggle("drawing", status.drawing !== null);
  version = status.version;
  isStale ||= !isFirst || isNew;
}

async function act(button) {
  try {
    await send({ command: JSON.parse(button.dataset.command) });
  } catch (error) {
    console.error(error);
    lost(true);
  }
}

function startLive(part) {
  for (const button of $$("[data-command]", part)) button.addEventListener("click", () => act(button));
  for (const bar of $$(".bar[data-seconds]", part)) bar.style.setProperty("--time", `${bar.dataset.seconds}s`);
}

// Once for everything that a page has inside #content.
function start() {
  const page = $("#content");
  for (const field of $$("input[data-zone]", page)) field.value = Intl.DateTimeFormat().resolvedOptions().timeZone;
  $$(".order", page).forEach(startOrder);
  $$("[data-when]", page).forEach(startHours);
  $$("form[data-save]", page).forEach(startForm);
  startLive(page);
  for (const key of $$("[data-key]", page)) hold(key, Number(key.dataset.key), (input) => send(input).catch(() => lost(true)));
}

start();
if ("clock" in document.body.dataset) post("/clock", new URLSearchParams({ now: Date.now() })).catch(console.error);
if ("follow" in $("#content").dataset) {
  follow(1000, showStatus);
  setInterval(() => { if (isStale) renew().catch(console.error); }, 500);
}
