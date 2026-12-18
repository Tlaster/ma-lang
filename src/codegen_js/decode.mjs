function $decode(value, schema, path, parents) {
  if (typeof schema === "string") {
    if (schema === "number" && typeof value === "bigint") return $integer(value)
    if (typeof value !== schema) $fail(path, "期望 " + schema)
    return value
  }
  if (schema[0] === "ref") {
    // Track the active path only. Two siblings may share a finite subtree.
    parents ??= new Set()
    if (parents.has(value)) $fail(path, "记录循环引用")
    parents.add(value)
    const record = $decode(value, $types.get(schema[1]), path, parents)
    parents.delete(value)
    return record
  }
  const child = (x, type, at) => $decode(x, type, at, parents)
  if (schema[0] === "optional") {
    return value === null ? null : child(value, schema[1], path)
  }
  if (schema[0] === "list" || schema[0] === "set") {
    const isSet = schema[0] === "set"
    if (!Array.isArray(value) && !(isSet && value instanceof Set)) $fail(path, "期望列表")
    const items = Array.from(value, (item, i) => child(item, schema[1], path + "[" + i + "]"))
    return isSet ? new Set(items) : items
  }
  if (schema[0] === "dict") {
    const out = new Map()
    if (value instanceof Map || Array.isArray(value)) {
      let i = 0
      for (const pair of value) {
        const at = path + "[" + i++ + "]"
        if (!Array.isArray(pair) || pair.length !== 2) $fail(at, "期望键值对")
        out.set(child(pair[0], schema[1], at + "[0]"), child(pair[1], schema[2], at + "[1]"))
      }
    } else {
      if (schema[1] !== "string" || !value || typeof value !== "object" || value instanceof Set) $fail(path, "期望字典")
      for (const [key, item] of Object.entries(value)) {
        out.set(key, child(item, schema[2], path + "." + key))
      }
    }
    return out
  }
  if (!value || typeof value !== "object" || Array.isArray(value)) $fail(path, "期望记录")
  // Emit only checked fields. An extra key must not become a typed value
  // through optional access. fromEntries also treats __proto__ as data.
  return Object.fromEntries(schema[1].map(([field, type]) => {
    const at = path + "." + field
    if (!Object.hasOwn(value, field)) {
      if (type[0] !== "optional") $fail(at, "缺少字段")
      return [field, null]
    }
    return [field, child(value[field], type, at)]
  }))
}
