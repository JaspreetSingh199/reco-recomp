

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


    // The briefing action borrows objective pictures from the mission
    // image manager. Use synchronous temporary raster storage; never
    // modify or take ownership of those source image headers.
    core::arch::global_asm!(r#"
    .pushsection .text.recoil_brief_picture,"ax",@progbits
    .global recoil_brief_picture_start
    .global recoil_brief_picture_bounds
    .global recoil_brief_picture_end
recoil_brief_picture_start:
    push ebp
    mov ebp,esp
    push ebx
    push esi
    push edi
    sub esp,96
    mov esi,ecx
    mov [ebp-16],esi
    call .Lbp_plan
    jc .Lbp_original
    mov [ebp-24],eax
    mov [ebp-28],edx
    mov edi,[esi+0x3c]
    mov [ebp-20],edi
    mov [ebp-32],ecx
    // Copy only the raster header read by the existing image draw.
    mov esi,edi
    lea edi,[ebp-108]
    mov ecx,14
    cld
    rep movsd
    mov eax,[ebp-24]
    mov [ebp-104],ax
    mov [ebp-56],eax
    mov edx,[ebp-28]
    mov [ebp-102],dx
    imul eax,edx
    mov [ebp-108],eax
    .byte 0xbf
    .global recoil_brief_picture_scratch
recoil_brief_picture_scratch:
    .long 0
    mov [ebp-92],edi
    mov dword ptr [ebp-36],0
.Lbp_row:
    mov ecx,[ebp-20]
    movzx eax,word ptr [ecx+6]
    imul eax,[ebp-36]
    xor edx,edx
    div dword ptr [ebp-28]
    imul eax,[ecx+0x34]
    imul eax,[ebp-32]
    add eax,[ecx+0x10]
    mov esi,eax
    mov ecx,[ecx+0x34]
    mov ebx,[ebp-24]
    xor edx,edx
.Lbp_pixel:
    mov al,[esi]
    stosb
    cmp dword ptr [ebp-32],1
    je .Lbp_next
    mov al,[esi+1]
    stosb
.Lbp_next:
    add edx,ecx
    cmp edx,[ebp-24]
    jb .Lbp_continue
    sub edx,[ebp-24]
    add esi,[ebp-32]
.Lbp_continue:
    dec ebx
    jnz .Lbp_pixel
    inc dword ptr [ebp-36]
    mov eax,[ebp-36]
    cmp eax,[ebp-28]
    jb .Lbp_row
    mov esi,[ebp-16]
    lea eax,[ebp-108]
    mov [esi+0x3c],eax
    call .Lbp_draw
    mov eax,[ebp-20]
    mov [esi+0x3c],eax
    jmp .Lbp_done
.Lbp_original:
    call .Lbp_draw
.Lbp_done:
    add esp,96
    pop edi
    pop esi
    pop ebx
    pop ebp
    ret
.Lbp_draw:
    mov ecx,esi
    .byte 0xb8
    .global recoil_brief_picture_draw
recoil_brief_picture_draw:
    .long 0
    call eax
    ret
recoil_brief_picture_bounds:
    push esi
    mov esi,ecx
    call .Lbp_plan
    jc .Lbp_original_bounds
    sub esp,16
    mov ecx,[esi+0x14]
    mov [esp],ecx
    add eax,ecx
    mov [esp+8],eax
    mov ecx,[esi+0x18]
    mov [esp+4],ecx
    add edx,ecx
    mov [esp+12],edx
    mov eax,esp
    push eax
    mov ecx,esi
    mov eax,[esi]
    call dword ptr [eax+0x1c]
    add esp,16
    pop esi
    ret
.Lbp_original_bounds:
    mov ecx,esi
    mov eax,[esi]
    pop esi
    jmp dword ptr [eax+0x74]
.Lbp_plan:
    push ebx
    push edi
    cmp dword ptr [esi],0x004cc898
    jne .Lbp_no
    cmp dword ptr [esi+0x34],0
    jne .Lbp_no
    cmp dword ptr [esi+0x38],0
    jne .Lbp_no
    cmp dword ptr [esi+0x48],0
    jne .Lbp_no
    mov edi,[esi+0x3c]
    test edi,edi
    jz .Lbp_no
    test byte ptr [edi+9],0x20
    jz .Lbp_no
    test byte ptr [edi+9],2
    jnz .Lbp_no
    cmp dword ptr [edi+20],0
    jne .Lbp_no
    cmp dword ptr [edi+48],0
    jne .Lbp_no
    cmp dword ptr [edi+16],0
    je .Lbp_no
    cmp word ptr [edi+14],256
    ja .Lbp_no
    cmp word ptr [edi+14],0
    je .Lbp_palette_ok
    cmp dword ptr [edi+24],0
    je .Lbp_no
.Lbp_palette_ok:
    movzx eax,word ptr [edi+4]
    test eax,eax
    jz .Lbp_no
    cmp eax,2048
    ja .Lbp_no
    cmp [edi+52],eax
    jne .Lbp_no
    movzx ecx,word ptr [edi+6]
    test ecx,ecx
    jz .Lbp_no
    cmp ecx,2048
    ja .Lbp_no
    imul eax,ecx
    cmp [edi],eax
    jne .Lbp_no
    mov eax,[esi+0x14]
    or eax,[esi+0x18]
    js .Lbp_no
    .byte 0xbb
    .global recoil_brief_picture_scale
recoil_brief_picture_scale:
    .long 100
    movzx eax,word ptr [edi+4]
    call .Lbp_round
    cmp eax,2048
    ja .Lbp_no
    push eax
    add eax,[esi+0x14]
    jc .Lbp_pop_no
    .byte 0x3d
    .global recoil_brief_picture_width
recoil_brief_picture_width:
    .long 640
    ja .Lbp_pop_no
    mov edx,[esi+0x1c]
    test edx,edx
    jz .Lbp_wfit
    movsx edx,word ptr [edx+4]
    test edx,edx
    jle .Lbp_pop_no
    cmp eax,edx
    ja .Lbp_pop_no
.Lbp_wfit:
    movzx eax,word ptr [edi+6]
    call .Lbp_round
    cmp eax,2048
    ja .Lbp_pop_no
    mov ebx,eax
    add eax,[esi+0x18]
    jc .Lbp_pop_no
    .byte 0x3d
    .global recoil_brief_picture_height
recoil_brief_picture_height:
    .long 480
    ja .Lbp_pop_no
    mov edx,[esi+0x1c]
    test edx,edx
    jz .Lbp_hfit
    movsx edx,word ptr [edx+6]
    test edx,edx
    jle .Lbp_pop_no
    cmp eax,edx
    ja .Lbp_pop_no
.Lbp_hfit:
    mov ecx,1
    cmp word ptr [edi+14],0
    jne .Lbp_bpp
    movzx ecx,byte ptr [edi+9]
    and ecx,1
    inc ecx
.Lbp_bpp:
    mov edx,ebx
    pop eax
    pop edi
    pop ebx
    clc
    ret
.Lbp_pop_no:
    add esp,4
.Lbp_no:
    pop edi
    pop ebx
    stc
    ret
.Lbp_round:
    imul eax,ebx
    add eax,50
    xor edx,edx
    mov ecx,100
    div ecx
    ret
recoil_brief_picture_end:
    .popsection
"#);

    // Explicitly positioned static custom-screen images have independent owned
    // storage. Resize before retail recomputes the image bounds; never alter
    // unpositioned, shared, animated or out-of-canvas images.
    core::arch::global_asm!(r#"
    .pushsection .text.recoil_menu_image,"ax",@progbits
    .global recoil_menu_image_start
    .global recoil_menu_image_end
recoil_menu_image_start:
    push ebp
    mov ebp,esp
    push ebx
    push edi
    sub esp,20
    cmp dword ptr [esi],0x004d3428
    jne .Lmenu_image_position
    cmp dword ptr [esi+0x34],1
    jne .Lmenu_image_position
    cmp dword ptr [esi+0x1c],0
    jne .Lmenu_image_position
    cmp dword ptr [esi+0x38],0
    jne .Lmenu_image_position
    cmp dword ptr [esi+0x48],0
    jne .Lmenu_image_position
    mov edi,[esi+0x3c]
    test edi,edi
    jz .Lmenu_image_position
    mov ecx,[ebp+8]
    mov edx,[ebp+12]
    .byte 0xb8
    .global recoil_menu_image_layout
recoil_menu_image_layout:
    .long 0
    call eax
    mov [ebp-12],eax
    mov [ebp-16],edx
    // Original, narrow 768-high left-edge background strips deliberately
    // overhang the original 480-high logical canvas. The retail clipper
    // already handles their signed y origin in the original modes.
    mov dword ptr [ebp-28],0
    cmp dword ptr [ebp+8],0
    jne .Lmenu_image_normal
    cmp word ptr [edi+6],768
    jne .Lmenu_image_normal
    cmp word ptr [edi+4],128
    ja .Lmenu_image_normal
    mov eax,[ebp+12]
    .byte 0x3d
    .global recoil_menu_image_strip_y
recoil_menu_image_strip_y:
    .long 0x80000000
    jne .Lmenu_image_normal
    mov dword ptr [ebp-28],1
.Lmenu_image_normal:
    cmp dword ptr [ebp-12],0
    jl .Lmenu_image_position
    cmp dword ptr [ebp-16],0
    jge .Lmenu_image_size
    cmp dword ptr [ebp-28],1
    jne .Lmenu_image_position
.Lmenu_image_size:
    .byte 0xbb
    .global recoil_menu_image_scale
recoil_menu_image_scale:
    .long 100
    movzx eax,word ptr [edi+4]
    test eax,eax
    jz .Lmenu_image_position
    imul eax,ebx
    add eax,50
    xor edx,edx
    mov ecx,100
    div ecx
    mov [ebp-20],eax
    add eax,[ebp-12]
    jc .Lmenu_image_position
    .byte 0x3d
    .global recoil_menu_image_width
recoil_menu_image_width:
    .long 640
    ja .Lmenu_image_position
    movzx eax,word ptr [edi+6]
    test eax,eax
    jz .Lmenu_image_position
    imul eax,ebx
    add eax,50
    xor edx,edx
    div ecx
    mov [ebp-24],eax
    add eax,[ebp-16]
    jo .Lmenu_image_position
    test eax,eax
    jle .Lmenu_image_position
    cmp dword ptr [ebp-28],1
    je .Lmenu_image_resize_call
    .byte 0x3d
    .global recoil_menu_image_height
recoil_menu_image_height:
    .long 480
    ja .Lmenu_image_position
.Lmenu_image_resize_call:
    mov ecx,edi
    .byte 0xb8
    .global recoil_menu_image_resize
recoil_menu_image_resize:
    .long 0
    call eax
    // A rejected/failed image resize retains the original placement.
    movzx eax,word ptr [edi+4]
    cmp eax,[ebp-20]
    jne .Lmenu_image_position
    movzx eax,word ptr [edi+6]
    cmp eax,[ebp-24]
    jne .Lmenu_image_position
    mov eax,[ebp-12]
    mov [ebp+8],eax
    mov eax,[ebp-16]
    mov [ebp+12],eax
.Lmenu_image_position:
    add esp,20
    pop edi
    pop ebx
    pop ebp
    mov ecx,esi
    mov edx,[esi]
    jmp dword ptr [edx+0xc]
recoil_menu_image_end:
    .popsection
"#);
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
