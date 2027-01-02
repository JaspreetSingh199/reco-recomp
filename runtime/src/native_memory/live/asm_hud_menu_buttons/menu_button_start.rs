
    // A plain retail BUTTONS leaf loads four independently owned bitmap
    // states in its shared binder. Scale the whole set or none; the same
    // current-header dimensions feed the draw and dynamic hit rectangle.
    core::arch::global_asm!(r#"
    .pushsection .text.recoil_menu_button,"ax",@progbits
    .global recoil_menu_button_start
    .global recoil_menu_button_end
recoil_menu_button_start:
    push ebp
    mov ebp,esp
    push ebx
    push esi
    push edi
    sub esp,948
    mov esi,ecx
    mov eax,[esi]
    mov dword ptr [ebp-32],0
    mov dword ptr [ebp-68],0
    cmp dword ptr [eax+0x7c],0x004b59f0
    jne .Lbutton_explicit
    cmp dword ptr [eax+0x2c],0x004b5350
    jne .Lbutton_tail
    jmp .Lbutton_common
.Lbutton_explicit:
    // Options checkboxes have no normal bitmap: a separately owned
    // rollover image and a checked label provide their visible states.
    cmp dword ptr [eax+0x7c],0x004b7340
    jne .Lbutton_not_checkbox
    cmp dword ptr [eax+0x2c],0x004b70b0
    jne .Lbutton_tail
    cmp dword ptr [eax+0x78],0x004b70c0
    jne .Lbutton_tail
    cmp dword ptr [esi+0x3c],0
    jne .Lbutton_tail
    cmp dword ptr [esi+0xdc],0
    jne .Lbutton_tail
    cmp dword ptr [esi+0xe0],0
    jne .Lbutton_tail
    cmp dword ptr [esi+0xf4],0
    jne .Lbutton_tail
    cmp dword ptr [esi+0x150],0
    jne .Lbutton_tail
    cmp dword ptr [esi+0x154],0
    jne .Lbutton_tail
    cmp dword ptr [esi+0x158],0
    jne .Lbutton_tail
    cmp dword ptr [esi+0x15c],0
    jne .Lbutton_tail
    cmp dword ptr [esi+0x160],0
    je .Lbutton_tail
    cmp dword ptr [esi+0x1c],0
    jne .Lbutton_tail
    cmp dword ptr [esi+0x48],0
    jne .Lbutton_tail
    mov edx,[esi+0x14]
    cmp edx,[esi+0xbc]
    jne .Lbutton_tail
    mov edx,[esi+0x18]
    cmp edx,[esi+0xc0]
    jne .Lbutton_tail
    mov dword ptr [ebp-32],3
    jmp .Lbutton_position_method
.Lbutton_not_checkbox:
    cmp dword ptr [eax+0x7c],0x004b82e0
    jne .Lbutton_not_cycle
    cmp dword ptr [eax+0x2c],0x004b5350
    jne .Lbutton_tail
    cmp dword ptr [eax+0x78],0x004b5740
    jne .Lbutton_tail
    cmp dword ptr [esi+0x3c],0
    jne .Lbutton_dynamic_cycle
    cmp dword ptr [esi+0xdc],0
    jne .Lbutton_tail
    cmp dword ptr [esi+0xe0],0
    jne .Lbutton_tail
    cmp dword ptr [esi+0xf4],0
    jne .Lbutton_tail
    cmp dword ptr [esi+0x1c],0
    jne .Lbutton_tail
    cmp dword ptr [esi+0x48],0
    jne .Lbutton_tail
    mov edx,[esi+0x14]
    cmp edx,[esi+0xbc]
    jne .Lbutton_tail
    mov edx,[esi+0x18]
    cmp edx,[esi+0xc0]
    jne .Lbutton_tail
    mov edx,[esi+0x150]
    cmp edx,1
    jb .Lbutton_tail
    cmp edx,20
    ja .Lbutton_tail
    // Each choice may own text, a preview image, or both.
    xor edx,edx
.Lbutton_cycle_preflight:
    mov ecx,[esi+edx*4+0x168]
    or ecx,[esi+edx*4+0x1b8]
    jz .Lbutton_tail
    inc edx
    cmp edx,[esi+0x150]
    jb .Lbutton_cycle_preflight
    mov dword ptr [ebp-32],4
    jmp .Lbutton_position_method
.Lbutton_dynamic_cycle:
    // The controls command-set selector binds normal/rollover art first;
    // its labels are populated later by 0x40a8ca with +bc/+c0 and
    // TEXTOFFSET. Preserve that future label origin in the same commit.
    cmp dword ptr [esi],0x004cd640
    jne .Lbutton_tail
    cmp dword ptr [esi+0x150],0
    jne .Lbutton_tail
    cmp dword ptr [esi+0x160],10
    jne .Lbutton_tail
    cmp dword ptr [esi+0x164],6
    jne .Lbutton_tail
    cmp dword ptr [esi+0xe0],0
    jne .Lbutton_tail
    cmp dword ptr [esi+0xf4],0
    jne .Lbutton_tail
    cmp dword ptr [esi+0xe4],0
    je .Lbutton_tail
    cmp dword ptr [esi+0x48],0
    jne .Lbutton_tail
    mov edx,[esi+0x14]
    cmp edx,[esi+0xbc]
    jne .Lbutton_tail
    mov edx,[esi+0x18]
    cmp edx,[esi+0xc0]
    jne .Lbutton_tail
    mov dword ptr [ebp-68],1
    jmp .Lbutton_common
.Lbutton_not_cycle:
    cmp dword ptr [eax+0x7c],0x004b85c0
    jne .Lbutton_cached
    // Briefing transport progress and options music/sound volume use
    // the same owned normal/fill pair and fraction setter. Their
    // postbind callbacks differ and must still run once.
    cmp dword ptr [esi],0x004cc910
    je .Lbutton_progress_vt
    cmp dword ptr [esi],0x004cdbc8
    jne .Lbutton_volume_second
    cmp dword ptr [eax+0x80],0x0040ccc0
    jne .Lbutton_tail
    jmp .Lbutton_progress_setter
.Lbutton_volume_second:
    cmp dword ptr [esi],0x004cdcd8
    jne .Lbutton_tail
    cmp dword ptr [eax+0x80],0x0040cc10
    jne .Lbutton_tail
    jmp .Lbutton_progress_setter
.Lbutton_progress_vt:
    cmp dword ptr [eax+0x80],0x00404e80
    jne .Lbutton_tail
.Lbutton_progress_setter:
    cmp dword ptr [eax+0x84],0x004b86b0
    jne .Lbutton_tail
    cmp dword ptr [eax+0x2c],0x004b5350
    jne .Lbutton_tail
    mov edx,[esi+0x3c]
    cmp edx,[esi+0x16c]
    jne .Lbutton_tail
    cmp dword ptr [esi+0x150],0
    je .Lbutton_tail
    mov dword ptr [ebp-32],2
    jmp .Lbutton_common
.Lbutton_cached:
    // The alternate binder caches its own MOUSERECT and retains aliases
    // for the enabled/disabled and rollover states. These are not new
    // owners; scale their shared headers through the same transaction.
    cmp dword ptr [eax+0x7c],0x004b8850
    jne .Lbutton_tail
    cmp dword ptr [eax+0x2c],0x004b8af0
    jne .Lbutton_tail
    cmp dword ptr [esi+0x158],1
    jne .Lbutton_tail
    mov edx,[esi+0x170]
    cmp edx,[esi+0x3c]
    jne .Lbutton_tail
    mov edx,[esi+0xf4]
    cmp edx,[esi+0x16c]
    jne .Lbutton_tail
    cmp edx,[esi+0x174]
    jne .Lbutton_tail
    mov edx,[esi+0xe4]
    cmp edx,[esi+0x178]
    jne .Lbutton_tail
    mov dword ptr [ebp-32],1
.Lbutton_common:
    cmp dword ptr [ebp-32],2
    je .Lbutton_position_method
    cmp dword ptr [eax+0x80],0x00404e80
    jne .Lbutton_tail
.Lbutton_position_method:
    cmp dword ptr [eax+0xc],0x004b3dd0
    jne .Lbutton_tail
    cmp dword ptr [ebp-32],3
    jae .Lbutton_ownership_ok
    cmp dword ptr [esi+0x34],1
    jne .Lbutton_tail
.Lbutton_ownership_ok:
    cmp dword ptr [esi+0x38],0
    jne .Lbutton_tail
    mov dword ptr [ebp-276],0
    mov edi,[esi+0x3c]
    cmp dword ptr [ebp-32],3
    jb .Lbutton_normal_header
    mov edi,[esi+0xe4]
    test edi,edi
    jz .Lbutton_tail
    // Verified original checkbox rollover is 33x23. A different
    // control definition must not inherit this hitbox policy.
    cmp dword ptr [ebp-32],3
    jne .Lbutton_header_ok
    cmp dword ptr [edi+4],0x00170021
    jne .Lbutton_tail
    jmp .Lbutton_header_ok
.Lbutton_normal_header:
    test edi,edi
    jz .Lbutton_tail
    cmp edi,[esi+0xdc]
    jne .Lbutton_tail
.Lbutton_header_ok:
    mov eax,[esi+0x14]
    or eax,[esi+0x18]
    js .Lbutton_tail
    movzx eax,word ptr [edi+4]
    cmp eax,1
    jb .Lbutton_tail
    cmp eax,4096
    ja .Lbutton_tail
    mov [ebp-16],eax
    movzx eax,word ptr [edi+6]
    cmp eax,1
    jb .Lbutton_tail
    cmp eax,4096
    ja .Lbutton_tail
    mov [ebp-20],eax
    cmp dword ptr [ebp-68],0
    je .Lbutton_check_cached_extent
    cmp dword ptr [ebp-16],10
    jbe .Lbutton_tail
    cmp dword ptr [ebp-20],6
    jbe .Lbutton_tail
.Lbutton_check_cached_extent:
    cmp dword ptr [ebp-32],3
    jb .Lbutton_clip_check
    // A cached hitbox is either empty before initial publication or
    // already exactly describes the original rollover extent.
    mov eax,[esi+0xcc]
    or eax,[esi+0xd0]
    or eax,[esi+0xd4]
    or eax,[esi+0xd8]
    jz .Lbutton_clip_check
    mov eax,[esi+0x14]
    cmp eax,[esi+0xcc]
    jne .Lbutton_tail
    add eax,[ebp-16]
    cmp eax,[esi+0xd4]
    jne .Lbutton_tail
    mov eax,[esi+0x18]
    cmp eax,[esi+0xd0]
    jne .Lbutton_tail
    add eax,[ebp-20]
    cmp eax,[esi+0xd8]
    jne .Lbutton_tail
.Lbutton_clip_check:
    // A clip associated with the screen's restore image must be precisely
    // the original button bounds, otherwise leave its custom layout alone.
    mov edx,[esi+0x1c]
    test edx,edx
    jz .Lbutton_fit
    mov eax,[esi+0x14]
    cmp eax,[esi+0x20]
    jne .Lbutton_tail
    add eax,[ebp-16]
    cmp eax,[esi+0x28]
    jne .Lbutton_tail
    mov eax,[esi+0x18]
    cmp eax,[esi+0x24]
    jne .Lbutton_tail
    add eax,[ebp-20]
    cmp eax,[esi+0x2c]
    jne .Lbutton_tail
.Lbutton_fit:
    // Transform the retail anchor before deriving the new top-left.
    // No publication until the existing bitmap/labels transaction commits.
    mov ecx,[esi+0x14]
    mov edx,[esi+0x18]
    cmp dword ptr [esi+0x48],0
    je .Lbutton_anchor
    mov eax,[ebp-16]
    shr eax,1
    add ecx,eax
    jo .Lbutton_tail
    mov eax,[ebp-20]
    shr eax,1
    add edx,eax
    jo .Lbutton_tail
.Lbutton_anchor:
    .byte 0xb8
    .global recoil_menu_button_layout
recoil_menu_button_layout:
    .long 0
    call eax
    mov [ebp-300],eax
    mov [ebp-304],edx
    .byte 0xbb
    .global recoil_menu_button_scale
recoil_menu_button_scale:
    .long 100
    mov eax,[ebp-16]
    imul eax,ebx
    add eax,50
    xor edx,edx
    mov ecx,100
    div ecx
    cmp eax,4096
    ja .Lbutton_tail
    // The retail +0x48 flag means the position setter stores
    // center minus floor(extent / 2). Preserve that same center.
    mov edx,[ebp-300]
    cmp dword ptr [esi+0x48],0
    je .Lbutton_x
    mov edi,eax
    shr edi,1
    sub edx,edi
    js .Lbutton_tail
.Lbutton_x:
    test edx,edx
    js .Lbutton_tail
    mov [ebp-52],edx
    add eax,edx
    jc .Lbutton_tail
    .byte 0x3d
    .global recoil_menu_button_width
recoil_menu_button_width:
    .long 640
    ja .Lbutton_tail
    mov [ebp-24],eax
    mov eax,[ebp-20]
    imul eax,ebx
    add eax,50
    xor edx,edx
    div ecx
    cmp eax,4096
    ja .Lbutton_tail
    mov edx,[ebp-304]
    cmp dword ptr [esi+0x48],0
    je .Lbutton_y
    mov edi,eax
    shr edi,1
    sub edx,edi
    js .Lbutton_tail
.Lbutton_y:
    test edx,edx
    js .Lbutton_tail
    mov [ebp-56],edx
    add eax,edx
    jc .Lbutton_tail
    .byte 0x3d
    .global recoil_menu_button_height
recoil_menu_button_height:
    .long 480
    ja .Lbutton_tail
    mov [ebp-28],eax
    mov edx,[esi+0x1c]
    test edx,edx
    jz .Lbutton_collect
    movsx eax,word ptr [edx+4]
    test eax,eax
    jle .Lbutton_tail
    cmp [ebp-24],eax
    ja .Lbutton_tail
    movsx eax,word ptr [edx+6]
    test eax,eax
    jle .Lbutton_tail
    cmp [ebp-28],eax
    ja .Lbutton_tail
.Lbutton_collect:
    // Four retail label vectors (normal/pressed/rollover/disabled).
    // Preflight positions and the actual measured, already DPI-adjusted
    // font extents; retain the retail label objects and rendering.
    mov [ebp-280],ebx
    mov dword ptr [ebp-284],0x110
.Lbutton_label_vector:
    mov eax,[ebp-284]
    mov edi,[esi+eax]
    mov edx,[esi+eax+4]
    cmp edi,edx
    je .Lbutton_next_vector
    // Both supported binders have a non-null current bitmap: the
    // alternate binder's cached MOUSERECT is therefore bitmap-based.
    test edi,edi
    jz .Lbutton_tail
    cmp edx,[esi+eax+8]
    ja .Lbutton_tail
    sub edx,edi
    jbe .Lbutton_tail
    test edx,3
    jnz .Lbutton_tail
    cmp edx,128
    ja .Lbutton_tail
    add edx,edi
    mov [ebp-288],edi
    mov [ebp-292],edx
.Lbutton_label:
    mov edi,[ebp-288]
    mov edi,[edi]
    test edi,edi
    jnz .Lbutton_label_present
    cmp dword ptr [ebp-284],0x168
    jne .Lbutton_tail
    cmp dword ptr [ebp-32],4
    jne .Lbutton_tail
    jmp .Lbutton_label_advance
.Lbutton_label_present:
    cmp dword ptr [edi],0x004cd388
    jne .Lbutton_tail
    cmp dword ptr [edi+0x278],0
    jne .Lbutton_tail
    cmp dword ptr [edi+0x1c],0
    jne .Lbutton_tail
    // A dirty text object must be measured by its existing virtual
    // routine before using the cached raster extent. It may refresh its
    // own cache, but positions and bitmap states are not published here.
    cmp dword ptr [edi+0x270],0
    je .Lbutton_label_metrics
    mov ecx,edi
    mov eax,[edi]
    call dword ptr [eax+0x90]
    cmp dword ptr [edi+0x270],0
    jne .Lbutton_tail
.Lbutton_label_metrics:
    mov ecx,[ebp-276]
    cmp ecx,32
    jae .Lbutton_tail
    lea edx,[ebp-688]
.Lbutton_label_unique:
    test ecx,ecx
    jz .Lbutton_label_record
    cmp [edx],edi
    je .Lbutton_tail
    add edx,12
    dec ecx
    jmp .Lbutton_label_unique
.Lbutton_label_record:
    mov [edx],edi
    mov [ebp-296],edx
    mov eax,[edi+0x14]
    sub eax,[esi+0x14]
    jo .Lbutton_tail
    cmp eax,[ebp-16]
    ja .Lbutton_tail
    imul eax,[ebp-280]
    add eax,50
    xor edx,edx
    mov ecx,100
    div ecx
    add eax,[ebp-52]
    jc .Lbutton_tail
    mov edx,[ebp-296]
    mov [edx+4],eax
    mov edx,[edi+0x25c]
    test edx,edx
    js .Lbutton_tail
    // The draw routine interprets +144 as left/center/right alignment.
    // Check the raster's left edge, not merely the stored anchor.
    mov ecx,[edi+0x144]
    test ecx,ecx
    jz .Lbutton_label_left
    cmp ecx,1
    jne .Lbutton_label_right
    shr edx,1
    sub eax,edx
    jc .Lbutton_tail
    jmp .Lbutton_label_left
.Lbutton_label_right:
    cmp ecx,2
    jne .Lbutton_tail
    sub eax,edx
    jc .Lbutton_tail
.Lbutton_label_left:
    cmp eax,[ebp-52]
    jb .Lbutton_tail
    add eax,[edi+0x25c]
    jc .Lbutton_tail
    mov ecx,100
    cmp eax,[ebp-24]
    ja .Lbutton_tail
    mov eax,[edi+0x18]
    sub eax,[esi+0x18]
    jo .Lbutton_tail
    cmp eax,[ebp-20]
    ja .Lbutton_tail
    imul eax,[ebp-280]
    add eax,50
    xor edx,edx
    div ecx
    add eax,[ebp-56]
    jc .Lbutton_tail
    mov edx,[ebp-296]
    mov [edx+8],eax
    mov edx,[edi+0x260]
    test edx,edx
    js .Lbutton_tail
    add eax,edx
    jc .Lbutton_tail
    cmp eax,[ebp-28]
    ja .Lbutton_tail
    inc dword ptr [ebp-276]
.Lbutton_label_advance:
    add dword ptr [ebp-288],4
    mov eax,[ebp-288]
    cmp eax,[ebp-292]
    jb .Lbutton_label
.Lbutton_next_vector:
    add dword ptr [ebp-284],16
    cmp dword ptr [ebp-284],0x150
    jb .Lbutton_label_vector
    cmp dword ptr [ebp-32],4
    jne .Lbutton_checked_child
    cmp dword ptr [ebp-284],0x150
    jne .Lbutton_labels_complete
    mov dword ptr [ebp-284],0x168
    lea eax,[esi+0x168]
    mov [ebp-288],eax
    mov edx,[esi+0x150]
    lea eax,[eax+edx*4]
    mov [ebp-292],eax
    jmp .Lbutton_label
.Lbutton_checked_child:
    cmp dword ptr [ebp-32],3
    jne .Lbutton_labels_complete
    cmp dword ptr [ebp-284],0x150
    jne .Lbutton_labels_complete
    // The checked label is an independent owned child (not part of
    // the four base state vectors). Use the same measured preflight.
    mov dword ptr [ebp-284],0x160
    lea eax,[esi+0x160]
    mov [ebp-288],eax
    add eax,4
    mov [ebp-292],eax
    jmp .Lbutton_label
.Lbutton_labels_complete:
    mov ebx,[ebp-280]
    cmp dword ptr [ebp-32],1
    jne .Lbutton_collect_states
    // Scale explicit hit endpoints relative to the unchanged image origin.
    // The retail MOUSERECT may be a subset of its bitmap. Preserve padding;
    // reject custom rectangles extending outside the supported visual area.
    mov eax,[esi+0x15c]
    cmp eax,[esi+0x164]
    jge .Lbutton_tail
    mov eax,[esi+0x160]
    cmp eax,[esi+0x168]
    jge .Lbutton_tail
    xor edi,edi
.Lbutton_mouse_rect:
    mov eax,[esi+edi*4+0x15c]
    mov ecx,edi
    and ecx,1
    sub eax,[esi+ecx*4+0x14]
    jo .Lbutton_tail
    test eax,eax
    js .Lbutton_tail
    cmp ecx,0
    jne .Lbutton_mouse_y
    cmp eax,[ebp-16]
    ja .Lbutton_tail
    jmp .Lbutton_mouse_scale
.Lbutton_mouse_y:
    cmp eax,[ebp-20]
    ja .Lbutton_tail
.Lbutton_mouse_scale:
    imul eax,ebx
    add eax,50
    xor edx,edx
    push ecx
    mov ecx,100
    div ecx
    pop ecx
    neg ecx
    add eax,[ebp+ecx*4-52]
    jc .Lbutton_tail
    mov [ebp+edi*4-48],eax
    inc edi
    cmp edi,4
    jb .Lbutton_mouse_rect
    mov eax,[ebp-48]
    cmp eax,[ebp-40]
    jge .Lbutton_tail
    mov eax,[ebp-44]
    cmp eax,[ebp-36]
    jge .Lbutton_tail
.Lbutton_collect_states:
    // Temporary compact pointer array for the shared allocation transaction:
    // count at +0, pointers from +0xbc. No retail object fields repurposed.
    lea edi,[ebp-960]
    mov dword ptr [edi],0
    xor ebx,ebx
.Lbutton_state:
    lea eax,[esi+ebx*4+0xdc]
    cmp ebx,3
    jne .Lbutton_field
    add eax,12
.Lbutton_field:
    mov eax,[eax]
    test eax,eax
    jz .Lbutton_next
    movzx edx,word ptr [eax+4]
    cmp edx,[ebp-16]
    jne .Lbutton_tail
    movzx edx,word ptr [eax+6]
    cmp edx,[ebp-20]
    jne .Lbutton_tail
    mov ecx,[edi]
    mov [edi+ecx*4+0xbc],eax
    inc dword ptr [edi]
.Lbutton_next:
    inc ebx
    cmp ebx,4
    jb .Lbutton_state
    cmp dword ptr [ebp-32],4
    je .Lbutton_preview_start
    cmp dword ptr [ebp-32],2
    jne .Lbutton_allocate
    // Preserve the same normalized progress on a matched fill pair.
    cmp dword ptr [edi],1
    jne .Lbutton_tail
    mov eax,[esi+0x150]
    movzx edx,word ptr [eax+4]
    cmp edx,[ebp-16]
    jne .Lbutton_tail
    movzx edx,word ptr [eax+6]
    cmp edx,[ebp-20]
    jne .Lbutton_tail
    mov [edi+0xc0],eax
    mov dword ptr [edi],2
    jmp .Lbutton_allocate
.Lbutton_preview_start:
    // Preview objects have independently owned images, possibly placed
    // outside the parent rollover. Preflight the absolute canvas bounds
    // and add every image to the same allocation transaction.
    mov dword ptr [ebp-60],0
.Lbutton_preview_next:
    mov eax,[ebp-60]
    cmp eax,[esi+0x150]
    jae .Lbutton_preview_done
    mov edi,[esi+eax*4+0x1b8]
    test edi,edi
    jz .Lbutton_preview_advance
    cmp dword ptr [edi],0x004d3428
    jne .Lbutton_tail
    cmp dword ptr [edi+0x34],1
    jne .Lbutton_tail
    cmp dword ptr [edi+0x38],0
    jne .Lbutton_tail
    cmp dword ptr [edi+0x48],0
    jne .Lbutton_tail
    cmp dword ptr [edi+0x1c],0
    jne .Lbutton_tail
    mov eax,[edi+0x3c]
    test eax,eax
    jz .Lbutton_tail
    mov [ebp-64],eax
    mov ecx,[ebp-276]
    cmp ecx,32
    jae .Lbutton_tail
    lea edx,[ebp-688]
.Lbutton_preview_unique:
    test ecx,ecx
    jz .Lbutton_preview_record
    cmp [edx],edi
    je .Lbutton_tail
    add edx,12
    dec ecx
    jmp .Lbutton_preview_unique
.Lbutton_preview_record:
    mov [edx],edi
    mov [ebp-296],edx
    mov ecx,[edi+0x14]
    mov edx,[edi+0x18]
    cmp ecx,-4096
    jl .Lbutton_tail
    cmp ecx,4096
    jg .Lbutton_tail
    cmp edx,-4096
    jl .Lbutton_tail
    cmp edx,4096
    jg .Lbutton_tail
    .byte 0xb8
    .global recoil_menu_preview_layout
recoil_menu_preview_layout:
    .long 0
    call eax
    mov ecx,[ebp-296]
    mov [ecx+4],eax
    mov [ecx+8],edx
    or eax,edx
    js .Lbutton_tail
    mov edi,[ebp-64]
    movzx eax,word ptr [edi+4]
    test eax,eax
    jz .Lbutton_tail
    cmp eax,4096
    ja .Lbutton_tail
    imul eax,[ebp-280]
    add eax,50
    xor edx,edx
    mov ecx,100
    div ecx
    cmp eax,4096
    ja .Lbutton_tail
    mov edx,[ebp-296]
    add eax,[edx+4]
    jc .Lbutton_tail
    .byte 0x3d
    .global recoil_menu_preview_width
recoil_menu_preview_width:
    .long 640
    ja .Lbutton_tail
    movzx eax,word ptr [edi+6]
    test eax,eax
    jz .Lbutton_tail
    cmp eax,4096
    ja .Lbutton_tail
    imul eax,[ebp-280]
    add eax,50
    xor edx,edx
    div ecx
    cmp eax,4096
    ja .Lbutton_tail
    mov edx,[ebp-296]
    add eax,[edx+8]
    jc .Lbutton_tail
    .byte 0x3d
    .global recoil_menu_preview_height
recoil_menu_preview_height:
    .long 480
    ja .Lbutton_tail
    lea edi,[ebp-960]
    mov ecx,[edi]
    cmp ecx,21
    jae .Lbutton_tail
    mov eax,[ebp-64]
    mov [edi+ecx*4+0xbc],eax
    inc dword ptr [edi]
    inc dword ptr [ebp-276]
.Lbutton_preview_advance:
    inc dword ptr [ebp-60]
    jmp .Lbutton_preview_next
.Lbutton_preview_done:
    lea edi,[ebp-960]
.Lbutton_allocate:
    mov ecx,edi
    .byte 0xb8
    .global recoil_menu_button_group
recoil_menu_button_group:
    .long 0
    call eax
    test eax,eax
    jz .Lbutton_tail
    cmp dword ptr [ebp-32],1
    jne .Lbutton_restore
    mov eax,[ebp-48]
    mov [esi+0x15c],eax
    mov eax,[ebp-44]
    mov [esi+0x160],eax
    mov eax,[ebp-40]
    mov [esi+0x164],eax
    mov eax,[ebp-36]
    mov [esi+0x168],eax
.Lbutton_restore:
    cmp dword ptr [ebp-32],3
    jb .Lbutton_restore_position
    mov eax,[ebp-52]
    mov [esi+0xbc],eax
    mov [esi+0xcc],eax
    mov eax,[ebp-56]
    mov [esi+0xc0],eax
    mov [esi+0xd0],eax
    mov eax,[ebp-24]
    mov [esi+0xd4],eax
    mov eax,[ebp-28]
    mov [esi+0xd8],eax
.Lbutton_restore_position:
    cmp dword ptr [ebp-68],0
    je .Lbutton_commit_position
    mov eax,[ebp-52]
    mov [esi+0xbc],eax
    mov eax,[ebp-56]
    mov [esi+0xc0],eax
    mov eax,10
    imul eax,[ebp-280]
    add eax,50
    xor edx,edx
    mov ecx,100
    div ecx
    mov [esi+0x160],eax
    mov eax,6
    imul eax,[ebp-280]
    add eax,50
    xor edx,edx
    div ecx
    mov [esi+0x164],eax
.Lbutton_commit_position:
    mov eax,[ebp-52]
    mov [esi+0x14],eax
    mov edx,[ebp-56]
    mov [esi+0x18],edx
    cmp dword ptr [esi+0x1c],0
    je .Lbutton_refresh
    mov [esi+0x20],eax
    mov [esi+0x24],edx
    mov eax,[ebp-24]
    mov [esi+0x28],eax
    mov eax,[ebp-28]
    mov [esi+0x2c],eax
.Lbutton_refresh:
    mov ecx,esi
    mov eax,[esi]
    call dword ptr [eax+0x20]
    cmp dword ptr [ebp-32],2
    jne .Lbutton_commit_labels
    mov ecx,esi
    mov eax,[esi]
    // One stack argument; align the call site for host SSE callbacks.
    // EDI is callee-saved and reinitialized at commit_labels.
    mov edi,esp
    and esp,-16
    sub esp,12
    push dword ptr [esi+0x14c]
    call dword ptr [eax+0x84]
    mov esp,edi
.Lbutton_commit_labels:
    // Commit child positions only after all owned images are committed.
    // The original setter handles its own dirty/refresh flag.
    lea edi,[ebp-688]
    mov ebx,[ebp-276]
.Lbutton_publish_label:
    test ebx,ebx
    jz .Lbutton_edit_caret
    mov ecx,[edi]
    mov eax,[ecx]
    push dword ptr [edi+8]
    push dword ptr [edi+4]
    call dword ptr [eax+0xc]
    add edi,12
    dec ebx
    jmp .Lbutton_publish_label
.Lbutton_edit_caret:
    // NAME inherits the normal bitmap/label binder. Its caret is an
    // independent primitive whose original zero half-width is consumed
    // every draw by 0x4b4810, around the measured text endpoint. At 200%
    // and above use the next visible symmetric width (three pixels).
    // Only after the field and label actually committed; do not alter
    // its character buffer, input focus, cursor index or blink state.
    cmp dword ptr [esi],0x004d0290
    jne .Lbutton_tail
    cmp dword ptr [esi+0x260],0x004d3500
    jne .Lbutton_tail
    cmp dword ptr [esi+0x368],0
    jne .Lbutton_tail
    cmp byte ptr [esi+0x370],0
    jne .Lbutton_tail
    cmp dword ptr [ebp-280],200
    jb .Lbutton_tail
    mov dword ptr [esi+0x368],1
.Lbutton_tail:
    mov ecx,esi
    mov eax,[esi]
    add esp,948
    pop edi
    pop esi
    pop ebx
    pop ebp
    jmp dword ptr [eax+0x80]
recoil_menu_button_end:
    .popsection
"#);
