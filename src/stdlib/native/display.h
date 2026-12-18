// A dry run measures a value without building a temporary string. It shares
// the rendering code with stdout, so measuring never repeats user code.
typedef struct {
    size_t units, columns;
} mp_measure;
MP_INLINE void mp_raw(mp_measure *size, mp_view v) {
    if (!size) {
        if (v.len)
            fwrite(v.data, 1, v.len, stdout);
        return;
    }
    for (size_t i = 0; i < v.len;) {
        unsigned lead = v.data[i++];
        size->units += 1 + (lead >= 0xf0);
        size->columns += 1 + (lead >= 0xe3);
        while (i < v.len && (v.data[i] & 0xc0) == 0x80)
            i++;
    }
}
#define MP_PUT(v) mp_raw(size, MP_TEXT(v))
MP_INLINE void mp_char(mp_measure *size, uint8_t ch) {
    if (!size)
        putchar(ch);
    else {
        size->units++;
        size->columns++;
    }
}
MP_INLINE void mp_show_text(mp_measure *size, mp_view v, int nested) {
    if (!nested) {
        mp_raw(size, v);
        return;
    }
    int q = '\'';
    if (v.len && memchr(v.data, q, v.len)) {
        if (!memchr(v.data, '"', v.len))
            q = '"';
        else if (!memchr(v.data, 96, v.len) && !memchr(v.data, '$', v.len))
            q = 96;
    }
    mp_char(size, q);
    for (size_t i = 0; i < v.len;) {
        uint8_t ch = v.data[i++];
        if (ch == q || ch == '\\')
            mp_char(size, '\\');
        if (ch >= 8 && ch <= 13) {
            mp_char(size, '\\');
            mp_char(size, "btnvfr"[ch - 8]);
        } else if (ch < 32 || ch == 127) {
            char esc[5];
            snprintf(esc, sizeof esc, "\\x%02X", (unsigned)ch);
            mp_raw(size, (mp_view){(const uint8_t *)esc, 4});
        } else {
            size_t begin = i - 1;
            while (i < v.len && (v.data[i] & 0xc0) == 0x80)
                i++;
            mp_raw(size, (mp_view){v.data + begin, i - begin});
        }
    }
    mp_char(size, q);
}
MP_INLINE void mp_show_num(mp_ctx *mp, mp_measure *size, mp_num n, int nested) {
    char buf[64];
    mp_raw(size, mp_render(mp, n, 1, buf, sizeof buf));
    if (nested && n.tag && n.mag > UINT64_C(9007199254740991))
        mp_char(size, 'n');
}
typedef void (*mp_row)(mp_ctx *, mp_measure *, const void *, size_t, int);
MP_INLINE void mp_numeric_row(mp_ctx *mp, mp_measure *size, const void *x, size_t j, int depth) {
    mp_show_num(mp, size, mp_item(*(const mp_list *)x, j), depth);
}
enum mp_display_kind { MP_LIST, MP_NUMBERS, MP_RECORD, MP_DICT, MP_SET };
MP_INLINE void mp_spaces(mp_measure *size, size_t n) {
    while (n--)
        mp_char(size, ' ');
}
MP_INLINE void mp_display(mp_ctx *mp, mp_measure *size, const void *src, size_t len, int depth,
                          enum mp_display_kind kind, mp_row row) {
    int list = kind == MP_LIST || kind == MP_NUMBERS;
    if (depth > 2 && len) {
        if (list) {
            MP_PUT("[Array]");
        } else if (kind == MP_DICT) {
            MP_PUT("[Map]");
        } else if (kind == MP_SET) {
            MP_PUT("[Set]");
        } else {
            MP_PUT("[Object]");
        }
        return;
    }
    size_t total = 2 + 2 * depth;
    if (kind == MP_DICT || kind == MP_SET) {
        char buf[40];
        int n = snprintf(buf, sizeof buf, "%s(%zu) ", kind == MP_DICT ? "Map" : "Set", len);
        mp_raw(size, (mp_view){(const uint8_t *)buf, (size_t)n});
        total += n;
    }
    mp_char(size, list ? '[' : '{');
    size_t count = list && len > 100 ? 100 : len;
    size_t lengths[100], widths[12] = {0}, widest = 0, cols = 1, columns = 0;
    if (!size) {
        for (size_t j = 0; j < count; j++) {
            mp_measure m = {0};
            row(mp, &m, src, j, depth + 1);
            total += m.units + 2;
            if (!list && total > 80)
                break;
            if (list) {
                lengths[j] = m.columns;
                columns += m.columns;
                if (widest < m.columns)
                    widest = m.columns;
            }
        }
        if (list && count > 6 && (widest + 2) * 3 + 2 * depth < 80) {
            double average = (double)columns / count;
            double scale = 1.0 / sqrt(fmax(1, (widest + average) / 2 - 1));
            cols = (size_t)(sqrt(2.5 * (double)count) * scale + 0.5);
            if (cols < 1)
                cols = 1;
            if (cols > 12)
                cols = 12;
            while (cols > 1 && cols * (widest + 2) + depth * 2 > 80)
                cols--;
            for (size_t i = 0; i < count; i++)
                if (lengths[i] > widths[i % cols])
                    widths[i % cols] = lengths[i];
        }
    }
    int lines = cols > 1 || total > 80;
    for (size_t j = 0; j < count; j++) {
        if (lines && j % cols == 0) {
            mp_char(size, '\n');
            mp_spaces(size, 2 + 2 * depth);
        } else
            mp_char(size, ' ');
        size_t pad = cols > 1 ? widths[j % cols] - lengths[j] : 0;
        if (kind == MP_NUMBERS)
            mp_spaces(size, pad);
        row(mp, size, src, j, depth + 1);
        if (j + 1 < count)
            mp_char(size, ',');
        if (kind != MP_NUMBERS && j + 1 < count && (j + 1) % cols)
            mp_spaces(size, pad);
    }
    if (len > count) {
        char buf[64];
        int n = snprintf(buf, sizeof buf, ",\n%*s... %zu more item%s", 2 + 2 * depth, "",
                         len - count, len == count + 1 ? "" : "s");
        mp_raw(size, (mp_view){(const uint8_t *)buf, (size_t)n});
    }
    if (lines) {
        mp_char(size, '\n');
        mp_spaces(size, depth * 2);
    } else if (count)
        mp_char(size, ' ');
    mp_char(size, list ? ']' : '}');
}
