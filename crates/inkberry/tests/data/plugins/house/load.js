export async function load({ settings: { address, token } }) {
  const headers = { Authorization: `Bearer ${token}` };
  return (await fetch(`${address}/now`, { headers })).json();
}
