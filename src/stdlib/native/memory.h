// Each invocation owns a stack of allocations. A scope hands surviving
// views to its parent and releases the rest, including on error exits.
#include <stdlib.h>
struct mp_block {
    struct mp_block *next;
    size_t capacity, used;
#ifdef MP_DATA
    size_t retained;
#endif
#ifdef MP_NESTED
    // The backing block doubles as a work-list node during scope exit.
    struct mp_block *pending;
    void (*visit)(mp_ctx *, struct mp_block *, const void *, size_t);
    size_t length;
    uint64_t generation;
#endif
    uint8_t data[];
};
MP_INLINE uint8_t *mp_alloc(mp_ctx *c, size_t n) {
    struct mp_block *b = c->spare;
    if (b && b->capacity >= n) {
        c->spare = NULL;
    } else {
        b = NULL;
        if (n <= SIZE_MAX - sizeof(*b)) {
            size_t bytes = sizeof(*b) + n;
            const ma_allocator *a = c->allocator;
            b = a ? a->allocate(a->context, bytes, _Alignof(struct mp_block)) : malloc(bytes);
        }
        if (!b) {
            mp_fail(c, 7, MP_TEXT("内存不足"));
            return NULL;
        }
        b->capacity = n;
    }
#ifdef MP_DATA
    b->retained = 0;
#endif
#ifdef MP_NESTED
    b->generation = 0;
    b->visit = NULL;
#endif
    b->used = n;
    b->next = c->blocks;
    c->blocks = b;
    return b->data;
}
MP_INLINE void mp_free_block(mp_ctx *c, struct mp_block *b) {
    if (!b)
        return;
    const ma_allocator *a = c->allocator;
    if (a)
        a->release(a->context, b, sizeof(*b) + b->capacity, _Alignof(struct mp_block));
    else
        free(b);
}
MP_INLINE void mp_recycle(mp_ctx *c, struct mp_block *b) {
    // A single spare suffices for repeated bounded reads. Do not retain
    // arbitrarily large transient allocations.
    if (!c->allocator && b->capacity <= 1024 * 1024 &&
        (!c->spare || c->spare->capacity < b->capacity)) {
        mp_free_block(c, c->spare);
        c->spare = b;
    } else
        mp_free_block(c, b);
}
#ifdef MP_DATA
// Look only in the current scope. Literals and borrowed data have no header.
MP_INLINE void mp_hold(mp_ctx *c, struct mp_block *mark, const void *p) {
    if (!p)
        return;
    for (struct mp_block *b = c->blocks; b != mark; b = b->next)
        if (b->data == p) {
            b->retained = 1;
            return;
        }
}
#endif
#ifdef MP_NESTED
// Only generated, owned arrays of aggregates and boxes use this path.
// Borrowed bytes, substrings and external pointers never have a header.
MP_INLINE void mp_enqueue(mp_ctx *c, const void *data, size_t length,
                          void (*visit)(mp_ctx *, struct mp_block *, const void *, size_t)) {
    if (!data)
        return;
    struct mp_block *b = (struct mp_block *)((uint8_t *)data - offsetof(struct mp_block, data));
    if (b->generation == c->generation + 1 && length <= b->length)
        return;
    b->generation = c->generation + 1;
    b->length = length;
    if (!b->visit) {
        b->pending = c->pending;
        c->pending = b;
        b->visit = visit;
    }
}
#endif
MP_INLINE void mp_rewind(mp_ctx *c, struct mp_block *mark, const mp_view *live, size_t count) {
#ifdef MP_NESTED
    while (c->pending) {
        struct mp_block *b = c->pending;
        c->pending = b->pending;
        b->visit(c, mark, b->data, b->length);
        b->visit = NULL;
    }
    c->generation++;
#endif
    struct mp_block **at = &c->blocks;
    while (*at != mark) {
        struct mp_block *b = *at;
        int keep = c->error.message.data == b->data || c->error.path.data == b->data;
        for (size_t i = 0; !keep && i < count; i++)
            keep = live[i].data == b->data;
#ifdef MP_DATA
#ifdef MP_NESTED
        keep |= b->generation == c->generation;
#endif
        keep |= b->retained;
        b->retained = 0;
#endif
        if (keep)
            at = &b->next;
        else {
            *at = b->next;
            mp_recycle(c, b);
        }
    }
}
MP_INLINE void mp_release(mp_ctx *c) {
    while (c->blocks) {
        struct mp_block *b = c->blocks;
        c->blocks = b->next;
        mp_free_block(c, b);
    }
    mp_free_block(c, c->spare);
    c->spare = NULL;
}
