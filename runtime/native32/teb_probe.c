/* Synthetic Linux i386 Windows ABI probe; no retail execution. */
#define _GNU_SOURCE
#include <asm/ldt.h>
#include <sys/syscall.h>
#include <unistd.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/mman.h>

static uint32_t __attribute__((stdcall,noinline)) provider(uint32_t a,uint32_t b) {
    return a+b;
}
int main(void) {
    if(sizeof(void*)!=4) return 1;
    uint32_t *teb=mmap(NULL,4096,PROT_READ|PROT_WRITE,MAP_PRIVATE|MAP_ANONYMOUS,-1,0);
    if(teb==MAP_FAILED) return 2;
    teb[0]=0xffffffffu;
    teb[0x18/4]=(uint32_t)(uintptr_t)teb;
    struct user_desc desc;
    memset(&desc,0,sizeof desc);
    desc.entry_number=(unsigned)-1;
    desc.base_addr=(unsigned)(uintptr_t)teb;
    desc.limit=4095;
    desc.seg_32bit=1;
    desc.useable=1;
    if(syscall(SYS_set_thread_area,&desc)<0) { perror("set_thread_area"); return 3; }
    unsigned short selector=(unsigned short)((desc.entry_number<<3)|3),old;
    uint32_t self,seh;
    __asm__ volatile("movw %%fs,%0; movw %3,%%fs; movl %%fs:0x18,%1; movl %%fs:0,%2; movw %0,%%fs"
        : "=&r"(old),"=&r"(self),"=&r"(seh) : "r"(selector) : "memory");
    uint32_t result,before,after;
    __asm__ volatile("movl %%esp,%0; pushl $23; pushl $19; call *%3; movl %%esp,%1"
        : "=&r"(before),"=&r"(after),"=a"(result) : "r"(provider) : "ecx","edx","cc","memory");
    desc.seg_not_present=1; desc.useable=0; desc.base_addr=0; desc.limit=0; desc.seg_32bit=0; desc.read_exec_only=1;
    if(syscall(SYS_set_thread_area,&desc)<0) { perror("release thread area"); return 4; }
    if(self!=(uint32_t)(uintptr_t)teb || seh!=0xffffffffu || before!=after || result!=42) return 5;
    munmap(teb,4096);
    puts("RECOIL_NATIVE_TEB_ABI_OK");
    return 0;
}
