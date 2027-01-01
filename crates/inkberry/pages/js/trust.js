/* After a change the panel asks the device only now. If somebody has to trust it first, that comes into the page as soon as it is known, and nothing that is being typed is lost. */
setTimeout(async function look(pause) {
  const page = await fetch(location.href).then(answer => answer.text()).catch(() => "");
  const its = new DOMParser().parseFromString(page, "text/html").getElementById("trust");
  if (its) $("main header").after(its); else if (pause < 6) setTimeout(look, ++pause * 1000, pause);
}, 1000, 1);
