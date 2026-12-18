#include "byte-swap.h"
#include <assert.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdlib.h>
#include <string.h>

typedef struct { size_t attempts, fail, live; } meter;
enum { workers = 8 };
static atomic_uint ready;

static void *take(void *context, size_t size, size_t alignment) {
    meter *m = context;
    if (++m->attempts == m->fail) return NULL;
    if (m->attempts == 2) {
        uint8_t input[8] = {42}, output[8];
        size_t n;
        assert(ma_swap64(input, 8, output, 8, &n) == 0 && n == 8 && output[7] == 42);
    }
    void *p = malloc(size);
    assert(p && (uintptr_t)p % alignment == 0);
    m->live++;
    return p;
}
static void give(void *context, void *p, size_t size, size_t alignment) {
    meter *m = context;
    assert(m->live && size && alignment && p);
    m->live--;
    free(p);
}
static void *worker(void *arg) {
    uint8_t input[1024] = {0}, output[1024];
    input[0] = *(const uint8_t *)arg;
    size_t n = 42;
    meter m = {0};
    ma_allocator a = {&m, take, give};
    assert(ma_swap64_with_allocator(&a, input, sizeof input, NULL, 1, &n) == 1);
    assert(!m.attempts && n == 42);
    atomic_fetch_add(&ready, 1);
    while (atomic_load(&ready) != workers) {}
    assert(ma_swap64_with_allocator(&a, input, sizeof input, output, sizeof output, &n) == 0);
    assert(n == sizeof output && output[7] == input[0] && !m.live);
    const size_t total = m.attempts;
    assert(total > 1 && total < 16);
    memset(output, 77, sizeof output);
    for (size_t k = 1; k <= total; k++) {
        m = (meter){.fail = k};
        n = 42;
        assert(ma_swap64_with_allocator(&a, input, sizeof input, output, sizeof output, &n) == 7);
        assert(!m.live && m.attempts == k && n == 42);
        for (size_t i = 0; i < sizeof output; i++) assert(output[i] == 77);
    }
    m = (meter){0};
    assert(ma_swap64_with_allocator(&a, input, sizeof input, NULL, 0, &n) == MA_BUFFER_TOO_SMALL);
    assert(m.attempts == total && !m.live && n == sizeof input);
    return NULL;
}
int main(void) {
    pthread_t threads[workers];
    uint8_t ids[workers];
    for (uint8_t i = 0; i < workers; i++) {
        ids[i] = i+1;
        assert(pthread_create(&threads[i], NULL, worker, &ids[i]) == 0);
    }
    for (size_t i = 0; i < workers; i++) assert(pthread_join(threads[i], NULL) == 0);
    return 0;
}
