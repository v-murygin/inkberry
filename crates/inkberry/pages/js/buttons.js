/* The words below the frame, the notes and the picture follow the choice at once. */
(() => {
  const form = $("#edit"), picture = $("#framed"), first = picture.src; let timer;
  const follow = () => {
    for (const select of $$("select", form)) {
      const { word, note } = select.selectedOptions[0].dataset, key = $(`[data-key="${CSS.escape(select.name)}"]`);
      $("span", key).textContent = word || form.dataset.unused; key.classList.toggle("no", !word);
      $("#" + CSS.escape(select.getAttribute("aria-describedby"))).textContent = note;
    }
  };
  /* The board draws the picture with the new names, but not once for each of several quick choices. */
  const draw = () => { clearTimeout(timer); timer = setTimeout(() => { picture.src = $(".save", form).hidden ? first : "/preview?" + new URLSearchParams(new FormData(form)); }, 400); };
  for (const event of ["change", "shown"]) form.addEventListener(event, () => { follow(); draw(); });
})();
