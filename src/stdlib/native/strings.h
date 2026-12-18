MP_INLINE mp_view mp_join(mp_ctx *c, mp_list src, mp_view sep) {
    const mp_view *items = src.data;
    size_t n = 0;
    for (size_t i = 0; i < src.len; i++) {
        size_t gap = i ? sep.len : 0;
        if (gap > SIZE_MAX - n || items[i].len > SIZE_MAX - n - gap) {
            mp_over(c);
            return (mp_view){0};
        }
        n += gap + items[i].len;
    }
    if (!n)
        return MP_TEXT("");
    uint8_t *buf = mp_alloc(c, n);
    if (!buf)
        return (mp_view){0};
    size_t offset = 0;
    for (size_t i = 0; i < src.len; i++) {
        if (i && sep.len) {
            memcpy(buf + offset, sep.data, sep.len);
            offset += sep.len;
        }
        if (items[i].len) {
            memcpy(buf + offset, items[i].data, items[i].len);
            offset += items[i].len;
        }
    }
    return (mp_view){buf, n};
}
// Splitting on an empty separator advances one Unicode code point.
MP_INLINE mp_list mp_split(mp_ctx *c, mp_view s, mp_view sep) {
    size_t count = 0;
    if (!sep.len)
        count = mp_length(s);
    else {
        count = 1;
        for (size_t i = 0; i < s.len;) {
            if (sep.len <= s.len - i && !memcmp(s.data + i, sep.data, sep.len)) {
                count++;
                i += sep.len;
            } else
                i++;
        }
    }
    mp_list result = mp_list_new(c, count, sizeof(mp_view));
    if (c->error.code)
        return (mp_list){0};
    size_t start = 0;
    for (size_t i = 0; i < count; i++) {
        size_t end = start;
        if (!sep.len) {
            end++;
            while (end < s.len && (s.data[end] & 0xc0) == 0x80)
                end++;
        } else
            while (end < s.len &&
                   (s.len - end < sep.len || memcmp(s.data + end, sep.data, sep.len)))
                end++;
        size_t n = end - start;
        uint8_t *text = n ? mp_alloc(c, n) : NULL;
        if (c->error.code)
            return (mp_list){0};
        if (n)
            memcpy(text, s.data + start, n);
        ((mp_view *)result.data)[i] = (mp_view){text, n};
        start = end + sep.len;
    }
    return result;
}
