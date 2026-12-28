# Read-only observation for the pinned PE32 image. Verify SHA-256 first.
# Run interactively after the regular native launcher has built the runtime.
set pagination off
set disassembly-flavor intel
hbreak *0x00430740
commands
  silent
  printf "FRONTEND_TRACE start-handler ecx=%08x esp=%08x\n", $ecx, $esp
  continue
end
hbreak *0x0042eb20
commands
  silent
  printf "FRONTEND_TRACE single-player-accept ecx=%08x esp=%08x\n", $ecx, $esp
  x/2wx $esp
  continue
end
hbreak *0x0042eed0
commands
  silent
  printf "FRONTEND_TRACE game-screen-accept ecx=%08x esp=%08x\n", $ecx, $esp
  x/2wx $esp
  continue
end
hbreak *0x0042f82e
commands
  silent
  printf "FRONTEND_TRACE first-game-update ecx=%08x eip=%08x\n", $ecx, $eip
  disable 4
  continue
end
echo Frontend trace set. Type run, select Start, and use the original menus to load a mission.\n
