#include <string.h>
// Views are immutable prefixes. Extending the longest prefix writes only
// unobserved bytes. Appending to an earlier version forks its backing store.
MP_INLINE mp_view mp_append(mp_ctx *c, mp_view v, mp_num n) {
    n = mp_whole(n);
    if (n.tag != 1 || n.mag > 255) {
        mp_fail_at(c, 5, MP_TEXT("$"), MP_TEXT("字节越界"));
        return (mp_view){0};
    }
    struct mp_block *b = c->blocks;
    if (!b || b->data != v.data || b->used != v.len || b->capacity <= v.len) {
        if (v.len > SIZE_MAX / 2) {
            mp_over(c);
            return (mp_view){0};
        }
        uint8_t *p = mp_alloc(c, v.len < 16 ? 32 : v.len * 2);
        if (!p)
            return (mp_view){0};
        if (v.len)
            memcpy(p, v.data, v.len);
        b = c->blocks;
    }
    b->data[v.len] = (uint8_t)n.mag;
    b->used = v.len + 1;
    return (mp_view){b->data, b->used};
}
