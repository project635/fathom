/* Independent STREAM-style reference for Fathom's memory benchmark (CI only).
 * Same method as McCalpin's STREAM: OpenMP threads, arrays far larger than
 * every cache, best of N timings. Prints GB/s for:
 *   read  = sum of a[] (integer, so it vectorizes)
 *   copy  = c[] = a[]  (bytes read + written, as STREAM and Fathom count it)
 * Build: gcc -O3 -march=native -fopenmp stream_ref.c -o stream_ref        */
#include <omp.h>
#include <stdio.h>
#include <stdlib.h>

#define N (64L * 1024 * 1024) /* 512 MiB per array of 64-bit words */
#define TRIES 8

int main(void) {
    unsigned long *a = aligned_alloc(4096, N * sizeof(long));
    unsigned long *c = aligned_alloc(4096, N * sizeof(long));
    #pragma omp parallel for
    for (long i = 0; i < N; i++) { a[i] = 1; c[i] = 0; } /* first touch */
    double best_read = 0, best_copy = 0; unsigned long sink = 0;
    for (int t = 0; t < TRIES; t++) {
        unsigned long s = 0; double t0 = omp_get_wtime();
        #pragma omp parallel for reduction(+ : s)
        for (long i = 0; i < N; i++) s += a[i];
        double t1 = omp_get_wtime();
        #pragma omp parallel for
        for (long i = 0; i < N; i++) c[i] = a[i];
        double t2 = omp_get_wtime();
        sink += s + c[t];
        double r = N * 8.0 / (t1 - t0) / 1e9, k = 2.0 * N * 8.0 / (t2 - t1) / 1e9;
        if (r > best_read) best_read = r;
        if (k > best_copy) best_copy = k;
    }
    printf("read %.2f\ncopy %.2f\n", best_read, best_copy);
    return sink == 42; /* keep the sums alive */
}
