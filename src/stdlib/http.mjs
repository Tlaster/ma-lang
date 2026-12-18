async function $索(url) {
  const response = await fetch(url)
  if (!response.ok) $fail("$", "HTTP " + response.status)
  return response.json()
}
