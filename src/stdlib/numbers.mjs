function $float(x) {
  if (typeof x !== "bigint") return x
  const f = Number(x)
  if (BigInt(f) !== x) $fail("$", "整数不能无损转浮点")
  return f
}
// Keep one call site per operation. A rounded Number result outside the
// safe range must be recomputed from the original operands, never converted.
function $small(x) { return Number.isSafeInteger(x) && !Object.is(x, -0) }
function $whole(x) { return typeof x === "bigint" || $small(x) }
function $add(x, y) {
  if ($small(x) && $small(y)) {
    const r = x + y
    if (Number.isSafeInteger(r)) return r
  } else if (!$whole(x) || !$whole(y)) return $float(x) + $float(y)
  return $integer(BigInt(x) + BigInt(y))
}
function $sub(x, y) {
  if ($small(x) && $small(y)) {
    const r = x - y
    if (Number.isSafeInteger(r)) return r
  } else if (!$whole(x) || !$whole(y)) return $float(x) - $float(y)
  return $integer(BigInt(x) - BigInt(y))
}
function $mul(x, y) {
  if ($small(x) && $small(y)) {
    const r = x * y
    if (Number.isSafeInteger(r)) return r === 0 ? 0 : r
  } else if (!$whole(x) || !$whole(y)) return $float(x) * $float(y)
  return $integer(BigInt(x) * BigInt(y))
}
function $div(x, y) { return $float(x) / $float(y) }
function $rem(x, y) {
  if ($small(x) && $small(y) && y !== 0) {
    const r = x % y
    return r === 0 ? 0 : r
  }
  if (!$whole(x) || !$whole(y)) return $float(x) % $float(y)
  const b = BigInt(y)
  if (b === 0n) $fail("$", "整数取余除数不能为0")
  return $integer(BigInt(x) % b)
}
function $pow(x, y) {
  if ($small(x) && $small(y) && y >= 0) {
    const r = x ** y
    if (Number.isSafeInteger(r)) return r === 0 ? 0 : r
  } else if (!$whole(x) || !$whole(y) || y < 0) return $float(x) ** $float(y)
  const a = BigInt(x), b = BigInt(y)
  if (b > 63n && (a > 1n || a < -1n)) $fail("$", "整数溢出")
  return $integer(a ** b)
}
