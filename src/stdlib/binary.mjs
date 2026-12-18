function $word(n) {
  if (typeof n !== "bigint" && !Number.isSafeInteger(n) || n < 0 || n > 18446744073709551615n)
    $fail("$", "需要非负整数")
  return BigInt(n)
}
function $width(n) {
  if (n < 1 || n > 8 || typeof n !== "bigint" && !Number.isInteger(n))
    $fail("$", "字节数应为1到8")
  return Number(n)
}
function $readWord(bytes, offset, width, big) {
  width = $width(width)
  offset = Number($word(offset))
  if (offset > bytes.length - width) $fail("$", "短输入")
  let value = 0n
  for (let i = 0; i < width; i++) {
    const b = bytes[offset + (big ? i : width - 1 - i)]
    if (b < 0 || b > 255 || typeof b !== "bigint" && !Number.isInteger(b))
      $fail("$", "字节越界")
    value = (value << 8n) | BigInt(b)
  }
  return $integer(value)
}
function $writeWord(bytes, n, width, big, own) {
  width = $width(width)
  const value = $word(n)
  if (value >> BigInt(width * 8)) $fail("$", "整数溢出")
  const out = own ? bytes : bytes.slice()
  for (let i = 0; i < width; i++) {
    const shift = 8 * (big ? width - 1 - i : i)
    out.push(Number((value >> BigInt(shift)) & 255n))
  }
  return out
}
function $读小端(b, p, w) { return $readWord(b, p, w, false) }
function $读大端(b, p, w) { return $readWord(b, p, w, true) }
function $写小端(b, n, w, own) { return $writeWord(b, n, w, false, own) }
function $写大端(b, n, w, own) { return $writeWord(b, n, w, true, own) }

function $shift(n) {
  if (n < 0 || n >= 64 || typeof n !== "bigint" && !Number.isInteger(n))
    $fail("$", "移位数应为0到63")
  return BigInt(n)
}
function $位与(a, b) { return $integer($word(a) & $word(b)) }
function $位或(a, b) { return $integer($word(a) | $word(b)) }
function $异或(a, b) { return $integer($word(a) ^ $word(b)) }
function $左移(a, b) { return $integer($word(a) << $shift(b)) }
function $右移(a, b) { return $integer($word(a) >> $shift(b)) }
