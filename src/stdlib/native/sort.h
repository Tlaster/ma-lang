// Sort indices, never re-evaluate a key during comparison. A tie always
// chooses the element in the left run, including for descending order.
typedef int (*mp_compare)(mp_list, size_t, size_t);
MP_INLINE int mp_cmp_text(mp_list keys, size_t a, size_t b) {
    const mp_view *v = keys.data;
    return mp_text_order(v[a], v[b]);
}
MP_INLINE int mp_cmp_num(mp_list keys, size_t a, size_t b) {
    int order = mp_order(mp_item(keys, a), mp_item(keys, b));
    return order == 2 ? 0 : order;
}
MP_INLINE mp_list mp_sort(mp_ctx *c, mp_list src, size_t width, mp_list keys, mp_compare compare,
                          int descending) {
    size_t n = src.len;
    if (n < 2)
        return src;
    size_t *a = mp_array(c, n, sizeof(size_t));
    if (!a)
        return (mp_list){0};
    size_t *b = mp_array(c, n, sizeof(size_t));
    if (!b)
        return (mp_list){0};
    for (size_t i = 0; i < n; i++)
        a[i] = i;
    // Small runs use stable binary insertion. An unordered key compares
    // equal, so its position is affected by the order of comparisons.
    if (n < 64) {
        for (size_t i = 1; i < n; i++) {
            size_t lo = 0, hi = i;
            while (lo < hi) {
                size_t mid = lo + (hi - lo) / 2;
                if (compare(keys, i, a[mid]) == (descending ? 1 : -1))
                    hi = mid;
                else
                    lo = mid + 1;
            }
            for (size_t j = i; j > lo; j--)
                a[j] = a[j - 1];
            a[lo] = i;
        }
    } else
        for (size_t run = 1; run < n; run *= 2) {
            for (size_t start = 0; start < n; start += 2 * run) {
                size_t mid = start + run < n ? start + run : n, end = mid + run < n ? mid + run : n;
                size_t i = start, j = mid;
                for (size_t k = start; k < end; k++) {
                    int left =
                        j == end || (i < mid && compare(keys, a[i], a[j]) != (descending ? -1 : 1));
                    b[k] = left ? a[i++] : a[j++];
                }
            }
            size_t *tmp = a;
            a = b;
            b = tmp;
        }
    mp_list out = mp_list_new(c, n, width);
    if (!c->error.code)
        for (size_t i = 0; i < n; i++)
            mp_copy_items((uint8_t *)out.data + i * width, src, a[i], 1, width);
    return out;
}
