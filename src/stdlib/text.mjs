function $拆(text, separator) {
  return separator === "" ? [...text] : text.split(separator)
}
function $连(items, separator) { return items.join(separator) }
function $化文(value) { return String(value) }
function $化数(value) {
  const text = value.trim()
  if (/^[+-]?[0-9]+$/.test(text) && !Number.isSafeInteger(Number(text))) return $integer(BigInt(text))
  return Number(value)
}
