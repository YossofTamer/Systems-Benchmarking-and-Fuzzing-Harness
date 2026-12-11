#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/*
 * Optional C demo target to showcase real AddressSanitizer detection on Windows.
 * Compile in a VS Developer Prompt with:
 *   cl /Zi /fsanitize=address targets\asan_demo.c /Fe:asan_demo.exe
 */
int main(void) {
    char input[64] = {0};
    if (!fgets(input, sizeof(input), stdin)) {
        return 0;
    }

    if (strncmp(input, "HEAP", 4) == 0) {
        char *buf = (char *)malloc(8);
        if (!buf) return 1;
        /* Intentional heap buffer overflow */
        buf[12] = 'X';
        free(buf);
    } else if (strncmp(input, "STACK", 5) == 0) {
        char buf[8];
        /* Intentional stack buffer overflow */
        buf[16] = 'Y';
        printf("%c\n", buf[16]);
    }

    printf("OK\n");
    return 0;
}
