#include "stream-sum.h"
#include "count.h"
#include <assert.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdlib.h>

enum { workers = 8 };
static const uint8_t marks[] = {1, 3, 2, 0, 2, 1, 255, 255};
static atomic_uint ready;
typedef struct {
    size_t calls, live;
    int fail;
} meter;

static void *take(void *context, size_t bytes, size_t alignment) {
    meter *m = context;
    if (++m->calls == 1) {
        // Re-enter the same library while the outer call owns its allocator.
        uint64_t result = 42;
        assert(ma_count_marks(marks, 3, &result) == 0 && result == 3);
        if (m->fail) return NULL;
    }
    void *ptr = malloc(bytes);
    assert(ptr && (uintptr_t)ptr % alignment == 0);
    m->live++;
    return ptr;
}
static void give(void *context, void *ptr, size_t bytes, size_t alignment) {
    meter *m = context;
    assert(m->live && bytes && alignment && ptr);
    m->live--;
    free(ptr);
}
static void *run(void *arg) {
    const unsigned id = *(unsigned *)arg;
    uint8_t input[17] = {0};
    input[9] = (uint8_t)id;
    meter meter_state;
    ma_allocator allocator = {&meter_state, take, give};
    atomic_fetch_add(&ready, 1);
    while (atomic_load(&ready) != workers) {}
    for (unsigned i = 0; i < 10000; ++i) {
        uint64_t out = 1234567;
        input[1] = (uint8_t)i;
        int short_input = (i + id) % 2;
        int32_t status = ma_sum64_le(input + 1, short_input ? 15 : 16, &out);
        assert(status == (short_input ? 2 : 0));
        assert(out == (short_input ? 1234567 : input[1] + id));

        meter_state = (meter){.fail = (i + id) % 3 == 0};
        out = 42;
        status = ma_count_marks_with_allocator(&allocator, marks, sizeof(marks), &out);
        assert(status == (meter_state.fail ? 7 : 0));
        assert(out == (meter_state.fail ? 42 : 5));
        assert(meter_state.calls && !meter_state.live);
    }
    return NULL;
}
int main(void) {
    pthread_t threads[workers];
    unsigned ids[workers];
    for (unsigned i = 0; i < workers; ++i) {
        ids[i] = i;
        assert(pthread_create(&threads[i], NULL, run, &ids[i]) == 0);
    }
    for (unsigned i = 0; i < workers; ++i)
        assert(pthread_join(threads[i], NULL) == 0);
    return 0;
}
