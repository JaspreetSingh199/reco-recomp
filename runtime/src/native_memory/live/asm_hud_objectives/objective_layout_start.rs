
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
    // Preserve the local frame while aligning the outgoing callback.
    mov edi,esp
    and esp,-16
    sub esp,8
    push dword ptr [ebp+12]
    push dword ptr [ebp+8]
    mov ecx,[ebp-68]
    mov edx,[ebp-72]
    .byte 0xb8
    .global recoil_ol_panel_bind
recoil_ol_panel_bind:
    .long 0x00413b10
    call eax
    mov esp,edi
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
    // Preserve the local frame while aligning the outgoing callback.
    mov edi,esp
    and esp,-16
    sub esp,8
    push dword ptr [ebp+12]
    push dword ptr [ebp+8]
    mov ecx,[ebp-68]
    mov edx,[ebp-72]
    .byte 0xb8
    .global recoil_ol_title_bind
recoil_ol_title_bind:
    .long 0x00413ad0
    call eax
    mov esp,edi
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
    // Preserve the local frame while aligning the outgoing callback.
    mov edi,esp
    and esp,-16
    sub esp,8
    push dword ptr [ebp+12]
    push dword ptr [ebp+8]
    mov ecx,[ebp-68]
    mov edx,[ebp-72]
    .byte 0xb8
    .global recoil_ol_body_bind
recoil_ol_body_bind:
    .long 0x00413ad0
    call eax
    mov esp,edi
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
    // Preserve the local frame while aligning the outgoing callback.
    mov edi,esp
    and esp,-16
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
    mov esp,edi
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
    // Preserve the local frame while aligning the outgoing callback.
    mov edi,esp
    and esp,-16
    sub esp,8
    push dword ptr [ebp+12]
    push dword ptr [ebp+8]
    mov ecx,[ebp-68]
    mov edx,[ebp-72]
    .byte 0xb8
    .global recoil_ol_notice_bind
recoil_ol_notice_bind:
    .long 0x00413ad0
    call eax
    mov esp,edi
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
