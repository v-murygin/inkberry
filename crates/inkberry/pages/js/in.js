/* Sign-in and setup: comfort only, every form works alone. */
(() => {
  const form = $("#digits"), asked = $("#asked"), drawn = $("#done"), zone = $("[name=time_zone]");

  /* The code stands in two groups, as on the panel. A full one signs in without a press. */
  if (form) {
    const box = $("#code"), only = () => box.value.replace(/\D/g, "").slice(0, 8);
    box.addEventListener("input", () => {
      $("#wrong").textContent = ""; box.removeAttribute("aria-invalid");
      if (box.selectionStart < box.value.length) return;
      const d = only(); box.value = d.length > 4 ? d.slice(0, 4) + " " + d.slice(4) : d;
      if (d.length === 8) form.requestSubmit();
    });
    if (box.autofocus && box.value) box.select();
  }
  if (asked) {
    const [seconds, next] = asked.dataset.reload.split(";url=");
    setTimeout(() => { if (!$("#code").value) location.replace(next); }, seconds * 1000);
  }

  if (zone) zone.value = Intl.DateTimeFormat().resolvedOptions().timeZone;

  /* The setup is done when the first picture hangs, or a notice that says what is missing. */
  const look = async status => {
    if (!status || status.drawing !== null) return;
    const page = new DOMParser().parseFromString(await (await fetch(location)).text(), "text/html");
    if ($("#done", page)) return;
    // With a notice the picture and what to do next are others too.
    for (const part of status.screen ? ["header"] : ["header", ".frame", ".body"]) $(part).innerHTML = $(part, page).innerHTML;
  };
  if (drawn) import("/live.js").then(live => live.follow(1000, look));
})();
