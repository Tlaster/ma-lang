function isOddPrime(n) {
  for (let d = 3; d * d <= n; d += 2) {
    if (n % d === 0) return false
  }
  return true
}

const limit = Number(process.argv[2])
let count = 1, sum = 2
for (let n = 3; n <= limit; n += 2) {
  if (isOddPrime(n)) {
    count++
    sum += n
  }
}
console.log(count)
console.log(sum)
