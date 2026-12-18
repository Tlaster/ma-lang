function $空册() { return [] }
function $添字节(bytes, value, own = false) {
  if (!Number.isInteger(value) || value < 0 || value > 255) $fail("$", "字节越界")
  const out = own ? bytes : bytes.slice()
  out.push(value)
  return out
}
