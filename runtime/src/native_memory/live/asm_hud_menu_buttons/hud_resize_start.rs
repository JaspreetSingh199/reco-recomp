core::arch::global_asm!(r#"
    .pushsection .text.recoil_hud_resize,"ax",@progbits
    .global recoil_hud_resize_start
    .global recoil_hud_resize_end
recoil_hud_resize_start:
    push ebp
    mov ebp, esp
    push ebx
    push esi
    push edi
    sub esp, 60
    mov [ebp-16], ecx
    .byte 0xb8
    .global recoil_hud_loader_operand
recoil_hud_loader_operand:
    .long 0x0046dd30
    call eax
    mov esi, eax
    test esi, esi
    jz .Lhud_done
    mov ecx, [ebp-16]
    test ecx, ecx
    jz .Lhud_done
    // Check each byte before reading the next one, including short names.
    cmp byte ptr [ecx], 0
    je .Lhud_done
    cmp byte ptr [ecx+1], 0
    je .Lhud_done
    cmp byte ptr [ecx+2], 0
    je .Lhud_done
    cmp byte ptr [ecx+3], 0
    je .Lhud_done
    cmp byte ptr [ecx+4], 0
    je .Lhud_done
    cmp byte ptr [ecx+5], 0
    je .Lhud_done
    cmp byte ptr [ecx+6], 0
    je .Lhud_done
    cmp byte ptr [ecx+7], 0
    je .Lhud_done
    // Match retail's case-insensitive archive lookup, but only exact
    // eight-letter ASCII names (the terminating NUL is checked below).
    mov eax, [ecx]
    mov edx, [ecx+4]
    or eax, 0x20202020
    or edx, 0x20202020
    cmp eax, 0x73706f74
    jne .Lhud_icon
    cmp edx, 0x70697274
    jne .Lhud_done
    jmp .Lhud_name_end
.Lhud_icon:
    cmp eax, 0x6e6f6369
    jne .Lhud_done
    cmp edx, 0x6b636162
    jne .Lhud_done
.Lhud_name_end:
    cmp byte ptr [ecx+8], 0
    jne .Lhud_done
    movzx eax, word ptr [esi+4]
    test eax, eax
    jz .Lhud_done
    cmp eax, 4096
    ja .Lhud_done
    mov [ebp-20], eax
    movzx ecx, word ptr [esi+6]
    test ecx, ecx
    jz .Lhud_done
    cmp ecx, 4096
    ja .Lhud_done
    mov [ebp-24], ecx
    imul eax, ecx
    cmp [esi], eax
    jne .Lhud_done
    mov eax, [ebp-20]
    cmp [esi+52], eax
    jne .Lhud_done
    .byte 0xa1
    .global recoil_hud_width_operand
recoil_hud_width_operand:
    .long 0x00632200
    cmp eax, 1024
    jbe .Lhud_done
    cmp eax, 4096
    ja .Lhud_done
    cmp eax, [ebp-20]
    jbe .Lhud_done
    mov [ebp-28], eax
    mov eax, [esi+16]
    test eax, eax
    jz .Lhud_done
    mov [ebp-32], eax
    test byte ptr [esi+9], 0x20
    jz .Lhud_done
    test byte ptr [esi+9], 2
    jnz .Lhud_done
    cmp dword ptr [esi+20], 0
    jne .Lhud_done
    cmp dword ptr [esi+48], 0
    jne .Lhud_done
    mov eax, 1
    cmp word ptr [esi+14], 0
    jne .Lhud_bpp
    movzx eax, byte ptr [esi+9]
    and eax, 1
    inc eax
.Lhud_bpp:
    mov [ebp-36], eax
    // Use the same effective DPI as measured HUD objects. The two outer
    // quarters scale uniformly on both axes; only the center absorbs width.
    .byte 0xb8
    .global recoil_hud_scale_operand
recoil_hud_scale_operand:
    .long 100
    mov [ebp-72], eax
    imul eax, [ebp-24]
    add eax, 50
    xor edx, edx
    mov ecx, 100
    div ecx
    cmp eax, 4096
    ja .Lhud_done
    cmp eax, 0
    je .Lhud_done
    // Keep the previous 100% widening policy; the added DPI resize must
    // fit the configured vertical dimension.
    cmp dword ptr [ebp-72], 100
    je .Lhud_height_ok
    .byte 0x3d
    .global recoil_hud_height_limit
recoil_hud_height_limit:
    .long 4096
    ja .Lhud_done
.Lhud_height_ok:
    mov [ebp-44], eax
    mov eax, [ebp-20]
    shr eax, 2
    mov [ebp-48], eax
    imul eax, [ebp-72]
    add eax, 50
    xor edx, edx
    div ecx
    mov [ebp-52], eax
    add eax, eax
    mov edx, [ebp-28]
    sub edx, eax
    jbe .Lhud_done
    mov [ebp-56], edx
    mov eax, [ebp-48]
    add eax, eax
    mov edx, [ebp-20]
    sub edx, eax
    mov [ebp-68], edx
    mov eax, [ebp-36]
    imul eax, [ebp-28]
    imul eax, [ebp-44]
    push eax
    .byte 0xff, 0x15
    .global recoil_hud_malloc_operand
recoil_hud_malloc_operand:
    .long 0x004cc5dc
    add esp, 4
    test eax, eax
    jz .Lhud_done
    cmp eax, [ebp-32]
    je .Lhud_done
    mov [ebp-40], eax
    mov edi, eax
    mov dword ptr [ebp-60], 0
.Lhud_row:
    mov eax, [ebp-60]
    imul eax, [ebp-24]
    xor edx, edx
    div dword ptr [ebp-44]
    imul eax, [ebp-20]
    mov ebx, eax
    xor ecx, ecx
.Lhud_pixel:
    mov eax, [ebp-52]
    cmp ecx, eax
    jb .Lhud_left_edge
    mov edx, [ebp-28]
    sub edx, eax
    cmp ecx, edx
    jae .Lhud_right_edge
    mov eax, ecx
    sub eax, [ebp-52]
    imul eax, [ebp-68]
    xor edx, edx
    div dword ptr [ebp-56]
    add eax, [ebp-48]
    jmp .Lhud_sample
.Lhud_left_edge:
    mov eax, ecx
    imul eax, [ebp-48]
    xor edx, edx
    div dword ptr [ebp-52]
    jmp .Lhud_sample
.Lhud_right_edge:
    mov eax, ecx
    sub eax, [ebp-28]
    add eax, [ebp-52]
    imul eax, [ebp-48]
    xor edx, edx
    div dword ptr [ebp-52]
    add eax, [ebp-20]
    sub eax, [ebp-48]
.Lhud_sample:
    add eax, ebx
    imul eax, [ebp-36]
    add eax, [ebp-32]
    mov dl, [eax]
    mov [edi], dl
    inc edi
    cmp dword ptr [ebp-36], 1
    je .Lhud_next
    mov dl, [eax+1]
    mov [edi], dl
    inc edi
.Lhud_next:
    inc ecx
    cmp ecx, [ebp-28]
    jb .Lhud_pixel
    inc dword ptr [ebp-60]
    mov eax, [ebp-60]
    cmp eax, [ebp-44]
    jb .Lhud_row
    mov eax, [ebp-28]
    mov [esi+4], ax
    mov [esi+52], eax
    mov edx, [ebp-44]
    mov [esi+6], dx
    imul eax, edx
    mov [esi], eax
    mov eax, [ebp-40]
    mov [esi+16], eax
    push dword ptr [ebp-32]
    .byte 0xff, 0x15
    .global recoil_hud_free_operand
recoil_hud_free_operand:
    .long 0x004cc5b4
    add esp, 4
.Lhud_done:
    mov eax, esi
    add esp, 60
    pop edi
    pop esi
    pop ebx
    pop ebp
    ret
recoil_hud_resize_end:
    .popsection
"#);
    // Independent nearest-neighbor resize for the single verified bitmap
    // font loader call. Run before the guest scans glyph delimiters, so the
    // original parser supplies consistent drawing and measurement metrics.
    core::arch::global_asm!(r#"
    .pushsection .text.recoil_font_atlas_resize,"ax",@progbits
    .global recoil_font_atlas_start
    .global recoil_font_atlas_end
recoil_font_atlas_start:
    push ebp
    mov ebp, esp
    push ebx
    push esi
    push edi
    sub esp, 40
    .byte 0xb8
    .global recoil_font_atlas_loader
recoil_font_atlas_loader:
    .long 0x0046d900
    call eax
    mov esi, eax
    test esi, esi
    jz .Lfont_done
    // Font parsing requires 16-bit columns. Reticles are bound as ordinary
    // owned images and also accept packed indexed pixels with their palette
    // metadata left unchanged. Never resize compressed/auxiliary images.
    mov al, [esi+9]
    and al, 0x23
    cmp al, 0x21
    jne .Lfont_indexed
    cmp word ptr [esi+14], 0
    jne .Lfont_indexed
    mov dword ptr [ebp-48], 2
    jmp .Lfont_format
.Lfont_indexed:
    .byte 0xb8
    .global recoil_font_atlas_indexed
recoil_font_atlas_indexed:
    .long 0
    test eax, eax
    jz .Lfont_done
    mov al, [esi+9]
    and al, 0x23
    cmp al, 0x20
    je .Lfont_palette
    cmp al, 0x21
    jne .Lfont_done
    cmp word ptr [esi+14], 0
    je .Lfont_done
.Lfont_palette:
    cmp word ptr [esi+14], 256
    ja .Lfont_done
    cmp word ptr [esi+14], 0
    je .Lfont_byte
    cmp dword ptr [esi+24], 0
    je .Lfont_done
.Lfont_byte:
    mov dword ptr [ebp-48], 1
.Lfont_format:
    cmp dword ptr [esi+20], 0
    jne .Lfont_done
    cmp dword ptr [esi+48], 0
    jne .Lfont_done
    mov eax, [esi+16]
    test eax, eax
    jz .Lfont_done
    mov [ebp-32], eax
    movzx eax, word ptr [esi+4]
    test eax, eax
    jz .Lfont_done
    cmp eax, 4096
    ja .Lfont_done
    cmp [esi+52], eax
    jne .Lfont_done
    mov [ebp-16], eax
    movzx ecx, word ptr [esi+6]
    test ecx, ecx
    jz .Lfont_done
    cmp ecx, 4096
    ja .Lfont_done
    mov [ebp-20], ecx
    imul eax, ecx
    cmp [esi], eax
    jne .Lfont_done
    .byte 0xbb
    .global recoil_font_atlas_scale
recoil_font_atlas_scale:
    .long 100
    cmp ebx, 100
    jbe .Lfont_done
    cmp ebx, 300
    ja .Lfont_done
    // Preserve the original font parser's space advance, scaled once.
    // EDX returns this value only on successful publication (-1 otherwise).
    mov eax, [ebp-16]
    xor edx, edx
    mov ecx, 95
    div ecx
    dec eax
    js .Lfont_space_ready
    imul eax, ebx
    add eax, 50
    xor edx, edx
    mov ecx, 100
    div ecx
.Lfont_space_ready:
    mov [ebp-52], eax
    mov eax, [ebp-16]
    imul eax, ebx
    add eax, 50
    xor edx, edx
    mov ecx, 100
    div ecx
    cmp eax, 4096
    ja .Lfont_done
    mov [ebp-24], eax
    mov eax, [ebp-20]
    imul eax, ebx
    add eax, 50
    xor edx, edx
    div ecx
    cmp eax, 4096
    ja .Lfont_done
    mov [ebp-28], eax
    imul eax, [ebp-24]
    imul eax, [ebp-48]
    push eax
    .byte 0xff,0x15
    .global recoil_font_atlas_malloc
recoil_font_atlas_malloc:
    .long 0x004cc5dc
    add esp, 4
    test eax, eax
    jz .Lfont_done
    cmp eax, [ebp-32]
    je .Lfont_done
    mov [ebp-36], eax
    mov edi, eax
    mov dword ptr [ebp-40], 0
.Lfont_row:
    mov eax, [ebp-40]
    imul eax, [ebp-20]
    xor edx, edx
    div dword ptr [ebp-28]
    imul eax, [ebp-16]
    imul eax, [ebp-48]
    add eax, [ebp-32]
    mov [ebp-44], eax
    xor ebx, ebx
.Lfont_column:
    mov eax, ebx
    imul eax, [ebp-16]
    xor edx, edx
    div dword ptr [ebp-24]
    mov ecx, [ebp-44]
    imul eax, [ebp-48]
    mov dl, [ecx+eax]
    mov [edi], dl
    inc edi
    cmp dword ptr [ebp-48], 1
    je .Lfont_next
    mov dl, [ecx+eax+1]
    mov [edi], dl
    inc edi
.Lfont_next:
    inc ebx
    cmp ebx, [ebp-24]
    jb .Lfont_column
    inc dword ptr [ebp-40]
    mov eax, [ebp-40]
    cmp eax, [ebp-28]
    jb .Lfont_row
    // Publish only after the whole replacement has been initialized.
    mov eax, [ebp-24]
    mov [esi+4], ax
    mov [esi+52], eax
    mov ecx, [ebp-28]
    mov [esi+6], cx
    imul eax, ecx
    mov [esi], eax
    mov eax, [ebp-36]
    mov [esi+16], eax
    push dword ptr [ebp-32]
    .byte 0xff,0x15
    .global recoil_font_atlas_free
recoil_font_atlas_free:
    .long 0x004cc5b4
    add esp, 4
    mov edx, [ebp-52]
    jmp .Lfont_return
.Lfont_done:
    mov edx, -1
.Lfont_return:
    mov eax, esi
    add esp, 40
    pop edi
    pop esi
    pop ebx
    pop ebp
    ret
recoil_font_atlas_end:
    .popsection
"#);
