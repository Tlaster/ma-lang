#include <limits.h>
MP_INLINE mp_view mp_arg(mp_ctx *c, mp_num index) {
    uint64_t i = mp_uint(c, mp_whole(index), INT_MAX);
    if (c->error.code || i >= (uint64_t)c->argc) {
        mp_fail(c, 1, MP_TEXT("参数越界"));
        return (mp_view){0};
    }
    return (mp_view){(const uint8_t *)c->argv[i], strlen(c->argv[i])};
}
MP_INLINE int mp_exit(mp_ctx *c, mp_num code) {
    c->exit_code = (int)mp_uint(c, mp_whole(code), 255);
    if (!c->error.code) {
        c->exiting = 1;
        c->error.code = 1;
    }
    return 0;
}
MP_INLINE int mp_finish(mp_ctx *c) {
    int status = c->exiting ? c->exit_code : !!c->error.code;
    if (c->error.code && !c->exiting) {
        mp_view msg = c->error.message;
        if (c->error.code == 2 && msg.len == 1 && msg.data[0] == '2')
            msg = MP_TEXT("短输入");
        if (msg.len)
            fwrite(msg.data, 1, msg.len, stderr);
        fputc('\n', stderr);
    }
    if (fflush(stdout) && !status)
        status = 1;
#ifdef MP_MEMORY
    mp_release(c);
#endif
    return status;
}
MP_INLINE int mp_print(mp_ctx *c, mp_view text) {
    if (c->error.code)
        return 0;
    if ((text.len && fwrite(text.data, 1, text.len, stdout) != text.len) ||
        fputc('\n', stdout) == EOF)
        mp_fail(c, 3, MP_TEXT("写入失败"));
    return 0;
}
MP_INLINE void mp_print_number(mp_ctx *c, mp_num n) {
    char buf[64];
    mp_print(c, mp_render(c, n, 1, buf, sizeof buf));
}
#ifdef MP_MEMORY
MP_INLINE void mp_host_error(mp_ctx *c, int32_t code, mp_view symbol) {
    mp_view prefix = mp_concat(c, symbol, MP_TEXT(" 返回错误 "));
    mp_view number = mp_format(c, mp_i(code), 0);
    mp_view message = mp_concat(c, prefix, number);
    if (!c->error.code)
        mp_fail_at(c, code, symbol, message);
}
#endif
