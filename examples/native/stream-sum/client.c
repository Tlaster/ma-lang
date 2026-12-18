#include "stream-sum.h"
#include <assert.h>
#include <string.h>

int main(void) {
    uint8_t data[17] = {0, 1, 0, 0, 0, 0, 0, 32, 0, 2};
    uint64_t out = 42;
    assert(ma_sum64_le(data + 1, 15, &out) == 2 && out == 42);
    assert(ma_sum64_le(data + 1, 16, &out) == 0 && out == UINT64_C(9007199254740995));
    out = 42;
    memset(data + 1, 255, 8);
    assert(ma_sum64_le(data + 1, 16, &out) == 5 && out == 42);
    assert(ma_sum64_le(NULL, 0, &out) == 0 && out == 0);
    return 0;
}
