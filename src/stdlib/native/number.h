// Exact integral domain [-2^63, 2^64-1]. Only mixed or changing numeric
// values need a tag. Magnitudes avoid signed overflow even at INT64_MIN.
#include <stdint.h>
#include <stddef.h>
#include <float.h>
#include <math.h>
_Static_assert(sizeof(double) == 8 && FLT_RADIX == 2 && DBL_MANT_DIG == 53 && DBL_MAX_EXP == 1024,
               "binary64 required");
#pragma STDC FP_CONTRACT OFF

// This header is embedded into a standalone translation unit. Only helpers
// reachable from this program need a definition in the resulting object.
#if defined(__GNUC__) || defined(__clang__)
#define MP_INLINE static inline __attribute__((unused))
#else
#define MP_INLINE static inline
#endif

typedef struct {
    const uint8_t *data;
    size_t len;
} mp_view;
#define MP_TEXT(s) ((mp_view){(const uint8_t *)(s), sizeof(s) - 1})
typedef struct {
    int32_t code;
    mp_view message, path;
} mp_error;
typedef struct {
    mp_error error;
#ifdef MP_CLI
    int argc, exiting, exit_code;
    char **argv;
#endif
#ifdef MP_MEMORY
    struct mp_block *blocks, *spare;
#ifdef MP_NESTED
    struct mp_block *pending;
    uint64_t generation;
#endif
    const struct ma_allocator *allocator;
#endif
} mp_ctx;
MP_INLINE void mp_fail_at(mp_ctx *c, int32_t code, mp_view path, mp_view msg) {
    c->error = (mp_error){code, msg, path};
}
MP_INLINE void mp_fail(mp_ctx *c, int32_t code, mp_view msg) {
    mp_fail_at(c, code, MP_TEXT(""), msg);
}
typedef struct {
    int tag;
    union {
        uint64_t mag;
        double fp;
    };
} mp_num;
MP_INLINE mp_num mp_u(uint64_t x) { return (mp_num){.tag = 1, .mag = x}; }
MP_INLINE mp_num mp_i(int64_t x) {
    return x < 0 ? (mp_num){.tag = -1, .mag = 0 - (uint64_t)x} : mp_u((uint64_t)x);
}
MP_INLINE mp_num mp_f(double x) { return (mp_num){.tag = 0, .fp = x}; }
// Integral binary64 values within the JS safe range can also do exact
// arithmetic. Keep explicit negative zero on the floating point path.
MP_INLINE mp_num mp_whole(mp_num n) {
    if (!n.tag && n.fp >= -9007199254740991. && n.fp <= 9007199254740991. &&
        (n.fp != 0 || !signbit(n.fp)) && (double)(int64_t)n.fp == n.fp)
        return mp_i((int64_t)n.fp);
    return n;
}
MP_INLINE mp_num mp_over(mp_ctx *c) {
    mp_fail_at(c, 5, MP_TEXT("$"), MP_TEXT("整数溢出"));
    return mp_u(0);
}
MP_INLINE mp_num mp_signed(mp_ctx *c, uint64_t mag, int sign) {
    if (sign < 0 && mag > (UINT64_C(1) << 63))
        return mp_over(c);
    return (mp_num){.tag = mag ? sign : 1, .mag = mag};
}
MP_INLINE double mp_float(mp_ctx *c, mp_num x) {
    if (!x.tag)
        return x.fp;
    uint64_t n = x.mag;
    while (n > UINT64_C(9007199254740991)) {
        if (n & 1) {
            mp_fail_at(c, 5, MP_TEXT("$"), MP_TEXT("整数不能无损转浮点"));
            return 0;
        }
        n >>= 1;
    }
    return x.tag < 0 ? -(double)x.mag : (double)x.mag;
}
MP_INLINE uint64_t mp_uint(mp_ctx *c, mp_num n, uint64_t max) {
    if (n.tag != 1 || n.mag > max) {
        mp_over(c);
        return 0;
    }
    return n.mag;
}
MP_INLINE int64_t mp_int(mp_ctx *c, mp_num n, uint64_t max) {
    if (!n.tag || n.mag > max + (n.tag < 0)) {
        mp_over(c);
        return 0;
    }
    return n.tag < 0 ? -(int64_t)(n.mag - 1) - 1 : (int64_t)n.mag;
}
MP_INLINE mp_num mp_neg(mp_ctx *c, mp_num n) {
    if (n.tag && !n.mag)
        return mp_f(-0.0);
    return n.tag ? mp_signed(c, n.mag, -n.tag) : mp_f(-n.fp);
}
MP_INLINE double mp_div(double a, double b) {
    if (isnan(a) || isnan(b) || (isinf(a) && isinf(b)))
        return NAN;
    if (b != 0.0)
        return a / b;
    if (a == 0.0)
        return NAN;
    return !!signbit(a) == !!signbit(b) ? INFINITY : -INFINITY;
}
MP_INLINE uint64_t mp_add_u(mp_ctx *c, uint64_t a, uint64_t b) {
    if (a > UINT64_MAX - b) {
        mp_over(c);
        return 0;
    }
    return a + b;
}
MP_INLINE uint64_t mp_mul_u(mp_ctx *c, uint64_t a, uint64_t b) {
    if (b && a > UINT64_MAX / b) {
        mp_over(c);
        return 0;
    }
    return a * b;
}
MP_INLINE mp_num mp_add(mp_ctx *c, mp_num a, mp_num b, int sub) {
    a = mp_whole(a);
    b = mp_whole(b);
    if (!a.tag || !b.tag) {
        double x = mp_float(c, a);
        double y = mp_float(c, b);
        return mp_f(sub ? x - y : x + y);
    }
    uint64_t x = a.mag, y = b.mag;
    int sign = sub ? -b.tag : b.tag;
    if (a.tag != sign)
        return x >= y ? mp_signed(c, x - y, a.tag) : mp_signed(c, y - x, sign);
    if (x > UINT64_MAX - y)
        return mp_over(c);
    return mp_signed(c, x + y, sign);
}
MP_INLINE mp_num mp_mul(mp_ctx *c, mp_num a, mp_num b) {
    a = mp_whole(a);
    b = mp_whole(b);
    if (!a.tag || !b.tag) {
        double x = mp_float(c, a);
        return mp_f(x * mp_float(c, b));
    }
    if (b.mag && a.mag > UINT64_MAX / b.mag)
        return mp_over(c);
    return mp_signed(c, a.mag * b.mag, a.tag * b.tag);
}
MP_INLINE uint64_t mp_rem_u(mp_ctx *c, uint64_t a, uint64_t b) {
    if (!b) {
        mp_fail_at(c, 6, MP_TEXT("$"), MP_TEXT("整数取余除数不能为0"));
        return 0;
    }
    return a % b;
}
MP_INLINE mp_num mp_rem(mp_ctx *c, mp_num a, mp_num b) {
    a = mp_whole(a);
    b = mp_whole(b);
    if (!a.tag || !b.tag) {
        double x = mp_float(c, a);
        return mp_f(fmod(x, mp_float(c, b)));
    }
    return mp_signed(c, mp_rem_u(c, a.mag, b.mag), a.tag);
}
MP_INLINE mp_num mp_divide(mp_ctx *c, mp_num a, mp_num b) {
    double x = mp_float(c, a);
    return mp_f(mp_div(x, mp_float(c, b)));
}
MP_INLINE mp_num mp_pow(mp_ctx *c, mp_num a, mp_num b) {
    a = mp_whole(a);
    b = mp_whole(b);
    if (!a.tag || b.tag <= 0) {
        double x = mp_float(c, a);
        double power = mp_float(c, b);
        if (fabs(x) == 1 && !isfinite(power))
            return mp_f(NAN);
        return mp_f(pow(x, power));
    }
    mp_num result = mp_u(1);
    for (uint64_t y = b.mag; y && !c->error.code; y >>= 1) {
        if (y & 1)
            result = mp_mul(c, result, a);
        if (y > 1)
            a = mp_mul(c, a, a);
    }
    return result;
}
// Compare without converting a large integer to double. 2 means unordered.
MP_INLINE int mp_order(mp_num a, mp_num b) {
    if (a.tag && b.tag) {
        if (a.tag != b.tag)
            return a.tag;
        return a.tag * ((a.mag > b.mag) - (a.mag < b.mag));
    }
    if ((!a.tag && isnan(a.fp)) || (!b.tag && isnan(b.fp)))
        return 2;
    if (!a.tag && !b.tag)
        return (a.fp > b.fp) - (a.fp < b.fp);
    if (!a.tag)
        return -mp_order(b, a);
    if (b.fp == 0.0)
        return a.mag ? a.tag : 0;
    if ((a.tag < 0) != (b.fp < 0.0))
        return a.tag;
    double d = b.fp < 0 ? -b.fp : b.fp;
    if (d >= 0x1p64)
        return -a.tag;
    uint64_t n = (uint64_t)d;
    if (a.mag != n)
        return a.tag * (a.mag > n ? 1 : -1);
    return (double)n == d ? 0 : -a.tag;
}
MP_INLINE int64_t mp_range_int(mp_ctx *c, mp_num x, mp_view path, mp_view label) {
    if (x.tag && x.mag <= UINT64_C(9007199254740991))
        return mp_int(c, x, INT64_MAX);
    if (!x.tag && x.fp >= -9007199254740991. && x.fp <= 9007199254740991. &&
        (double)(int64_t)x.fp == x.fp)
        return (int64_t)x.fp;
    mp_fail_at(c, 6, path, label);
    return 0;
}
MP_INLINE int mp_text_order(mp_view a, mp_view b) {
    for (size_t i = 0; i < a.len && i < b.len; ++i) {
        if (a.data[i] != b.data[i]) {
            // UTF-16 orders surrogate pairs before U+E000..U+FFFF.
            // UTF-8 is otherwise order-preserving for Unicode scalar values.
            unsigned x = a.data[i], y = b.data[i];
            if (x == 0xee || x == 0xef)
                x += 7;
            if (y == 0xee || y == 0xef)
                y += 7;
            return x > y ? 1 : -1;
        }
    }
    return (a.len > b.len) - (a.len < b.len);
}
#if defined(MP_CLI) && defined(MP_MEMORY)
MP_INLINE void mp_index_error(mp_ctx *, mp_num, int);
#endif
MP_INLINE size_t mp_bound(mp_ctx *c, mp_num n, size_t len, int index) {
    n = mp_whole(n);
    int valid = n.tag == 1 || (!n.tag && isfinite(n.fp) && n.fp >= 0 &&
                               (n.fp >= 0x1p64 || (double)(uint64_t)n.fp == n.fp));
    if (valid) {
        uint64_t value = n.tag ? n.mag : (n.fp >= 0x1p64 ? UINT64_MAX : (uint64_t)n.fp);
        if (value < len)
            return (size_t)value;
        if (!index)
            return len;
    }
#if defined(MP_CLI) && defined(MP_MEMORY)
    mp_index_error(c, n, valid);
#else
    mp_fail_at(c, 2, MP_TEXT("$"), valid ? MP_TEXT("下标越界") : MP_TEXT("需要非负整数"));
#endif
    return 0;
}
MP_INLINE size_t mp_count(mp_ctx *c, mp_num n, size_t len) { return mp_bound(c, n, len, 0); }
MP_INLINE uint64_t mp_index(mp_ctx *c, mp_view v, mp_num n) {
    size_t i = mp_bound(c, n, v.len, 1);
    return c->error.code ? 0 : v.data[i];
}
MP_INLINE uint64_t mp_length(mp_view text) {
    uint64_t len = 0;
    for (size_t i = 0; i < text.len; ++i)
        len += (text.data[i] & 0xc0) != 0x80;
    return len;
}
