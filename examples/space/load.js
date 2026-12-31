// Asks for the picture of the day, and then for the picture itself.
export async function load({ settings }) {
  const address = new URL("https://api.nasa.gov/planetary/apod");
  address.searchParams.set("api_key", settings["api-key"]);
  const answer = await fetch(address);
  if (!answer.ok) throw new Error(`NASA answered ${answer.status}`);
  const { title, date, url, media_type } = await answer.json();

  // On some days it is a film. Then there is only its title.
  const picture = media_type === "image" ? await show(url) : null;
  return { title, date, picture };
}

async function show(url) {
  const answer = await fetch(url);
  return answer.ok ? answer.picture() : null;
}
