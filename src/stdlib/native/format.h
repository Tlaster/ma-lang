#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <inttypes.h>
MP_INLINE mp_view mp_render(mp_ctx *c, mp_num n, int display, char *buf, size_t capacity) {
    int k;
    if (n.tag)
        k = snprintf(buf, capacity, "%s%" PRIu64, n.tag < 0 ? "-" : "", n.mag);
    else if (isnan(n.fp))
        return MP_TEXT("NaN");
    else if (isinf(n.fp))
        return n.fp < 0 ? MP_TEXT("-Infinity") : MP_TEXT("Infinity");
    else if (n.fp == 0)
        return display && signbit(n.fp) ? MP_TEXT("-0") : MP_TEXT("0");
    else {
        // Find a decimal precision that round-trips, then use the same
        // fixed/scientific notation cutoffs as JS.
        int digits = 1;
        for (;; digits++) {
            k = snprintf(buf, capacity, "%.*g", digits, n.fp);
            if (digits == 17 || strtod(buf, NULL) == n.fp)
                break;
        }
        char *exp = strchr(buf, 'e');
        if (exp) {
            int power = atoi(exp + 1);
            if (power >= -6 && power < 21) {
                int decimals = digits - power - 1;
                if (decimals >= 0)
                    k = snprintf(buf, capacity, "%.*f", decimals, n.fp);
                else {
                    // Round the significant digits before padding a large integer.
                    char *point = strchr(buf, '.');
                    if (point) {
                        memmove(point, point + 1, (size_t)(exp - point - 1));
                        --exp;
                    }
                    memset(exp, '0', (size_t)-decimals);
                    k = (int)(exp - buf) - decimals;
                }
            } else
                k = (int)(exp - buf) + snprintf(exp, (size_t)(buf + capacity - exp), "e%+d", power);
        }
    }
    if (k < 0 || (size_t)k >= capacity) {
        mp_fail(c, 6, MP_TEXT("数值格式错误"));
        return (mp_view){0};
    }
    return (mp_view){(const uint8_t *)buf, (size_t)k};
}
