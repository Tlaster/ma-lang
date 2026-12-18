// Keep the call count and input identical when changing the worker count.
#include "stream-sum.h"
#include <inttypes.h>
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>

enum { calls = 2000000, max_workers = 8 };
struct range {
    unsigned start, end;
    uint64_t sum;
    int32_t error;
};

static void *sum_range(void *p) {
    struct range *r = p;
    uint8_t data[8] = {0};
    for (unsigned i = r->start; i < r->end; ++i) {
        data[0] = (uint8_t)i;
        uint64_t out;
        r->error = ma_sum64_le(data, sizeof(data), &out);
        if (r->error) break;
        r->sum += out;
    }
    return NULL;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    int workers = atoi(argv[1]);
    if (workers < 1 || workers > max_workers) return 2;
    struct range ranges[max_workers] = {0};
    pthread_t threads[max_workers];
    for (int i = 0; i < workers; ++i) {
        ranges[i].start = calls * i / workers;
        ranges[i].end = calls * (i + 1) / workers;
        if (pthread_create(&threads[i], NULL, sum_range, &ranges[i])) return 1;
    }
    uint64_t sum = 0;
    for (int i = 0; i < workers; ++i) {
        if (pthread_join(threads[i], NULL) || ranges[i].error) return 1;
        sum += ranges[i].sum;
    }
    printf("%" PRIu64 "\n", sum);
    return 0;
}
