function $印(value) {
  console.log(typeof value === "bigint" ? String(value) : value)
  return value
}
