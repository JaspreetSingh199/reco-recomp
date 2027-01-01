

    // The shared button binder finishes all four label-state vectors before
    // the alternate class derives its cached hit rectangle. Move text-only
    // controls here, not in the later bitmap postbind transaction.
    core::arch::global_asm!(r#"
    .pushsection .text.recoil_text_layout,"ax",@progbits
    .global recoil_text_layout_start
    .global recoil_text_layout_entry
    .global recoil_text_layout_end
recoil_text_layout_start:
.Ltl_core:
    push ebp
    mov ebp,esp
    push ebx
    push esi
    push edi
    sub esp,416
    mov esi,ecx
    mov eax,[esi]
    cmp dword ptr [eax+0x80],0x00404e80
    jne .Ltl_done
    cmp dword ptr [eax+0x7c],0x004b59f0
    je .Ltl_check
    cmp dword ptr [eax+0x7c],0x004b8850
    jne .Ltl_done
.Ltl_check:
    // No bitmap, alternate-state bitmap or independently restored area.
    mov eax,[esi+0x3c]
    or eax,[esi+0xdc]
    or eax,[esi+0xe0]
    or eax,[esi+0xe4]
    or eax,[esi+0xf4]
    or eax,[esi+0x1c]
    jnz .Ltl_done
    mov dword ptr [ebp-16],0
    mov dword ptr [ebp-20],0x110
.Ltl_vector:
    mov eax,[ebp-20]
    mov ebx,[esi+eax]
    mov edx,[esi+eax+4]
    cmp ebx,edx
    je .Ltl_next_vector
    test ebx,ebx
    jz .Ltl_done
    cmp edx,[esi+eax+8]
    ja .Ltl_done
    sub edx,ebx
    jbe .Ltl_done
    test edx,3
    jnz .Ltl_done
    cmp edx,128
    ja .Ltl_done
    add edx,ebx
    mov [ebp-24],edx
.Ltl_label:
    mov edi,[ebx]
    test edi,edi
    jz .Ltl_done
    cmp dword ptr [edi],0x004cd388
    jne .Ltl_done
    cmp dword ptr [edi+0x278],0
    jne .Ltl_done
    cmp dword ptr [edi+0x1c],0
    jne .Ltl_done
    cmp dword ptr [edi+0x270],0
    je .Ltl_measure
    mov ecx,edi
    mov eax,[edi]
    call dword ptr [eax+0x90]
    cmp dword ptr [edi+0x270],0
    jne .Ltl_done
.Ltl_measure:
    mov ecx,[ebp-16]
    cmp ecx,32
    jae .Ltl_done
    lea edx,[ebp-428]
.Ltl_unique:
    test ecx,ecx
    jz .Ltl_record
    cmp [edx],edi
    je .Ltl_done
    add edx,12
    dec ecx
    jmp .Ltl_unique
.Ltl_record:
    mov [edx],edi
    mov [ebp-28],edx
    mov ecx,[edi+0x14]
    cmp ecx,-4096
    jl .Ltl_done
    cmp ecx,4096
    jg .Ltl_done
    mov edx,[edi+0x18]
    cmp edx,-4096
    jl .Ltl_done
    cmp edx,4096
    jg .Ltl_done
    .byte 0xb8
    .global recoil_text_layout_coords
recoil_text_layout_coords:
    .long 0
    call eax
    mov ecx,[ebp-28]
    mov [ecx+4],eax
    mov [ecx+8],edx
    mov ecx,[edi+0x25c]
    test ecx,ecx
    jle .Ltl_done
    mov [ebp-32],ecx
    cmp dword ptr [edi+0x144],0
    je .Ltl_left
    cmp dword ptr [edi+0x144],1
    jne .Ltl_right
    shr ecx,1
    jmp .Ltl_offset
.Ltl_right:
    cmp dword ptr [edi+0x144],2
    jne .Ltl_done
.Ltl_offset:
    sub eax,ecx
    jo .Ltl_done
.Ltl_left:
    test eax,eax
    js .Ltl_done
    add eax,[ebp-32]
    jo .Ltl_done
    .byte 0x3d
    .global recoil_text_layout_width
recoil_text_layout_width:
    .long 640
    ja .Ltl_done
    test edx,edx
    js .Ltl_done
    mov ecx,[edi+0x260]
    test ecx,ecx
    jle .Ltl_done
    add edx,ecx
    jo .Ltl_done
    .byte 0x81,0xfa
    .global recoil_text_layout_height
recoil_text_layout_height:
    .long 480
    ja .Ltl_done
    inc dword ptr [ebp-16]
    add ebx,4
    cmp ebx,[ebp-24]
    jb .Ltl_label
.Ltl_next_vector:
    add dword ptr [ebp-20],16
    cmp dword ptr [ebp-20],0x150
    jb .Ltl_vector
    // All states must fit before moving any label.
    lea edi,[ebp-428]
    mov ebx,[ebp-16]
.Ltl_publish:
    test ebx,ebx
    jz .Ltl_done
    mov ecx,[edi]
    mov eax,[ecx]
    push dword ptr [edi+8]
    push dword ptr [edi+4]
    call dword ptr [eax+0xc]
    add edi,12
    dec ebx
    jmp .Ltl_publish
.Ltl_done:
    add esp,416
    pop edi
    pop esi
    pop ebx
    pop ebp
    ret
recoil_text_layout_entry:
    // Stack is still the verified original binder frame. Restrict entry
    // to the custom-screen binder or its alternate cached-hit subclass.
    cmp dword ptr [esp+0x40],0x004ba0a2
    je .Ltl_apply
    cmp dword ptr [esp+0x40],0x004b8865
    jne .Ltl_tail
    // The alternate class may provide an explicit rectangle instead of
    // measured bounds. Keep that custom layout intact until its offsets
    // can be transformed together with the label geometry.
    mov ecx,[esp+0x44]
    test ecx,ecx
    jz .Ltl_tail
    mov edx,0x004e4770
    mov eax,0x0048cf70
    call eax
    test eax,eax
    jnz .Ltl_tail
.Ltl_apply:
    mov ecx,edi
    call .Ltl_core
.Ltl_tail:
    mov ecx,[esp+0x34]
    pop ebx
    pop ebp
    pop edi
    push 0x004b6fa8
    ret
recoil_text_layout_end:
    .popsection
"#);

    // Shared left-anchored 640x480 custom-screen layout. The original
    // vertical origin centers the logical canvas; scale around the same
    // center rather than multiplying the display-relative margin.
    core::arch::global_asm!(r#"
    .pushsection .text.recoil_menu_layout,"ax",@progbits
    .global recoil_menu_layout_start
    .global recoil_menu_layout_end
recoil_menu_layout_start:
    push ebx
    push esi
    mov esi,edx
    mov eax,ecx
    .byte 0xbb
    .global recoil_menu_layout_scale
recoil_menu_layout_scale:
    .long 100
    cmp ebx,100
    je .Lmenu_layout_done
    cmp ecx,-4096
    jl .Lmenu_layout_done
    cmp ecx,4096
    jg .Lmenu_layout_done
    cmp edx,-4096
    jl .Lmenu_layout_done
    cmp edx,4096
    jg .Lmenu_layout_done
    call .Lmenu_layout_axis
    push eax
    mov eax,esi
    .byte 0x2d
    .global recoil_menu_layout_center_sub
recoil_menu_layout_center_sub:
    .long 240
    call .Lmenu_layout_axis
    .byte 0x05
    .global recoil_menu_layout_center_add
recoil_menu_layout_center_add:
    .long 240
    mov esi,eax
    pop eax
.Lmenu_layout_done:
    mov edx,esi
    pop esi
    pop ebx
    ret
.Lmenu_layout_axis:
    imul eax,ebx
    test eax,eax
    js .Lmenu_layout_negative
    add eax,50
    jmp .Lmenu_layout_div
.Lmenu_layout_negative:
    sub eax,50
.Lmenu_layout_div:
    cdq
    mov ecx,100
    idiv ecx
    ret
recoil_menu_layout_end:
    .popsection
"#);

    // A shared position-setter adapter for the background text, explicit
    // primitive and decoded background-video bind sites. The normal virtual
    // setter still owns position/dirty state and consumes the two arguments.
    core::arch::global_asm!(r#"
    .pushsection .text.recoil_menu_position,"ax",@progbits
    .global recoil_menu_position_start
    .global recoil_menu_position_end
recoil_menu_position_start:
    mov ecx,[esp+4]
    mov edx,[esp+8]
    .byte 0xb8
    .global recoil_menu_position_layout
recoil_menu_position_layout:
    .long 0
    call eax
    mov [esp+4],eax
    mov [esp+8],edx
    mov ecx,esi
    mov edx,[esi]
    jmp dword ptr [edx+0xc]
recoil_menu_position_end:
    .popsection
"#);


    // Scale explicit WORDWRAP bounds with the same DPI as fonts and
    // positions. The original setter consumes the caller-local RECT.
    core::arch::global_asm!(r#"
    .pushsection .text.recoil_menu_wrap,"ax",@progbits
    .global recoil_menu_wrap_start
    .global recoil_menu_wrap_end
recoil_menu_wrap_start:
    push ebx
    push esi
    mov esi,ecx
    mov edx,[esi]
    cmp dword ptr [edx+0x6c],0x0040bec0
    jne .Lwrap_tail
    mov ebx,[esp+12]
    cmp dword ptr [ebx],0
    jne .Lwrap_tail
    cmp dword ptr [ebx+4],0
    jne .Lwrap_tail
    mov eax,[ebx+8]
    test eax,eax
    jle .Lwrap_tail
    cmp eax,4096
    ja .Lwrap_tail
    mov edx,[ebx+12]
    test edx,edx
    jle .Lwrap_tail
    cmp edx,4096
    ja .Lwrap_tail
    push edx
    call .Lwrap_round
    .byte 0x3d
    .global recoil_menu_wrap_width
recoil_menu_wrap_width:
    .long 640
    ja .Lwrap_reject
    mov ecx,eax
    pop eax
    push ecx
    call .Lwrap_round
    .byte 0x3d
    .global recoil_menu_wrap_height
recoil_menu_wrap_height:
    .long 480
    ja .Lwrap_reject
    pop ecx
    mov [ebx+8],ecx
    mov [ebx+12],eax
    jmp .Lwrap_tail
.Lwrap_reject:
    add esp,4
.Lwrap_tail:
    mov ecx,esi
    mov edx,[esi]
    pop esi
    pop ebx
    jmp dword ptr [edx+0x6c]
.Lwrap_round:
    .byte 0x69,0xc0
    .global recoil_menu_wrap_scale
recoil_menu_wrap_scale:
    .long 100
    add eax,50
    xor edx,edx
    mov ecx,100
    div ecx
    ret
recoil_menu_wrap_end:
    .popsection
"#);

    // Briefing locator keeps its original logical radius and decay state.
    // Only the draw call, its restore rectangle and its hit test consume
    // the DPI-adjusted radius; no change to the original animation clock.
    core::arch::global_asm!(r#"
    .pushsection .text.recoil_locator,"ax",@progbits
    .global recoil_locator_start
    .global recoil_locator_bounds
    .global recoil_locator_hit
    .global recoil_locator_end
recoil_locator_start:
    push esi
    mov esi,ecx
    push dword ptr [esi+0x34]
    mov eax,[esi+0x34]
    call .Llocator_round
    mov [esi+0x34],eax
    mov ecx,esi
    .byte 0xb8
    .global recoil_locator_draw
recoil_locator_draw:
    .long 0x004bc4c0
    call eax
    pop eax
    mov [esi+0x34],eax
    pop esi
    ret
recoil_locator_bounds:
    // Inline entry in the original update, ESI=this. Keep EDI pushed
    // on the original frame and leave EAX as the new bottom edge.
    push edi
    mov eax,[esi+0x34]
    call .Llocator_round
    mov edi,eax
    mov ecx,esi
    mov edx,[esi]
    call dword ptr [edx+0x64]
    sub eax,edi
    mov [esi+0x20],eax
    mov ecx,esi
    mov edx,[esi]
    call dword ptr [edx+0x68]
    sub eax,edi
    mov [esi+0x24],eax
    mov ecx,esi
    mov edx,[esi]
    call dword ptr [edx+0x64]
    lea eax,[eax+edi+1]
    mov [esi+0x28],eax
    mov ecx,esi
    mov edx,[esi]
    call dword ptr [edx+0x68]
    lea eax,[eax+edi+1]
    // The unchanged tail reloads the *logical* radius for its decay.
    push 0x00403cfc
    ret
recoil_locator_hit:
    push ebx
    push esi
    mov esi,ecx
    mov eax,[esi+0x34]
    call .Llocator_round
    mov ebx,eax
    test ebx,ebx
    jle .Llocator_miss
    cmp ebx,12288
    ja .Llocator_miss
    mov eax,[esp+12]
    sub eax,[esi+0x14]
    jo .Llocator_miss
    cmp eax,ebx
    jge .Llocator_miss
    mov ecx,ebx
    neg ecx
    cmp eax,ecx
    jle .Llocator_miss
    mov edx,[esp+16]
    sub edx,[esi+0x18]
    jo .Llocator_miss
    cmp edx,ebx
    jge .Llocator_miss
    cmp edx,ecx
    jle .Llocator_miss
    imul eax,eax
    imul edx,edx
    add eax,edx
    imul ebx,ebx
    cmp eax,ebx
    setl al
    movzx eax,al
    jmp .Llocator_return
.Llocator_miss:
    xor eax,eax
.Llocator_return:
    pop esi
    pop ebx
    ret 8
.Llocator_round:
    test eax,eax
    jle .Llocator_identity
    cmp eax,4096
    ja .Llocator_identity
    .byte 0x69,0xc0
    .global recoil_locator_scale
recoil_locator_scale:
    .long 100
    add eax,50
    xor edx,edx
    mov ecx,100
    div ecx
.Llocator_identity:
    ret
recoil_locator_end:
    .popsection
"#);
