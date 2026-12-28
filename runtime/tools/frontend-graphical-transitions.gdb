# Read-only graphical transition observation for pinned retail PE32 only.
# Verify SHA-256 as documented in NATIVE_FRONTEND_REPLACEMENT.md.
set pagination off
set disassembly-flavor intel
hbreak *0x00443160
commands
  silent
  printf "FRONTEND_QUEUE ecx=%08x esp=%08x\n", $ecx, $esp
  x/5wx $esp
  x/wx 0x004f3dec
  continue
end
hbreak *0x00442e85
commands
  silent
  printf "FRONTEND_ACCEPT eax=%08x ecx=%08x\n", $eax, $ecx
  x/wx 0x004f3d70
  continue
end
hbreak *0x00442e95
commands
  silent
  printf "FRONTEND_STORED eax=%08x ecx=%08x\n", $eax, $ecx
  x/wx 0x004f3d70
  x/8wx 0x004f3d80
  continue
end
hbreak *0x0042f82e
commands
  silent
  printf "FRONTEND_FIRST_UPDATE ecx=%08x\n", $ecx
  disable 1 2 3 4
  continue
end
echo Type run; select New Game/name/difficulty normally. No guest writes.\n
