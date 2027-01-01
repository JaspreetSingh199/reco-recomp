    // Scale verified decoded background-video frames and their restore bounds
    // from a shared, preallocated scratch buffer without mutating AVI state.
    core::arch::global_asm!(r#"
    .pushsection .text.recoil_menu_anim,"ax",@progbits
    .global recoil_menu_anim_start
    .global recoil_menu_anim_end
    .global recoil_menu_anim_bounds
recoil_menu_anim_start:
    // ESI is the verified custom-screen animation object. Preserve the
    // original fastcall arguments and build a temporary decoded header.
    push ebp
    mov ebp,esp
    push ebx
    push esi
    push edi
    sub esp,84
    mov [ebp-16],ecx
    mov [ebp-20],edx
    cmp ecx,[esi+0x34]
    jne .Lanim_original
    cmp edx,[esi+0x14]
    jne .Lanim_original
    mov eax,[ebp+8]
    cmp eax,[esi+0x18]
    jne .Lanim_original
    cmp dword ptr [ebp+16],0
    jne .Lanim_original
    call .Lanim_plan
    jc .Lanim_original
    mov [ebp-24],eax
    mov [ebp-28],edx
    lea edi,[ebp-96]
    mov esi,[ebp-16]
    mov ecx,14
    cld
    rep movsd
    mov eax,[ebp-24]
    mov [ebp-92],ax
    mov [ebp-44],eax
    mov ecx,[ebp-28]
    mov [ebp-90],cx
    imul eax,ecx
    add eax,eax
    mov [ebp-96],eax
    .byte 0xbf
    .global recoil_menu_anim_scratch
recoil_menu_anim_scratch:
    .long 0
    mov [ebp-80],edi
    mov dword ptr [ebp-32],0
.Lanim_row:
    mov ecx,[ebp-16]
    movzx eax,word ptr [ecx+6]
    imul eax,[ebp-32]
    xor edx,edx
    div dword ptr [ebp-28]
    imul eax,[ecx+0x34]
    mov esi,[ecx+0x10]
    lea esi,[esi+eax*2]
    mov ecx,[ecx+0x34]
    mov ebx,[ebp-24]
    xor edx,edx
.Lanim_col:
    mov ax,[esi]
    stosw
    add edx,ecx
    cmp edx,[ebp-24]
    jb .Lanim_col_next
    sub edx,[ebp-24]
    add esi,2
.Lanim_col_next:
    dec ebx
    jnz .Lanim_col
    inc dword ptr [ebp-32]
    mov eax,[ebp-32]
    cmp eax,[ebp-28]
    jb .Lanim_row
    lea ecx,[ebp-96]
    jmp .Lanim_draw
.Lanim_original:
    mov ecx,[ebp-16]
.Lanim_draw:
    mov edx,[ebp-20]
    push dword ptr [ebp+16]
    push dword ptr [ebp+12]
    push dword ptr [ebp+8]
    .byte 0xb8
    .global recoil_menu_anim_draw
recoil_menu_anim_draw:
    .long 0x0048f500
    call eax
    add esp,84
    pop edi
    pop esi
    pop ebx
    pop ebp
    ret 12

recoil_menu_anim_bounds:
    // Existing rectangle computation supplies one mutable local RECT.
    // Match the very same guarded draw dimensions, then tail-call setter.
    call .Lanim_plan
    jc .Lanim_bounds_original
    mov ecx,[esp+4]
    add eax,[esi+0x14]
    add edx,[esi+0x18]
    mov [ecx+8],eax
    mov [ecx+12],edx
.Lanim_bounds_original:
    mov ecx,esi
    mov edx,[esi]
    jmp dword ptr [edx+0x1c]

.Lanim_plan:
    push ebx
    push edi
    cmp dword ptr [esi],0x004d4248
    jne .Lanim_no
    mov edi,[esi+0x34]
    test edi,edi
    jz .Lanim_no
    // AVI constructor 46413d allocates a decoded image, sets its byte
    // count, dimensions, stride, and clears palette, alpha and surface.
    cmp dword ptr [edi+0x30],0
    jne .Lanim_no
    cmp dword ptr [edi+0x18],0
    jne .Lanim_no
    cmp dword ptr [edi+0x14],0
    jne .Lanim_no
    cmp dword ptr [edi+0x10],0
    je .Lanim_no
    mov eax,[edi+0x48]
    test eax,eax
    jz .Lanim_no
    cmp word ptr [eax+0x0e],16
    jne .Lanim_no
    movzx eax,word ptr [edi+4]
    test eax,eax
    jz .Lanim_no
    cmp eax,2048
    ja .Lanim_no
    cmp [edi+0x34],eax
    jne .Lanim_no
    movzx ecx,word ptr [edi+6]
    test ecx,ecx
    jz .Lanim_no
    cmp ecx,2048
    ja .Lanim_no
    imul eax,ecx
    add eax,eax
    cmp [edi],eax
    jb .Lanim_no
    mov eax,[esi+0x14]
    or eax,[esi+0x18]
    js .Lanim_no
    .byte 0xbb
    .global recoil_menu_anim_scale
recoil_menu_anim_scale:
    .long 100
    movzx eax,word ptr [edi+4]
    imul eax,ebx
    add eax,50
    xor edx,edx
    mov ecx,100
    div ecx
    cmp eax,2048
    ja .Lanim_no
    push eax
    add eax,[esi+0x14]
    jc .Lanim_wfail
    .byte 0x3d
    .global recoil_menu_anim_width
recoil_menu_anim_width:
    .long 640
    ja .Lanim_wfail
    mov edx,[esi+0x1c]
    test edx,edx
    jz .Lanim_width_ok
    movsx edx,word ptr [edx+4]
    test edx,edx
    jle .Lanim_wfail
    cmp eax,edx
    ja .Lanim_wfail
.Lanim_width_ok:
    movzx eax,word ptr [edi+6]
    imul eax,ebx
    add eax,50
    xor edx,edx
    div ecx
    cmp eax,2048
    ja .Lanim_wfail
    mov ebx,eax
    add eax,[esi+0x18]
    jc .Lanim_wfail
    .byte 0x3d
    .global recoil_menu_anim_height
recoil_menu_anim_height:
    .long 480
    ja .Lanim_wfail
    mov edx,[esi+0x1c]
    test edx,edx
    jz .Lanim_plan_ok
    movsx edx,word ptr [edx+6]
    test edx,edx
    jle .Lanim_wfail
    cmp eax,edx
    ja .Lanim_wfail
.Lanim_plan_ok:
    mov edx,ebx
    pop eax
    pop edi
    pop ebx
    clc
    ret
.Lanim_wfail:
    add esp,4
.Lanim_no:
    pop edi
    pop ebx
    stc
    ret
recoil_menu_anim_end:
    .popsection
"#);
