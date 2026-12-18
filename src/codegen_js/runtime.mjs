function $field(value, key) {
  return Object.hasOwn(value, key) ? value[key] : null
}
function $safeField(value, key) {
  if (value == null) return null
  return key === "长" ? $length(value) : $field(value, key)
}
function $length(value) {
  if (value instanceof Map || value instanceof Set) return value.size
  if (typeof value === "string") return [...value].length
  return Array.isArray(value) ? value.length : $field(value, "长")
}
function $fail(path, message) {
  throw Object.assign(new Error(path + " " + message), {path})
}
function $count(n) {
  // Wide integers exceed any possible array length. Avoid rounding the
  // original index when reporting it to the caller.
  if (typeof n === "bigint" && n >= 0n) return Math.min(Number(n), Number.MAX_SAFE_INTEGER)
  if (!Number.isInteger(n) || n < 0) $fail("$[" + n + "]", "需要非负整数")
  return n
}
function $index(xs, i) {
  if (xs instanceof Map) return xs.get(i) ?? null
  if ($count(i) >= xs.length) $fail("$[" + i + "]", "下标越界")
  return xs[i]
}
// Keep ordinary JS values small. Canonical integer keys also work in Map and Set.
function $integer(n) {
  if (n < -9223372036854775808n || n > 18446744073709551615n) $fail("$", "整数溢出")
  return n >= -9007199254740991n && n <= 9007199254740991n ? Number(n) : n
}
function $equal(x, y) {
  // Only the numeric representations are interchangeable. Never coerce strings or null.
  if (typeof x === "bigint" && Number.isInteger(y)) return x === BigInt(y)
  if (typeof y === "bigint" && Number.isInteger(x)) return BigInt(x) === y
  return x === y
}
function $neg(x) { return typeof x === "bigint" ? $integer(-x) : -x }
