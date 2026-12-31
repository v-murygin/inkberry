/* The picture follows what is chosen, before it is saved. */
{
  const form = $("#edit");
  const show = () => { const now = new FormData(form); $("#print").src = "/samples/weather?" + new URLSearchParams({ lang: now.get("lang"), units: now.get("units"), clock: now.get("clock") }); };
  form.addEventListener("change", show); form.addEventListener("shown", show);
}
