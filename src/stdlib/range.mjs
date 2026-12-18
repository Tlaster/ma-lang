function $checkRange(start, end, step) {
  if (!Number.isSafeInteger(start)) $fail("区间.起点", "需要安全整数")
  if (!Number.isSafeInteger(end)) $fail("区间.终点", "需要安全整数")
  if (!Number.isSafeInteger(step)) $fail("区间.步长", "需要安全整数")
  if (step === 0) $fail("区间.步长", "不能为0")
}
function $range(start, end, step) {
  $checkRange(start, end, step)
  // Only materialized lists are limited by the maximum JS array length.
  if ((end - start) / step >= 0xffffffff) $fail("区间", "列表过长，请用遍直接遍历区间")
  const values = []
  for (let i = start; step > 0 ? i <= end : i >= end; i += step) values.push(i)
  return values
}
