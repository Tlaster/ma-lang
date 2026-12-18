// Only literal module and export names reach this helper. Host code can
// mutate its arguments, so it must never receive a live Ma container.
let $loadModule = specifier => import(specifier)
async function $外(specifier, name, ...args) {
  const host = await $loadModule(specifier)
  if (!Object.hasOwn(host, name) || typeof host[name] !== "function") {
    $fail("$", specifier + " 未导出函数 " + name)
  }
  const fn = host[name]
  return fn(...structuredClone(args))
}
