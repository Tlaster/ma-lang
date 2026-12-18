#include "read-u64.h"
#include <assert.h>
#include <stddef.h>
#include <stdint.h>

int main(void) {
    const uint8_t data[] = {0, 1, 0, 0, 0, 0, 0, 32, 0};
    const uint8_t max[] = {255, 255, 255, 255, 255, 255, 255, 255};
    uint64_t out = 42;
    assert(ma_read64_le(NULL, 0, &out) == 2 && out == 42);
    assert(ma_read64_le(NULL, 8, &out) == 1 && out == 42);
    assert(ma_read64_le(data, 8, NULL) == 1);
    for (size_t n = 0; n < 8; n++)
        assert(ma_read64_le(data, n, &out) == 2 && out == 42);
    assert(ma_read64_le(data + 1, 8, &out) == 0 && out == UINT64_C(9007199254740993));
    assert(ma_read64_le(max, 8, &out) == 0 && out == UINT64_MAX);
}
