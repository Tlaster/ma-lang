function $频数(items) {
  const result = new Map()
  for (const key of items) result.set(key, (result.get(key) ?? 0) + 1)
  return result
}
function $典() { return new Map() }
function $置(table, key, value, own = false) { return (own ? table : new Map(table)).set(key, value) }
function $查(table, key) { return table.get(key) ?? null }
function $含(table, key) { return table.has(key) }
function $删(table, key, own = false) {
  const result = own ? table : table instanceof Map ? new Map(table) : new Set(table)
  result.delete(key)
  return result
}
function $键(table) { return [...table.keys()] }
function $值(table) { return [...table.values()] }
function $集(items) { return new Set(items) }
function $入(items, item, own = false) { return (own ? items : new Set(items)).add(item) }
function $并(a, b) { return new Set([...a, ...b]) }
function $交(a, b) { return new Set([...a].filter(x => b.has(x))) }
function $差(a, b) { return new Set([...a].filter(x => !b.has(x))) }
