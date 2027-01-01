# Binary-index-first research

The private project Library contains `recoil_call_index_v2.sqlite3`, its README, and a modular generator ZIP. Use V2 for local supplied binary interoperability evidence. The generated DB and original executable/codec/asset files stay outside Git. The optional generator source and tests can be reviewed separately for commit.

V2 integrity and five synthetic generator tests passed. 108 unique PE32 modules indexed, 202,802 static call sites, 43,728 API reference records, 19 cabinet executable entries indexed; 225 valid cabinet entries inventoried. 2,730 additional indirect-call candidates, 29,665 unresolved across all modules. 126 non-PE32 binaries are recorded but not scanned. No game assets or instruction listings in the DB.

Use the binary fingerprint (SHA-256) to select the intended module; for the original supplied Recoil.exe: `22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0` (module ID 1 in V2). Preferred VAs are not relocated runtime addresses. Query by module, site, IAT, import name or export ordinal. Evidence and provider matches are static candidates, not confirmation of actual guest behavior. Use targeted debugger evidence for uncertain call/ABI paths.

Private files are not tracked Git dependencies; do not download retail binaries or embed original code/assets. No P1/P2 implementation credit for the index itself.
