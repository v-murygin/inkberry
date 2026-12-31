/* The link of a calendar: says what is happening while the board opens it. Any address will do. */

/** The address in what was pasted, or null if there is none. web/advice.rs finds the same. */
function address(text) {
  const whole = /(https?|webcals?):\/\/(\S+)/i.exec(text);
  const rest = (whole ? whole[2] : text.trim().replace(/^[<«“„"'([]+/, "")).replace(/[>»”“"')\],;.]+$/, "");
  const site = rest.split(/[/?#]/)[0];
  const is = whole ? site.split("@").pop().split(":")[0] : /^[^:@]*\.[^:@.\d][^:@.]*(:\d+)?$/.test(site) && !/\s/.test(rest);
  return is ? (whole && whole[1].toLowerCase() === "http" ? "http" : "https") + "://" + rest : null;
}

$$("form.linkbox[data-opening]").forEach(form => {
  const field = $("[name=link]", form), answer = $(".answer", form), says = $("[data-status]", form), button = $("button", form);
  form.addEventListener("submit", e => {
    const found = address(field.value);
    if (!found) {
      e.preventDefault();
      answer.replaceChildren($("template", form).content.cloneNode(true));
      answer.hidden = false;
      field.setAttribute("aria-invalid", "true");
      field.setAttribute("aria-describedby", "answer keep");
      return field.focus();
    }
    answer.hidden = button.disabled = true;
    says.innerHTML = insert(esc(form.dataset.opening), { host: `<b>${esc(found.split(/[/?#]+/)[1].split("@").pop())}</b>` });
  });
  field.addEventListener("input", () => { field.removeAttribute("aria-invalid"); answer.hidden = true; });
  addEventListener("pageshow", () => { button.disabled = false; says.textContent = ""; });
});
