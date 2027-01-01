    // NANITE has three visual objects sharing exactly one owned image.
    // Perform the original binding first, then resize the owner once and
    // transform measured child positions and the root RECT together.
    core::arch::global_asm!(r#"
    .pushsection .text.recoil_nanite,"ax",@progbits
    .global recoil_nanite_start
    .global recoil_nanite_end
recoil_nanite_start:
    push ebp
    mov ebp, esp
    push ebx
    push esi
    push edi
    sub esp, 68
    mov [ebp-16], ecx
    push dword ptr [ebp+8]
    .byte 0xb8
    .global recoil_nanite_init
recoil_nanite_init:
    .long 0x0040f2e0
    call eax
    mov [ebp-20], eax
    mov esi, [ebp-16]
    cmp dword ptr [esi], 0x004ce870
    jne .Lnanite_done
    cmp dword ptr [esi+0x1c], 0
    jne .Lnanite_done
    lea edi, [esi+0x3c]
    cmp dword ptr [edi+0x34], 1
    jne .Lnanite_done
    mov eax, [edi+0x3c]
    test eax, eax
    jz .Lnanite_done
    mov [ebp-32], eax
    mov ecx, 3
.Lnanite_children:
    cmp dword ptr [edi], 0x004d3428
    jne .Lnanite_done
    cmp [edi+0x3c], eax
    jne .Lnanite_done
    cmp dword ptr [edi+0x38], 0
    jne .Lnanite_done
    cmp dword ptr [edi+0x48], 0
    jne .Lnanite_done
    cmp ecx, 3
    je .Lnanite_child_next
    cmp dword ptr [edi+0x34], 0
    jne .Lnanite_done
.Lnanite_child_next:
    add edi, 0xbc
    dec ecx
    jnz .Lnanite_children
    // Screen delta is render width minus 640, as set by 40f94d.
    .byte 0xa1
    .global recoil_nanite_delta
recoil_nanite_delta:
    .long 0x004e61f0
    cmp eax, -640
    jl .Lnanite_done
    cmp eax, 4096
    jg .Lnanite_done
    cdq
    sub eax, edx
    sar eax, 1
    add eax, 320
    mov [ebp-24], eax
    .byte 0xbb
    .global recoil_nanite_scale
recoil_nanite_scale:
    .long 100
    // Precompute all coordinates before any pixel allocation.
    mov edi, esi
    lea esi, [ebp-80]
    mov ecx, 4
.Lnanite_positions:
    mov eax, [edi+0x14]
    sub eax, [ebp-24]
    call .Lnanite_round
    jc .Lnanite_done
    add eax, [ebp-24]
    mov [esi], eax
    mov eax, [edi+0x18]
    call .Lnanite_round
    jc .Lnanite_done
    mov [esi+4], eax
    add esi, 8
    cmp ecx, 4
    jne .Lnanite_next_child
    add edi, 0x3c
    jmp .Lnanite_next_position
.Lnanite_next_child:
    add edi, 0xbc
.Lnanite_next_position:
    dec ecx
    jnz .Lnanite_positions
    mov edi, [ebp-16]
    mov eax, [edi+0x20]
    cmp eax, [edi+0x28]
    jge .Lnanite_done
    mov eax, [edi+0x24]
    cmp eax, [edi+0x2c]
    jge .Lnanite_done
    lea edi, [edi+0x20]
    lea esi, [ebp-48]
    mov ecx, 4
.Lnanite_rect:
    mov eax, [edi]
    test ecx, 1
    jnz .Lnanite_y
    sub eax, [ebp-24]
.Lnanite_y:
    call .Lnanite_round
    jc .Lnanite_done
    test ecx, 1
    jnz .Lnanite_rect_store
    add eax, [ebp-24]
.Lnanite_rect_store:
    mov [esi], eax
    add esi, 4
    add edi, 4
    dec ecx
    jnz .Lnanite_rect
    mov edi, [ebp-32]
    mov eax, [edi+16]
    mov [ebp-28], eax
    mov ecx, edi
    .byte 0xb8
    .global recoil_nanite_resize
recoil_nanite_resize:
    .long 0
    call eax
    mov eax, [edi+16]
    cmp eax, [ebp-28]
    je .Lnanite_done
    // One backing allocation changed; all references retain their header.
    mov esi, [ebp-16]
    lea edi, [ebp-80]
    mov ebx, 4
.Lnanite_publish:
    mov ecx, esi
    push dword ptr [edi+4]
    push dword ptr [edi]
    mov eax, [ecx]
    call dword ptr [eax+0x0c]
    add edi, 8
    cmp ebx, 4
    jne .Lnanite_publish_child
    add esi, 0x3c
    jmp .Lnanite_publish_next
.Lnanite_publish_child:
    add esi, 0xbc
.Lnanite_publish_next:
    dec ebx
    jnz .Lnanite_publish
    lea eax, [ebp-48]
    push eax
    push 0
    mov ecx, [ebp-16]
    mov eax, [ecx]
    call dword ptr [eax+0x18]
.Lnanite_done:
    mov eax, [ebp-20]
    add esp, 68
    pop edi
    pop esi
    pop ebx
    pop ebp
    ret 4
.Lnanite_round:
    cmp eax, -4096
    jl .Lnanite_bad_coord
    cmp eax, 4096
    jg .Lnanite_bad_coord
    imul eax, ebx
    test eax, eax
    js .Lnanite_negative
    add eax, 50
    jmp .Lnanite_div
.Lnanite_negative:
    sub eax, 50
.Lnanite_div:
    push ecx
    mov ecx, 100
    cdq
    idiv ecx
    pop ecx
    clc
    ret
.Lnanite_bad_coord:
    stc
    ret
recoil_nanite_end:
    .popsection
"#);
    // At the verified SENSOR initializer call, the original routine halves
    // the origin and size independently. For two odd values this loses one
    // pixel compared with halving both endpoints of the exclusion RECT.
    // Adjust only the half-resolution path and restore the full-size
    // published endpoints so software/HUD coordinates remain unchanged.
    core::arch::global_asm!(r#"
    .pushsection .text.recoil_sensor_edges,"ax",@progbits
    .global recoil_sensor_edges_start
    .global recoil_sensor_edges_end
recoil_sensor_edges_start:
    push ebp
    mov ebp,esp
    push ebx
    push esi
    push edi
    sub esp,20
    mov [ebp-16],ecx
    mov [ebp-20],edx
    mov esi,[ebp+8]
    mov edi,[ebp+12]
    mov dword ptr [ebp-24],0
    mov dword ptr [ebp-28],0
    cmp ecx,0
    jl .Lsensor_call
    cmp edx,0
    jl .Lsensor_call
    cmp esi,1
    jl .Lsensor_call
    cmp edi,1
    jl .Lsensor_call
    cmp ecx,4096
    ja .Lsensor_call
    cmp edx,4096
    ja .Lsensor_call
    cmp esi,4096
    ja .Lsensor_call
    cmp edi,4096
    ja .Lsensor_call
    .byte 0xb8
    .global recoil_sensor_edges_mode
recoil_sensor_edges_mode:
    .long 0x00408380
    call eax
    test eax,eax
    jz .Lsensor_call
    mov eax,[ebp-16]
    and eax,esi
    and eax,1
    add esi,eax
    mov [ebp-24],eax
    mov eax,[ebp-20]
    and eax,edi
    and eax,1
    add edi,eax
    mov [ebp-28],eax
.Lsensor_call:
    push edi
    push esi
    mov ecx,[ebp-16]
    mov edx,[ebp-20]
    .byte 0xb8
    .global recoil_sensor_edges_original
recoil_sensor_edges_original:
    .long 0x00410d10
    call eax
    mov ebx,eax
    .byte 0xba
    .global recoil_sensor_edges_rect
recoil_sensor_edges_rect:
    .long 0x004e6ab0
    mov eax,[ebp-24]
    sub [edx+8],eax
    mov eax,[ebp-28]
    sub [edx+12],eax
    mov eax,ebx
    add esp,20
    pop edi
    pop esi
    pop ebx
    pop ebp
    ret 8
recoil_sensor_edges_end:
    .popsection
"#);
