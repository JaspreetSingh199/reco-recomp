/* Local RN32 image mapping preflight; never calls retail entrypoint. */
#define _GNU_SOURCE
#include <sys/mman.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#ifndef MAP_FIXED_NOREPLACE
#define MAP_FIXED_NOREPLACE 0x100000
#endif
static int map_one(const char *path) {
    FILE *f=fopen(path,"rb");
    if(!f) { perror("open"); return 3; }
    char magic[4]; uint32_t h[4];
    if(fread(magic,1,4,f)!=4 || memcmp(magic,"RN32",4) || fread(h,4,4,f)!=4) return 4;
    uint32_t base=h[0],entry=h[1],size=h[2],count=h[3];
    if(!base || base%4096 || !size || size>512u*1024u*1024u ||
       count!=(size+4095u)/4096u || (uint64_t)base+count*4096ull>UINT32_MAX ||
       entry<base || entry-base>=size) return 5;
    unsigned char *flags=malloc(count);
    if(!flags || fread(flags,1,count,f)!=count) return 6;
    for(uint32_t i=0;i<count;i++) if(flags[i]>7 || (flags[i]&6)==6) return 7;
    if(!(flags[(entry-base)/4096]&4)) return 8;
    size_t length=count*4096u;
    void *p=mmap((void*)(uintptr_t)base,length,PROT_READ|PROT_WRITE,
        MAP_PRIVATE|MAP_ANONYMOUS|MAP_FIXED_NOREPLACE,-1,0);
    if(p==MAP_FAILED) { perror("mmap"); return 9; }
    if((uintptr_t)p!=base) return 10;
    if(fread(p,1,size,f)!=size || fgetc(f)!=EOF || ferror(f)) return 11;
    fclose(f);
    for(uint32_t i=0;i<count;) {
        uint32_t j=i+1;
        while(j<count && flags[j]==flags[i]) j++;
        int prot=(flags[i]&1?PROT_READ:0)|(flags[i]&2?PROT_WRITE:0)|(flags[i]&4?PROT_EXEC:0);
        if(mprotect((char*)p+i*4096u,(j-i)*4096u,prot)) { perror("mprotect"); return 12; }
        i=j;
    }
    printf("RECOIL_NATIVE_IMAGE_OK base=%08x entry=%08x pages=%u\n",base,entry,count);
    free(flags);
    return 0;
}

int main(int argc,char **argv) {
    if(argc<2 || sizeof(void*)!=4 || sysconf(_SC_PAGESIZE)!=4096) return 2;
    for(int i=1;i<argc;i++) {
        int result=map_one(argv[i]);
        if(result) { fprintf(stderr,"mapping failed: %s (%d)\n",argv[i],result); return result; }
    }
    printf("RECOIL_NATIVE_MULTI_OK images=%d\n",argc-1);
    return 0;
}
