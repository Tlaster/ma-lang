#ifndef MA_ALLOCATOR_V1
#define MA_ALLOCATOR_V1
#include <stddef.h>
// The context and callbacks live for one synchronous call. Release receives
// the original byte size and alignment, including the block's bookkeeping.
typedef struct ma_allocator {
    void *context;
    void *(*allocate)(void *context, size_t size, size_t alignment);
    void (*release)(void *context, void *ptr, size_t size, size_t alignment);
} ma_allocator;
#endif
