#include <inttypes.h>
#include <stdio.h>

extern uint32_t akrilogos_benchmark(uint32_t case_id, uint32_t seed, uint32_t rounds);

int benchmark_process(void) {
    char input[32];
    uint32_t seed;
    uint32_t rounds;
    if (fgets(input, sizeof input, stdin) == NULL ||
        sscanf(input, "%" SCNu32 " %" SCNu32, &seed, &rounds) != 2) {
        return 1;
    }

    for (uint32_t case_id = 0; case_id < 4; ++case_id) {
        printf("%" PRIu32 " ", akrilogos_benchmark(case_id, seed, rounds));
    }
    if (putchar('\n') == EOF || fflush(stdout) == EOF) {
        return 1;
    }
    // Keep the process alive after the kernels so the runner can read /proc.
    return getchar() == EOF && !ferror(stdin) ? 0 : 1;
}

#ifndef RUST_MAIN
int main(void) {
    return benchmark_process();
}
#endif
