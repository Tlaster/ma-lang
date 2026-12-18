#include "byte-swap.h"
#include <assert.h>
#include <string.h>

int main(void) {
    const uint8_t input[] = {1,0,0,0,0,0,32,0, 2,0,0,0,0,0,0,0};
    const uint8_t expected[] = {0,32,0,0,0,0,0,1, 0,0,0,0,0,0,0,2};
    uint8_t out[sizeof input] = {42};
    size_t needed = 0;
    assert(ma_swap64(input, 15, out, sizeof out, &needed) == 2);
    assert(needed == 0 && out[0] == 42);
    assert(ma_swap64(input, sizeof input, out, 8, &needed) == MA_BUFFER_TOO_SMALL);
    assert(needed == sizeof expected && out[0] == 42);
    assert(ma_swap64(input, sizeof input, out, sizeof out, &needed) == 0);
    assert(needed == sizeof expected && !memcmp(out, expected, needed));
    return 0;
}
