/* Sign-in and setup: comfort only, every form works alone. */
(() => {
  const form = $("#digits"), asked = $("#asked"), drawn = $("#done"), zone = $("[name=time_zone]"), glass = $(".glass");
  if (glass?.dataset.draw) put(glass, { draw: glass.dataset.draw + "s" });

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

  /* The setup is done when the first picture hangs. */
  const look = async status => {
    if (!status?.screen || status.drawing !== null) return;
    const page = new DOMParser().parseFromString(await (await fetch(location)).text(), "text/html");
    $("header").innerHTML = $("header", page).innerHTML; glass.classList.remove("drawing");
  };
  if (drawn) import("/live.js").then(live => live.follow(1000, look));
})();
