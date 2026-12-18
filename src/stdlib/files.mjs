import {readFileSync as $read, writeFileSync as $write, openSync as $open, closeSync as $close, readSync as $readPart, writeSync as $writePart} from 'node:fs'
function $读(path) { return $read(path, 'utf8') }
function $写(path, text) { $write(path, text, 'utf8') }
// Node can mark inherited pipes nonblocking. Retry only the unfinished
// transfer and yield the CPU while waiting for a slow peer.
let $ioWait
function $transfer(op, fd, data, offset, count) {
  for (;;) {
    try {
      return op(fd, data, offset, count, null)
    } catch (e) {
      if (e.code === 'EINTR') continue
      if (e.code !== 'EAGAIN' && e.code !== 'EWOULDBLOCK') throw e
      $ioWait ??= new Int32Array(new SharedArrayBuffer(4))
      Atomics.wait($ioWait, 0, 0, 1)
    }
  }
}
function $读字节(path, count) {
  if (count === undefined) return path === "-" ? $chunk(0, Number.MAX_SAFE_INTEGER) : Array.from($read(path))
  const fd = path === "-" ? 0 : $open(path, "r")
  try {
    return $chunk(fd, count)
  } finally {
    if (path !== "-") $close(fd)
  }
}
function $chunk(fd, count) {
  const scratch = new Uint8Array(Math.min($count(count), 65536))
  const bytes = []
  while (bytes.length < count) {
    const got = $transfer($readPart, fd, scratch, 0, Math.min(scratch.length, count - bytes.length))
    if (!got) break
    for (let i = 0; i < got; i++) bytes.push(scratch[i])
  }
  return bytes
}
function $packBytes(bytes) {
  for (const [i, value] of bytes.entries()) {
    if (!Number.isInteger(value) || value < 0 || value > 255) $fail("$[" + i + "]", "字节越界")
  }
  return new Uint8Array(bytes)
}
function $writeAll(fd, bytes) {
  for (let offset = 0; offset < bytes.length;) {
    const sent = $transfer($writePart, fd, bytes, offset, bytes.length - offset)
    if (!sent) $fail("$", "写入失败")
    offset += sent
  }
}
function $写字节(path, bytes) {
  const data = $packBytes(bytes)
  if (path === "-") $writeAll(1, data)
  else $write(path, data)
}
function $开卷(path) {
  return {fd: path === "-" ? 0 : $open(path, "r"), owned: path !== "-", writing: false}
}
function $开写卷(path) {
  return {fd: path === "-" ? 1 : $open(path, "w"), owned: path !== "-", writing: true}
}
function $读块(file, count) {
  if (file.fd === null) $fail("$", "卷已关闭")
  if (file.writing) $fail("$", "写卷不能读")
  return $chunk(file.fd, count)
}
function $写块(file, bytes) {
  if (file.fd === null) $fail("$", "卷已关闭")
  if (!file.writing) $fail("$", "读卷不能写")
  $writeAll(file.fd, $packBytes(bytes))
}
function $合卷(file) {
  const fd = file.fd
  file.fd = null
  if (fd !== null && file.owned) $close(fd)
}
function $dropFiles(files) {
  while (files.length) {
    try { $合卷(files.pop()) } catch { /* A fallback close must preserve a pending exit. */ }
  }
}
