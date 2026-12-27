/* Synthetic native mapping test. No retail execution. */
#define _GNU_SOURCE
#include <sys/mman.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#ifndef MAP_FIXED_NOREPLACE
#define MAP_FIXED_NOREPLACE 0x100000
#endif
int main(void) {
    const uintptr_t base = 0x00400000;
    const size_t size = 969u * 4096u;
    if (sizeof(void *) != 4 || sysconf(_SC_PAGESIZE) != 4096) return 2;
    void *p = mmap((void *)base, size, PROT_NONE,
        MAP_PRIVATE | MAP_ANONYMOUS | MAP_FIXED_NOREPLACE, -1, 0);
    if (p == MAP_FAILED) { perror("mmap preferred base"); return 3; }
    if ((uintptr_t)p != base) { munmap(p,size); return 4; }
    unsigned char *code = (unsigned char *)p + 4096;
    /* mov eax,42; ret -- synthetic fixture, not retail code. */
    const unsigned char fixture[] = {0xb8,42,0,0,0,0xc3};
    if (mprotect(code,4096,PROT_READ|PROT_WRITE)) { perror("mprotect RW"); munmap(p,size); return 5; }
    memcpy(code,fixture,sizeof fixture);
    if (mprotect(code,4096,PROT_READ|PROT_EXEC)) { perror("mprotect RX"); munmap(p,size); return 6; }
    int (*entry)(void) = (int (*)(void))code;
    int result = entry();
    munmap(p,size);
    if (result != 42) return 7;
    puts("RECOIL_NATIVE_MAP_OK");
    return 0;
}
