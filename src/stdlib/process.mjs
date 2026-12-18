import { argv as $argv, exit as $exit } from "node:process"
function $参数个数() { return $argv.length - 2 }
function $参数(i) {
  if ($count(i) >= $参数个数()) $fail("$", "参数越界")
  return $argv[i + 2]
}
class $Exit { constructor(code) { this.code = code } }
function $退出(code) {
  if ($count(code) > 255) $fail("$", "退出码越界")
  throw new $Exit(code)
}
