// Only the selected window is read. Byte storage can be borrowed and unaligned.
MP_INLINE uint64_t mp_word(mp_ctx *c, mp_num n) {
    n = mp_whole(n);
    if (n.tag == 1)
        return n.mag;
    if (!n.tag && n.fp == 0)
        return 0;
    mp_fail_at(c, 5, MP_TEXT("$"), MP_TEXT("$ 需要非负整数"));
    return 0;
}
enum mp_bit_op { MP_AND, MP_OR, MP_XOR, MP_SHL, MP_SHR };
MP_INLINE uint64_t mp_bits(mp_ctx *c, mp_num a, mp_num b, enum mp_bit_op op) {
    uint64_t x = mp_word(c, a);
    if (c->error.code) return 0;
    uint64_t y = mp_word(c, b);
    if (op == MP_SHL || op == MP_SHR) {
        if (c->error.code || y >= 64) {
            mp_fail_at(c, 5, MP_TEXT("$"), MP_TEXT("$ 移位数应为0到63"));
            return 0;
        }
        if (op == MP_SHR) return x >> y;
        if (x > (UINT64_MAX >> y)) {
            mp_fail_at(c, 5, MP_TEXT("$"), MP_TEXT("$ 整数溢出"));
            return 0;
        }
        return x << y;
    }
    return op == MP_AND ? x & y : op == MP_OR ? x | y : x ^ y;
}
#ifdef MP_DATA
MP_INLINE unsigned mp_width(mp_ctx *c, mp_num n) {
    n = mp_whole(n);
    if (n.tag != 1 || n.mag < 1 || n.mag > 8) {
        mp_fail_at(c, 5, MP_TEXT("$"), MP_TEXT("$ 字节数应为1到8"));
        return 0;
    }
    return (unsigned)n.mag;
}
MP_INLINE uint64_t mp_read_word(mp_ctx *c, mp_list src, mp_num offset, mp_num size, int big) {
    unsigned width = mp_width(c, size);
    if (!width) return 0;
    uint64_t pos = mp_word(c, offset);
    if (c->error.code) return 0;
    if (pos > src.len || src.len - pos < width) {
        mp_fail_at(c, 2, MP_TEXT("$"), MP_TEXT("$ 短输入"));
        return 0;
    }
    uint64_t result = 0;
    for (unsigned i = 0; i < width; ++i) {
        size_t at = (size_t)pos + (big ? i : width - 1 - i);
        uint64_t byte;
        if (src.bytes) {
            byte = ((const uint8_t *)src.data)[at];
        } else {
            byte = mp_word(c, mp_item(src, at));
            if (c->error.code || byte > 255) {
                mp_fail_at(c, 5, MP_TEXT("$"), MP_TEXT("$ 字节越界"));
                return 0;
            }
        }
        result = result * 256 + byte;
    }
    return result;
}
#ifdef MP_BUFFERS
MP_INLINE mp_list mp_write_word(mp_ctx *c, mp_list src, mp_num value, mp_num size, int big) {
    unsigned width = mp_width(c, size);
    if (!width) return src;
    uint64_t n = mp_word(c, value);
    if (c->error.code) return src;
    if (width < 8 && (n >> (width * 8))) {
        mp_fail_at(c, 5, MP_TEXT("$"), MP_TEXT("$ 整数溢出"));
        return src;
    }
    for (unsigned i = 0; i < width; ++i) {
        unsigned shift = 8 * (big ? width - 1 - i : i);
        src = mp_push_byte(c, src, mp_u((n >> shift) & 255));
        if (c->error.code) return (mp_list){0};
    }
    return src;
}
#endif
#endif
