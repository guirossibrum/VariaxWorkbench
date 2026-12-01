/* Research-only native CPU instruction comparison; no vendor code or libm. */
#include <stdint.h>

/* Inputs must be finite and within +/- 2^20. Those bounds keep this helper
 * away from x87 range-reduction fallback; callers record rejected scenarios. */
double x87_reference(int operation, double input, int single) {
    if (operation < 0 || operation > 2 || !(input > -1048576.0 && input < 1048576.0))
        return __builtin_nan("");
    unsigned short previous, nearest = 0x37f;
    __asm__ volatile("fnstcw %0" : "=m"(previous));
    __asm__ volatile("fldcw %0" : : "m"(nearest));
    double result;
    if (single) {
        float value = (float)input, output;
        if (operation == 0) __asm__ volatile("flds %1; fsin; fstps %0" : "=m"(output) : "m"(value) : "st");
        else if (operation == 1) __asm__ volatile("flds %1; fcos; fstps %0" : "=m"(output) : "m"(value) : "st");
        else __asm__ volatile("flds %1; fptan; fstp %%st(0); fstps %0" : "=m"(output) : "m"(value) : "st");
        result = output;
    } else {
        if (operation == 0) __asm__ volatile("fldl %1; fsin; fstpl %0" : "=m"(result) : "m"(input) : "st");
        else if (operation == 1) __asm__ volatile("fldl %1; fcos; fstpl %0" : "=m"(result) : "m"(input) : "st");
        else __asm__ volatile("fldl %1; fptan; fstp %%st(0); fstpl %0" : "=m"(result) : "m"(input) : "st");
    }
    __asm__ volatile("fldcw %0" : : "m"(previous));
    return result;
}

/* One real x87 instruction on an 80-bit stack image.
 * operation 1 FYL2X: ST0 = ST1 * log2(ST0), then pop.
 * operation 2 F2XM1: ST0 = 2^ST0 - 1.
 * operation 3 FSCALE: ST0 = ST0 * 2^trunc(ST1).
 * operation 4 FRNDINT: round ST0 with the supplied control word.
 * operation 5: narrow ST0 with FSTP and return the 8-byte double in regs.
 * regs holds depth little-endian 10-byte values, ST0 at index 0.
 * The host x87 state is saved and restored. No vendor code and no libm. */
struct x87_tbyte {
    unsigned char bytes[10];
    unsigned char pad[6];
};

int x87_step(int operation, unsigned char *regs, int *depth, unsigned short fpcw) {
    if (!regs || !depth) return -1;
    int count = *depth;
    if (operation < 1 || operation > 5 || count < 1 || count > 8) return -1;
    if ((operation == 1 || operation == 3) && count < 2) return -1;
    struct x87_tbyte local[8];
    for (int index = 0; index < count; index++) {
        for (int byte = 0; byte < 10; byte++)
            local[index].bytes[byte] = regs[index * 10 + byte];
        for (int byte = 0; byte < 6; byte++)
            local[index].pad[byte] = 0;
    }
    struct { unsigned char raw[512]; } __attribute__((aligned(16))) saved;
    __asm__ volatile("fxsave %0" : "=m"(saved)::"memory");
    __asm__ volatile("fninit");
    __asm__ volatile("fldcw %0" :: "m"(fpcw));
    for (int index = count - 1; index >= 0; index--)
        __asm__ volatile("fldt %0" :: "m"(local[index]) : "st", "memory");
    if (operation == 1) __asm__ volatile("fyl2x" ::: "st");
    else if (operation == 2) __asm__ volatile("f2xm1" ::: "st");
    else if (operation == 3) __asm__ volatile("fscale" ::: "st");
    else if (operation == 4) __asm__ volatile("frndint" ::: "st");
    int written = operation == 1 ? count - 1 : count;
    if (operation == 5) {
        double narrowed;
        __asm__ volatile("fstpl %0" : "=m"(narrowed) :: "st");
        __asm__ volatile("fnclex");
        __asm__ volatile("fxrstor %0" :: "m"(saved) : "st", "memory");
        for (int byte = 0; byte < 8; byte++)
            regs[byte] = ((unsigned char *)&narrowed)[byte];
        return 0;
    }
    for (int index = 0; index < written; index++)
        __asm__ volatile("fstpt %0" : "=m"(local[index]) :: "st", "memory");
    __asm__ volatile("fnclex");
    __asm__ volatile("fxrstor %0" :: "m"(saved) : "st", "memory");
    for (int index = 0; index < written; index++)
        for (int byte = 0; byte < 10; byte++)
            regs[index * 10 + byte] = local[index].bytes[byte];
    *depth = written;
    return 0;
}
