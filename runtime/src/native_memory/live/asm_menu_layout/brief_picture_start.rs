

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
