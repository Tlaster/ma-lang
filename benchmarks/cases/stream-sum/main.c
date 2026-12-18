#include <inttypes.h>
#include <stdio.h>

int main(int argc, char **argv) {
    if (argc != 2) return 1;
    FILE *file = fopen(argv[1], "rb");
    if (!file) return 1;
    uint8_t buf[65536];
    uint64_t sum = 0;
    size_t size;
    while ((size = fread(buf, 1, sizeof(buf), file)) != 0) {
        if (size % 8) return 1;
        for (size_t offset = 0; offset < size; offset += 8) {
            uint64_t word = 0;
            for (int j = 0; j < 8; j++)
                word |= (uint64_t)buf[offset + j] << (8 * j);
            sum += word;
        }
    }
    if (ferror(file) || fclose(file)) return 1;
    printf("%" PRIu64 "\n", sum);
}
