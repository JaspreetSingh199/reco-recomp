/* Synthetic IAT binding test; no retail execution. */
#define _GNU_SOURCE
#include <stdint.h>
#include <stdio.h>
#include <sys/mman.h>
#include <unistd.h>
typedef uint32_t (__attribute__((stdcall)) *import_fn)(uint32_t,uint32_t);
static uint32_t __attribute__((stdcall,noinline)) add(uint32_t a,uint32_t b) { return a+b; }
static uint32_t __attribute__((stdcall,noinline)) sub(uint32_t a,uint32_t b) { return a-b; }
int main(void) {
    if(sizeof(void*)!=4 || sysconf(_SC_PAGESIZE)!=4096) return 1;
    import_fn *iat=mmap(NULL,4096,PROT_READ|PROT_WRITE,MAP_PRIVATE|MAP_ANONYMOUS,-1,0);
    if(iat==MAP_FAILED) return 2;
    iat[0]=add; iat[1]=sub;
    if(mprotect(iat,4096,PROT_READ)) { perror("mprotect"); return 3; }
    import_fn volatile *slots=iat;
    if(slots[0](19,23)!=42 || slots[1](65,23)!=42) return 4;
    munmap(iat,4096);
    puts("RECOIL_NATIVE_IAT_OK");
    return 0;
}
