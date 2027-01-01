    // Scale a measured UI group as a transaction. All original images are
    // supplied by the guest; keep the group's offsets and pixels unchanged if
    // any header, alias, dimension or allocation fails validation.
    core::arch::global_asm!(r#"
    .pushsection .text.recoil_ui_group,"ax",@progbits
    .global recoil_ui_group_start
    .global recoil_ui_group_end
recoil_ui_group_start:
    push ebp
    mov ebp, esp
    push ebx
    push esi
    push edi
    sub esp, 720
    mov [ebp-16], ecx
    .byte 0xb8
    .global recoil_ui_group_count
recoil_ui_group_count:
    .long 3
    mov [ebp-20], eax
    .byte 0xb8
    .global recoil_ui_group_scale
recoil_ui_group_scale:
    .long 100
    mov [ebp-24], eax
    .byte 0xb8
    .global recoil_ui_group_anchor
recoil_ui_group_anchor:
    .long 0xd8
    mov [ebp-28], eax
    xor ebx, ebx
    // Anchor zero is the bounded leaf-button transaction: the caller
    // supplies a bounded compact list of independently owned headers.
    test eax,eax
    jnz .Lgroup_anchored
    mov ecx,[ebp-16]
    mov eax,[ecx]
    cmp eax,1
    jb .Lgroup_fail
    cmp eax,[ebp-20]
    ja .Lgroup_fail
    mov [ebp-20],eax
    jmp .Lgroup_prepare
.Lgroup_anchored:
    // The retail layout adds screen-size deltas to 640x480 coordinates.
    // Scale displacement from the original anchor, not its absolute position.
    mov dword ptr [ebp-728], 320
    mov dword ptr [ebp-732], 0
    cmp dword ptr [ebp-20], 3
    jne .Lgroup_anchor_ready
    mov dword ptr [ebp-728], 640
    mov dword ptr [ebp-732], 480
.Lgroup_anchor_ready:
    // Bound signed anchor offsets before multiplying; round symmetrically.
    mov edi, [ebp-16]
    add edi, eax
    mov eax, [edi]
    cmp eax, -4096
    jl .Lgroup_fail
    cmp eax, 4096
    jg .Lgroup_fail
    sub eax, [ebp-728]
    imul eax, [ebp-24]
    test eax, eax
    js .Lgroup_xneg
    add eax, 50
    jmp .Lgroup_xdiv
.Lgroup_xneg:
    sub eax, 50
.Lgroup_xdiv:
    cdq
    mov ecx, 100
    idiv ecx
    add eax, [ebp-728]
    mov [ebp-720], eax
    mov eax, [edi+4]
    cmp eax, -4096
    jl .Lgroup_fail
    cmp eax, 4096
    jg .Lgroup_fail
    sub eax, [ebp-732]
    imul eax, [ebp-24]
    test eax, eax
    js .Lgroup_yneg
    add eax, 50
    jmp .Lgroup_ydiv
.Lgroup_yneg:
    sub eax, 50
.Lgroup_ydiv:
    cdq
    idiv ecx
    add eax, [ebp-732]
    mov [ebp-724], eax
.Lgroup_prepare:
    lea esi, [ebp-704]
    mov eax, ebx
    shl eax, 5
    add esi, eax
    mov edi, [ebp-16]
    lea edi, [edi+ebx*4+0xbc]
    cmp dword ptr [ebp-28],0
    je .Lgroup_field
    cmp ebx, 5
    jb .Lgroup_field
    add edi, 8
.Lgroup_field:
    mov edi, [edi]
    test edi, edi
    jz .Lgroup_fail
    mov [esi], edi
    test byte ptr [edi+9], 0x20
    jz .Lgroup_fail
    test byte ptr [edi+9], 2
    jnz .Lgroup_fail
    cmp dword ptr [edi+20], 0
    jne .Lgroup_fail
    cmp dword ptr [edi+48], 0
    jne .Lgroup_fail
    mov edx, [edi+16]
    test edx, edx
    jz .Lgroup_fail
    mov [esi+4], edx
    // Reject shared headers/backing allocations. The owner will free each.
    lea ecx, [ebp-704]
.Lgroup_alias:
    cmp ecx, esi
    je .Lgroup_dims
    cmp [ecx], edi
    je .Lgroup_fail
    cmp [ecx+4], edx
    je .Lgroup_fail
    add ecx, 32
    jmp .Lgroup_alias
.Lgroup_dims:
    movzx eax, word ptr [edi+4]
    test eax, eax
    jz .Lgroup_fail
    cmp eax, 4096
    ja .Lgroup_fail
    cmp [edi+52], eax
    jne .Lgroup_fail
    mov [esi+12], eax
    movzx ecx, word ptr [edi+6]
    test ecx, ecx
    jz .Lgroup_fail
    cmp ecx, 4096
    ja .Lgroup_fail
    mov [esi+16], ecx
    imul eax, ecx
    cmp [edi], eax
    jne .Lgroup_fail
    mov eax, 1
    cmp word ptr [edi+14], 0
    jne .Lgroup_bpp
    movzx eax, byte ptr [edi+9]
    and eax, 1
    inc eax
.Lgroup_bpp:
    mov [esi+28], eax
    mov eax, [esi+12]
    imul eax, [ebp-24]
    add eax, 50
    xor edx, edx
    mov ecx, 100
    div ecx
    cmp eax, 4096
    ja .Lgroup_fail
    mov [esi+20], eax
    mov eax, [esi+16]
    imul eax, [ebp-24]
    add eax, 50
    xor edx, edx
    div ecx
    cmp eax, 4096
    ja .Lgroup_fail
    mov [esi+24], eax
    imul eax, [esi+20]
    imul eax, [esi+28]
    push eax
    .byte 0xff,0x15
    .global recoil_ui_group_malloc
recoil_ui_group_malloc:
    .long 0x004cc5dc
    add esp, 4
    test eax, eax
    jz .Lgroup_fail
    cmp eax, [esi+4]
    je .Lgroup_fail
    mov [esi+8], eax
    mov edi, eax
    mov dword ptr [ebp-708], 0
.Lgroup_row:
    mov eax, [ebp-708]
    imul eax, [esi+16]
    xor edx, edx
    div dword ptr [esi+24]
    imul eax, [esi+12]
    imul eax, [esi+28]
    add eax, [esi+4]
    mov [ebp-716], eax
    mov dword ptr [ebp-712], 0
.Lgroup_col:
    mov eax, [ebp-712]
    imul eax, [esi+12]
    xor edx, edx
    div dword ptr [esi+20]
    imul eax, [esi+28]
    add eax, [ebp-716]
    mov dl, [eax]
    mov [edi], dl
    inc edi
    cmp dword ptr [esi+28], 1
    je .Lgroup_next
    mov dl, [eax+1]
    mov [edi], dl
    inc edi
.Lgroup_next:
    inc dword ptr [ebp-712]
    mov eax, [ebp-712]
    cmp eax, [esi+20]
    jb .Lgroup_col
    inc dword ptr [ebp-708]
    mov eax, [ebp-708]
    cmp eax, [esi+24]
    jb .Lgroup_row
    inc ebx
    cmp ebx, [ebp-20]
    jb .Lgroup_prepare

    // All allocations succeeded. Publish all headers and anchor offsets
    // before releasing any old pixel storage.
    lea esi, [ebp-704]
    mov ecx, ebx
.Lgroup_publish:
    mov edi, [esi]
    mov eax, [esi+20]
    mov [edi+4], ax
    mov [edi+52], eax
    mov edx, [esi+24]
    mov [edi+6], dx
    imul eax, edx
    mov [edi], eax
    mov eax, [esi+8]
    mov [edi+16], eax
    add esi, 32
    dec ecx
    jnz .Lgroup_publish
    cmp dword ptr [ebp-28],0
    je .Lgroup_no_anchor_publish
    mov edi, [ebp-16]
    add edi, [ebp-28]
    mov eax, [ebp-720]
    mov [edi], eax
    mov eax, [ebp-724]
    mov [edi+4], eax
.Lgroup_no_anchor_publish:
    mov edi, 4
    // Keep the original and scaled layout entry points separate. The
    // selected target survives allocator callbacks in a local stack slot.
    .byte 0xb8
    .global recoil_ui_group_layout_scaled
recoil_ui_group_layout_scaled:
    .long 0
    mov [ebp-20], eax
    jmp .Lgroup_release
.Lgroup_fail:
    mov edi, 8
    .byte 0xb8
    .global recoil_ui_group_layout_original
recoil_ui_group_layout_original:
    .long 0
    mov [ebp-20], eax
.Lgroup_release:
    test ebx, ebx
    jz .Lgroup_tail
    dec ebx
    mov eax, ebx
    shl eax, 5
    lea esi, [ebp-704]
    add esi, eax
    push dword ptr [esi+edi]
    .byte 0xff,0x15
    .global recoil_ui_group_free
recoil_ui_group_free:
    .long 0x004cc5b4
    add esp, 4
    jmp .Lgroup_release
.Lgroup_tail:
    cmp dword ptr [ebp-28],0
    jne .Lgroup_layout_tail
    xor eax,eax
    cmp edi,4
    sete al
    add esp,272
    pop edi
    pop esi
    pop ebx
    pop ebp
    ret
.Lgroup_layout_tail:
    mov ecx, [ebp-16]
    mov eax, [ebp-20]
    add esp, 720
    pop edi
    pop esi
    pop ebx
    pop ebp
    jmp eax
recoil_ui_group_end:
    .popsection
"#);
