#include <inttypes.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>

static bool is_odd_prime(uint64_t n) {
    for (uint64_t d = 3; d * d <= n; d += 2)
        if (n % d == 0) return false;
    return true;
}

int main(int argc, char **argv) {
    if (argc != 2) return 1;
    uint64_t limit = strtoull(argv[1], NULL, 10);
    uint64_t count = 1, sum = 2;
    for (uint64_t n = 3; n <= limit; n += 2) {
        if (is_odd_prime(n)) {
            count++;
            sum += n;
        }
    }
    printf("%" PRIu64 "\n%" PRIu64 "\n", count, sum);
}
