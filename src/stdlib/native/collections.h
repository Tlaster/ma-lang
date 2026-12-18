// Dense entries preserve insertion order. The open-addressed index contains
// entry numbers plus one (zero is an empty slot). A set has no values array.
typedef struct {
    void *keys, *values;
    size_t *slots;
    size_t len, cap;
} mp_table;
enum mp_key_type { MP_NUMBER_KEY, MP_TEXT_KEY, MP_BOOL_KEY };
MP_INLINE size_t mp_key_size(enum mp_key_type k) {
    return k == MP_NUMBER_KEY ? sizeof(mp_num) : k == MP_TEXT_KEY ? sizeof(mp_view) : sizeof(int);
}
MP_INLINE const void *mp_key_at(mp_table table, enum mp_key_type k, size_t i) {
    return (const uint8_t *)table.keys + i * mp_key_size(k);
}
MP_INLINE uint64_t mp_hash(enum mp_key_type k, const void *p) {
    uint64_t bits = 0;
    if (k == MP_TEXT_KEY) {
        mp_view s = *(const mp_view *)p;
        bits = UINT64_C(14695981039346656037);
        for (size_t i = 0; i < s.len; i++)
            bits = (bits ^ s.data[i]) * UINT64_C(1099511628211);
    } else if (k == MP_BOOL_KEY)
        bits = *(const int *)p;
    else {
        mp_num v = *(const mp_num *)p;
        // Equal integers and floats must hash alike. Collisions of nearby
        // large integers are resolved by the exact comparator below.
        double d = v.tag ? v.tag * (double)v.mag : v.fp;
        if (isnan(d))
            bits = UINT64_MAX;
        else if (d != 0)
            memcpy(&bits, &d, sizeof d);
    }
    bits = (bits ^ (bits >> 30)) * UINT64_C(0xbf58476d1ce4e5b9);
    bits = (bits ^ (bits >> 27)) * UINT64_C(0x94d049bb133111eb);
    return bits ^ (bits >> 31);
}
MP_INLINE int mp_key_eq(enum mp_key_type k, const void *a, const void *b) {
    if (k == MP_TEXT_KEY)
        return mp_text_order(*(const mp_view *)a, *(const mp_view *)b) == 0;
    if (k == MP_BOOL_KEY)
        return *(const int *)a == *(const int *)b;
    mp_num x = *(const mp_num *)a, y = *(const mp_num *)b;
    return mp_order(x, y) == 0 || (!x.tag && !y.tag && isnan(x.fp) && isnan(y.fp));
}
MP_INLINE size_t mp_bucket(mp_table t, enum mp_key_type k, const void *key) {
    size_t mask = t.cap * 2 - 1, slot = mp_hash(k, key) & mask;
    while (t.slots[slot] && !mp_key_eq(k, mp_key_at(t, k, t.slots[slot] - 1), key))
        slot = (slot + 1) & mask;
    return slot;
}
MP_INLINE size_t mp_lookup(mp_table t, enum mp_key_type k, const void *key) {
    return t.len ? t.slots[mp_bucket(t, k, key)] - 1 : SIZE_MAX;
}
#ifdef MP_MEMORY
MP_INLINE mp_table mp_table_new(mp_ctx *c, enum mp_key_type k, size_t width, size_t n) {
    mp_table t = {0};
    if (!n)
        return t;
    if (n > SIZE_MAX / (4 * sizeof(size_t))) {
        mp_over(c);
        return t;
    }
    t.cap = 4;
    while (t.cap < n)
        t.cap *= 2;
    t.keys = mp_array(c, t.cap, mp_key_size(k));
    if (!t.keys)
        return (mp_table){0};
    if (width) {
        t.values = mp_array(c, t.cap, width);
        if (!t.values)
            return (mp_table){0};
    }
    t.slots = mp_array(c, t.cap * 2, sizeof(size_t));
    if (!t.slots)
        return (mp_table){0};
    memset(t.slots, 0, 2 * t.cap * sizeof(size_t));
    return t;
}
// The caller reserves capacity before making the first observable change.
MP_INLINE size_t mp_insert(mp_table *t, enum mp_key_type k, const void *key) {
    size_t slot = mp_bucket(*t, k, key);
    if (t->slots[slot])
        return t->slots[slot] - 1;
    size_t i = t->len++;
    t->slots[slot] = i + 1;
    size_t w = mp_key_size(k);
    void *p = (uint8_t *)t->keys + i * w;
    memcpy(p, key, w);
    if (k == MP_NUMBER_KEY && mp_order(*(mp_num *)p, mp_u(0)) == 0)
        *(mp_num *)p = mp_u(0);
    return i;
}
MP_INLINE mp_table mp_update(mp_ctx *c, mp_table t, enum mp_key_type k, size_t width,
                             const void *key, const void *value, int del, int own) {
    size_t old = mp_lookup(t, k, key);
    if (del && old == SIZE_MAX && own)
        return t;
    size_t n = t.len + (!del && old == SIZE_MAX) - (del && old != SIZE_MAX);
    if (!own || n > t.cap || del) {
        mp_table copy = mp_table_new(c, k, width, n);
        if (c->error.code)
            return (mp_table){0};
        for (size_t j = 0; j < t.len; j++) {
            if (del && j == old)
                continue;
            size_t i = mp_insert(&copy, k, mp_key_at(t, k, j));
            if (width)
                memcpy((uint8_t *)copy.values + i * width, (uint8_t *)t.values + j * width, width);
        }
        t = copy;
    }
    if (!del) {
        size_t i = mp_insert(&t, k, key);
        if (width)
            memcpy((uint8_t *)t.values + i * width, value, width);
    }
    return t;
}
MP_INLINE mp_table mp_collect(mp_ctx *c, mp_list items, enum mp_key_type k, int freq) {
    mp_table t = mp_table_new(c, k, freq ? sizeof(mp_num) : 0, items.len);
    if (c->error.code)
        return (mp_table){0};
    for (size_t j = 0; j < items.len; j++) {
        mp_num tmp;
        const void *key;
        if (items.bytes) {
            tmp = mp_item(items, j);
            key = &tmp;
        } else
            key = (const uint8_t *)items.data + j * mp_key_size(k);
        size_t prev = t.len, i = mp_insert(&t, k, key);
        if (freq) {
            mp_num *counts = t.values;
            counts[i] = mp_u(i == prev ? 1 : counts[i].mag + 1);
        }
    }
    return t;
}
MP_INLINE mp_list mp_unique(mp_ctx *c, mp_list items, enum mp_key_type k) {
    mp_table t = mp_collect(c, items, k, 0);
    return (mp_list){t.keys, t.len, 0};
}
MP_INLINE mp_list mp_column(mp_ctx *c, mp_table t, size_t width, int values) {
    mp_list out = mp_list_new(c, t.len, width);
    if (!c->error.code && t.len)
        memcpy((void *)out.data, values ? t.values : t.keys, t.len * width);
    return out;
}
enum mp_set_op { MP_UNION, MP_INTERSECT, MP_DIFF };
MP_INLINE mp_table mp_combine(mp_ctx *c, mp_table a, mp_table b, enum mp_key_type k,
                              enum mp_set_op op) {
    mp_table result = mp_table_new(c, k, 0, a.len + (op == MP_UNION ? b.len : 0));
    if (c->error.code)
        return (mp_table){0};
    for (size_t i = 0; i < a.len; i++) {
        const void *p = mp_key_at(a, k, i);
        if (op == MP_UNION || ((mp_lookup(b, k, p) != SIZE_MAX) == (op == MP_INTERSECT)))
            mp_insert(&result, k, p);
    }
    if (op == MP_UNION)
        for (size_t i = 0; i < b.len; i++)
            mp_insert(&result, k, mp_key_at(b, k, i));
    return result;
}
// Group keys have already been evaluated once. Remember the original first
// index to preserve a first negative zero even when the hash key is +0.
typedef struct {
    size_t first;
    mp_list items;
} mp_group;
MP_INLINE mp_table mp_groups(mp_ctx *c, mp_list src, size_t width, mp_list keys,
                             enum mp_key_type k) {
    mp_table result = mp_table_new(c, k, sizeof(mp_group), src.len);
    if (c->error.code)
        return (mp_table){0};
    mp_group *groups = result.values;
    for (size_t j = 0; j < src.len; j++) {
        size_t prev = result.len;
        size_t i = mp_insert(&result, k, (const uint8_t *)keys.data + j * mp_key_size(k));
        if (i == prev)
            groups[i] = (mp_group){.first = j};
        groups[i].items.len++;
    }
    for (size_t i = 0; i < result.len; i++) {
        groups[i].items.data = mp_array(c, groups[i].items.len, width);
        if (c->error.code)
            return (mp_table){0};
        groups[i].items.len = 0;
    }
    for (size_t j = 0; j < src.len; j++) {
        size_t i = mp_lookup(result, k, (const uint8_t *)keys.data + j * mp_key_size(k));
        mp_list *g = &groups[i].items;
        mp_copy_items((uint8_t *)g->data + g->len++ * width, src, j, 1, width);
    }
    return result;
}
#endif
