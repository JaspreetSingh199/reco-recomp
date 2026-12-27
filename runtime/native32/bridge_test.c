#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <stdint.h>
#include <stdio.h>
typedef uint32_t (WINAPI *version_fn)(void);
typedef uint32_t (WINAPI *add_fn)(uint32_t,uint32_t);
int main(void) {
    HMODULE dll = LoadLibraryA("recoilbridge.dll");
    if (!dll) { fprintf(stderr,"LoadLibrary: %lu\n",(unsigned long)GetLastError()); return 1; }
    version_fn version = (version_fn)GetProcAddress(dll,"RecoilBridgeVersion");
    add_fn add = (add_fn)GetProcAddress(dll,"RecoilBridgeAdd");
    if (!version || !add || version()!=1 || add(19,23)!=42) { FreeLibrary(dll); return 2; }
    puts("RECOIL_NATIVE_BRIDGE_OK");
    FreeLibrary(dll);
    return 0;
}
