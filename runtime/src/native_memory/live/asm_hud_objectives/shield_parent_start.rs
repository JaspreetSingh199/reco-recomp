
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
