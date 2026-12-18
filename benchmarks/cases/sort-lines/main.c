#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int compare(const void *a, const void *b) {
    return strcmp(*(const char *const *)a, *(const char *const *)b);
}

int main(int argc, char **argv) {
    if (argc != 2) return 1;
    FILE *file = fopen(argv[1], "rb");
    if (!file || fseek(file, 0, SEEK_END)) return 1;
    long size = ftell(file);
    if (size < 0 || fseek(file, 0, SEEK_SET)) return 1;
    char *text = malloc((size_t)size + 1);
    if (!text || fread(text, 1, size, file) != (size_t)size) return 1;
    fclose(file);
    text[size] = '\0';

    size_t count = 1;
    for (long i = 0; i < size; i++) count += text[i] == '\n';
    const char **lines = calloc(count, sizeof(*lines));
    if (!lines) return 1;
    lines[0] = text;
    size_t next = 1;
    char *p = text;
    while ((p = strchr(p, '\n')) != NULL) {
        *p++ = '\0';
        lines[next++] = p;
    }
    qsort(lines, count, sizeof(*lines), compare);
    for (size_t i = 0; i < count; i++) puts(lines[i]);
    free(lines);
    free(text);
}
