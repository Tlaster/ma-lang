export function 明日(今日) {
  const date = new Date(今日 + "T00:00:00Z")
  date.setUTCDate(date.getUTCDate() + 1)
  return date.toISOString().slice(0, 10)
}
