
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
