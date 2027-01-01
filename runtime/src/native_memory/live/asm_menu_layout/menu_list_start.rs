

    // The original command list allocates its row objects only after
    // parsing the selected anchor, spacing and upper/lower offsets.
    // Adjust that one geometry before retail lays out the rows.
    core::arch::global_asm!(r#"
    .pushsection .text.recoil_menu_list,"ax",@progbits
    .global recoil_menu_list_start
    .global recoil_menu_list_end
recoil_menu_list_start:
    push ebp
    mov ebp,esp
    push ebx
    push esi
    push edi
    sub esp,268
    mov esi,ecx
    mov eax,[esi]
    cmp dword ptr [eax+0x7c],0x004b8de0
    jne .Lml_fail
    cmp dword ptr [eax+0x2c],0x004b70b0
    jne .Lml_fail
    cmp dword ptr [eax+0xc],0x004b3dd0
    jne .Lml_fail
    cmp dword ptr [esi+0x418],0
    jne .Lml_fail
    cmp dword ptr [esi+0x42c],15
    jne .Lml_fail
    cmp dword ptr [esi+0x434],0
    jne .Lml_fail
    cmp dword ptr [esi+0x438],0xc1c80000
    jne .Lml_fail
    cmp dword ptr [esi+0x43c],0
    jne .Lml_fail
    cmp dword ptr [esi+0x440],0x41900000
    jne .Lml_fail
    cmp dword ptr [esi+0x48],0
    jne .Lml_fail
    cmp dword ptr [esi+0x38],0
    jne .Lml_fail
    // Original command lists have no ordinary/checked label children.
    mov eax,[esi+0x150]
    or eax,[esi+0x154]
    or eax,[esi+0x15c]
    or eax,[esi+0x160]
    or eax,[esi+0xe0]
    jnz .Lml_fail
    mov ecx,[esi+0xbc]
    mov edx,[esi+0xc0]
    cmp ecx,0
    jl .Lml_fail
    cmp ecx,4096
    jg .Lml_fail
    cmp edx,0
    jl .Lml_fail
    cmp edx,4096
    jg .Lml_fail
    .byte 0xb8
    .global recoil_menu_list_layout
recoil_menu_list_layout:
    .long 0
    call eax
    mov [ebp-16],eax
    mov [ebp-20],edx
    test eax,eax
    js .Lml_fail
    .byte 0x3d
    .global recoil_menu_list_width
recoil_menu_list_width:
    .long 640
    jae .Lml_fail
    .byte 0xbb
    .global recoil_menu_list_scale
recoil_menu_list_scale:
    .long 100
    // Bound the first and last row baselines (two above, four below).
    mov eax,55
    call .Lml_round
    cmp [ebp-20],eax
    jl .Lml_fail
    mov eax,93
    call .Lml_round
    add eax,[ebp-20]
    jc .Lml_fail
    .byte 0x3d
    .global recoil_menu_list_height
recoil_menu_list_height:
    .long 480
    jae .Lml_fail
    mov edi,[esi+0x3c]
    test edi,edi
    jnz .Lml_art
    // CMD_COMMAND_BTN is a text-only list.
    mov eax,[esi+0xdc]
    or eax,[esi+0xe4]
    or eax,[esi+0xf4]
    or eax,[esi+0x158]
    jnz .Lml_fail
    mov eax,[esi+0xbc]
    cmp eax,[esi+0x14]
    jne .Lml_fail
    mov eax,[esi+0xc0]
    cmp eax,[esi+0x18]
    jne .Lml_fail
    mov eax,[ebp-16]
    mov [ebp-24],eax
    mov edx,[ebp-20]
    mov [ebp-28],edx
    jmp .Lml_publish
.Lml_art:
    cmp dword ptr [esi+0x34],1
    jne .Lml_fail
    cmp edi,[esi+0xdc]
    jne .Lml_fail
    cmp edi,[esi+0x158]
    jne .Lml_fail
    mov eax,[esi+0xbc]
    sub eax,7
    cmp eax,[esi+0x14]
    jne .Lml_fail
    mov eax,[esi+0xc0]
    sub eax,3
    cmp eax,[esi+0x18]
    jne .Lml_fail
    movzx eax,word ptr [edi+4]
    test eax,eax
    jz .Lml_fail
    cmp eax,4096
    ja .Lml_fail
    mov [ebp-32],eax
    movzx eax,word ptr [edi+6]
    test eax,eax
    jz .Lml_fail
    cmp eax,4096
    ja .Lml_fail
    mov [ebp-36],eax
    // The inherited cached hit rectangle corresponds to the normal art.
    mov eax,[esi+0x14]
    cmp eax,[esi+0xcc]
    jne .Lml_fail
    add eax,[ebp-32]
    cmp eax,[esi+0xd4]
    jne .Lml_fail
    mov eax,[esi+0x18]
    cmp eax,[esi+0xd0]
    jne .Lml_fail
    add eax,[ebp-36]
    cmp eax,[esi+0xd8]
    jne .Lml_fail
    mov eax,7
    call .Lml_round
    mov edx,[ebp-16]
    sub edx,eax
    js .Lml_fail
    mov [ebp-24],edx
    mov eax,3
    call .Lml_round
    mov edx,[ebp-20]
    sub edx,eax
    js .Lml_fail
    mov [ebp-28],edx
    mov eax,[ebp-32]
    call .Lml_round
    add eax,[ebp-24]
    jc .Lml_fail
    .byte 0x3d
    .global recoil_menu_list_art_width
recoil_menu_list_art_width:
    .long 640
    ja .Lml_fail
    mov [ebp-40],eax
    mov eax,[ebp-36]
    call .Lml_round
    add eax,[ebp-28]
    jc .Lml_fail
    .byte 0x3d
    .global recoil_menu_list_art_height
recoil_menu_list_art_height:
    .long 480
    ja .Lml_fail
    mov [ebp-44],eax
    mov eax,[esi+0x1c]
    test eax,eax
    jz .Lml_collect
    movsx edx,word ptr [eax+4]
    cmp edx,[ebp-40]
    jl .Lml_fail
    movsx edx,word ptr [eax+6]
    cmp edx,[ebp-44]
    jl .Lml_fail
    // The base binder may have installed its restore before the cached
    // hit rectangle existed. Accept only empty or matching old bounds.
    mov edx,[esi+0x20]
    or edx,[esi+0x24]
    or edx,[esi+0x28]
    or edx,[esi+0x2c]
    jz .Lml_collect
    mov edx,[esi+0xcc]
    cmp edx,[esi+0x20]
    jne .Lml_fail
    mov edx,[esi+0xd0]
    cmp edx,[esi+0x24]
    jne .Lml_fail
    mov edx,[esi+0xd4]
    cmp edx,[esi+0x28]
    jne .Lml_fail
    mov edx,[esi+0xd8]
    cmp edx,[esi+0x2c]
    jne .Lml_fail
.Lml_collect:
    lea ecx,[ebp-280]
    mov dword ptr [ecx],3
    mov [ecx+0xbc],edi
    mov eax,[esi+0xe4]
    call .Lml_same_extent
    jc .Lml_fail
    mov [ecx+0xc0],eax
    mov eax,[esi+0xf4]
    call .Lml_same_extent
    jc .Lml_fail
    mov [ecx+0xc4],eax
    .byte 0xb8
    .global recoil_menu_list_group
recoil_menu_list_group:
    .long 0
    call eax
    test eax,eax
    jz .Lml_fail
    mov eax,[ebp-24]
    mov [esi+0xcc],eax
    mov edx,[ebp-28]
    mov [esi+0xd0],edx
    mov ecx,[ebp-40]
    mov [esi+0xd4],ecx
    mov edi,[ebp-44]
    mov [esi+0xd8],edi
    cmp dword ptr [esi+0x1c],0
    je .Lml_publish
    mov [esi+0x20],eax
    mov [esi+0x24],edx
    mov [esi+0x28],ecx
    mov [esi+0x2c],edi
.Lml_publish:
    mov eax,[ebp-16]
    mov [esi+0xbc],eax
    mov eax,[ebp-20]
    mov [esi+0xc0],eax
    mov eax,[ebp-24]
    mov [esi+0x14],eax
    mov eax,[ebp-28]
    mov [esi+0x18],eax
    mov eax,15
    call .Lml_round
    mov [esi+0x42c],eax
    // Store already computed signed offsets in their original f32 format.
    mov eax,25
    call .Lml_round
    neg eax
    mov [ebp-48],eax
    fild dword ptr [ebp-48]
    fstp dword ptr [esi+0x438]
    mov eax,18
    call .Lml_round
    mov [ebp-48],eax
    fild dword ptr [ebp-48]
    fstp dword ptr [esi+0x440]
    mov eax,1
    jmp .Lml_exit
.Lml_fail:
    xor eax,eax
.Lml_exit:
    add esp,268
    pop edi
    pop esi
    pop ebx
    pop ebp
    ret
.Lml_round:
    imul eax,ebx
    add eax,50
    xor edx,edx
    push ecx
    mov ecx,100
    div ecx
    pop ecx
    ret
.Lml_same_extent:
    test eax,eax
    jz .Lml_bad
    movzx edx,word ptr [eax+4]
    cmp edx,[ebp-32]
    jne .Lml_bad
    movzx edx,word ptr [eax+6]
    cmp edx,[ebp-36]
    jne .Lml_bad
    clc
    ret
.Lml_bad:
    stc
    ret
recoil_menu_list_end:
    .popsection
"#);

    // Text-only control bounds are the union of the actual normal-state
    // label rasters. Preserve explicit MOUSERECT overrides in retail.
    core::arch::global_asm!(r#"
    .pushsection .text.recoil_text_button,"ax",@progbits
    .global recoil_text_button_start
    .global recoil_text_button_end
    .global recoil_text_button_getter
    .global recoil_text_button_binder
recoil_text_button_start:
.Ltext_button_core:
    push ebp
    mov ebp,esp
    push ebx
    push esi
    push edi
    sub esp,24
    mov ebx,ecx
    mov esi,[ebx+0x110]
    mov eax,[ebx+0x114]
    test esi,esi
    jz .Ltext_button_fail
    cmp eax,[ebx+0x118]
    ja .Ltext_button_fail
    sub eax,esi
    jbe .Ltext_button_fail
    test eax,3
    jnz .Ltext_button_fail
    cmp eax,128
    ja .Ltext_button_fail
    add eax,esi
    mov [ebp-16],eax
    mov dword ptr [ebp-20],0x7fffffff
    mov dword ptr [ebp-24],0x7fffffff
    mov dword ptr [ebp-28],0x80000000
    mov dword ptr [ebp-32],0x80000000
.Ltext_button_next:
    mov edi,[esi]
    test edi,edi
    jz .Ltext_button_fail
    cmp dword ptr [edi],0x004cd388
    jne .Ltext_button_fail
    cmp dword ptr [edi+0x278],0
    jne .Ltext_button_fail
    cmp dword ptr [edi+0x270],0
    je .Ltext_button_measured
    mov ecx,edi
    mov eax,[edi]
    call dword ptr [eax+0x90]
    cmp dword ptr [edi+0x270],0
    jne .Ltext_button_fail
.Ltext_button_measured:
    mov eax,[edi+0x25c]
    test eax,eax
    jle .Ltext_button_fail
    mov edx,[edi+0x260]
    test edx,edx
    jle .Ltext_button_fail
    mov ecx,[edi+0x14]
    mov [ebp-36],eax
    cmp dword ptr [edi+0x144],0
    je .Ltext_button_left
    cmp dword ptr [edi+0x144],1
    jne .Ltext_button_right
    shr eax,1
    jmp .Ltext_button_offset
.Ltext_button_right:
    cmp dword ptr [edi+0x144],2
    jne .Ltext_button_fail
.Ltext_button_offset:
    sub ecx,eax
    jo .Ltext_button_fail
.Ltext_button_left:
    cmp ecx,[ebp-20]
    jge .Ltext_button_right_edge
    mov [ebp-20],ecx
.Ltext_button_right_edge:
    add ecx,[ebp-36]
    jo .Ltext_button_fail
    cmp ecx,[ebp-28]
    jle .Ltext_button_top
    mov [ebp-28],ecx
.Ltext_button_top:
    mov ecx,[edi+0x18]
    cmp ecx,[ebp-24]
    jge .Ltext_button_bottom
    mov [ebp-24],ecx
.Ltext_button_bottom:
    add ecx,edx
    jo .Ltext_button_fail
    cmp ecx,[ebp-32]
    jle .Ltext_button_advance
    mov [ebp-32],ecx
.Ltext_button_advance:
    add esi,4
    cmp esi,[ebp-16]
    jb .Ltext_button_next
    // No rectangle writes until every label has passed.
    mov eax,[ebp-20]
    mov [ebx+0xcc],eax
    mov eax,[ebp-24]
    mov [ebx+0xd0],eax
    mov eax,[ebp-28]
    mov [ebx+0xd4],eax
    mov eax,[ebp-32]
    mov [ebx+0xd8],eax
    lea eax,[ebx+0xcc]
    jmp .Ltext_button_return
.Ltext_button_fail:
    xor eax,eax
.Ltext_button_return:
    add esp,24
    pop edi
    pop esi
    pop ebx
    pop ebp
    ret
recoil_text_button_getter:
    mov ecx,edi
    call .Ltext_button_core
    test eax,eax
    jz .Ltext_button_getter_fallback
    push 0x004b5621
    ret
.Ltext_button_getter_fallback:
    // An idle cycle has no current bitmap. Use the committed rollover
    // rectangle only when it matches the actual visual state; retain
    // normal label semantics and unsupported/empty rectangles.
    mov eax,[edi]
    cmp dword ptr [eax+0x7c],0x004b82e0
    jne .Ltext_button_retail_fallback
    cmp dword ptr [eax+0x78],0x004b5740
    jne .Ltext_button_retail_fallback
    mov eax,[edi+0xe4]
    test eax,eax
    jz .Ltext_button_retail_fallback
    mov ecx,[edi+0x14]
    cmp ecx,[edi+0xcc]
    jne .Ltext_button_retail_fallback
    mov edx,[edi+0x18]
    cmp edx,[edi+0xd0]
    jne .Ltext_button_retail_fallback
    movzx edx,word ptr [eax+4]
    test edx,edx
    jz .Ltext_button_retail_fallback
    add ecx,edx
    cmp ecx,[edi+0xd4]
    jne .Ltext_button_retail_fallback
    movzx ecx,word ptr [eax+6]
    test ecx,ecx
    jz .Ltext_button_retail_fallback
    mov edx,[edi+0x18]
    add edx,ecx
    cmp edx,[edi+0xd8]
    jne .Ltext_button_retail_fallback
    lea eax,[edi+0xcc]
    push 0x004b5621
    ret
.Ltext_button_retail_fallback:
    xor eax,eax
    mov ecx,[edi+0x110]
    push 0x004b53a5
    ret
recoil_text_button_binder:
    mov ecx,esi
    call .Ltext_button_core
    test eax,eax
    jz .Ltext_button_binder_fallback
    push 0x004b89f0
    ret
.Ltext_button_binder_fallback:
    mov eax,[esi+0x110]
    push 0x004b8914
    ret
recoil_text_button_end:
    .popsection
"#);
