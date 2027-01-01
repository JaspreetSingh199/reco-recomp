### 205 — Modes (P1)

- [ ] 205A Mode state
- [ ] 205B Underwater detection
- [ ] 205C Underwater movement
- [ ] 205D Weapon restrictions
- [ ] 205E Correct underwater defects
- [ ] 205F Correct transitions
- [ ] 205G Regression

### 206 — AI (P1)

- [ ] 206A Update cadence
- [ ] 206B Activation
- [ ] 206C Targeting
- [ ] 206D Range
- [ ] 206E Correct activation
- [ ] 206F Correct targeting
- [ ] 206G Correct range
- [ ] 206H Correct timing
- [ ] 206I Regression

### 207 — Turrets/carriers (P1)

- [ ] 207A Rotation speed
- [ ] 207B Correct rotation
- [ ] 207C Carrier ownership
- [ ] 207D Self-hit conditions
- [ ] 207E Correct self-hit
- [ ] 207F Regression

### 208 — Pickups/animation (P1)

- [ ] 208A Pickup movement
- [ ] 208B Correct timing
- [ ] 208C Collection
- [ ] 208D Reward application
- [ ] 208E Correct reward
- [ ] 208F Animation advancement
- [ ] 208G Correct timing
- [ ] 208H Regression

### 209 — Keyboard/focus (P1)

- [ ] 209A Acquisition
- [ ] 209B Focus loss
- [ ] 209C Focus restoration
- [ ] 209D Stuck keys
- [ ] 209E Modifiers
- [ ] 209F Simultaneous keys
- [ ] 209G Binding persistence
- [ ] 209H Regression

### 210 — Mouse (P1)

- [ ] 210A Relative motion
- [ ] 210B Sensitivity
- [ ] 210C Mouse-only bindings
- [ ] 210D Steering
- [ ] 210E Correct steering timing
- [ ] 210F Capture/release
- [ ] 210G Regression

### 211 — Controller (P1)

- [ ] 211A Enumeration
- [ ] 211B Acquisition
- [ ] 211C Axis normalization
- [ ] 211D Ranges
- [ ] 211E Dead zones
- [ ] 211F Buttons
- [ ] 211G POV
- [ ] 211H Force feedback audit
- [ ] 211I Verified missing force feedback
- [ ] 211J Regression

Evidence gates: nonlocal transfer must not abandon active Rust frames; codec owner drawing requires actual callback evidence; retail fixes require verified routine mapping and behavioral fixtures. Do not invent addresses or implement speculative balance changes. Existing P2 batch 180 gates remain applicable. Shared P1/P2 fixes are implemented once.

## Next chat prompt (copy verbatim)

Continue JaspreetSingh199/reco-recomp on work/native-x86 only. Read the latest source and both handoffs, including the 2027-01-01 P2 evidence gates. First run local native i686 compilation and focused regression validation, then collect the exact codec and retail behavior evidence for remaining unchecked P2 items 185H–N, 186, 187B–K, 189B–D/F and 190–195. Keep same-stack unwind safe; do not abandon host frames or speculate about simulation. Repair verified failures in independent commits with [skip ci], update both handoffs and progress, and never inflate completion. User-supplied legitimately acquired installation required; no bundled retail assets, no ownership bypass, no CI, no main or work/discovery-shadow changes. Do not begin unrelated features.


185A mapped; 185B/C partial source commit 8d85353850589282ab26358f027edfcec8a1f57d tracks synchronous call_guest_abi frames by dispatcher and TEB with scoped cleanup and interleaved-thread regression. Direct SEH handler calls not yet tracked; no stack transfer or local compilation/tests. P2 83.3%, P1 0%. Next integrate direct SEH calls and review coverage before ticking B/C.


185B/C source complete for shared synchronous callback bridge and direct SEH search/unwind handler calls: 75c28fb433e35a6b94be438f4a61283ca5d88b2b. Added dispatcher isolation/recursive target regression; local filters callback_frames_. No compilation or test execution. Tracking is not a nonlocal transfer mechanism. P2 83.3%, P1 0%. Next 185D.


185D partial: 0ec2ad208a7d0e80d56df55b8a23a393a08f30fa introduces NativeUnwindRequest and integrates same-stack guard validation with regression native_unwind_request_rejects_unsupported_transfers. Persistent pending state and propagation not implemented; no unsafe transfer enabled. No local tests/build. P2 83.3%, P1 0%. Next pending-state lifecycle or independent 185E validation.


185D source complete for owned single-consumption pending unwind state across existing provider boundary: 3326d9873c36405803fe97cd6d501d1f22110405. Validates active TEB before consuming request/context/chain. Regression pending_native_unwind_rejects_changed_owner. No persistent cross-fiber queue or nonlocal transfer enabled; those propagation semantics remain later tasks. No compilation/tests. P2 83.3%, P1 0%. Next 185E.


185E source complete for existing same-stack pending unwind: 14c21731e48b7f78aa599291bb7d7753b04c0644 validates capture and resume bounds against active TEB, checked arithmetic, alignment and context ESP. Regression pending_native_unwind_checks_stack_bounds. Future nonlocal destination stacks need additional validation when implemented. No compilation/tests. P2 83.3%, P1 0%. Next 185F.


## 2027-01-01 — Native source modularization (source-only)

User requested mechanical modularization before continuing functional P2/P1 work. On work/native-x86 from 6a31808344809f305fdb3b439ab267453c080346, native_memory.rs is reduced from 15,680 to 248 lines. Existing tests/live/bridge/teb modules retain their paths, visibility and cfg gates; same-scope include fragments separate assembly, mapping/patches, dispatch, SEH, fibers, callbacks and regression groups. Split inherent impls duplicate only the original wrapper/cfg. Programmatic recursive source reconstruction exactly matches the original; no local Rust compiler available, no compilation/tests/gameplay or CI run. See runtime/docs/NATIVE_MODULE_MAP.md for the source map and local validation commands. No changes to P0/P1/P2 status (P0 recorded 100%, P1 0%, P2 10/12 = 83.3%); 185F remains next, now in native_memory/pending_unwind.rs and native_memory/bridge/entry.rs. Resolve reported baseline compiler errors in a separate batch. Preserve the existing providers, software rendering, native performance and evidence gates. Local pi worktree changes were not part of the remote baseline; do not assume they have been integrated. No retail assets or binaries bundled.


## 2027-01-01 — 185F/G same-stack unwind preflight

Source adds nonzero caller-matching target EIP, exact captured context EIP and executable guest mapping checks, plus registration interval/order/non-overlap and current-chain ownership checks before invoking any unwind handler or mutating the chain. Existing same-stack and active TEB guards retained. Regression filters pending_native_unwind_validates_target_ip and pending_native_unwind_validates_registration_ownership; also run native_targeted_unwind and pending_native_unwind. Remote baseline still had the reported missing bridge LiveMemory import and interactive-only window_screen_origin used by headless providers; corrected both in source. No arbitrary nonlocal transfer, exit unwind, collided unwind or host-frame abandonment implemented. No compilation or tests executed here; local validation required. P2 package count remains 10/12 (83.3%). P1 unchanged. Continue 185H–N only for supportable checked same-stack behavior; general nonlocal transfer remains evidence/design gated. Preserve original providers, licensing and the user-supplied installation requirement.


## 2027-01-01 — 188 dialog lifecycle and 187/189 audit

Reviewed existing narrow standard modal/hidden resource admission, prepublished control state and WM_INITDIALOG, root-queue/host WM_COMMAND order, EndDialog first-result semantics, owner disable/restore and nested modal limit. Fixed nested hidden/owned dialog subtree retirement (cycle-safe child-first cleanup), modeless initialization error cleanup, and stale procedure reuse between WM_DESTROY and WM_NCDESTROY. Existing DC/paint/canvas/queue retirement reused for every removed HWND; unrelated owner/sibling state preserved. Added dialog_subtree_cleanup_retires_nested_controls_and_preserves_owner; rerun hidden_dialog_template_creates_controls_and_cleans_up, dialog_destroy_retires_owned_window_dcs_only, dialog_end_paint_requires_matching_window_and_context. Actual native callbacks/gameplay not exercised here. Existing supported standard lifecycle source is reviewed, not general owner-drawn behavior. 187A: parser admits push/default/check/group, limited static styles, simple dropdown and numeric edit, deliberately rejects owner-draw styles; no measured owner-draw callback proof. 189A: prior batch 180 recorded all static import names admitted; no actual codec DLL/call trace here to independently validate the dynamic dependency closure, About/config callbacks or exact codec-specific behavior. 189E open/close existing reserve/query/close/quarantine flow and synthetic tests reviewed; real codec validation pending. P2 remains 83.3% (10/12); no compilation/tests/gameplay/CI. 185H–N/186 general nonlocal/handler transfer still requires evidence and a host-frame-safe architecture; 190–195 require mapped retail behavior fixtures. Do not fabricate unsupported return values or change game simulation speculatively.


## 2027-01-01 — Actual installer codec evidence (185/187/189)

Read-only metadata inspection of the user-supplied InstallShield data1.cab succeeded using the open-source unshield utility built in temporary storage. The archive contains Ir50_32.dll (739328 bytes, SHA-256 56760e0ea8c8709f4a0c34bee7289a87188aedd8bddfd05f8f62bee2f3f91238) and MSVFW32.DLL (129536 bytes, SHA-256 4cbdbf180f4619916e181c7d62bcdd38e46845c56a9699e23bace922ec0635c5). No binaries committed or distributed. Actual Indeo PE imports include six module families WINMM, KERNEL32, USER32, GDI32, ADVAPI32, OLE32; recorded inventory consistent. The inspected seven standard RT_DIALOG templates (101,102,103,107,108,109,110) contain no BS_OWNERDRAW, SS_OWNERDRAW or owner-draw combo/list styles. Modal resources 101/103 use ordinary controls; hidden pages include SS_BITMAP and radio buttons. This does not rule out dynamic callback behavior; do not implement arbitrary WM_MEASUREITEM/WM_DRAWITEM without call evidence. Dynamic LoadLibrary/GetProcAddress call-site operands resolve to ir50_qc.dll / ir50_qcx.dll (CompressQuery), ir50_lcs.dll (SetRTEKey), OleAut32.dll (LoadRegTypeLib), kernel32.dll (IsTNT), user32.dll (MessageBoxA). The three Indeo side DLLs are not listed in the installer archive. Whether the optional paths execute during decoding/configuration needs a trace; no fabricated modules or exports. Two direct calls to the codec RtlUnwind import thunk use the normal return address as TargetIp, consistent with the checked same-stack path. This is not proof that subsequent guest CRT control flow cannot abandon host frames or that recursion during active search is safe. Actual codec runtime observation remains blocked here by lack of Rust/i686 runtime and Wine; use the legitimately acquired installed codec and existing diagnostic/launch workflow locally. P2 remains 10/12 (83.3%).

Same-stack integration regression: complete_pending_unwind now shared by the actual bridge arm and synthetic regression pending_native_unwind_boundary_rejects_before_mutation_and_returns_normally. Rejections cover wrong TEB, non-executable IP, truncated capture, stale handler and active search with unchanged registration/record; then successful normally returning handler path, preserved target and cleared search state. No compilation/test execution, no unsafe nonlocal transfer enabled.


189F static regression: added installed_indeo_static_import_inventory_is_admitted using all 161 named imports (WINMM 2, KERNEL32 92, USER32 42, GDI32 6, ADVAPI32 12, OLE32 7) from the actual installer codec, checking native admission with existing provider registration, no retail DLL fixture. Game executable static ICSendMessage call sites observed only ICM_DECOMPRESS_BEGIN and ICM_DECOMPRESS_END, not configuration/About messages; codec itself explicitly invokes DialogBoxParamA for resources 101 and 103. Thus these optional UI paths are not verified requirements for ordinary movie decompression; actual optional callbacks and dynamic dependencies remain unvalidated. Use local cargo test filter installed_indeo_static_import_inventory_is_admitted. No compilation/test execution in this environment. P2 83.3%, no unsupported owner-draw implementation or gameplay simulation claims.


## 2027-01-01 — Remaining P2 evidence gates and local validation

Previous source commits: 60e011fad3d956c316650d25017e5b22cadf98be (185F/G and two baseline compiler fixes), 93f4e4524626f94c0a852c0733fbc3c1de448be6 (188 lifecycle), d18bd9b24061374f9047402f3c13625ce94531f1 (checked unwind integration and installer evidence), c883b6a9dda1423efe5976afda84b780c675cf6f (189 static import regression). Added native_unwind_releases_scratch_after_rejected_dispositions to exercise runtime-owned record lifetime and search-state reset across normally returning unsupported dispositions and successful unwind. This is rejection coverage, not implementation of nested/collided unwind or nonlocal transfer. The older unavailability statement for the codec DLL is superseded by the InstallShield extraction evidence above.

Local validation (from repository root, using installed i686 dependencies): cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-prototype --no-run; then repeat with test filters pending_native_unwind, native_targeted_unwind, native_unwind_releases_scratch, installed_indeo_static_import_inventory_is_admitted, dialog_subtree_cleanup and -- --test-threads=1. Also check the headless feature set per existing build instructions. Runtime evidence to collect: actual native codec playback/open/close and any optional configuration/About path, NATIVE_SEH_UNWIND_REQUEST and NATIVE_SEH_DISPOSITION lines, module/lookup failures, exact failing callback/TEB and host callback nesting. Existing same-stack checks must remain fail-closed. Owner-draw callbacks not present in static codec dialog resources: only implement if dynamic trace demonstrates requirement. Retail simulation (190–195) still requires reproducible vehicle delta/position, destroyed-entity mine, turret aim/effect, HOVER transition and warning-audio observations plus verified guest consumer mapping. Do not modify retail code or assets speculatively. No local compiler, Wine, gameplay or CI run here. P2 remains 10/12 (83.3%), not 100%; P1 unchanged. No retail binaries or assets committed.


186E incremental source fix 347ffca5436cb48d1fe9f18a47010e109a884997: preserve primary SEH search/unwind errors when scratch free also fails. Existing cleanup regressions remain applicable; dual failure not independently tested. Local compilation pending; 186E not fully validated. P2 remains 83.3%.


186E cleanup source and focused regression completed in a77cdd93a87702364825e8418be29925acca2c21. Shared finish_seh_cleanup covers both search and unwind; native_seh_cleanup_preserves_both_failures exercises all four result combinations. Local compilation and execution pending; no claim of general nonlocal unwind support. P2 package completion unchanged at 83.3%.


### P2 SEH checkpoint — 2027-01-01
264f4b7 checks active TEB at unwind completion; 005a60a rejects stale search snapshots before callbacks. Added native_seh_search_rejects_stale_snapshot_before_callback and native_unwind_rejects_invalid_caller_records_before_unlink. Source and regression fixtures only; local i686 execution pending. Run focused native_seh_search and native_unwind tests with existing native features. General nonlocal/nested/collided unwind remains unsupported; P2 package count unchanged. Modularization policy in AGENTS.md (4c1d800). Continue independent actionable P2 work, not speculative retail fixes.


## 2027-01-01 — P2 standard codec page presentation and native redraw integration

Seven independent source commits on work/native-x86, verified ahead of ee05cc5:
- 68817b54cb1b081009f00675f680801f0c67361a: transitive live WS_CHILD modal ownership; cycle/owned-popup rejection, ancestor-relative clipping and hidden/disabled ancestor state. Nested DCs stay off the gameplay primary.
- 7e868f5047fb930a4694335ff910088ea166cf52: nested WM_PAINT queue selection and host-generated WM_COMMAND routing to the immediate page parent; unrelated messages retained.
- d960f96eb8a4bb2602ddffd4b57f40dcffb53a87: parent-first host layout/composition with ancestor clipping for labels, canvases and hit testing; bounded geometry, root-only OK/Cancel shortcuts, manual radio interaction.
- 4f72403c41cfc45ab84708330cd7c00d7458c9f0: SS_BITMAP ordinal/name resource loading from the mapped guest module, bounded host-owned decoded pixels, separate retained GDI overlay and subtree retirement; no invented GDI handles or bundled bitmaps.
- 449f9bf7192794aca1ce56f8b5a17029346eb89c: standard auto-radio sibling group selection (WS_GROUP), unrelated groups and pages unchanged.
- 0c5f19228f8febb57536c4210cb7489397634700: host bitmap presentation and auto-radio input integration.
- a79c05675241193faba488e05cea41378ee1ef1f: native callback admission of MoveWindow synchronous repaint, previously rejected despite the provider returning a GuestCallSequence.

Focused regression source: codec_modal_nested_page_owns_drawing_and_paint_messages, codec_static_bitmap_resource_is_composited_and_retired_with_page, codec_modal_auto_radio_selection_stays_within_page_group, native_codec_move_window_routes_synchronous_modal_repaint. Also rerun codec_modal_geometry_reconciles_canvas_dirty_region_and_paint_callback, dialog_modal_canvas_text_blit_and_composition_are_isolated, dialog_subtree_cleanup_retires_nested_controls_and_preserves_owner and hidden_dialog_template_creates_controls_and_cleans_up. Use cargo test --manifest-path runtime/Cargo.toml --target i686-unknown-linux-gnu --features interactive,d3d2-prototype <filter> -- --test-threads=1; test headless separately. No compiler available here (command -v rustc/cargo returned no executable); no tests, gameplay or CI executed.

187F–J standard-control infrastructure is extended, but the owner-draw-specific structures/callbacks/state remain unchecked: actual seven Indeo templates contain no owner-draw controls. 189C/D standard configuration/About page support improved, still needs real codec trace. SS_BITMAP support uses template geometry and a bounded resource-backed static image; no general STM_SETIMAGE, full control style support or pixel-perfect Win32 layout claimed. 189F synthetic coverage expanded, runtime regression review pending. 185H–N/186 need evidence of nonlocal or exceptional transfer and a host-frame-safe implementation; 190–195 need actual retail behavioral fixtures/mapped consumers. No arbitrary simulated retail changes; existing documented absolute timestamp precision fix is distinct from zero-delta vehicle behavior. P2 remains 10/12 packages (83.3%), P1 unchanged. Preserve modularization policy and original compatibility providers; no retail binaries/assets or ownership bypass.


P2 small batch 786d33e086d9ed9354504f562a25f05044f3cde8: queued WM_COMMAND for nested modal guest pages now delivered in queue order alongside WM_PAINT; default-control sentinel and unrelated windows excluded. Extended codec_modal_nested_page_owns_drawing_and_paint_messages regression. Source only, local i686 validation pending; P2 remains 83.3%. Continue bounded independent batches.


### P2 bounded SEH continuation checkpoint
6c50b3c checks original and live noncontinuable flags before resuming. Regression native_seh_rejects_handler_marked_noncontinuable_record added; local execution pending. Restricted same-stack architecture unchanged; P2 remains 10/12 packages. Continue independent actionable P2 tasks.


### P2 target registration checkpoint
20431ba snapshots target registration bytes and rejects handler modifications before unlinking the current frame. Added native_unwind_rejects_modified_target_registration. This detects mutation, not rollback of guest writes. Local regression execution pending; same-stack restriction and 10/12 package count unchanged.


### P2 190/191 timing consumer research
Verified supplied retail SHA256 22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0. At 0x4a56d0 raw delta stored 0x56b42c, scaled/capped delta 0x56b424, accumulated raw/scaled 0x56b430/0x56b428. Candidate object-state consumer: 0x4050b5, 0x405119, 0x405142 multiply scaled delta and converge at 0x40514d–0x405153 accumulating [ebx+0x4fc]. Alternate path 0x4050ef–0x4050f8 multiplies integer local by constant without explicit delta. At 0x4053ff–0x40543e scaled delta feeds a coefficient and blend into [ebx+0x4f8]. Object identity and field semantics unverified. Next trace these sites with player movement, EBX identity, delta and before/after fields; compare zero/short intervals. Do not clamp global delta or patch alternate path without evidence. 190A/B partial research, no runtime changes, no tests, P2 unchanged.


### 190A caller and object ownership mapping
Retail objdump verified SHA256 22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0. Direct calls to 404e90 at 426507/426554/426667 occur inside linked-object traversal (42640f loads ESI=[EDI+4], 426583 advances EDI=[EDI]); all gated by payload +510 nonzero. Payload +60 distinguishes types/states 1–6; wrapper compared to global 4f36a4 and special wrappers 4f3a88/4f3770. 404e90 loads payload [ECX+4], dispatches seven modes via +58c and jump table 405024; 404f7e calls 405040, which loads EBX=[ECX+4] and accesses secondary wrapper [ECX+8]. Thus prior +4fc/+4f8 consumers are mode-specific entity payload updates, not established universal player movement. Direct calls to outer 426350 at 429c75/429ca7/429cb5. Next resolve 4f36a4 assignment at 4209cb and input path 425a20, distinguish entity mode and actual player position before patching. 190A partial, no runtime changes/tests; P2 unchanged.


### P2 190/191 caller classification
Retail objdump verified SHA256 22423e0bb090b6be6e10bca7c1d851da7e3708c30d27687369d40f93987d0 (corrects typo in preceding checkpoint). Direct callers of 404e90: 426507,426554,426667, all gated by object state +510 nonzero. Dispatcher reads wrapper ECX+4 state, selects seven modes via state+58c at 404f69–404f75; mode1 calls 405040 at 404f7e. Handler EBX=[wrapper+4], second linked state via wrapper+8. Delta accumulates +4fc and subtracts into +508 at 4051e9; +4f8 is initialized via vector operation 404eec and smoothed at 40543e. Vector normalization, sin/cos and mode selection suggest camera/controller rather than direct vehicle translation, not proven class identity. 4703a0 returns 561c80 (input-state candidate); alternate integer increment may be input displacement rather than elapsed-rate. Do not patch. Next identify actual position integration through object update calls 4399c0/439ba0 and confirm field identity. 190A/B and 191A partial, no runtime changes or tests, P2 unchanged.


### P2 190/191 object update classification
Direct retail objdump: 4399c0 checks state+f34, active flag +48 and accumulated scaled time 56b428 against +58; at 439a39 multiplies +4c by scaled delta 56b424, dispatches 43bcc0 for distinguished wrapper global 4f3a88, otherwise 43b870. Both callees inspect state+60, source flags and amount; 43bd77 calls 43b5d0 with negated amount, 43b93c can zero +f34. These are likely damage/status paths, not established position integration. 439ba0 dispatches state+5e0; 439c02/439c4c accumulate scaled delta into +f28, 439c38 sets state4 and 439cc5 sets state8 with timer reset. State purpose unverified. Next inspect 43b5d0 and initialization/xrefs of 4f3a88, then locate actual coordinate writes. No runtime patch or tests; 190/191 partial, P2 unchanged.


### P2 190/191 paired update classification
Direct objdump of supplied Recoil.exe SHA256 22423e0bb090b6be6e10bca7c1d851da7e3708c30d27687369d40f93987d0 confirms paired calls 41ba0d/41ba14 and 4264f1/4264f8 to 439ba0/4399c0. 439ba0 dispatches state+5e0 via tables 43a3bc/43a3a0, accumulates scaled delta into +f28 at 439c02 and 439c4c, +f2c at 439d29; transitions to 4,8,16 at 439c38/439cc5/439d5e. Calls 44e300,44df00,44e030 with linked object from [state+f20]+c. 4399c0 checks state+48, deadline +58 against accumulated scaled time, multiplies +4c by delta at 439a3c and dispatches 43bcc0 or 43b870 depending on wrapper equality with global 4f3a88. These are timed state/effect candidates, not proven vehicle position integration. Next map 44e300 and 43bcc0/43b870 semantics and callers/writers of 4f3a88. No runtime patch or tests; P2 unchanged.


### P2 190/191 Object3D and effect classification
Local objdump and raw PE string extraction verified SHA256 22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0. 44e300 diagnostics reference Object3d.c (4ddeac), null node (4dd9d4), null class data (4dd9bc); writes three arguments to [node+38]+54/58/5c, tests flag bit3 and float comparisons. Exact vector meaning unverified. 43bcc0 excludes state+5a0 nonzero and +60 modes4/5; 43b870 excludes mode4 and linked self-object; both route effect flags bits12/21 to 43b730/43b790. 43b730 initializes +48/+4c/+50/+54/+58 and replaces resource handle +5c via 45c040/45df70. Global 4f3a88 direct MOV writers 41fcf5,420a18,420dfb; next inspect their surrounding initialization to identify distinguished object. No vehicle translation proven, no runtime patch/tests; P2 unchanged.


### P2 190/191 object subsystem evidence
Local objdump verified retail SHA256 22423e0bb090b6be6e10bca7c1d851da7e3708c30d27687369d40f93987d0. 44e300 diagnostics reference Object3d.c at 4ddeac and null node/class data strings at 4dd9d4/4dd9bc; writes three arguments to [node+38]+54/58/5c, sets dirty flags and calls 44d990. 43bcc0 rejects state+5a0 nonzero and state+60 values4/5; 43b870 rejects state+60=4 and linked self-reference at 43b8d2. Both inspect source flags bits12/21. 43b5d0 adds or replaces state+f34, clamps against class+398 and zero, multiplies by class+39c into global4f3754 and calls411f10. Direct global4f3a88 writers 41fcf5,420a18,420dfb; last assigns wrapper when newly assigned object ID equals1. 420a18 also follows writes of state+444 to globals4f3ab0/4f3718/57da28. Next inspect 44e270 position getter candidate and callers writing its corresponding vector, plus 411f10 to classify effect. No verified vehicle integration or patch; P2 unchanged; no tests.


### P2 Object3d classification
Direct local objdump and PE string mapping: 44e300 references 4ddeac (D:\\Proj\\GameZRecoil\\zClass\\Object3d.c), 4dd9d4 (Null node pointer.), 4dd9bc (Null class data pointer). At 44e347/44e34c/44e356 writes three arguments to [node+38]+58/+54/+5c; sets flags and calls 44d990. Not proven position/velocity. 43bcc0 and 43b870 check state+60==4 (43bcc0 also 5); 43bcc0 additionally checks +5a0 and applies negated scalar via 43b5d0 at 43bd77. Candidate distinguished object global 4f3a88 direct MOV writers 41fcf5,420a18,420dfb. Next inspect writer contexts and 43b5d0 to establish identity and scalar semantics. No runtime patch/tests, P2 unchanged.


### P2 broad retail mapping 190–195
Actual objdump and PE data mapping of supplied executable SHA256 22423e0bb090b6be6e10bca10a7c2d851da7e3708c30d27687369d40f93987d0. 190: VehicleList string 4dc2d4 referenced 41f5be; vehicle.zrd 4dc35c referenced 41fe63/41fe83. Distinguished wrapper 4f3a88 cleared 41fcf5, assigned ESI 420a18, assigned wrapper for index1 420dfb. 43b5d0 adds/replaces state+f34, clamps to zero and linked definition+398, multiplies by definition+39c and sends to 411f10 (normalized HUD-like presentation, not movement). 192: MineData%03d at 4dd224 referenced 43cd66 in numbered resource construction loop; DummyMineData 4dd234 at 43cca5; trigger not established. 193: turret.cpp string 4dd19c referenced 437b25 in failed resource lookup diagnostic; success stores 4f3fd4 at 437b54; aiming/effects not established. 194: 42aadb reads linked definition+ a4, jump table 42ac6c maps 0 BASIC,1 FLY,2 SUB,3 TRACK,4 HOVER,5 AMPHIB; 422787 writes 4 to [ebx+a4]. This is type classification, not proven dynamic transition. 195: lock-on/no-ammo resource names 4e4590/4e4580 loaded 4b1231/4b1251 via 48cf70 and 4a0990; handles stored 779a74/779a8c at 4b124c/4b126c. Only direct handle readers found 4b04fc/4b0600, both call 49f960 with float1 at 4b0507/4b060b; lock-on cooldown compares 56bcac against 779a78 then updates deadline; no-ammo wrapper called 43c2bb. 195A source mapping complete for these two warnings; silence cause pending. No speculative fixes, no tests, P2 10/12 unchanged. Next inspect shared 49f960 and trace actual handles, 422787 context, mine trigger and turret update consumers. Preserve source-only preservation workflow.


### P2 195B warning playback gates
Direct objdump of supplied Recoil.exe: 49f960 returns zero if 56b2a4,56b2a0 or ECX is zero. Resource type [ecx]==1 dispatches 4a5230 -> 4a5250; otherwise 49fcf0 repeats gates, requires [ecx+0c]&8 at 49fd1d, resets +30 and multiplies resource gain +10 by *[56b3c4] and requested gain before 49fa10. Global writers: 4a12d5 sets 56b2a0=1; 4a12e1,4a148b,4a1fbc,4a1ff3 write 56b2a4. Type1 path checks global 56b420 and calls 4a5350 if zero; checks resource+0c and lookup 48cbd0 before proceeding. Next trace warning handles, resource type/flags, both globals and effective gain at actual playback; no verified silence cause yet. No runtime changes/tests, P2 unchanged.


### 195B warning playback gates
Direct objdump of supplied Recoil.exe: 49f960 returns zero if 56b2a4,56b2a0 or ECX is zero. Type [ECX]==1 dispatches 4a5230 then 4a5250; other types dispatch 49fcf0, which repeats gates and requires bit8 in byte [ECX+c] at 49fd1d. Gain at 49fd29–49fd40 is [ECX+10] * *[56b3c4] * requested gain, then calls 49fa10. Type1 path can reject at 4a5285 following 48cbd0 lookup. Global writers 4a12d5 (56b2a0=1), 4a12e1/4a148b/4a1fbc/4a1ff3 (56b2a4). Trace warning handle type, flags, globals, gain and downstream return before fixing; actual silence cause not established. No runtime changes/tests; P2 unchanged.


### 195B diagnostic checkpoint
446f2d8 extends existing RECOIL_WARNING_AUDIO_TRACE snapshots with low-byte flags and estimated source*master gain for non-type-1 objects (requested gain 1 at mapped warning sites). This is a snapshot, not actual playback return or buffer telemetry. Run existing hardware frontend with RECOIL_WARNING_AUDIO_TRACE=1 and reproduce warnings; collect WARNING_AUDIO_SNAPSHOT and RETAIL_WARNING. No compile/tests executed; no root cause established. P2 unchanged.
