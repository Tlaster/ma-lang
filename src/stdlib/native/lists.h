// Numeric sequences may borrow byte storage, including across a generic call.
// All other elements have one statically known C type per list.
#include <string.h>
typedef struct {
    const void *data;
    size_t len;
    int bytes;
} mp_list;
MP_INLINE mp_num mp_item(mp_list x, size_t i) {
    return x.bytes ? mp_u(((const uint8_t *)x.data)[i]) : ((const mp_num *)x.data)[i];
}
#ifdef MP_MEMORY
MP_INLINE void *mp_array(mp_ctx *c, size_t count, size_t width) {
    if (!count)
        return NULL;
    if (count > SIZE_MAX / width) {
        mp_over(c);
        return NULL;
    }
    return mp_alloc(c, count * width);
}
MP_INLINE mp_list mp_list_new(mp_ctx *c, size_t count, size_t width) {
    return (mp_list){mp_array(c, count, width), count, 0};
}
MP_INLINE void mp_copy_items(void *dest, mp_list src, size_t offset, size_t n, size_t width) {
    if (!n)
        return;
    if (src.bytes) {
        for (size_t i = 0; i < n; i++)
            ((mp_num *)dest)[i] = mp_item(src, i + offset);
    } else
        memcpy(dest, (const uint8_t *)src.data + offset * width, n * width);
}
MP_INLINE mp_list mp_push(mp_ctx *c, mp_list src, const void *item, size_t width) {
    if (src.len >= SIZE_MAX / width) {
        mp_over(c);
        return (mp_list){0};
    }
    size_t n = src.len * width;
    struct mp_block *b = c->blocks;
    // Only extend an unobserved suffix. Earlier versions keep their lengths.
    if (src.bytes || !b || src.data != b->data || b->used != n || b->capacity < n + width) {
        size_t cap = src.len < 4 ? 4 : (src.len > SIZE_MAX / 2 ? src.len + 1 : 2 * src.len);
        void *data = mp_array(c, cap, width);
        if (!data)
            return (mp_list){0};
        mp_copy_items(data, src, 0, src.len, width);
        b = c->blocks;
    }
    memcpy(b->data + n, item, width);
    b->used = n + width;
    return (mp_list){b->data, src.len + 1, 0};
}
MP_INLINE mp_list mp_slice(mp_ctx *c, mp_list x, mp_num n, size_t width, int drop) {
    size_t k = mp_count(c, n, x.len);
    if (c->error.code)
        return (mp_list){0};
    size_t len = drop ? x.len - k : k;
    mp_list r = mp_list_new(c, len, width);
    if (!c->error.code)
        mp_copy_items((void *)r.data, x, drop ? k : 0, len, width);
    return r;
}
MP_INLINE mp_list mp_range(mp_ctx *c, int64_t start, int64_t end, int64_t step) {
    if ((step > 0 && start > end) || (step < 0 && start < end))
        return (mp_list){0};
    uint64_t n = (uint64_t)((end - start) / step) + 1;
    if (n > UINT32_MAX) {
        mp_fail_at(c, 6, MP_TEXT("区间"), MP_TEXT("区间 列表过长，请用遍直接遍历区间"));
        return (mp_list){0};
    }
    mp_list r = mp_list_new(c, (size_t)n, sizeof(mp_num));
    if (!c->error.code)
        for (size_t i = 0; i < n; i++, start += step)
            ((mp_num *)r.data)[i] = mp_i(start);
    return r;
}
#endif

// Byte-only consumers validate general numeric lists before any I/O or C call.
MP_INLINE mp_view mp_pack(mp_ctx *c, mp_list x) {
    if (x.bytes || !x.len)
        return (mp_view){x.data, x.len};
#ifdef MP_MEMORY
    uint8_t *data = mp_alloc(c, x.len);
    if (!data)
        return (mp_view){0};
    for (size_t i = 0; i < x.len; i++) {
        mp_num n = mp_whole(mp_item(x, i));
        if (n.tag != 1 || n.mag > 255) {
            mp_fail_at(c, 5, MP_TEXT("$"), MP_TEXT("字节越界"));
            return (mp_view){0};
        }
        data[i] = (uint8_t)n.mag;
    }
    return (mp_view){data, x.len};
#else
    mp_fail(c, 7, MP_TEXT("需要字节片"));
    return (mp_view){0};
#endif
}
// The result can borrow input or live in the invocation's arena. Validate
// every byte before publishing either the payload or its size.
MP_INLINE int32_t mp_copy_result(mp_ctx *c, mp_list result, uint8_t *dst, size_t capacity, size_t *needed) {
    if (c->error.code)
        return c->error.code;
    mp_view bytes = mp_pack(c, result);
    if (c->error.code)
        return c->error.code;
    *needed = bytes.len;
    if (bytes.len > capacity)
        return -1;
    if (bytes.len)
        memcpy(dst, bytes.data, bytes.len);
    return 0;
}
#if defined(MP_MEMORY) && defined(MP_BUFFERS)
MP_INLINE mp_list mp_push_byte(mp_ctx *c, mp_list x, mp_num n) {
    if (x.bytes) {
        mp_view result = mp_append(c, (mp_view){x.data, x.len}, n);
        return (mp_list){result.data, result.len, 1};
    }
    n = mp_whole(n);
    if (n.tag != 1 || n.mag > 255) {
        mp_fail_at(c, 5, MP_TEXT("$"), MP_TEXT("$ 字节越界"));
        return (mp_list){0};
    }
    return mp_push(c, x, &n, sizeof n);
}
#endif
