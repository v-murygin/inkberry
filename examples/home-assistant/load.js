// Asks Home Assistant for the states of some entities, all at the same time.
export async function load({ settings }) {
  const names = settings.entities.split(/[\s,]+/).filter(Boolean).slice(0, 8);
  const states = await Promise.all(names.map((name) => ask(settings, name)));
  return { states };
}

async function ask({ address, token }, name) {
  const answer = await fetch(new URL(`/api/states/${name}`, address), {
    headers: { authorization: `Bearer ${token}` },
  });
  if (answer.status === 404) return { name, value: null, unit: "" };
  if (!answer.ok) throw new Error(`Home Assistant answered ${answer.status}`);
  const { state, attributes } = await answer.json();
  return {
    name: attributes.friendly_name ?? name,
    // `unavailable` and `unknown` are no values.
    value: /^un(available|known)$/.test(state) ? null : state,
    unit: attributes.unit_of_measurement ?? "",
  };
}
