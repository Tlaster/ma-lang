function $留(xs, n) { return xs.slice(0, $count(n)) }
function $弃(xs, n) { return xs.slice($count(n)) }
function $去重(xs) { return [...new Set(xs)] }
function $长(value) { return $length(value) }
function $推(xs, value, own = false) {
  const result = own ? xs : xs.slice()
  result.push(value)
  return result
}
function $升排(xs, own = false) { return $sort(xs, null, 1, own) }
function $降排(xs, own = false) { return $sort(xs, null, -1, own) }
function $group(xs, key) {
  const groups = new Map()
  for (const item of xs) {
    const k = key(item)
    if (!groups.has(k)) groups.set(k, {键: k, 组: []})
    groups.get(k).组.push(item)
  }
  return [...groups.values()]
}
function $sort(xs, key, direction, own) {
  if (!own) xs = xs.slice()
  const compare = (a, b) => a < b ? -direction : a > b ? direction : 0
  if (!key) return xs.sort(compare)
  const rows = xs.map(item => ({item, value: key(item)}))
  rows.sort((a, b) => compare(a.value, b.value))
  for (let i = 0; i < rows.length; i++) xs[i] = rows[i].item
  return xs
}
