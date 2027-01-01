/* A file is sent as soon as it is chosen or dropped. */
$$(".take input").forEach(field => {
  const form = field.form, says = $("[data-status]", form);
  field.addEventListener("change", () => {
    if (!field.files.length) return;
    says.innerHTML = insert(esc(form.dataset.reading), { name: `<b>${esc(field.files[0].name)}</b>` });
    form.requestSubmit();
  });
  addEventListener("pageshow", () => { says.textContent = ""; });
});
/* While the panel reads or the board restarts, this page looks every second whether it goes on. Without script the page loads itself again. */
if ($("[data-again]")) setTimeout(async function look() {
  const answer = await fetch(location.href).catch(() => null), page = answer ? await answer.text() : "data-again";
  if (page.includes("data-again")) setTimeout(look, 1000); else location.replace(answer.url);
}, 1000);
$(".kinds [aria-current]")?.scrollIntoView({ block: "nearest", inline: "center" });
