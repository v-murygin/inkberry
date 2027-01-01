/* What does not count for what is chosen hides and keeps its value. What is wrong shows, or nobody could repair it. */
(() => {
  const form = $("#edit"), boxes = $("#boxes", form);
  const sift = () => {
    const all = new FormData(form);
    for (const x of $$("[data-needs]", form)) x.hidden = !x.dataset.values.split(" ").includes(all.get(x.dataset.needs) ?? "off") && !$(".wrong", x);
    if (boxes) boxes.hidden = !$(".pick > :not([hidden])", boxes);
  };
  for (const on of ["change", "shown"]) form.addEventListener(on, sift);
  sift();
})();
