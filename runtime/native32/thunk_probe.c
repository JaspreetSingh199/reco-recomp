/* Original runtime ABI probe; no retail code or synthetic guest addresses called. */
#define _GNU_SOURCE
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>

typedef uint32_t (*dispatch_fn)(uint32_t, const uint32_t *, uint32_t);
static uint32_t dispatch(uint32_t id, const uint32_t *frame, uint32_t ecx) {
    (void)ecx;
    return id == 1 && frame[0] != 0 ? frame[1] + frame[2] : 0;
}
static void emit32(unsigned char **p, uint32_t v) {
    memcpy(*p, &v, 4); *p += 4;
}
/* Preserve callee-saved registers; align the SysV stack before the C call.
 * Frame points to original return address and arguments. */
static size_t emit(unsigned char *p, uint32_t id, uint16_t pop, dispatch_fn fn) {
    unsigned char *start=p;
    const unsigned char prefix[]={0x55,0x89,0xe5,0x83,0xe4,0xf0,0x83,0xec,0x04,
        0x51,0x8d,0x45,0x04,0x50,0x68};
    memcpy(p,prefix,sizeof prefix); p+=sizeof prefix;
    emit32(&p,id);
    *p++=0xb8; emit32(&p,(uint32_t)(uintptr_t)fn);
    *p++=0xff; *p++=0xd0; *p++=0xc9;
    if(pop) { *p++=0xc2; memcpy(p,&pop,2); p+=2; }
    else *p++=0xc3;
    return (size_t)(p-start);
}
typedef uint32_t (__attribute__((stdcall)) *stdcall_fn)(uint32_t,uint32_t);
typedef uint32_t (*cdecl_fn)(uint32_t,uint32_t);
int main(void) {
    if(sizeof(void*)!=4 || sysconf(_SC_PAGESIZE)!=4096) return 1;
    unsigned char *p=mmap(NULL,4096,PROT_READ|PROT_WRITE,MAP_PRIVATE|MAP_ANONYMOUS,-1,0);
    if(p==MAP_FAILED) return 2;
    emit(p,1,8,dispatch); emit(p+64,1,0,dispatch);
    if(mprotect(p,4096,PROT_READ|PROT_EXEC)) return 3;
    stdcall_fn s=(stdcall_fn)(void*)p;
    cdecl_fn c=(cdecl_fn)(void*)(p+64);
    for(unsigned i=0;i<10000;i++) if(s(19,23)!=42 || c(20,22)!=42) return 4;
    munmap(p,4096);
    puts("RECOIL_NATIVE_THUNK_OK");
    return 0;
}
