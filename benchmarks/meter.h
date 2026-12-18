#include <stdlib.h>
#include <stddef.h>
#include <stdio.h>
#include <assert.h>
static size_t calls, live, peak;
static void *count_alloc(size_t bytes) {
    max_align_t *p=malloc(sizeof(*p)+bytes);
    assert(p);
    *(size_t *)p=bytes;
    live+=bytes;
    if(live>peak)peak=live;
    ++calls;
    return p+1;
}
static void count_free(void *ptr){
    if(!ptr)return;
    max_align_t *p=(max_align_t *)ptr-1;
    live-=*(size_t *)p;
    free(p);
}
static void report(void) __attribute__((destructor));
static void report(void){fprintf(stderr,"%zu %zu %zu\n",calls,peak,live);}
#define malloc count_alloc
#define free count_free
