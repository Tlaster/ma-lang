import { closeSync, openSync, readSync } from "node:fs"

const fd = openSync(process.argv[2], "r")
const buf = Buffer.alloc(65536)
let sum = 0n
for (;;) {
  const size = readSync(fd, buf, 0, buf.length, null)
  if (size === 0) break
  if (size % 8 !== 0) throw new Error("incomplete word")
  for (let pos = 0; pos < size; pos += 8) sum += buf.readBigUInt64LE(pos)
}
closeSync(fd)
console.log(String(sum))
