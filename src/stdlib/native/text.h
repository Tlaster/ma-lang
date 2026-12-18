#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <inttypes.h>
MP_INLINE mp_view mp_concat(mp_ctx *c, mp_view a, mp_view b) {
    if (c->error.code)
        return (mp_view){0};
    if (a.len > SIZE_MAX - b.len) {
        mp_over(c);
        return (mp_view){0};
    }
    uint8_t *p = mp_alloc(c, a.len + b.len);
    if (!p)
        return (mp_view){0};
    if (a.len)
        memcpy(p, a.data, a.len);
    if (b.len)
        memcpy(p + a.len, b.data, b.len);
    return (mp_view){p, a.len + b.len};
}
MP_INLINE mp_view mp_format(mp_ctx *c, mp_num n, int display) {
    char buf[64];
    mp_view v = mp_render(c, n, display, buf, sizeof buf);
    if (v.data != (const uint8_t *)buf)
        return v;
    size_t k = v.len;
    uint8_t *p = mp_alloc(c, k);
    if (!p)
        return (mp_view){0};
    memcpy(p, buf, (size_t)k);
    return (mp_view){p, (size_t)k};
}
MP_INLINE void mp_index_error(mp_ctx *c, mp_num n, int valid) {
    c->error = (mp_error){0};
    mp_view index = mp_format(c, n, 0);
    mp_view prefix = mp_concat(c, MP_TEXT("$["), index);
    mp_view path = mp_concat(c, prefix, MP_TEXT("]"));
    mp_view message = mp_concat(c, path, valid ? MP_TEXT(" 下标越界") : MP_TEXT(" 需要非负整数"));
    if (!c->error.code)
        mp_fail_at(c, 2, path, message);
}
// Consume one scalar or one malformed subsequence, without reading past end.
// The replacement behavior is shared by text files and Unicode operations.
MP_INLINE size_t mp_utf8(const uint8_t *p, size_t n, uint32_t *out) {
    unsigned first = *p;
    if (first < 128) {
        *out = first;
        return 1;
    }
    *out = UINT32_MAX;
    if (first < 0xc2 || first >= 0xf5)
        return 1;
    size_t width = first < 0xe0 ? 2 : first < 0xf0 ? 3 : 4;
    uint32_t cp = first & (0x7f >> width);
    for (size_t i = 1; i < width; i++) {
        if (i == n || (p[i] & 0xc0) != 0x80)
            return i;
        if (i == 1 && ((first == 0xe0 && p[i] < 0xa0) || (first == 0xed && p[i] >= 0xa0) ||
                       (first == 0xf0 && p[i] < 0x90) || (first == 0xf4 && p[i] >= 0x90)))
            return 1;
        cp = (cp << 6) | (p[i] & 63);
    }
    *out = cp;
    return width;
}
MP_INLINE mp_view mp_decode(mp_ctx *c, mp_view src) {
    uint8_t *out = NULL;
    size_t len = 0;
    for (size_t i = 0; i < src.len;) {
        uint32_t cp;
        size_t width = mp_utf8(src.data + i, src.len - i, &cp);
        if (cp == UINT32_MAX) {
            if (!out) {
                if (src.len > SIZE_MAX / 3) {
                    mp_over(c);
                    return (mp_view){0};
                }
                out = mp_alloc(c, src.len * 3);
                if (!out)
                    return (mp_view){0};
                memcpy(out, src.data, i);
            }
            memcpy(out + len, "\xef\xbf\xbd", 3);
            len += 3;
        } else {
            if (out)
                memcpy(out + len, src.data + i, width);
            len += width;
        }
        i += width;
    }
    return out ? (mp_view){out, len} : src;
}
MP_INLINE int mp_space(uint32_t u) {
    return (u >= 9 && u <= 13) || u == 32 || u == 0xa0 || u == 0x1680 ||
           (u >= 0x2000 && u <= 0x200a) || u == 0x2028 || u == 0x2029 || u == 0x202f ||
           u == 0x205f || u == 0x3000 || u == 0xfeff;
}
MP_INLINE mp_num mp_parse(mp_ctx *c, mp_view text) {
    size_t begin = text.len, endpos = 0;
    for (size_t i = 0; i < text.len;) {
        uint32_t cp;
        size_t n = mp_utf8(text.data + i, text.len - i, &cp);
        if (!mp_space(cp)) {
            if (begin == text.len)
                begin = i;
            endpos = i + n;
        }
        i += n;
    }
    if (begin >= endpos)
        return mp_u(0);
    const uint8_t *p = text.data + begin;
    size_t len = endpos - begin;
    if (len > 2 && p[0] == '0') {
        unsigned base = p[1] | 32;
        unsigned bits = base == 'x' ? 4 : base == 'b' ? 1 : base == 'o' ? 3 : 0;
        if (bits) {
            // Collect the first 53 significant bits and round the discarded
            // part once, including for literals much wider than uint64_t.
            uint64_t mantissa = 0;
            int exponent = 0, half = 0, sticky = 0;
            for (size_t j = 2; j < len; j++) {
                unsigned a = p[j], d = a >= '0' && a <= '9'                 ? a - '0'
                                       : (a | 32) >= 'a' && (a | 32) <= 'f' ? (a | 32) - 'a' + 10
                                                                            : 16;
                if (d >= (1u << bits))
                    return mp_f(NAN);
                for (unsigned i = bits; i; i--) {
                    int bit = (d >> (i - 1)) & 1;
                    if (mantissa < (UINT64_C(1) << 52))
                        mantissa = 2 * mantissa + bit;
                    else {
                        if (!exponent)
                            half = bit;
                        else
                            sticky |= bit;
                        if (exponent < 1024)
                            exponent++;
                    }
                }
            }
            if (half && (sticky || (mantissa & 1)))
                mantissa++;
            return mp_f(ldexp((double)mantissa, exponent));
        }
    }
    size_t start = *p == '-' || *p == '+';
    size_t i = start;
    while (i < len && p[i] >= '0' && p[i] <= '9')
        ++i;
    if (i == len && i > start) {
        uint64_t n = 0;
        for (i = start; i < len; i++) {
            unsigned d = p[i] - '0';
            if (n > (UINT64_MAX - d) / 10)
                return mp_over(c);
            n = n * 10 + d;
        }
        if (*p == '-' && !n)
            return mp_f(-0.0);
        return mp_signed(c, n, *p == '-' ? -1 : 1);
    }
    if (len - start == 8 && !memcmp(p + start, "Infinity", 8))
        return mp_f(*p == '-' ? -INFINITY : INFINITY);
    for (size_t j = start; j < len; j++) {
        uint8_t ch = p[j];
        if ((ch < '0' || ch > '9') && ch != '+' && ch != '-' && ch != '.' && ch != 'e' && ch != 'E')
            return mp_f(NAN);
    }
    if (len == SIZE_MAX)
        return mp_over(c);
    char *buf = (char *)mp_alloc(c, len + 1);
    if (!buf)
        return mp_u(0);
    memcpy(buf, p, len);
    buf[len] = 0;
    char *end;
    double value = strtod(buf, &end);
    return mp_f(end == buf + len ? value : NAN);
}
