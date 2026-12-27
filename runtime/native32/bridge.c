/* Original Recoil runtime integration probe, MIT. */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <stdint.h>
/* A real PE32 stdcall boundary, independent of the interpreter. */
__declspec(dllexport) uint32_t WINAPI RecoilBridgeVersion(void) { return 1; }
__declspec(dllexport) uint32_t WINAPI RecoilBridgeAdd(uint32_t a, uint32_t b) { return a+b; }
