#include <stdio.h>
#include <string.h>
#include <errno.h>
// Capture errno at the operation, before formatting or cleanup can change it.
MP_INLINE void mp_io_error(mp_ctx *c, int code, mp_view op, const mp_view *path, mp_view fallback) {
    if (c->error.code)
        return;
    mp_view description;
    char buf[48];
    switch (code) {
    case ENOENT:
        description = MP_TEXT("ENOENT: no such file or directory");
        break;
    case EISDIR:
        description = MP_TEXT("EISDIR: illegal operation on a directory");
        break;
    case ENOTDIR:
        description = MP_TEXT("ENOTDIR: not a directory");
        break;
    case EACCES:
        description = MP_TEXT("EACCES: permission denied");
        break;
    case EPERM:
        description = MP_TEXT("EPERM: operation not permitted");
        break;
    case ENOSPC:
        description = MP_TEXT("ENOSPC: no space left on device");
        break;
    case EIO:
        description = MP_TEXT("EIO: i/o error");
        break;
    case EMFILE:
        description = MP_TEXT("EMFILE: too many open files");
        break;
    case EROFS:
        description = MP_TEXT("EROFS: read-only file system");
        break;
    case ELOOP:
        description = MP_TEXT("ELOOP: too many symbolic links encountered");
        break;
    case ENAMETOOLONG:
        description = MP_TEXT("ENAMETOOLONG: name too long");
        break;
    case 0:
        mp_fail(c, 3, fallback);
        return;
    default:
        snprintf(buf, sizeof buf, "errno %d", code);
        description = (mp_view){(const uint8_t *)buf, strlen(buf)};
    }
    mp_view message = mp_concat(c, description, MP_TEXT(", "));
    message = mp_concat(c, message, op);
    if (path) {
        message = mp_concat(c, message, MP_TEXT(" '"));
        message = mp_concat(c, message, *path);
        message = mp_concat(c, message, MP_TEXT("'"));
    }
    if (!c->error.code)
        mp_fail_at(c, 3, path ? *path : MP_TEXT(""), message);
}

// "-" denotes an inherited stream for binary I/O only.
MP_INLINE FILE *mp_open(mp_ctx *c, mp_view path, int write, int binary) {
    if (binary && path.len == 1 && *path.data == '-')
        return write ? stdout : stdin;
    if (path.len == SIZE_MAX || (path.len && memchr(path.data, 0, path.len))) {
        mp_fail(c, 3, MP_TEXT("无效路径"));
        return NULL;
    }
    char *name = (char *)mp_alloc(c, path.len + 1);
    if (!name)
        return NULL;
    if (path.len)
        memcpy(name, path.data, path.len);
    name[path.len] = 0;
    FILE *f = fopen(name, write ? "wb" : "rb");
    if (!f)
        mp_io_error(c, errno, MP_TEXT("open"), &path, MP_TEXT("打开文件失败"));
    return f;
}
typedef struct {
    FILE *stream;
    int writing;
} mp_file;
MP_INLINE int mp_close(mp_ctx *c, mp_file *file) {
    FILE *f = file->stream;
    file->stream = NULL;
    if (f && f != stdin) {
        errno = 0;
        if ((f == stdout ? fflush(f) : fclose(f)) && c)
            mp_io_error(c, errno, MP_TEXT("close"), NULL, MP_TEXT("关闭文件失败"));
    }
    return 0;
}
MP_INLINE mp_view mp_read_chunk(mp_ctx *c, mp_file *file, mp_num count) {
    size_t limit = (size_t)mp_uint(c, mp_whole(count), SIZE_MAX);
    FILE *f = file->stream;
    if (!f)
        mp_fail(c, 3, MP_TEXT("卷已关闭"));
    else if (file->writing)
        mp_fail(c, 3, MP_TEXT("写卷不能读"));
    if (c->error.code)
        return (mp_view){0};
    size_t n = 0, cap = 0;
    uint8_t *data = NULL;
    while (n < limit) {
        if (n == cap) {
            cap = cap ? (cap > limit / 2 ? limit : cap * 2) : (limit <= 1024 * 1024 ? limit : 4096);
            uint8_t *p = mp_alloc(c, cap);
            if (!p)
                break;
            if (n) {
                memcpy(p, data, n);
                // The previous backing block belongs solely to this read.
                struct mp_block *old = c->blocks->next;
                c->blocks->next = old->next;
                mp_recycle(c, old);
            }
            data = p;
        }
        size_t got = fread(data + n, 1, cap - n, f);
        n += got;
        if (ferror(f)) {
            mp_io_error(c, errno, MP_TEXT("read"), NULL, MP_TEXT("读取失败"));
            break;
        }
        if (!got || feof(f))
            break;
    }
    return (mp_view){data, n};
}
MP_INLINE mp_view mp_read(mp_ctx *c, mp_view path, int binary, mp_num count) {
    mp_file file = {mp_open(c, path, 0, binary), 0};
    if (!file.stream)
        return (mp_view){0};
    mp_view v = mp_read_chunk(c, &file, count);
    mp_close(c, &file);
    return binary || c->error.code ? v : mp_decode(c, v);
}
MP_INLINE int mp_write_chunk(mp_ctx *c, mp_file *file, mp_view view) {
    FILE *f = file->stream;
    if (!f)
        mp_fail(c, 3, MP_TEXT("卷已关闭"));
    else if (!file->writing)
        mp_fail(c, 3, MP_TEXT("读卷不能写"));
    else if (view.len) {
        errno = 0;
        if (fwrite(view.data, 1, view.len, f) != view.len || ferror(f))
            mp_io_error(c, errno, MP_TEXT("write"), NULL, MP_TEXT("写入失败"));
    }
    return 0;
}
MP_INLINE int mp_write(mp_ctx *c, mp_view path, int binary, mp_view view) {
    mp_file file = {mp_open(c, path, 1, binary), 1};
    if (file.stream)
        mp_write_chunk(c, &file, view);
    return mp_close(c, &file);
}
