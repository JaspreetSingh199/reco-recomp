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

    // SENSOR owns a monitor and a centered overlay, then binds a small
    // primitive cropped from the monitor. Move the two owned images,
    // logical root, map viewport, and crop as one guarded transaction.
    core::arch::global_asm!(r#"
    .pushsection .text.recoil_sensor_layout,"ax",@progbits
    .global recoil_sensor_layout_start
    .global recoil_sensor_layout_end
    .global recoil_sensor_objective
recoil_sensor_layout_start:
    push ebp
    mov ebp,esp
    push ebx
    push esi
    push edi
    sub esp,340
    mov [ebp-16],ecx
    mov [ebp-20],edx
    cmp edx,0x004e6c6c
    jne .Lsl_bind
    cmp dword ptr [ecx],4
    jne .Lsl_bind
    mov eax,[ecx+4]
    test eax,eax
    jz .Lsl_bind
    cmp dword ptr [eax+4],4
    jb .Lsl_bind
    cmp dword ptr [eax+4],5
    ja .Lsl_bind
    cmp dword ptr [eax+0xc],121
    jne .Lsl_bind
    cmp dword ptr [eax+0x14],63
    jne .Lsl_bind
    cmp dword ptr [eax+0x1c],126
    jne .Lsl_bind
    cmp dword ptr [eax+0x24],105
    jne .Lsl_bind
    cmp dword ptr [ebp+8],0
    jne .Lsl_bind
    cmp dword ptr [ebp+12],0
    jne .Lsl_bind
    mov esi,[ebp+16]
    test esi,esi
    jz .Lsl_bind
    cmp dword ptr [ebp+20],0
    je .Lsl_bind
    cmp dword ptr [esi],0
    jne .Lsl_bind
    mov edi,0x004e6af4
    call .Lsl_owned
    jc .Lsl_bind
    cmp dword ptr [eax+4],0x00760086
    jne .Lsl_bind
    cmp dword ptr [edi+0x14],0
    jne .Lsl_bind
    mov edx,[edi+0x18]
    cmp edx,[esi+4]
    jne .Lsl_bind
    test edx,edx
    js .Lsl_bind
    mov [ebp-24],edx
    add edx,118
    .byte 0x81,0xfa
    .global recoil_sensor_layout_height
recoil_sensor_layout_height:
    .long 480
    jne .Lsl_bind
    mov [ebp-28],edx
    mov [ebp-164],eax
    mov edi,0x004e6bb0
    call .Lsl_owned
    jc .Lsl_bind
    cmp dword ptr [eax+4],0x00150015
    jne .Lsl_bind
    cmp dword ptr [edi+0x14],50
    jne .Lsl_bind
    mov edx,[ebp-24]
    add edx,48
    cmp edx,[edi+0x18]
    jne .Lsl_bind
    mov [ebp-160],eax
    // Only the exact original layout is eligible, including the viewport.
    mov edi,0x004edb58
    cmp dword ptr [edi],10
    jne .Lsl_bind
    mov eax,[ebp-24]
    add eax,8
    cmp [edi+4],eax
    jne .Lsl_bind
    add eax,100
    cmp [edi+12],eax
    jne .Lsl_bind
    cmp dword ptr [edi+8],110
    jne .Lsl_bind
    cmp dword ptr [edi+16],100
    jne .Lsl_bind
    cmp dword ptr [edi+20],100
    jne .Lsl_bind
    .byte 0xbb
    .global recoil_sensor_layout_scale
recoil_sensor_layout_scale:
    .long 100
    mov eax,134
    call .Lsl_round
    mov [ebp-32],eax
    // Keep room for the original retractable objective panel attached
    // to the monitor's right edge. The panel retains its own dimensions.
    add eax,386
    .byte 0x3d
    .global recoil_sensor_layout_width
recoil_sensor_layout_width:
    .long 640
    ja .Lsl_bind
    mov eax,118
    call .Lsl_round
    mov edx,[ebp-28]
    sub edx,eax
    js .Lsl_bind
    mov [ebp-36],edx
    mov eax,21
    call .Lsl_round
    shr eax,1
    mov [ebp-40],eax
    mov eax,60
    call .Lsl_round
    sub eax,[ebp-40]
    mov [ebp-44],eax
    mov eax,58
    call .Lsl_round
    sub eax,[ebp-40]
    add eax,[ebp-36]
    mov [ebp-48],eax
    mov eax,10
    call .Lsl_round
    mov [ebp-52],eax
    mov eax,8
    call .Lsl_round
    add eax,[ebp-36]
    mov [ebp-56],eax
    mov eax,110
    call .Lsl_round
    mov [ebp-60],eax
    mov eax,108
    call .Lsl_round
    add eax,[ebp-36]
    mov [ebp-64],eax
    // Prepare private inclusive rectangle config for the original binder.
    lea eax,[ebp-148]
    mov dword ptr [ebp-156],4
    mov [ebp-152],eax
    mov dword ptr [ebp-144],4
    mov eax,121
    call .Lsl_round
    mov [ebp-136],eax
    mov eax,63
    call .Lsl_round
    mov [ebp-128],eax
    mov eax,127
    call .Lsl_round
    dec eax
    mov [ebp-120],eax
    mov eax,106
    call .Lsl_round
    dec eax
    mov [ebp-112],eax
    // The compact group owns both images or neither; no pixel allocation
    // or layout field is published on the failure path.
    lea ecx,[ebp-352]
    mov dword ptr [ecx],2
    .byte 0xb8
    .global recoil_sensor_layout_group
recoil_sensor_layout_group:
    .long 0
    call eax
    test eax,eax
    jz .Lsl_bind
    push dword ptr [ebp-36]
    push 0
    mov ecx,0x004e6af4
    mov eax,[ecx]
    call dword ptr [eax+0xc]
    push dword ptr [ebp-48]
    push dword ptr [ebp-44]
    mov ecx,0x004e6bb0
    mov eax,[ecx]
    call dword ptr [eax+0xc]
    mov edx,[ebp+16]
    mov eax,[ebp-36]
    mov [edx+4],eax
    mov edx,0x004e6ac0
    mov dword ptr [edx],0
    mov [edx+4],eax
    mov eax,[ebp-32]
    mov [edx+8],eax
    mov eax,[ebp-28]
    mov [edx+12],eax
    mov edi,0x004edb58
    mov ecx,[ebp-52]
    mov edx,[ebp-56]
    mov [edi],ecx
    mov [edi+4],edx
    mov eax,[ebp-60]
    mov [edi+8],eax
    sub eax,ecx
    mov [edi+16],eax
    mov ebx,[ebp-64]
    mov [edi+12],ebx
    sub ebx,edx
    mov [edi+20],ebx
    push ebx
    push eax
    .byte 0xb8
    .global recoil_sensor_layout_edges
recoil_sensor_layout_edges:
    .long 0
    call eax
    lea eax,[ebp-156]
    mov [ebp-16],eax
.Lsl_bind:
    push dword ptr [ebp+20]
    push dword ptr [ebp+16]
    push dword ptr [ebp+12]
    push dword ptr [ebp+8]
    mov ecx,[ebp-16]
    mov edx,[ebp-20]
    .byte 0xb8
    .global recoil_sensor_layout_bind
recoil_sensor_layout_bind:
    .long 0x00413c10
    call eax
    add esp,340
    pop edi
    pop esi
    pop ebx
    pop ebp
    ret 16
.Lsl_owned:
    cmp dword ptr [edi],0x004d3428
    jne .Lsl_not_owned
    cmp dword ptr [edi+0x34],1
    jne .Lsl_not_owned
    cmp dword ptr [edi+0x38],0
    jne .Lsl_not_owned
    cmp dword ptr [edi+0x48],0
    jne .Lsl_not_owned
    cmp dword ptr [edi+0x1c],0
    jne .Lsl_not_owned
    mov eax,[edi+0x3c]
    test eax,eax
    jz .Lsl_not_owned
    clc
    ret
.Lsl_not_owned:
    stc
    ret
.Lsl_round:
    imul eax,ebx
    add eax,50
    xor edx,edx
    mov ecx,100
    div ecx
    ret

recoil_sensor_objective:
    // The tab is 15 pixels wide at offset 134-15. Shift its original
    // anchor by the committed monitor's added width; the existing
    // objective initializer computes all associated panel geometry.
    push ebp
    mov ebp,esp
    push ebx
    push esi
    push edi
    sub esp,228
    mov esi,ecx
    mov edi,edx
    mov eax,[ebp+16]
    mov [ebp-16],eax
    test eax,eax
    jz .Lso_bind
    cmp edi,0x004e657c
    jne .Lso_bind
    cmp dword ptr [esi],4
    jne .Lso_bind
    mov edx,[esi+4]
    test edx,edx
    jz .Lso_bind
    cmp dword ptr [edx+0x14],119
    jne .Lso_bind
    cmp dword ptr [edx+0x1c],0
    jne .Lso_bind
    cmp dword ptr [eax],0
    jne .Lso_bind
    mov ecx,[eax+4]
    cmp ecx,[0x004e6ac4]
    jne .Lso_bind
    mov [ebp-24],ecx
    .byte 0xbb
    .global recoil_sensor_objective_scale
recoil_sensor_objective_scale:
    .long 100
    mov eax,134
    call .Lsl_round
    cmp eax,[0x004e6ac8]
    jne .Lso_bind
    sub eax,134
    jle .Lso_bind
    mov [ebp-28],eax
    lea eax,[ebp-28]
    mov [ebp-16],eax
.Lso_bind:
    push dword ptr [ebp+24]
    push dword ptr [ebp+20]
    push dword ptr [ebp-16]
    push dword ptr [ebp+12]
    push dword ptr [ebp+8]
    mov ecx,esi
    mov edx,edi
    .byte 0xb8
    .global recoil_sensor_objective_bind
recoil_sensor_objective_bind:
    .long 0x00413d30
    call eax
    mov [ebp-32],eax
    test eax,eax
    jz .Lso_return
    lea edx,[ebp-28]
    cmp edx,[ebp-16]
    jne .Lso_return
    cmp dword ptr [ebp+20],0
    jne .Lso_return
    cmp dword ptr [ebp+24],0
    jne .Lso_return
    call .Lsl_owned
    jc .Lso_return
    cmp eax,[ebp-32]
    jne .Lso_return
    cmp word ptr [eax+4],15
    jne .Lso_return
    movzx eax,word ptr [eax+6]
    cmp eax,1
    jb .Lso_return
    cmp eax,118
    ja .Lso_return
    cmp dword ptr [edi+0x18],0
    jl .Lso_return
    mov edx,[ebp-24]
    cmp edx,[edi+0x18]
    jne .Lso_return
    call .Lsl_round
    add eax,[edi+0x18]
    .byte 0x3d
    .global recoil_sensor_tab_height
recoil_sensor_tab_height:
    .long 480
    ja .Lso_return
    mov eax,386
    call .Lsl_round
    add eax,[0x004e6ac8]
    .byte 0x3d
    .global recoil_sensor_tab_width
recoil_sensor_tab_width:
    .long 640
    ja .Lso_return
    mov eax,[edi+0x14]
    add eax,15
    cmp eax,[0x004e6ac8]
    jne .Lso_return
    mov eax,15
    call .Lsl_round
    mov edx,[0x004e6ac8]
    sub edx,eax
    js .Lso_return
    mov [ebp-36],edx
    lea ecx,[ebp-240]
    mov dword ptr [ecx],1
    mov eax,[ebp-32]
    mov [ecx+0xbc],eax
    .byte 0xb8
    .global recoil_sensor_tab_group
recoil_sensor_tab_group:
    .long 0
    call eax
    test eax,eax
    jz .Lso_return
    push dword ptr [edi+0x18]
    push dword ptr [ebp-36]
    mov ecx,edi
    mov eax,[edi]
    call dword ptr [eax+0xc]
.Lso_return:
    mov eax,[ebp-32]
    add esp,228
    pop edi
    pop esi
    pop ebx
    pop ebp
    ret 20
recoil_sensor_layout_end:
    .popsection
"#);

    // OBJECTIVE uses a shared group of original panel, crop and text
    // offsets. All five binders preflight the complete group before using
    // a private, scaled configuration. The committed SENSOR width gates
    // the transform and original animation time/color values are untouched.
    core::arch::global_asm!(r#"
    .pushsection .text.recoil_objective_layout,"ax",@progbits
    .global recoil_objective_layout_start
    .global recoil_objective_layout_end
recoil_objective_layout_start:
    .global recoil_ol_panel
recoil_ol_panel:
    push ebp
    mov ebp,esp
    push ebx
    push esi
    push edi
    sub esp,64
    mov [ebp-68],ecx
    mov [ebp-72],edx
    mov esi,ecx
    sub esi,0
    call .Lol_preflight
    jc .Lol_panel_call
    lea edi,[ebp-64]
    mov dword ptr [ebp-24],4
    mov [ebp-20],edi
    mov dword ptr [edi+4],4
    .byte 0xc7,0x47,12
    .global recoil_ol_panel_0
recoil_ol_panel_0:
    .long 0
    .byte 0xc7,0x47,20
    .global recoil_ol_panel_1
recoil_ol_panel_1:
    .long 0
    .byte 0xc7,0x47,28
    .global recoil_ol_panel_2
recoil_ol_panel_2:
    .long 386
    .byte 0xc7,0x47,36
    .global recoil_ol_panel_3
recoil_ol_panel_3:
    .long 55
    lea eax,[ebp-24]
    mov [ebp-68],eax
.Lol_panel_call:
    push dword ptr [ebp+12]
    push dword ptr [ebp+8]
    mov ecx,[ebp-68]
    mov edx,[ebp-72]
    .byte 0xb8
    .global recoil_ol_panel_bind
recoil_ol_panel_bind:
    .long 0x00413b10
    call eax
    add esp,64
    pop edi
    pop esi
    pop ebx
    pop ebp
    ret 8
    .global recoil_ol_title
recoil_ol_title:
    push ebp
    mov ebp,esp
    push ebx
    push esi
    push edi
    sub esp,64
    mov [ebp-68],ecx
    mov [ebp-72],edx
    mov esi,ecx
    sub esi,16
    call .Lol_preflight
    jc .Lol_title_call
    lea edi,[ebp-64]
    mov dword ptr [ebp-24],4
    mov [ebp-20],edi
    mov dword ptr [edi+4],2
    .byte 0xc7,0x47,12
    .global recoil_ol_title_0
recoil_ol_title_0:
    .long 3
    .byte 0xc7,0x47,20
    .global recoil_ol_title_1
recoil_ol_title_1:
    .long 2
    lea eax,[ebp-24]
    mov [ebp-68],eax
.Lol_title_call:
    push dword ptr [ebp+12]
    push dword ptr [ebp+8]
    mov ecx,[ebp-68]
    mov edx,[ebp-72]
    .byte 0xb8
    .global recoil_ol_title_bind
recoil_ol_title_bind:
    .long 0x00413ad0
    call eax
    add esp,64
    pop edi
    pop esi
    pop ebx
    pop ebp
    ret 8
    .global recoil_ol_body
recoil_ol_body:
    push ebp
    mov ebp,esp
    push ebx
    push esi
    push edi
    sub esp,64
    mov [ebp-68],ecx
    mov [ebp-72],edx
    mov esi,ecx
    sub esi,24
    call .Lol_preflight
    jc .Lol_body_call
    lea edi,[ebp-64]
    mov dword ptr [ebp-24],4
    mov [ebp-20],edi
    mov dword ptr [edi+4],2
    .byte 0xc7,0x47,12
    .global recoil_ol_body_0
recoil_ol_body_0:
    .long 3
    .byte 0xc7,0x47,20
    .global recoil_ol_body_1
recoil_ol_body_1:
    .long 17
    lea eax,[ebp-24]
    mov [ebp-68],eax
.Lol_body_call:
    push dword ptr [ebp+12]
    push dword ptr [ebp+8]
    mov ecx,[ebp-68]
    mov edx,[ebp-72]
    .byte 0xb8
    .global recoil_ol_body_bind
recoil_ol_body_bind:
    .long 0x00413ad0
    call eax
    add esp,64
    pop edi
    pop esi
    pop ebx
    pop ebp
    ret 8
    .global recoil_ol_primitive
recoil_ol_primitive:
    push ebp
    mov ebp,esp
    push ebx
    push esi
    push edi
    sub esp,64
    mov [ebp-68],ecx
    mov [ebp-72],edx
    mov esi,ecx
    sub esi,32
    call .Lol_preflight
    jc .Lol_primitive_call
    lea edi,[ebp-64]
    mov dword ptr [ebp-24],4
    mov [ebp-20],edi
    mov dword ptr [edi+4],4
    .byte 0xc7,0x47,12
    .global recoil_ol_primitive_0
recoil_ol_primitive_0:
    .long 5
    .byte 0xc7,0x47,20
    .global recoil_ol_primitive_1
recoil_ol_primitive_1:
    .long 6
    .byte 0xc7,0x47,28
    .global recoil_ol_primitive_2
recoil_ol_primitive_2:
    .long 10
    .byte 0xc7,0x47,36
    .global recoil_ol_primitive_3
recoil_ol_primitive_3:
    .long 48
    lea eax,[ebp-24]
    mov [ebp-68],eax
.Lol_primitive_call:
    push dword ptr [ebp+20]
    push dword ptr [ebp+16]
    push dword ptr [ebp+12]
    push dword ptr [ebp+8]
    mov ecx,[ebp-68]
    mov edx,[ebp-72]
    .byte 0xb8
    .global recoil_ol_primitive_bind
recoil_ol_primitive_bind:
    .long 0x00413c10
    call eax
    add esp,64
    pop edi
    pop esi
    pop ebx
    pop ebp
    ret 16
    .global recoil_ol_notice
recoil_ol_notice:
    push ebp
    mov ebp,esp
    push ebx
    push esi
    push edi
    sub esp,64
    mov [ebp-68],ecx
    mov [ebp-72],edx
    mov esi,ecx
    sub esi,40
    call .Lol_preflight
    jc .Lol_notice_call
    lea edi,[ebp-64]
    mov dword ptr [ebp-24],4
    mov [ebp-20],edi
    mov dword ptr [edi+4],2
    .byte 0xc7,0x47,12
    .global recoil_ol_notice_0
recoil_ol_notice_0:
    .long 3
    .byte 0xc7,0x47,20
    .global recoil_ol_notice_1
recoil_ol_notice_1:
    .long 350
    lea eax,[ebp-24]
    mov [ebp-68],eax
.Lol_notice_call:
    push dword ptr [ebp+12]
    push dword ptr [ebp+8]
    mov ecx,[ebp-68]
    mov edx,[ebp-72]
    .byte 0xb8
    .global recoil_ol_notice_bind
recoil_ol_notice_bind:
    .long 0x00413ad0
    call eax
    add esp,64
    pop edi
    pop esi
    pop ebx
    pop ebp
    ret 8
.Lol_preflight:
    .byte 0xb8
    .global recoil_ol_sensor_width
recoil_ol_sensor_width:
    .long 134
    cmp eax,[0x004e6ac8]
    jne .Lol_bad
    .byte 0xb8
    .global recoil_ol_total_width
recoil_ol_total_width:
    .long 520
    .byte 0x3d
    .global recoil_ol_target_width
recoil_ol_target_width:
    .long 640
    ja .Lol_bad
    cmp dword ptr [esi+0],4
    jne .Lol_bad
    mov edi,[esi+4]
    test edi,edi
    jz .Lol_bad
    cmp dword ptr [edi+4],4
    jne .Lol_bad
    cmp dword ptr [edi+12],0
    jne .Lol_bad
    cmp dword ptr [edi+20],0
    jne .Lol_bad
    cmp dword ptr [edi+28],386
    jne .Lol_bad
    cmp dword ptr [edi+36],55
    jne .Lol_bad
    cmp dword ptr [esi+16],4
    jne .Lol_bad
    mov edi,[esi+20]
    test edi,edi
    jz .Lol_bad
    cmp dword ptr [edi+4],2
    jne .Lol_bad
    cmp dword ptr [edi+12],3
    jne .Lol_bad
    cmp dword ptr [edi+20],2
    jne .Lol_bad
    cmp dword ptr [esi+24],4
    jne .Lol_bad
    mov edi,[esi+28]
    test edi,edi
    jz .Lol_bad
    cmp dword ptr [edi+4],2
    jne .Lol_bad
    cmp dword ptr [edi+12],3
    jne .Lol_bad
    cmp dword ptr [edi+20],17
    jne .Lol_bad
    cmp dword ptr [esi+32],4
    jne .Lol_bad
    mov edi,[esi+36]
    test edi,edi
    jz .Lol_bad
    cmp dword ptr [edi+4],4
    jne .Lol_bad
    cmp dword ptr [edi+12],5
    jne .Lol_bad
    cmp dword ptr [edi+20],6
    jne .Lol_bad
    cmp dword ptr [edi+28],10
    jne .Lol_bad
    cmp dword ptr [edi+36],48
    jne .Lol_bad
    cmp dword ptr [esi+40],4
    jne .Lol_bad
    mov edi,[esi+44]
    test edi,edi
    jz .Lol_bad
    cmp dword ptr [edi+4],2
    jne .Lol_bad
    cmp dword ptr [edi+12],3
    jne .Lol_bad
    cmp dword ptr [edi+20],350
    jne .Lol_bad
    clc
    ret
.Lol_bad:
    stc
    ret
recoil_objective_layout_end:
    .popsection
"#);


    // The objective primitive's animation recomputes horizontal edges
    // from the tab position every time it moves. Adjust those edges only
    // for the exact scaled crop dimensions published by the binder.
    core::arch::global_asm!(r#"
    .pushsection .text.recoil_objective_motion,"ax",@progbits
    .global recoil_objective_motion_start
    .global recoil_objective_motion_end
recoil_objective_motion_start:
    .byte 0xb8
    .global recoil_objective_motion_original
recoil_objective_motion_original:
    .long 0
    call eax
    .byte 0x81,0x3d
    .long 0x004e6838
    .global recoil_objective_motion_width
recoil_objective_motion_width:
    .long 6
    jne .Lom_done
    .byte 0x81,0x3d
    .long 0x004e6834
    .global recoil_objective_motion_height
recoil_objective_motion_height:
    .long 43
    jne .Lom_done
    .byte 0x68
    .global recoil_objective_motion_left_delta
recoil_objective_motion_left_delta:
    .long 0
    fld dword ptr [0x004e6730]
    fiadd dword ptr [esp]
    fstp dword ptr [0x004e6730]
    fld dword ptr [0x004e673c]
    fiadd dword ptr [esp]
    fstp dword ptr [0x004e673c]
    add esp,4
    .byte 0x68
    .global recoil_objective_motion_right_delta
recoil_objective_motion_right_delta:
    .long 0
    fld dword ptr [0x004e6748]
    fiadd dword ptr [esp]
    fstp dword ptr [0x004e6748]
    fld dword ptr [0x004e6754]
    fiadd dword ptr [esp]
    fstp dword ptr [0x004e6754]
    add esp,4
.Lom_done:
    ret
recoil_objective_motion_end:
    .popsection
"#);

    // SHIELD's three bind calls share one initializer stack frame. Its
    // final local dword is unused until the gauge writes its output RECT.
    // Use that caller-owned slot to carry the committed image DPI between
    // these calls; the complete initializer is fingerprinted at install.
    core::arch::global_asm!(r#"
    .pushsection .text.recoil_shield_parent,"ax",@progbits
    .global recoil_shield_parent_start
    .global recoil_shield_parent_end
recoil_shield_parent_start:
    push ebp
    mov ebp, esp
    push ebx
    push esi
    push edi
    sub esp, 16
    mov [ebp-16], ecx
    mov esi, edx
    mov dword ptr [ebp+56], 100
    push dword ptr [ebp+24]
    push dword ptr [ebp+20]
    push dword ptr [ebp+16]
    push dword ptr [ebp+12]
    push dword ptr [ebp+8]
    .byte 0xb8
    .global recoil_shield_parent_bind
recoil_shield_parent_bind:
    .long 0x00413d30
    call eax
    mov edi, eax
    test edi, edi
    jz .Lshield_parent_done
    cmp dword ptr [esi], 0x004d3428
    jne .Lshield_parent_done
    cmp dword ptr [esi+0x34], 1
    jne .Lshield_parent_done
    cmp [esi+0x3c], edi
    jne .Lshield_parent_done
    cmp dword ptr [esi+0x38], 0
    jne .Lshield_parent_done
    cmp dword ptr [esi+0x48], 0
    jne .Lshield_parent_done
    cmp dword ptr [esi+0xbc], 0x004ce610
    jne .Lshield_parent_done
    cmp dword ptr [esi+0x360], 0x004ce320
    jne .Lshield_parent_done
    // Preflight both configuration lists before publishing the parent.
    mov ecx, [ebp-16]
    cmp dword ptr [ecx+8], 4
    jne .Lshield_parent_done
    cmp dword ptr [ecx+16], 4
    jne .Lshield_parent_done
    mov edx, [ecx+12]
    test edx, edx
    jz .Lshield_parent_done
    cmp dword ptr [edx+4], 3
    jl .Lshield_parent_done
    mov eax, [edx+0x14]
    cmp eax, -4096
    jl .Lshield_parent_done
    cmp eax, 4096
    jg .Lshield_parent_done
    mov eax, [edx+0x1c]
    cmp eax, -4096
    jl .Lshield_parent_done
    cmp eax, 4096
    jg .Lshield_parent_done
    mov edx, [ecx+20]
    test edx, edx
    jz .Lshield_parent_done
    cmp dword ptr [edx+4], 4
    jl .Lshield_parent_done
    mov eax, [edx+0x0c]
    cmp eax, -4096
    jl .Lshield_parent_done
    cmp eax, [edx+0x1c]
    jg .Lshield_parent_done
    cmp dword ptr [edx+0x1c], 4095
    jg .Lshield_parent_done
    mov eax, [edx+0x14]
    cmp eax, -4096
    jl .Lshield_parent_done
    cmp eax, [edx+0x24]
    jg .Lshield_parent_done
    cmp dword ptr [edx+0x24], 4095
    jg .Lshield_parent_done
    .byte 0xbb
    .global recoil_shield_parent_scale
recoil_shield_parent_scale:
    .long 100
    // Preserve signed displacement from the right/bottom screen anchor.
    mov ecx, [ebp+8]
    add ecx, 640
    mov eax, [esi+0x14]
    sub eax, ecx
    cmp eax, -4096
    jl .Lshield_parent_done
    cmp eax, 4096
    jg .Lshield_parent_done
    call .Lshield_parent_round
    add eax, ecx
    mov [ebp-20], eax
    mov ecx, [ebp+12]
    add ecx, 480
    mov eax, [esi+0x18]
    sub eax, ecx
    cmp eax, -4096
    jl .Lshield_parent_done
    cmp eax, 4096
    jg .Lshield_parent_done
    call .Lshield_parent_round
    add eax, ecx
    mov [ebp-24], eax
    mov eax, [edi+16]
    mov [ebp-28], eax
    mov ecx, edi
    .byte 0xb8
    .global recoil_shield_parent_resize
recoil_shield_parent_resize:
    .long 0
    call eax
    mov eax, [edi+16]
    cmp eax, [ebp-28]
    je .Lshield_parent_done
    // The existing owned-image resize transaction has committed. Use the
    // original position virtual method (which refreshes its dirty state).
    push dword ptr [ebp-24]
    push dword ptr [ebp-20]
    mov ecx, esi
    mov eax, [esi]
    call dword ptr [eax+0x0c]
    mov [ebp+56], ebx
    // The constructor's original font stays unscaled until this point.
    // Reuse its verified font setter parameters; GDI applies effective DPI.
    push 2
    push 0
    push 0
    push 6
    push 500
    push 10
    push 0x004dacc0
    lea ecx, [esi+0xbc]
    .byte 0xb8
    .global recoil_shield_parent_font
recoil_shield_parent_font:
    .long 0x004babb0
    call eax
.Lshield_parent_done:
    mov eax, edi
    add esp, 16
    pop edi
    pop esi
    pop ebx
    pop ebp
    ret 20
.Lshield_parent_round:
    imul eax, ebx
    test eax, eax
    js .Lshield_parent_neg
    add eax, 50
    jmp .Lshield_parent_div
.Lshield_parent_neg:
    sub eax, 50
.Lshield_parent_div:
    push ecx
    mov ecx, 100
    cdq
    idiv ecx
    pop ecx
    ret
recoil_shield_parent_end:
    .popsection
"#);

    core::arch::global_asm!(r#"
    .pushsection .text.recoil_shield_child,"ax",@progbits
    .global recoil_shield_child_start
    .global recoil_shield_child_end
recoil_shield_child_start:
    push ebp
    mov ebp, esp
    push ebx
    push esi
    push edi
    sub esp, 64
    mov [ebp-16], edx
    mov [ebp-20], ecx
    .byte 0xb8
    .global recoil_shield_child_gauge
recoil_shield_child_gauge:
    .long 0
    mov [ebp-24], eax
    // Before the gauge writes its output RECT, this is the same caller
    // local previously written by the parent wrapper.
    mov ebx, [ebp+48+eax*4]
    cmp ebx, 101
    jb .Lshield_child_bind
    cmp ebx, 300
    ja .Lshield_child_bind
    mov edi, [ecx+4]
    lea esi, [ebp-64]
    // Build a private list using only fields consumed by the original
    // binders. Do not mutate or retain pointers to the parsed config.
    mov dword ptr [ebp-72], 4
    mov [ebp-68], esi
    mov eax, [edi+4]
    mov [esi+4], eax
    mov eax, [edi+0x0c]
    cmp dword ptr [ebp-24], 0
    je .Lshield_child_first
    call .Lshield_child_round
.Lshield_child_first:
    mov [esi+0x0c], eax
    mov eax, [edi+0x14]
    call .Lshield_child_round
    mov [esi+0x14], eax
    mov eax, [edi+0x1c]
    add eax, [ebp-24]
    call .Lshield_child_round
    sub eax, [ebp-24]
    mov [esi+0x1c], eax
    cmp dword ptr [ebp-24], 0
    je .Lshield_child_ready
    // Inclusive gauge right/bottom -> scale exclusive endpoint -> inclusive.
    mov eax, [edi+0x24]
    inc eax
    call .Lshield_child_round
    dec eax
    mov [esi+0x24], eax
.Lshield_child_ready:
    lea ecx, [ebp-72]
    mov [ebp-20], ecx
.Lshield_child_bind:
    cmp dword ptr [ebp-24], 0
    je .Lshield_child_text_args
    push dword ptr [ebp+20]
.Lshield_child_text_args:
    push dword ptr [ebp+16]
    push dword ptr [ebp+12]
    push dword ptr [ebp+8]
    mov ecx, [ebp-20]
    mov edx, [ebp-16]
    .byte 0xb8
    .global recoil_shield_child_target
recoil_shield_child_target:
    .long 0
    call eax
    mov ecx, [ebp-24]
    add esp, 64
    pop edi
    pop esi
    pop ebx
    pop ebp
    test ecx, ecx
    jnz .Lshield_child_gauge_ret
    ret 12
.Lshield_child_gauge_ret:
    ret 16
.Lshield_child_round:
    imul eax, ebx
    test eax, eax
    js .Lshield_child_neg
    add eax, 50
    jmp .Lshield_child_div
.Lshield_child_neg:
    sub eax, 50
.Lshield_child_div:
    mov ecx, 100
    cdq
    idiv ecx
    ret
recoil_shield_child_end:
    .popsection
"#);
    // The STATS parser returns the baseline timer position via two
    // pointers. Keep the original parser and adjust only successful output.
    core::arch::global_asm!(r#"
    .pushsection .text.recoil_timer_layout,"ax",@progbits
    .global recoil_timer_layout_start
    .global recoil_timer_layout_end
recoil_timer_layout_start:
    push ebp
    mov ebp,esp
    push ebx
    push esi
    push edi
    mov esi,edx
    mov edi,[ebp+8]
    push dword ptr [ebp+12]
    push edi
    .byte 0xb8
    .global recoil_timer_parser
recoil_timer_parser:
    .long 0x00413ad0
    call eax
    mov ebx,eax
    test eax,eax
    jz .Ltimer_exit
    test esi,esi
    jz .Ltimer_exit
    test edi,edi
    jz .Ltimer_exit
    mov eax,[esi]
    cmp eax,-4096
    jl .Ltimer_exit
    cmp eax,4096
    jg .Ltimer_exit
    mov ecx,[edi]
    cmp ecx,-4096
    jl .Ltimer_exit
    cmp ecx,4096
    jg .Ltimer_exit
    .byte 0x2d
    .global recoil_timer_anchor_sub
recoil_timer_anchor_sub:
    .long 640
    .byte 0x69,0xc0
    .global recoil_timer_scale_x
recoil_timer_scale_x:
    .long 100
    test eax,eax
    js .Ltimer_xneg
    add eax,50
    jmp .Ltimer_xdiv
.Ltimer_xneg:
    sub eax,50
.Ltimer_xdiv:
    cdq
    mov ecx,100
    idiv ecx
    .byte 0x05
    .global recoil_timer_anchor_add
recoil_timer_anchor_add:
    .long 640
    mov [esi],eax
    mov eax,[edi]
    .byte 0x69,0xc0
    .global recoil_timer_scale_y
recoil_timer_scale_y:
    .long 100
    test eax,eax
    js .Ltimer_yneg
    add eax,50
    jmp .Ltimer_ydiv
.Ltimer_yneg:
    sub eax,50
.Ltimer_ydiv:
    cdq
    idiv ecx
    mov [edi],eax
.Ltimer_exit:
    mov eax,ebx
    pop edi
    pop esi
    pop ebx
    pop ebp
    ret 8
recoil_timer_layout_end:
    .popsection
"#);
