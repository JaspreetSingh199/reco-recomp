//! Checked guest address regions for the native provider boundary.
#[cfg(all(target_os="linux",target_arch="x86"))]
#[path="native_config.rs"]
mod config;
use crate::dispatch::GuestIo;
use std::collections::BTreeMap;

// Explicit extended modes keep the retail high-resolution layout selector.
// The actual render extent is independent of this legacy enumeration.
#[cfg(any(test, all(target_os="linux",target_arch="x86")))]
fn render_mode_plan(width:u32,height:u32)->Option<(u32,bool)> {
    match (width,height) {
        (800,600)=>Some((6,false)),
        (1024,768)=>Some((7,false)),
        (1280,720)|(1280,800)|(1600,900)|(1920,1080)|(2560,1440)|(3840,2160)=>Some((7,true)),
        _=>None,
    }
}

#[derive(Default)]
pub(crate) struct NativeMemory {
    regions: BTreeMap<u32, (Vec<u8>, bool)>,
    allocations: BTreeMap<u32, u32>,
}
impl NativeMemory {
    // Staging adapter: owned bytes, not live process mappings.
    pub(crate) fn insert(&mut self, base: u32, bytes: Vec<u8>, writable: bool) -> Result<(), String> {
        let size = u32::try_from(bytes.len()).map_err(|_| "region too large")?;
        let end = base.checked_add(size).ok_or("region overflow")?;
        if base == 0 || size == 0 || self.regions.iter().any(|(&b,(v,_))| b < end && base < b.saturating_add(v.len() as u32)) {
            return Err("invalid or overlapping region".into());
        }
        self.regions.insert(base,(bytes,writable));
        Ok(())
    }
    fn locate(&self, address: u32, length: usize, write: bool) -> Result<(u32,usize),String> {
        let (&base,(bytes,writable)) = self.regions.range(..=address).next_back().ok_or("unmapped address")?;
        let offset = (address-base) as usize;
        if offset.checked_add(length).is_none_or(|end| end > bytes.len()) || (write && !writable) {
            return Err("native region access denied".into());
        }
        Ok((base,offset))
    }
}
impl GuestIo for NativeMemory {
    fn read_u32(&self,a:u32)->Result<u32,String>{
        Ok(u32::from_le_bytes(self.read_bytes(a,4)?.try_into().unwrap()))
    }
    fn write_u32(&mut self,a:u32,v:u32)->Result<(),String>{self.write_bytes(a,&v.to_le_bytes())}
    fn read_bytes(&self,a:u32,n:usize)->Result<Vec<u8>,String>{
        let (b,o)=self.locate(a,n,false)?;
        Ok(self.regions[&b].0[o..o+n].to_vec())
    }
    fn write_bytes(&mut self,a:u32,v:&[u8])->Result<(),String>{
        let (b,o)=self.locate(a,v.len(),true)?;
        self.regions.get_mut(&b).unwrap().0[o..o+v.len()].copy_from_slice(v);
        Ok(())
    }
    fn allocate(&mut self,_size:u32)->Result<u32,String>{Err("native allocator not connected".into())}
    fn allocate_aligned(&mut self,_size:u32,_alignment:u32)->Result<u32,String>{Err("native allocator not connected".into())}
    fn free(&mut self,_a:u32)->Result<(),String>{Err("native allocator not connected".into())}
    fn allocation_size(&self,a:u32)->Result<u32,String>{self.allocations.get(&a).copied().ok_or("unknown allocation".into())}
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn extended_render_modes_keep_a_valid_retail_selector() {
        assert_eq!(render_mode_plan(800,600),Some((6,false)));
        assert_eq!(render_mode_plan(1024,768),Some((7,false)));
        for (w,h) in [(1280,720),(1280,800),(1600,900),(1920,1080),(2560,1440),(3840,2160)] {
            assert_eq!(render_mode_plan(w,h),Some((7,true)));
        }
        assert_eq!(render_mode_plan(640,480),None);
        assert_eq!(render_mode_plan(0,0),None);
    }
    #[test]
    fn native_memory_checks_permissions_and_bounds() {
        let mut m=NativeMemory::default();
        m.insert(0x1000,vec![0;8],true).unwrap();
        m.insert(0x2000,vec![0;8],false).unwrap();
        assert!(m.insert(0x1004,vec![0;8],true).is_err());
        m.write_u32(0x1004,42).unwrap();
        assert_eq!(m.read_u32(0x1004).unwrap(),42);
        assert!(m.write_u32(0x1006,99).is_err());
        assert_eq!(m.read_u32(0x1004).unwrap(),42);
        assert!(m.write_u32(0x2000,42).is_err());
        assert!(m.read_u32(0x3000).is_err());
        assert!(m.allocate(4).is_err());
    }
}

 // Owned, address-identical allocations for the Linux i686 worker.
 // No arbitrary host pointer registration: all mappings originate here.
 #[cfg(all(target_os="linux",target_arch="x86"))]
 pub(crate) mod live {
    use super::*;
    use std::ffi::c_void;
    unsafe extern "C" {
        fn mmap(addr:*mut c_void,len:usize,prot:i32,flags:i32,fd:i32,offset:i32)->*mut c_void;
        fn munmap(addr:*mut c_void,len:usize)->i32;
        fn mprotect(addr:*mut c_void,len:usize,prot:i32)->i32;
    }
    #[derive(Default)]
    pub(crate) struct LiveMemory {
        regions:BTreeMap<u32,(usize,u32)>,
        images:BTreeMap<u32,(usize,Vec<u8>)>,
        provider_pointers:BTreeMap<u32,u32>,
    }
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
    // Scale a measured UI group as a transaction. All original images are
    // supplied by the guest; keep the group's offsets and pixels unchanged if
    // any header, alias, dimension or allocation fails validation.
    core::arch::global_asm!(r#"
    .pushsection .text.recoil_ui_group,"ax",@progbits
    .global recoil_ui_group_start
    .global recoil_ui_group_end
recoil_ui_group_start:
    push ebp
    mov ebp, esp
    push ebx
    push esi
    push edi
    sub esp, 720
    mov [ebp-16], ecx
    .byte 0xb8
    .global recoil_ui_group_count
recoil_ui_group_count:
    .long 3
    mov [ebp-20], eax
    .byte 0xb8
    .global recoil_ui_group_scale
recoil_ui_group_scale:
    .long 100
    mov [ebp-24], eax
    .byte 0xb8
    .global recoil_ui_group_anchor
recoil_ui_group_anchor:
    .long 0xd8
    mov [ebp-28], eax
    xor ebx, ebx
    // Anchor zero is the bounded leaf-button transaction: the caller
    // supplies a bounded compact list of independently owned headers.
    test eax,eax
    jnz .Lgroup_anchored
    mov ecx,[ebp-16]
    mov eax,[ecx]
    cmp eax,1
    jb .Lgroup_fail
    cmp eax,[ebp-20]
    ja .Lgroup_fail
    mov [ebp-20],eax
    jmp .Lgroup_prepare
.Lgroup_anchored:
    // The retail layout adds screen-size deltas to 640x480 coordinates.
    // Scale displacement from the original anchor, not its absolute position.
    mov dword ptr [ebp-728], 320
    mov dword ptr [ebp-732], 0
    cmp dword ptr [ebp-20], 3
    jne .Lgroup_anchor_ready
    mov dword ptr [ebp-728], 640
    mov dword ptr [ebp-732], 480
.Lgroup_anchor_ready:
    // Bound signed anchor offsets before multiplying; round symmetrically.
    mov edi, [ebp-16]
    add edi, eax
    mov eax, [edi]
    cmp eax, -4096
    jl .Lgroup_fail
    cmp eax, 4096
    jg .Lgroup_fail
    sub eax, [ebp-728]
    imul eax, [ebp-24]
    test eax, eax
    js .Lgroup_xneg
    add eax, 50
    jmp .Lgroup_xdiv
.Lgroup_xneg:
    sub eax, 50
.Lgroup_xdiv:
    cdq
    mov ecx, 100
    idiv ecx
    add eax, [ebp-728]
    mov [ebp-720], eax
    mov eax, [edi+4]
    cmp eax, -4096
    jl .Lgroup_fail
    cmp eax, 4096
    jg .Lgroup_fail
    sub eax, [ebp-732]
    imul eax, [ebp-24]
    test eax, eax
    js .Lgroup_yneg
    add eax, 50
    jmp .Lgroup_ydiv
.Lgroup_yneg:
    sub eax, 50
.Lgroup_ydiv:
    cdq
    idiv ecx
    add eax, [ebp-732]
    mov [ebp-724], eax
.Lgroup_prepare:
    lea esi, [ebp-704]
    mov eax, ebx
    shl eax, 5
    add esi, eax
    mov edi, [ebp-16]
    lea edi, [edi+ebx*4+0xbc]
    cmp dword ptr [ebp-28],0
    je .Lgroup_field
    cmp ebx, 5
    jb .Lgroup_field
    add edi, 8
.Lgroup_field:
    mov edi, [edi]
    test edi, edi
    jz .Lgroup_fail
    mov [esi], edi
    test byte ptr [edi+9], 0x20
    jz .Lgroup_fail
    test byte ptr [edi+9], 2
    jnz .Lgroup_fail
    cmp dword ptr [edi+20], 0
    jne .Lgroup_fail
    cmp dword ptr [edi+48], 0
    jne .Lgroup_fail
    mov edx, [edi+16]
    test edx, edx
    jz .Lgroup_fail
    mov [esi+4], edx
    // Reject shared headers/backing allocations. The owner will free each.
    lea ecx, [ebp-704]
.Lgroup_alias:
    cmp ecx, esi
    je .Lgroup_dims
    cmp [ecx], edi
    je .Lgroup_fail
    cmp [ecx+4], edx
    je .Lgroup_fail
    add ecx, 32
    jmp .Lgroup_alias
.Lgroup_dims:
    movzx eax, word ptr [edi+4]
    test eax, eax
    jz .Lgroup_fail
    cmp eax, 4096
    ja .Lgroup_fail
    cmp [edi+52], eax
    jne .Lgroup_fail
    mov [esi+12], eax
    movzx ecx, word ptr [edi+6]
    test ecx, ecx
    jz .Lgroup_fail
    cmp ecx, 4096
    ja .Lgroup_fail
    mov [esi+16], ecx
    imul eax, ecx
    cmp [edi], eax
    jne .Lgroup_fail
    mov eax, 1
    cmp word ptr [edi+14], 0
    jne .Lgroup_bpp
    movzx eax, byte ptr [edi+9]
    and eax, 1
    inc eax
.Lgroup_bpp:
    mov [esi+28], eax
    mov eax, [esi+12]
    imul eax, [ebp-24]
    add eax, 50
    xor edx, edx
    mov ecx, 100
    div ecx
    cmp eax, 4096
    ja .Lgroup_fail
    mov [esi+20], eax
    mov eax, [esi+16]
    imul eax, [ebp-24]
    add eax, 50
    xor edx, edx
    div ecx
    cmp eax, 4096
    ja .Lgroup_fail
    mov [esi+24], eax
    imul eax, [esi+20]
    imul eax, [esi+28]
    push eax
    .byte 0xff,0x15
    .global recoil_ui_group_malloc
recoil_ui_group_malloc:
    .long 0x004cc5dc
    add esp, 4
    test eax, eax
    jz .Lgroup_fail
    cmp eax, [esi+4]
    je .Lgroup_fail
    mov [esi+8], eax
    mov edi, eax
    mov dword ptr [ebp-708], 0
.Lgroup_row:
    mov eax, [ebp-708]
    imul eax, [esi+16]
    xor edx, edx
    div dword ptr [esi+24]
    imul eax, [esi+12]
    imul eax, [esi+28]
    add eax, [esi+4]
    mov [ebp-716], eax
    mov dword ptr [ebp-712], 0
.Lgroup_col:
    mov eax, [ebp-712]
    imul eax, [esi+12]
    xor edx, edx
    div dword ptr [esi+20]
    imul eax, [esi+28]
    add eax, [ebp-716]
    mov dl, [eax]
    mov [edi], dl
    inc edi
    cmp dword ptr [esi+28], 1
    je .Lgroup_next
    mov dl, [eax+1]
    mov [edi], dl
    inc edi
.Lgroup_next:
    inc dword ptr [ebp-712]
    mov eax, [ebp-712]
    cmp eax, [esi+20]
    jb .Lgroup_col
    inc dword ptr [ebp-708]
    mov eax, [ebp-708]
    cmp eax, [esi+24]
    jb .Lgroup_row
    inc ebx
    cmp ebx, [ebp-20]
    jb .Lgroup_prepare

    // All allocations succeeded. Publish all headers and anchor offsets
    // before releasing any old pixel storage.
    lea esi, [ebp-704]
    mov ecx, ebx
.Lgroup_publish:
    mov edi, [esi]
    mov eax, [esi+20]
    mov [edi+4], ax
    mov [edi+52], eax
    mov edx, [esi+24]
    mov [edi+6], dx
    imul eax, edx
    mov [edi], eax
    mov eax, [esi+8]
    mov [edi+16], eax
    add esi, 32
    dec ecx
    jnz .Lgroup_publish
    cmp dword ptr [ebp-28],0
    je .Lgroup_no_anchor_publish
    mov edi, [ebp-16]
    add edi, [ebp-28]
    mov eax, [ebp-720]
    mov [edi], eax
    mov eax, [ebp-724]
    mov [edi+4], eax
.Lgroup_no_anchor_publish:
    mov edi, 4
    // Keep the original and scaled layout entry points separate. The
    // selected target survives allocator callbacks in a local stack slot.
    .byte 0xb8
    .global recoil_ui_group_layout_scaled
recoil_ui_group_layout_scaled:
    .long 0
    mov [ebp-20], eax
    jmp .Lgroup_release
.Lgroup_fail:
    mov edi, 8
    .byte 0xb8
    .global recoil_ui_group_layout_original
recoil_ui_group_layout_original:
    .long 0
    mov [ebp-20], eax
.Lgroup_release:
    test ebx, ebx
    jz .Lgroup_tail
    dec ebx
    mov eax, ebx
    shl eax, 5
    lea esi, [ebp-704]
    add esi, eax
    push dword ptr [esi+edi]
    .byte 0xff,0x15
    .global recoil_ui_group_free
recoil_ui_group_free:
    .long 0x004cc5b4
    add esp, 4
    jmp .Lgroup_release
.Lgroup_tail:
    cmp dword ptr [ebp-28],0
    jne .Lgroup_layout_tail
    xor eax,eax
    cmp edi,4
    sete al
    add esp,272
    pop edi
    pop esi
    pop ebx
    pop ebp
    ret
.Lgroup_layout_tail:
    mov ecx, [ebp-16]
    mov eax, [ebp-20]
    add esp, 720
    pop edi
    pop esi
    pop ebx
    pop ebp
    jmp eax
recoil_ui_group_end:
    .popsection
"#);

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
    push dword ptr [esi+0x14c]
    call dword ptr [eax+0x84]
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
    impl LiveMemory {
        // Resize a live allocation without changing its address, within reserved pages.
        pub(crate) fn register_provider_pointer(&mut self, provider:u32, address:u32)->Result<(),String>{
            if !self.is_executable(address) || self.provider_pointers.contains_key(&provider){
                return Err("invalid or duplicate native provider pointer".into());
            }
            self.provider_pointers.insert(provider,address);
            Ok(())
        }
        // Windows pointer probes must not touch bytes or mutate protection.
        pub(crate) fn probe_data(&self, address:u32, size:u32, write:bool)->bool {
            size==0 || (address!=0 && address.checked_add(size-1).is_some()
                && self.check(address,size as usize,write).is_ok())
        }
        pub(crate) fn is_executable(&self, address: u32) -> bool {
            self.images.range(..=address).next_back().is_some_and(|(&base,(len,pages))|{
                let offset=(address-base) as usize;
                offset<*len && pages[offset/4096]&4!=0
            })
        }
        pub(crate) fn resize_in_place(&mut self, address: u32, size: u32) -> bool {
            let Some((capacity, old_size)) = self.regions.get_mut(&address) else {
                return false;
            };
            if size == 0 || size as usize > *capacity || address.checked_add(size).is_none() {
                return false;
            }
            if size > *old_size {
                // Previously truncated bytes must not become visible again.
                unsafe {
                    std::ptr::write_bytes((address + *old_size) as *mut u8, 0, (size - *old_size) as usize);
                }
            }
            *old_size = size;
            true
        }
        pub(crate) fn map_thunks(&mut self,code:&[u8])->Result<u32,String>{
            if code.is_empty() || code.len()>1024*1024{return Err("invalid thunk arena size".into());}
            let len=(code.len()+4095)&!4095;
            let p=unsafe{mmap(std::ptr::null_mut(),len,3,0x22,-1,0)};
            if p as usize==usize::MAX{return Err("thunk mmap failed".into());}
            let base=p as u32;
            if base==0 || base.checked_add(len as u32).is_none(){
                unsafe{munmap(p,len);}return Err("thunk address overflow".into());
            }
            unsafe{std::ptr::write_bytes(p.cast::<u8>(),0xcc,len);
                std::ptr::copy_nonoverlapping(code.as_ptr(),p.cast::<u8>(),code.len());}
            if unsafe{mprotect(p,len,5)}!=0{
                unsafe{munmap(p,len);}return Err("thunk protection failed".into());
            }
            self.images.insert(base,(len,vec![5;len/4096]));
            Ok(base)
        }
        // Three verified original movie error paths. All sites are checked
        // before any code page is modified; the caller also verifies the full
        // input image SHA-256 and explicit codec selection.
        fn movie_init_guard_code(begin:bool)->Vec<u8>{
            // On success, restore flags and execute the displaced MOVs.
            let site=if begin{0x004640eau32}else{0x0046409e};
            let original: [u8;6]=if begin{[0x8b,0x4d,0x68,0x8b,0x75,0x64]}else{[0x8b,0x3d,0xac,0xc4,0x4c,0]};
            let mut code=vec![0x9c,0x85,0xc0,if begin{0x75}else{0x74},13,0x9d];
            code.extend(original);code.push(0x68);code.extend((site+6).to_le_bytes());code.push(0xc3);
            // Failure: only fields allocated before this exact call are
            // released, using the same IAT functions as the retail destructor.
            code.push(0x9d);
            fn release_field(code:&mut Vec<u8>,field:u32,iat:u32,cdecl:bool){
                code.extend([0x8b,0x85]);code.extend(field.to_le_bytes());
                code.extend([0x85,0xc0,0x74,if cdecl{10}else{7},0x50,0xff,0x15]);
                code.extend(iat.to_le_bytes());
                if cdecl{code.extend([0x83,0xc4,4]);}
                code.extend([0xc7,0x85]);code.extend(field.to_le_bytes());code.extend(0u32.to_le_bytes());
            }
            if begin{release_field(&mut code,0xe0,0x004cc5f8,false);}
            else{code.extend([0xc7,0x85,0xe0,0,0,0,0,0,0,0]);}
            release_field(&mut code,0x44,0x004cc5b4,true);
            release_field(&mut code,0x48,0x004cc5b4,true);
            if begin{release_field(&mut code,0xe4,0x004cc5b4,true);}
            release_field(&mut code,0x40,0x004cc01c,false);
            code.extend([0xff,0x15,0x38,0xc0,0x4c,0,0xc7,0x45,0x3c,0,0,0,0]);
            // Existing error epilogue: pop EDI,ESI,EBP,EBX,ECX; RET.
            code.extend([0x68,0xcc,0x3f,0x46,0,0xc3]);
            code
        }

        // Retail's inactive destructor deliberately skips video allocations.
        // Clean up each partial initialization here, with END only after a
        // successful ICM_DECOMPRESS_BEGIN. EBP is the controller throughout.
        fn movie_allocation_cleanup_code(begun:bool)->Vec<u8>{
            let mut code=Vec::new();
            if begun {
                code.extend([0x6a,0,0x6a,0,0x68,0x0e,0x40,0,0,
                    0xff,0xb5,0xe0,0,0,0,0xff,0x15,0xf4,0xc5,0x4c,0]);
            }
            for (field,iat,cdecl) in [
                (0xe0u32,0x004cc5f8u32,false),(0x10,0x004cc5b4,true),
                (0xe4,0x004cc5b4,true),(0x44,0x004cc5b4,true),
                (0x48,0x004cc5b4,true),(0x40,0x004cc01c,false)
            ]{
                code.extend([0x8b,0x85]);code.extend(field.to_le_bytes());
                code.extend([0x85,0xc0,0x74,if cdecl{10}else{7},0x50,0xff,0x15]);
                code.extend(iat.to_le_bytes());
                if cdecl{code.extend([0x83,0xc4,4]);}
                code.extend([0xc7,0x85]);code.extend(field.to_le_bytes());code.extend(0u32.to_le_bytes());
            }
            code.extend([0xff,0x15,0x38,0xc0,0x4c,0,0xc7,0x45,0x3c,0,0,0,0,
                0x68,0xcc,0x3f,0x46,0,0xc3]);
            code
        }
        fn movie_allocation_guard_code(stage:usize,site:u32,original:&[u8])->Vec<u8>{
            let mut code=Vec::new();
            let jump=|code:&mut Vec<u8>,addr:u32|{code.push(0x68);code.extend(addr.to_le_bytes());code.push(0xc3);};
            if stage==0 {
                // Initialize fields not initialized by the original constructor.
                code.extend([0x89,0x5d,0x40,0x89,0x9d,0xe0,0,0,0]);
                code.extend(original);jump(&mut code,site+original.len() as u32);
                return code;
            }
            if stage==3 {return Self::movie_allocation_cleanup_code(false);}
            // Preserve flags on the original success path. For calloc
            // failures the two cdecl arguments are still on the stack.
            code.push(0x9c);
            let mut failures=Vec::new();
            if stage==1 {
                code.extend([0x8b,0x44,0x24,0x14,0x83,0xf8,40,0x72,0]);
                failures.push(code.len()-1);
                code.extend([0x3d,0,0,0x10,0,0x77,0]);failures.push(code.len()-1);
            }else{
                code.extend([0x85,0xc0,0x74,0]);failures.push(code.len()-1);
                if stage==2 {
                    code.extend([0x83,0x7d,0x44,0,0x74,0]);failures.push(code.len()-1);
                }
            }
            code.push(0x9d);code.extend(original);jump(&mut code,site+original.len() as u32);
            let failure=code.len();
            for off in failures{code[off]= (failure-off-1) as u8;}
            code.push(0x9d);
            if stage==2{
                // Keep a successful output-header allocation even if input
                // allocation failed, so cleanup can release either one.
                code.extend([0x89,0x45,0x48]);
            }
            if stage>=4{code.extend([0x83,0xc4,8]);}
            code.extend(Self::movie_allocation_cleanup_code(stage==5));
            code
        }
        const MOVIE_ALLOCATION_SITES:[(u32,&'static [u8]);6]=[
            (0x00463efa,&[0x89,0x9d,4,1,0,0]),
            (0x00463f41,&[0x8b,0x44,0x24,0x10,0x8b,0x3d,0xac,0xc4,0x4c,0]),
            (0x00463f6c,&[0x89,0x45,0x48,0x8b,0x55,0x44]),
            (0x00463fc7,&[0xe8,0xca,0x23,6,0]),
            (0x004640b5,&[0x89,0x85,0xe4,0,0,0,0x8b,0x45,0x48]),
            (0x0046413f,&[0x89,0x45,0x10,0x8b,0x45,0x48]),
        ];
        pub(crate) fn install_movie_allocation_guards(&mut self)->Result<(),String>{
            for (site,expected) in Self::MOVIE_ALLOCATION_SITES.into_iter().chain([
                (0x00463fcc,&[0x5f,0x5e,0x5d,0x5b,0x59,0xc3][..]),
                (0x004640b3,&[0xff,0xd7][..]),
                (0x0046413d,&[0xff,0xd7][..]),
                (0x00463d71,&[0x89,0x46,0x44,0x89,0x46,0x48,0x89,0x86,0xe4,0,0,0][..]),
            ]){
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("movie allocation image missing")?;
                let off=(site-base) as usize;
                if off.checked_add(expected.len()).is_none_or(|end|end>*len)||off%4096+expected.len()>4096||
                   pages[off/4096]!=5||unsafe{std::slice::from_raw_parts(site as *const u8,expected.len())}!=expected{
                    return Err("movie allocation guard signature mismatch".into());
                }
            }
            let mut thunks=Vec::new();
            for (stage,(site,original)) in Self::MOVIE_ALLOCATION_SITES.into_iter().enumerate(){
                thunks.push(self.map_thunks(&Self::movie_allocation_guard_code(stage,site,original))?);
            }
            for ((site,original),thunk) in Self::MOVIE_ALLOCATION_SITES.into_iter().zip(thunks){
                let mut patch=vec![0x90;original.len()];patch[0]=0xe9;
                patch[1..5].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
                let page=(site&!4095) as *mut c_void;
                if unsafe{mprotect(page,4096,3)}!=0{return Err("movie allocation protection change failed".into());}
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,patch.len());}
                if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            }
            Ok(())
        }

        const MOVIE_OUTPUT_SITES:[(u32,&'static [u8]);7]=[
            (0x00463709,&[0x8b,0xe8,0x3b,0xef,0x74,0x6a]),
            (0x00463720,&[0x85,0xc0,0x75,4,0x89,0x44,0x24,0x10]),
            (0x0046374b,&[0x85,0xc0,0x75,4,0x89,0x44,0x24,0x10]),
            (0x00464628,&[0x8b,0x4c,0x24,0x14,0x33,0xd2,0x8b,0xc1]),
            (0x004644ba,&[0x8b,0x86,4,1,0,0]),
            (0x004644fb,&[0x8b,0x86,4,1,0,0]),
            (0x00464528,&[0x8b,0x86,4,1,0,0]),
        ];
        fn movie_output_guard_code(stage:usize)->Vec<u8>{
            fn jump(code:&mut Vec<u8>,addr:u32){code.push(0x68);code.extend(addr.to_le_bytes());code.push(0xc3);}
            let mut code=Vec::new();
            if stage>=4{
                // All original callers either test the result as BOOL or
                // ignore it. The internal next-frame cursor wraps to zero
                // on the last successful frame; never conflate that with a
                // failure. The elapsed-time EOF guard ends the scene.
                code.extend([0xb8,1,0,0,0]);
                jump(&mut code,Self::MOVIE_OUTPUT_SITES[stage].0+6);
                return code;
            }
            if stage==3{
                // ECX is still needed for the first length at Unlock;
                // EAX is the SECOND length used to advance the sample cursor.
                code.extend([0x8b,0x4c,0x24,0x14,0x8b,0x44,0x24,0x10,0x33,0xd2]);
                jump(&mut code,0x00464630);
                return code;
            }
            if stage==0{
                // Non-looping movie update: finish when the elapsed target
                // is outside the stream; never draw the old output at EOF.
                code.extend([0x8b,0xe8,0x85,0xed,0x78,0,0x3b,0x6b,0x4c,0x7d,0,
                    0x3b,0xef,0x74,6]);
                jump(&mut code,0x0046370f);
                jump(&mut code,0x00463779);
                let failure=code.len();
                code[5]=(failure-6) as u8;code[10]=(failure-11) as u8;
            }else{
                code.extend([0x85,0xc0,0x74,6]);
                jump(&mut code,if stage==1{0x00463728}else{0x00463753});
                if stage==2 {
                    // Matched unlock of the retail render surface, before
                    // abandoning the failed frame rather than presenting it.
                    code.extend([0xb8,0xd0,0x68,0x4a,0,0xff,0xd0]);
                }
            }
            code.extend([0xc7,0x44,0x24,0x10,0,0,0,0]);
            jump(&mut code,0x00463779);code
        }
        pub(crate) fn install_movie_output_guards(&mut self)->Result<(),String>{
            for (site,expected) in Self::MOVIE_OUTPUT_SITES.into_iter().chain([
                (0x0046371b,&[0xe8,0x80,0x0c,0,0][..]),
                (0x0046373d,&[0xe8,0xfe,0x30,4,0][..]),
                (0x00463746,&[0xe8,0x55,0x0c,0,0][..]),
                (0x00463753,&[0xe8,0x78,0x31,4,0][..]),
                (0x00463779,&[0x8b,0x44,0x24,0x10,0x5f,0x5e][..]),
                (0x00464603,&[0xe8,0xc4,0x1d,6,0][..]),
                (0x00464630,&[0xf7,0xb6,0x68,1,0,0][..]),
                (0x00464648,&[0x8b,0x54,0x24,4,0x50,0x51][..]),
                (0x004644c0,&[0x5f,0x5e,0xc2,4,0][..]),
                (0x00464501,&[0xc7,0x86,0xdc,1,0,0,0,0,0,0][..]),
                (0x0046452e,&[0x5f,0x5e,0xc2,4,0][..]),
            ]){
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("movie output image missing")?;
                let off=(site-base) as usize;
                if off.checked_add(expected.len()).is_none_or(|end|end>*len)||off%4096+expected.len()>4096||
                   pages[off/4096]!=5||unsafe{std::slice::from_raw_parts(site as *const u8,expected.len())}!=expected{
                    return Err("movie output guard signature mismatch".into());
                }
            }
            let mut thunks=Vec::new();
            for stage in 0..Self::MOVIE_OUTPUT_SITES.len(){
                thunks.push(self.map_thunks(&Self::movie_output_guard_code(stage))?);
            }
            for ((site,original),thunk) in Self::MOVIE_OUTPUT_SITES.into_iter().zip(thunks){
                let mut patch=vec![0x90;original.len()];patch[0]=0xe9;
                patch[1..5].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
                let page=(site&!4095) as *mut c_void;
                if unsafe{mprotect(page,4096,3)}!=0{return Err("movie output protection change failed".into());}
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,patch.len());}
                if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            }
            Ok(())
        }

        const MOVIE_AUDIO_SITES:[(u32,&'static [u8]);13]=[
            (0x004641b7,&[0xc7,7,0,0,0,0,0x8b,0x46,0x38]),
            (0x00464209,&[0x89,0x86,0xc4,1,0,0]),
            (0x00464253,&[0x8b,0x86,0xe0,1,0,0]),
            (0x0046427e,&[0x89,0x86,0xcc,1,0,0]),
            (0x004642cc,&[0x89,0x86,0xd0,1,0,0]),
            (0x00464328,&[0x89,0x86,0xcc,1,0,0]),
            (0x0046435f,&[0x5f,0x5e,0x5b,0x59,0xc3]),
            (0x0046437c,&[0x89,0x86,0xd0,1,0,0]),
            (0x004a387f,&[0x8d,0x4c,0x24,0x0c,0x8b,0xf0]),
            (0x004641f1,&[0x8b,0x44,0x24,0x0c,0x8b,0x1d,0xac,0xc4,0x4c,0]),
            (0x00464261,&[0x8b,0x86,0x60,1,0,0]),
            (0x00464307,&[0x0f,0xaf,0x86,0x68,1,0,0]),
            (0x004642d2,&[0x8b,0x86,0xc8,1,0,0,0x33,0xd2,0xc7,0x86,0xdc,1,0,0,1,0,0,0]),
        ];
        fn movie_audio_cleanup_code()->Vec<u8>{
            let mut code=Vec::new();
            // The sound object, if ever published, owns the DirectSound
            // buffer but not the caller's PCM/format allocations.
            code.extend([0x8b,0x8e,0xd0,1,0,0,0x85,0xc9,0x74,7,
                0xb8,0x10,0x39,0x4a,0,0xff,0xd0,0xc7,0x86,0xd0,1,0,0,0,0,0,0]);
            for (field,iat,cdecl) in [(0x1ccu32,0x004cc5b4u32,true),
                (0x1c4,0x004cc5b4,true),(0x134,0x004cc01c,false)]{
                code.extend([0x8b,0x86]);code.extend(field.to_le_bytes());
                code.extend([0x85,0xc0,0x74,if cdecl{10}else{7},0x50,0xff,0x15]);
                code.extend(iat.to_le_bytes());
                if cdecl{code.extend([0x83,0xc4,4]);}
                code.extend([0xc7,0x86]);code.extend(field.to_le_bytes());code.extend(0u32.to_le_bytes());
            }
            code.extend([0xc7,0x86,0x30,1,0,0,0,0,0,0,0x5f,0x5e,0x5b,0x59,0xc3]);
            code
        }
        fn movie_audio_guard_code(stage:usize)->Vec<u8>{
            let (site,original)=Self::MOVIE_AUDIO_SITES[stage];
            if stage==6{return Self::movie_audio_cleanup_code();}
            if stage==12{
                // Both halves were primed before playback. Retain the half
                // extent in the object, but start the AVI sample cursor after
                // the complete ring. Refill the first half only after crossing.
                let mut code=vec![0x8b,0x86,0xc8,1,0,0,0x01,0xc0,0x33,0xd2,
                    0xc7,0x86,0xdc,1,0,0,0,0,0,0];
                code.push(0x68);code.extend((site+original.len() as u32).to_le_bytes());code.push(0xc3);
                return code;
            }
            if stage>=9{
                let mut code=Vec::new();
                let mut failure=Vec::new();
                let branch=|code:&mut Vec<u8>,failure:&mut Vec<usize>,op:u8|{
                    code.extend([op,0]);failure.push(code.len()-1);
                };
                match stage {
                    9=>{
                        // The PCM format read by DirectSound has at least
                        // 16 bytes. Bound allocation before calling calloc.
                        code.extend(&original[..4]);
                        code.extend([0x83,0xf8,16]);branch(&mut code,&mut failure,0x72);
                        code.extend([0x3d,0,0,1,0]);branch(&mut code,&mut failure,0x77);
                        code.extend(&original[4..]);
                    }
                    10=>{
                        // Two equal, sample-aligned halves must fit the
                        // existing 16 MiB DirectSound secondary-buffer limit.
                        code.extend(original);
                        code.extend([0x85,0xc0]);branch(&mut code,&mut failure,0x74);
                        code.extend([0x3d,0,0,0x80,0]);branch(&mut code,&mut failure,0x77);
                        code.extend([0x33,0xd2,0xf7,0xb6,0x68,1,0,0,0x85,0xd2]);
                        branch(&mut code,&mut failure,0x75);
                        code.extend(original);
                    }
                    11=>{
                        // Signed sample-count multiplication must not
                        // wrap or exceed the actual buffer provider limit.
                        code.extend(original);branch(&mut code,&mut failure,0x70);
                        code.extend([0x85,0xc0]);branch(&mut code,&mut failure,0x7e);
                        code.extend([0x3d,0,0,0,1]);branch(&mut code,&mut failure,0x77);
                    }
                    _=>unreachable!(),
                }
                code.push(0x68);code.extend((site+original.len() as u32).to_le_bytes());code.push(0xc3);
                for at in failure{code[at]=(code.len()-at-1) as u8;}
                code.extend(Self::movie_audio_cleanup_code());return code;
            }
            if stage==8{
                // The movie-only sound factory has not constructed its local
                // resource yet. On calloc failure return via its SEH epilogue.
                return vec![0x85,0xc0,0x74,12,0x8d,0x4c,0x24,0x0c,0x8b,0xf0,
                    0x68,0x85,0x38,0x4a,0,0xc3,0x33,0xf6,0x68,0xfa,0x38,0x4a,0,0xc3];
            }
            let mut code=Vec::new();
            if stage==0 {
                code.extend([0xc7,0x86,0xcc,1,0,0,0,0,0,0]);
            }else{
                code.push(0x9c);
                if stage==2{
                    // AVISTREAMINFO.dwSampleSize is the PCM divisor used
                    // by the constructor and all subsequent ring refills.
                    code.extend([0x83,0xbe,0x68,1,0,0,0,0x7e,0]);
                }else{code.extend([0x85,0xc0,0x74,0]);}
                let branch=code.len()-1;
                code.push(0x9d);code.extend(original);
                if stage==3{code.extend([0x01,0xc9]);} // initial read spans both halves
                code.push(0x68);code.extend((site+original.len() as u32).to_le_bytes());code.push(0xc3);
                code[branch]=(code.len()-branch-1) as u8;
                code.push(0x9d);code.extend(Self::movie_audio_cleanup_code());
                return code;
            }
            code.extend(original);code.push(0x68);code.extend((site+original.len() as u32).to_le_bytes());code.push(0xc3);
            code
        }
        pub(crate) fn install_movie_audio_guards(&mut self)->Result<(),String>{
            for (site,expected) in Self::MOVIE_AUDIO_SITES.into_iter().chain([
                (0x00464202,&[0x83,0xc4,8][..]),
                (0x0046427b,&[0x83,0xc4,8][..]),
                (0x004642c7,&[0xe8,0x84,0xf5,3,0][..]),
                (0x00464284,&[0x33,0xd2,0x6a,0,0x6a,0,0x51,0x50,0x8b,0xc1,0xf7,0xb6,0x68,1,0,0][..]),
                (0x004642e4,&[0xf7,0xb6,0x68,1,0,0][..]),
                (0x00464325,&[0x83,0xc4,8][..]),
                (0x0046435c,&[0x83,0xc4,0x10][..]),
                (0x00464377,&[0xe8,0xd4,0xf4,3,0][..]),
            ]){
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("movie audio image missing")?;
                let off=(site-base) as usize;
                if off.checked_add(expected.len()).is_none_or(|end|end>*len)||off%4096+expected.len()>4096||
                   pages[off/4096]!=5||unsafe{std::slice::from_raw_parts(site as *const u8,expected.len())}!=expected{
                    return Err("movie audio guard signature mismatch".into());
                }
            }
            let mut thunks=Vec::new();
            for stage in 0..Self::MOVIE_AUDIO_SITES.len(){
                thunks.push(self.map_thunks(&Self::movie_audio_guard_code(stage))?);
            }
            for ((site,original),thunk) in Self::MOVIE_AUDIO_SITES.into_iter().zip(thunks){
                let mut patch=vec![0x90;original.len()];patch[0]=0xe9;
                patch[1..5].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
                let page=(site&!4095) as *mut c_void;
                if unsafe{mprotect(page,4096,3)}!=0{return Err("movie audio protection change failed".into());}
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,patch.len());}
                if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            }
            Ok(())
        }

        // The two archive loaders attach a shared palette to a newly loaded
        // image. Its original embedded palette may have been allocated by
        // the image reader; release only owned storage, never shared palette
        // or the independent alpha mask. Preserve all other flags.
        // The original simulation clock has one private previous-time word.
        // Reset and update now store raw u32 milliseconds there; public
        // absolute/accumulated float fields and original scale/cap stay intact.
        const SIM_TICK_SITES:[(u32,&'static [u8]);3]=[
            (0x004a56aa,&[0x89,0x44,0x24,0,0xc7,0x44,0x24,4,0,0,0,0,
                0xdf,0x6c,0x24,0,0xd8,0x0d,0x50,0x2f,0x4d,0,0xd9,0x1d,0xb0,0x2f,0x4e,0]),
            (0x004a5713,&[0xd9,0xc0,0xd8,0x25,0xb0,0x2f,0x4e,0,0xd9,0x1d,0x2c,0xb4,0x56,0]),
            (0x004a576e,&[0xd9,0x1d,0xb0,0x2f,0x4e,0]),
        ];
        fn simulation_tick_delta_code(previous:u32,scale:u32,delta:u32,resume:u32)->Vec<u8>{
            // The original GetTickCount result is still in [ESP] and the
            // following word is zero. Preserve EFLAGS (the original TEST
            // selects the frame cap), EAX and the three existing x87 values.
            let mut code=vec![0x9c,0x8b,0x54,0x24,4,0x8b,0xca,0x2b,0x15];
            code.extend(previous.to_le_bytes());
            code.extend([0x89,0x0d]);code.extend(previous.to_le_bytes());
            code.extend([0x89,0x54,0x24,4,0xdf,0x6c,0x24,4,0xd8,0x0d]);
            code.extend(scale.to_le_bytes());
            code.extend([0xd9,0x1d]);code.extend(delta.to_le_bytes());
            code.extend([0x9d,0x68]);code.extend(resume.to_le_bytes());code.push(0xc3);
            code
        }
        pub(crate) fn install_simulation_tick_precision_fix(&mut self)->Result<(),String>{
            for (site,expected) in Self::SIM_TICK_SITES.into_iter().chain([
                (0x004a56a5,&[0xe8,0x26,3,0,0][..]),
                (0x004a56d3,&[0xe8,0xf8,2,0,0,0x89,0x44,0x24,0,0xc7,0x44,0x24,4,0,0,0,0,0xdf,0x6c,0x24,0][..]),
                (0x004a570b,&[0x85,0xc0,0xd9,0x15,0xb4,0x2f,0x4e,0][..]),
            ]){
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("simulation clock image missing")?;
                let off=(site-base) as usize;
                if off.checked_add(expected.len()).is_none_or(|end|end>*len)||
                    off%4096+expected.len()>4096||pages[off/4096]!=5||
                    unsafe{std::slice::from_raw_parts(site as *const u8,expected.len())}!=expected{
                    return Err("simulation clock signature mismatch".into());
                }
            }
            if self.read_bytes(0x004d2f50,4)?!=0.001f32.to_le_bytes()||
                !self.probe_data(0x004e2fb0,4,true)||!self.probe_data(0x0056b42c,4,true){
                return Err("simulation clock data signature mismatch".into());
            }
            let thunk=self.map_thunks(&Self::simulation_tick_delta_code(0x004e2fb0,0x004d2f50,0x0056b42c,0x004a5721))?;
            let page=0x004a5000 as *mut c_void;
            if unsafe{mprotect(page,4096,3)}!=0{return Err("simulation clock protection change failed".into());}
            for (index,(site,original)) in Self::SIM_TICK_SITES.into_iter().enumerate(){
                let mut patch=vec![0x90;original.len()];
                match index{
                    0=>patch[..5].copy_from_slice(&[0xa3,0xb0,0x2f,0x4e,0]), // reset raw tick
                    1=>{patch[0]=0xe9;patch[1..5].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());}
                    _=>patch[..2].copy_from_slice(&[0xdd,0xd8]), // pop old absolute x87 value
                }
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,patch.len());}
            }
            if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            Ok(())
        }

        // Verified RGB565 keyed indexed uniform-alpha spans: the partial
        // alpha branch discarded the texel index and indexed the palette
        // with the signed destination RGB565 word. Zero-extend the texel
        // into EAX and use it for the palette read; preserve color blending,
        // key rejection, alpha endpoints and original instruction extents.
        const PALETTED_ALPHA_PATCHES:[(u32,&'static [u8],&'static [u8]);4]=[
            (0x0049c070,&[0x66,0x0f,0xb6,0x04,0x01],&[0x0f,0xb6,0x04,0x01,0x90]),
            (0x0049c0a2,&[0x0f,0xbf,0x7d,0,0x33,0xc0,0x8b,0xcf,0x66,0x8b,0x04,0x7e],
                &[0x0f,0xbf,0x7d,0,0x8b,0xcf,0x0f,0xb7,0x04,0x46,0x90,0x90]),
            (0x0049c280,&[0x66,0x0f,0xb6,0x04,0x01],&[0x0f,0xb6,0x04,0x01,0x90]),
            (0x0049c2b2,&[0x0f,0xbf,0x7d,0,0x33,0xc0,0x8b,0xcf,0x66,0x8b,0x04,0x7e],
                &[0x0f,0xbf,0x7d,0,0x8b,0xcf,0x0f,0xb7,0x04,0x46,0x90,0x90]),
        ];
        pub(crate) fn install_paletted_uniform_alpha_fix(&mut self)->Result<(),String>{
            for (site,expected,replacement) in Self::PALETTED_ALPHA_PATCHES{
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("paletted alpha image missing")?;
                let off=(site-base) as usize;
                if expected.len()!=replacement.len()||
                    off.checked_add(expected.len()).is_none_or(|end|end>*len)||
                    off%4096+expected.len()>4096||pages[off/4096]!=5||
                    unsafe{std::slice::from_raw_parts(site as *const u8,expected.len())}!=expected{
                    return Err("paletted alpha signature mismatch".into());
                }
            }
            // All four replacements share this one executable page. Check
            // every signature before enabling writes or publishing a patch.
            let page=0x0049c000 as *mut c_void;
            if unsafe{mprotect(page,4096,3)}!=0{return Err("paletted alpha protection change failed".into());}
            for (site,_,replacement) in Self::PALETTED_ALPHA_PATCHES{
                unsafe{std::ptr::copy_nonoverlapping(replacement.as_ptr(),site as *mut u8,replacement.len());}
            }
            if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            Ok(())
        }

        const PALETTE_ATTACH_SITES:[(u32,&'static [u8]);2]=[
            (0x0046ddd0,&[0x8b,0x46,0x18,0x85,0xc0,0x74,0x19]),
            (0x0046d9ea,&[0xa1,0x7c,0xd7,0x53,0,0x8b,0x0c,0x90,0x89,0x4b,0x18]),
        ];
        fn palette_attach_code(fallback:bool)->Vec<u8>{
            let mut code=Vec::new();
            let reg=if fallback{3}else{6}; // EBX / ESI image descriptor
            let resume=if fallback{0x0046d9f5u32}else{0x0046de0c};
            if fallback{
                code.extend([0xa1,0x7c,0xd7,0x53,0,0x8b,0x0c,0x90]);
            }else{
                code.extend([0x8b,0x97,0xa0,0,0,0,0x8b,0x45,0x24,0x03,0xd0,
                    0xa1,0x7c,0xd7,0x53,0,0x8b,0x0c,0x90]);
            }
            code.extend([0x85,0xc0|(reg<<3)|reg,0x74,0]);let null=code.len()-1;
            code.extend([0x8b,0x40|reg,0x18,0x85,0xc0,0x74,0]);let mut retain=vec![code.len()-1];
            code.extend([0x39,0xc8,0x74,0]);retain.push(code.len()-1);
            code.extend([0xf6,0x40|reg,9,0x80,0x74,0]);retain.push(code.len()-1);
            code.extend([0xf6,0x40|reg,9,0x10,0x75,0]);retain.push(code.len()-1);
            code.extend([0x51,0x50,0xff,0x15,0xb4,0xc5,0x4c,0,0x83,0xc4,4,0x59]);
            let attach=code.len();
            for off in retain{code[off]=(attach-off-1) as u8;}
            code.extend([0x80,0x60|reg,9,0x7f,0x66,0xc7,0x40|reg,0x0e,0,1,
                0x89,0x48|reg,0x18]);
            code[null]=(code.len()-null-1) as u8;
            code.push(0x68);code.extend(resume.to_le_bytes());code.push(0xc3);code
        }
        pub(crate) fn install_palette_attachment_fix(&mut self)->Result<(),String>{
            for (site,expected) in Self::PALETTE_ATTACH_SITES.into_iter().chain([
                (0x0046ddc1,&[0xe8,0xaa,0x11,0,0][..]),
                (0x0046ddf0,&[0x66,0xc7,0x46,0x0e,0,1][..]),
                (0x0046de09,&[0x89,0x4e,0x18][..]),
                (0x0046d9d3,&[0xe8,0x98,0x15,0,0][..]),
                (0x0046ed23,&[0xf6,0x46,9,0x40][..]),
                (0x0046ed45,&[0x8a,0x4e,9,0xf6,0xc1,0x80,0x74,0x1a,0xf6,0xc1,0x10][..]),
            ]){
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("palette attachment image missing")?;
                let off=(site-base) as usize;
                if off.checked_add(expected.len()).is_none_or(|end|end>*len)||off%4096+expected.len()>4096||
                   pages[off/4096]!=5||unsafe{std::slice::from_raw_parts(site as *const u8,expected.len())}!=expected{
                    return Err("palette attachment signature mismatch".into());
                }
            }
            let thunks=[self.map_thunks(&Self::palette_attach_code(false))?,self.map_thunks(&Self::palette_attach_code(true))?];
            for ((site,original),thunk) in Self::PALETTE_ATTACH_SITES.into_iter().zip(thunks){
                let mut patch=vec![0x90;original.len()];patch[0]=0xe9;
                patch[1..5].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
                let page=(site&!4095) as *mut c_void;
                if unsafe{mprotect(page,4096,3)}!=0{return Err("palette attachment protection change failed".into());}
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,patch.len());}
                if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            }
            Ok(())
        }

        // Verified sound snapshots are lists owned by the caller. Stop and
        // resume traverse them; the original destructor frees only list nodes.
        const SOUND_SNAPSHOT_SITES:[(u32,&'static [u8]);8]=[
            (0x00417d94,&[0xe8,0x67,0x87,8,0]),
            (0x0042f73e,&[0xe8,0xbd,0x0d,7,0]),
            (0x0042f95a,&[0xe8,0xa1,0x0b,7,0]),
            (0x00463035,&[0xe8,0xc6,0xd4,3,0]),
            (0x00407098,&[0xe8,0xf3,0x94,9,0]),
            (0x00435f23,&[0xe8,0x68,0xa6,6,0]),
            (0x004a0733,&[0x8b,0x44,0x24,0x10,0x5b]),
            (0x004a0790,&[0x8b,0x44,0x24,0x10,0x5b]),
        ];
        fn sound_snapshot_code(stage:usize)->Vec<u8>{
            if stage>=6{
                let site=Self::SOUND_SNAPSHOT_SITES[stage].0;
                // The mute/unmute routine's EBX owns its temporary snapshot;
                // the return value is a separate local restored afterward.
                let mut code=vec![0x8b,0xcb,0xb8,0xf0,5,0x4a,0,0xff,0xd0,
                    0x8b,0x44,0x24,0x10,0x5b,0x68];
                code.extend((site+5).to_le_bytes());code.push(0xc3);return code;
            }
            let mut code=vec![0x85,0xc9,0x74,0,0x51,0xb8];
            let target=if stage<4{0x004a0500u32}else{0x004a0590};
            code.extend(target.to_le_bytes());
            code.extend([0xff,0xd0,0x59,0x50,0xb8,0xf0,5,0x4a,0,0xff,0xd0,0x58]);
            if stage>=4{
                code.extend([0xc7,0x46,if stage==4{0x0c}else{0x18},0,0,0,0]);
            }
            code.push(0xc3);
            code[3]=(code.len()-4) as u8;
            code.extend([0x33,0xc0,0xc3]);code
        }
        pub(crate) fn install_sound_snapshot_cleanup(&mut self)->Result<(),String>{
            for (site,expected) in Self::SOUND_SNAPSHOT_SITES.into_iter().chain([
                (0x00417d8d,&[0xe8,0x5e,0x82,8,0,0x8b,0xc8][..]),
                (0x0042f737,&[0xe8,0xb4,8,7,0,0x8b,0xc8][..]),
                (0x0042f953,&[0xe8,0x98,6,7,0,0x8b,0xc8][..]),
                (0x0046302e,&[0xe8,0xbd,0xcf,3,0,0x8b,0xc8][..]),
                (0x00406fa4,&[0x89,0x46,0x0c][..]),
                (0x00435d81,&[0x89,0x46,0x18][..]),
                (0x00407091,&[0x8b,0x4e,0x0c,0x85,0xc9,0x74,5][..]),
                (0x00435f1c,&[0x8b,0x4e,0x18,0x85,0xc9,0x74,5][..]),
                (0x004a05f0,&[0x57,0x8b,0xf9,0x85,0xff,0x74,0x6f][..]),
                (0x004a0641,&[0x8b,0x4f,4,0x51,0xe8,0x20,0x55,2,0][..]),
                (0x004a06b5,&[0xe8,0x36,0xf9,0xff,0xff,0x8b,0x0d,0xac,0xb2,0x56,0,0x8b,0xd8][..]),
            ]){
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("sound snapshot image missing")?;
                let off=(site-base) as usize;
                if off.checked_add(expected.len()).is_none_or(|end|end>*len)||off%4096+expected.len()>4096||
                    pages[off/4096]!=5||unsafe{std::slice::from_raw_parts(site as *const u8,expected.len())}!=expected{
                    return Err("sound snapshot signature mismatch".into());
                }
            }
            let mut thunks=Vec::new();
            for stage in 0..Self::SOUND_SNAPSHOT_SITES.len(){thunks.push(self.map_thunks(&Self::sound_snapshot_code(stage))?);}
            for (stage,((site,_),thunk)) in Self::SOUND_SNAPSHOT_SITES.into_iter().zip(thunks).enumerate(){
                let mut patch=[if stage<6{0xe8}else{0xe9},0,0,0,0];
                patch[1..].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
                let page=(site&!4095) as *mut c_void;
                if unsafe{mprotect(page,4096,3)}!=0{return Err("sound snapshot protection change failed".into());}
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,5);}
                if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            }
            Ok(())
        }

        const SOUND_RESUME_GAIN_SITES:[(u32,&'static [u8]);5]=[
            (0x004a059b,&[0xd9,2,0x8b,0x47,4,0x8b,8,0xd8,0x61,0x10]),
            (0x004a0408,&[0x85,0xc0,0x8b,0xf9,0x74,0x27,0x8b,0x4e,0x24,3,0xc8,0x8b,0x46,8,0x89,0x4e,0x24,0x51,0x8b,0x10]),
            (0x0049fd43,&[0xe8,0xc8,0xfc,0xff,0xff]),
            (0x0049fd97,&[0xe8,0x74,0xfc,0xff,0xff]),
            (0x004a122a,&[0x89,0x46,0x24,0xe8,0xfe,0x17,0,0]),
        ];
        fn sound_resume_gain_code()->Vec<u8>{
            let mut code=Vec::new();
            let jump=|code:&mut Vec<u8>,addr:u32|{code.push(0x68);code.extend(addr.to_le_bytes());code.push(0xc3);};
            code.extend([0x83,0x3d,0xac,0xb2,0x56,0,0,0x75,0]);
            let legacy=code.len()-1;
            // Snapshot list sentinel stores the pre-menu linear slider; use
            // the original gain-to-DirectSound conversion for both values.
            // The old path multiplies this float's value by 10000 before
            // adding it to the individual stored DirectSound volume.
            code.extend([0x8b,0x47,4,0x8b,8,0x50,0x51,0x52,
                0xff,0x32,0xb8,0xa0,0xf9,0x49,0,0xff,0xd0,0x50,
                0x8b,0x4c,0x24,8,0xff,0x71,0x10,
                0xb8,0xa0,0xf9,0x49,0,0xff,0xd0,
                0x5a,0x2b,0xd0,0x52,0xdb,4,0x24,0x83,0xc4,4,
                0xd8,0x35,0xc0,0x2e,0x4d,0,0x5a,0x59,0x58]);
            jump(&mut code,0x004a05a5);
            code[legacy]=(code.len()-legacy-1) as u8;
            code.extend(Self::SOUND_RESUME_GAIN_SITES[0].1);
            jump(&mut code,0x004a05a5);code
        }
        // Two retail callers pass ECX=source and retain the pre-slider
        // multiplier in their outer argument frame. Retain both operands
        // before the original call and publish only its returned voice.
        fn sound_capture_play_code(provider:u32,multiplier_offset:u8)->Vec<u8>{
            let mut code=vec![0x55,0x8b,0xec,0x83,0xec,8,
                0x8b,0x41,0x10,0x89,0x45,0xfc,0x8b,0x45,multiplier_offset,0x89,0x45,0xf8,
                0xff,0x75,0x10,0xff,0x75,0x0c,0xff,0x75,8,
                0xb8,0x10,0xfa,0x49,0,0xff,0xd0,
                0x9c,0x60,0xff,0x75,0xf8,0xff,0x75,0xfc,0x50,0xb8];
            code.extend(provider.to_le_bytes());
            code.extend([0xff,0xd0,0x61,0x9d,0x8b,0xe5,0x5d,0xc2,0x0c,0]);
            code
        }
        fn sound_capture_set_code(provider:u32)->Vec<u8>{
            // Original setter argument at ESP+16, then flags/registers and
            // factor=1 add 40 bytes. Preserve the original call ABI.
            let mut code=vec![0x89,0x46,0x24,0x9c,0x60,0x68,0,0,0x80,0x3f,
                0xff,0x74,0x24,0x38,0x56,0xb8];
            code.extend(provider.to_le_bytes());
            code.extend([0xff,0xd0,0x61,0x9d,0x68,0x32,0x12,0x4a,0,
                0x68,0x30,0x2a,0x4a,0,0xc3]);
            code
        }
        fn sound_resume_source_code(provider:u32)->Vec<u8>{
            let mut code=vec![0x8b,0xf9,0x9c,0x60,0x56,0xb8];
            code.extend(provider.to_le_bytes());
            code.extend([0xff,0xd0,0x83,0xf8,0xff,0x74,0]);
            let fallback=code.len()-1;
            // Native helper performs retail's own volume conversion.
            // Restore its result into saved ECX before popad.
            code.extend([0x50,0xb8,0xa0,0xf9,0x49,0,0xff,0xd0,
                0x89,0x44,0x24,0x18,0x61,0x9d,0x8b,0x46,8,0xeb,0]);
            let clamp=code.len()-1;
            code[fallback]=(code.len()-fallback-1) as u8;
            code.extend([0x61,0x9d,0x85,0xc0,0x75,6,0x68,0x35,4,0x4a,0,0xc3,
                0x8b,0x4e,0x24,3,0xc8,0x8b,0x46,8]);
            code[clamp]=(code.len()-clamp-1) as u8;
            code.extend([0x85,0xc9,0x7e,2,0x33,0xc9,0x81,0xf9,0xf0,0xd8,0xff,0xff,
                0x7d,5,0xb9,0xf0,0xd8,0xff,0xff,0x89,0x4e,0x24,0x51,0x8b,0x10,
                0x68,0x1c,4,0x4a,0,0xc3]);
            code
        }
        pub(crate) fn install_sound_resume_gain(&mut self,capture:u32,resume:u32)->Result<(),String>{
            for (site,expected) in Self::SOUND_RESUME_GAIN_SITES.into_iter().chain([
                (0x0049f9a0,&[0x55,0x8b,0xec,0xd9,0x45,8,0xd8,0x1d,0xb0,0x2e,0x4d,0][..]),
                (0x0049f9d2,&[0xd9,5,4,0x22,0x4e,0,0xd9,0x45,8,0xd9,0xf1][..]),
                (0x004a04d1,&[0xd9,0x44,0x24,0x10,0xd8,0x0d,0xc0,0x2e,0x4d,0][..]),
                (0x004a040e,&[0x8b,0x4e,0x24,3,0xc8,0x8b,0x46,8][..]),
                (0x004a05c9,&[0xe8,0xc2,0xfe,0xff,0xff][..]),
                (0x0049fd29,&[0xd9,0x41,0x10,0xc7,0x41,0x30,0,0,0,0,0x50,0xa1,0xc4,0xb3,0x56,0,0x51,0xd8,8,0xd8,0x4c,0x24,0x10,0xd9,0x1c,0x24][..]),
                (0x0049fd80,&[0xd9,0x41,0x10,0xd8,0x4c,0x24,8,0xa1,0xc4,0xb3,0x56,0,0x56,0x6a,0,0x51,0xd8,8,0x33,0xd2,0xd9,0x1c,0x24][..]),
                (0x004a1213,&[0x51,0xd9,1,0xd8,0x4c,0x24,0x0c,0xd9,0x1c,0x24][..]),
            ]){
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("sound gain image missing")?;
                let off=(site-base) as usize;
                if off.checked_add(expected.len()).is_none_or(|end|end>*len)||off%4096+expected.len()>4096||
                    pages[off/4096]!=5||unsafe{std::slice::from_raw_parts(site as *const u8,expected.len())}!=expected{
                    return Err("sound resume gain signature mismatch".into());
                }
            }
            if self.read_bytes(0x004d2ec0,4)?!=10000f32.to_le_bytes(){return Err("sound resume gain constant mismatch".into());}
            let thunks=[self.map_thunks(&Self::sound_resume_gain_code())?,
                self.map_thunks(&Self::sound_resume_source_code(resume))?,
                self.map_thunks(&Self::sound_capture_play_code(capture,24))?,
                self.map_thunks(&Self::sound_capture_play_code(capture,28))?,
                self.map_thunks(&Self::sound_capture_set_code(capture))?];
            for (index,((site,original),thunk)) in Self::SOUND_RESUME_GAIN_SITES.into_iter().zip(thunks).enumerate(){
                let mut patch=vec![0x90;original.len()];patch[0]=if index==2||index==3{0xe8}else{0xe9};
                patch[1..5].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
                let page=(site&!4095) as *mut c_void;
                if unsafe{mprotect(page,4096,3)}!=0{return Err("sound gain protection change failed".into());}
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,patch.len());}
                if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            }
            Ok(())
        }

        const CD_SELECTION_SITES:[(u32,&'static [u8]);2]=[
            (0x0042f1ea,&[0x83,0xe9,2,0xf7,0xf9]),
            (0x0042f8c0,&[0x83,0xe9,2,0xf7,0xf9]),
        ];
        fn cd_selection_guard_code(site:u32)->Vec<u8>{
            let mut code=vec![0x83,0xf9,2,0x72,0,0x74,0,0x83,0xe9,2,0xf7,0xf9];
            let jump=|code:&mut Vec<u8>,addr:u32|{code.push(0x68);code.extend(addr.to_le_bytes());code.push(0xc3);};
            jump(&mut code,site+5);
            // A single audio track is track 2; keep the original caller's
            // subsequent +2. A data-only/no-device disc starts no playback.
            code[6]=(code.len()-7) as u8;
            code.extend([0x33,0xd2]);jump(&mut code,site+5);
            code[4]=(code.len()-5) as u8;
            jump(&mut code,if site==0x0042f1ea{0x0042f1fe}else{0x0042f8d4});
            code
        }
        pub(crate) fn install_cd_selection_guard(&mut self)->Result<(),String>{
            for (site,expected) in Self::CD_SELECTION_SITES.into_iter().chain([
                (0x0042f1e0,&[0xe8,0x4b,0x37,7,0,0x8b,0xc8,0x8b,0xc6,0x99][..]),
                (0x0042f8b6,&[0xe8,0x75,0x30,7,0,0x8b,0xc8,0x8b,0xc6,0x99][..]),
                (0x0042f1ef,&[0x8b,0xca,0xba,5,0,0,0,0x83,0xc1,2,0xe8,0xe2,0x33,7,0][..]),
                (0x0042f8c5,&[0x8b,0xca,0xba,5,0,0,0,0x83,0xc1,2,0xe8,0x0c,0x2d,7,0][..]),
            ]){
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("CD selection image missing")?;
                let off=(site-base) as usize;
                if off.checked_add(expected.len()).is_none_or(|end|end>*len)||off%4096+expected.len()>4096||
                   pages[off/4096]!=5||unsafe{std::slice::from_raw_parts(site as *const u8,expected.len())}!=expected{
                    return Err("CD selection signature mismatch".into());
                }
            }
            let thunks=[self.map_thunks(&Self::cd_selection_guard_code(0x0042f1ea))?,
                self.map_thunks(&Self::cd_selection_guard_code(0x0042f8c0))?];
            for ((site,_),thunk) in Self::CD_SELECTION_SITES.into_iter().zip(thunks){
                let mut patch=[0xe9,0,0,0,0];patch[1..].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
                let page=(site&!4095) as *mut c_void;
                if unsafe{mprotect(page,4096,3)}!=0{return Err("CD selection protection change failed".into());}
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,5);}
                if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            }
            Ok(())
        }

        pub(crate) fn install_retail_warning_thunk(&mut self,provider:u32)->Result<(),String>{
            let site=0x00404e80u32;
            let original=[0xc3,0x90,0x90,0x90,0x90];
            let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("retail warning image missing")?;
            let off=(site-base) as usize;
            if off+original.len()>*len||off%4096+original.len()>4096||pages[off/4096]!=5||
               unsafe{std::slice::from_raw_parts(site as *const u8,5)}!=original{
                return Err("retail warning signature mismatch".into());
            }
            // Preserve the no-op's GPRs, flags and cdecl caller stack.
            // pushfd; pushad; lea eax,[esp+36]; push eax; call provider.
            let mut code=vec![0x9c,0x60,0x8d,0x44,0x24,0x24,0x50,0xb8];
            code.extend(provider.to_le_bytes());
            code.extend([0xff,0xd0,0x61,0x9d,0xc3]);
            let thunk=self.map_thunks(&code)?;
            let mut patch=[0xe9,0,0,0,0];
            patch[1..].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
            let page=(site&!4095) as *mut c_void;
            if unsafe{mprotect(page,4096,3)}!=0{return Err("retail warning protection change failed".into());}
            unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,5);}
            if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            Ok(())
        }
        pub(crate) fn install_movie_audio_clock_thunk(&mut self,provider:u32)->Result<(),String>{
            let site=0x00463704u32;
            let original=[0xe8,0x9d,0x29,6,0];
            let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("movie clock image missing")?;
            let off=(site-base) as usize;
            if off+original.len()>*len||off%4096+original.len()>4096||pages[off/4096]!=5||
               unsafe{std::slice::from_raw_parts(site as *const u8,5)}!=original{
                return Err("movie audio clock signature mismatch".into());
            }
            // Retain the original x87 truncation and pass controller, wall
            // target and previous displayed frame to a stdcall provider.
            let mut code=vec![0xb8,0xa6,0x60,0x4c,0,0xff,0xd0,0x57,0x50,0x53,0xb8];
            code.extend(provider.to_le_bytes());
            code.extend([0xff,0xd0,0x68,0x09,0x37,0x46,0,0xc3]);
            let thunk=self.map_thunks(&code)?;
            let mut patch=[0xe9,0,0,0,0];patch[1..].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
            let page=(site&!4095) as *mut c_void;
            if unsafe{mprotect(page,4096,3)}!=0{return Err("movie audio clock protection change failed".into());}
            unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,5);}
            if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            Ok(())
        }
        // Both retail movie update paths truncate dwRate/dwScale to integer
        // FPS. Use the original stream header fraction, and bypass playback
        // when initialization never published the active video controller.
        fn movie_clock_guard_code(looping:bool)->Vec<u8>{
            let mut code=if looping{vec![0x9c]}else{vec![0x8b,0x5e,0x10,0x9c]};
            let mut failures=Vec::new();
            if !looping{
                code.extend([0x85,0xdb,0x74,0]);failures.push(code.len()-1);
            }
            let reg=if looping{6}else{3};
            // Active flag, positive signed scale/rate, and (for the modulo
            // path) positive stream length. No x87 operation on failure.
            code.extend([0x83,0x78|reg,0x3c,1,0x75,0]);failures.push(code.len()-1);
            for field in [0x64,0x68].into_iter().chain(looping.then_some(0x4c)){
                code.extend([0x83,0x78|reg,field,0,0x7e,0]);failures.push(code.len()-1);
            }
            code.push(0x9d);
            if looping{
                code.extend([0xdb,0x46,0x68,0xda,0x76,0x64]); // FILD rate; FIDIV scale
            }else{
                code.extend([0xdd,0x44,0x24,0x18,0xdc,0x66,0x18,
                    0xda,0x4b,0x68,0xda,0x73,0x64]); // elapsed * rate / scale
            }
            let resume=if looping{0x004bfe5au32}else{0x00463704};
            code.push(0x68);code.extend(resume.to_le_bytes());code.push(0xc3);
            let failure=code.len();
            for off in failures{code[off]=(failure-off-1) as u8;}
            code.push(0x9d);
            if !looping{code.extend([0xc7,0x44,0x24,0x10,0,0,0,0]);}
            let skip=if looping{0x004bfe6eu32}else{0x00463779};
            code.push(0x68);code.extend(skip.to_le_bytes());code.push(0xc3);
            code
        }
        pub(crate) fn install_movie_error_guards(&mut self)->Result<(),String>{
            let sites:[(u32,&[u8]);5]=[
                (0x0046409e,&[0x8b,0x3d,0xac,0xc4,0x4c,0]),
                (0x004640ea,&[0x8b,0x4d,0x68,0x8b,0x75,0x64]),
                (0x0046445a,&[0x33,0xc0,0x5f,0x5e,0xc2,4,0]),
                (0x004636f4,&[0x8b,0x5e,0x10,0xdd,0x44,0x24,0x18,0xdc,0x66,0x18,0xda,0x8b,0xec,0,0,0]),
                (0x004bfe54,&[0xdb,0x86,0xec,0,0,0]),
            ];
            // Also verify the calls and the matching critical-section success
            // path rather than treating unrelated matching MOVs as patch sites.
            for (site,expected) in sites.iter().copied().chain([
                (0x00464099,&[0xe8,0x10,0x23,0x06,0][..]),
                (0x004640e5,&[0xe8,0xb8,0x22,0x06,0][..]),
                (0x00463fcc,&[0x5f,0x5e,0x5d,0x5b,0x59,0xc3][..]),
                (0x0046440f,&[0x57,0xff,0x15,0xd0,0xc0,0x4c,0][..]),
                (0x00464461,&[0x57,0xff,0x15,0xc4,0xc0,0x4c,0][..]),
            ]){
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("movie code image missing")?;
                let off=(site-base) as usize;
                if off.checked_add(expected.len()).is_none_or(|end|end>*len)||off%4096+expected.len()>4096||
                   pages[off/4096]!=5||unsafe{std::slice::from_raw_parts(site as *const u8,expected.len())}!=expected{
                    return Err("movie error guard signature mismatch".into());
                }
            }
            let blocks=[Self::movie_init_guard_code(false),Self::movie_init_guard_code(true),
                // The decode failure epilogue omitted the matched leave.
                vec![0x57,0xff,0x15,0xc4,0xc0,0x4c,0,0x33,0xc0,0x5f,0x5e,0xc2,4,0],
                Self::movie_clock_guard_code(false),Self::movie_clock_guard_code(true)];
            let mut thunks=Vec::new();
            for code in &blocks{thunks.push(self.map_thunks(code)?);}
            for ((site,expected),thunk) in sites.into_iter().zip(thunks){
                let mut patch=vec![0x90;expected.len()];patch[0]=0xe9;
                patch[1..5].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
                let page=(site&!4095) as *mut c_void;
                if unsafe{mprotect(page,4096,3)}!=0{return Err("movie guard code protection change failed".into());}
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,patch.len());}
                if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            }
            Ok(())
        }
        // Both difficulty filename selectors checked a different archive
        // collection than their immediate loader. Use the loader's own
        // mounted-archive search and translate its -1 miss sentinel to BOOL.
        fn difficulty_archive_lookup_code()->[u8;17]{
            [0xb8,0xc0,0xd1,0x48,0,0xff,0xd0,0x83,0xf8,0xff,0x0f,0x95,0xc0,0x0f,0xb6,0xc0,0xc3]
        }
        pub(crate) fn install_difficulty_archive_lookup(&mut self)->Result<(),String>{
            let sites:[(u32,[u8;5]);2]=[
                (0x0041de1a,[0xe8,0x21,0xef,0x06,0]),
                (0x0041fe7a,[0xe8,0xc1,0xce,0x06,0]),
            ];
            for (site,expected) in sites.iter().map(|(site,bytes)|(*site,bytes.as_slice())).chain([
                (0x0041df59,&[0xe8,0x62,0xee,0x06,0][..]),
                (0x0042054c,&[0xe8,0x6f,0xc8,0x06,0][..]),
                (0x0048ce0d,&[0xe8,0xae,0x03,0,0][..]),
                (0x0048d1c0,&[0x56,0x57,0x8b,0xf9,0x8b,0x0d,0x84,0xb1,0x56,0][..]),
            ]){
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("difficulty archive image missing")?;
                let off=(site-base) as usize;
                if off.checked_add(expected.len()).is_none_or(|end|end>*len)||off%4096+expected.len()>4096||
                    pages[off/4096]!=5||unsafe{std::slice::from_raw_parts(site as *const u8,expected.len())}!=expected{
                    return Err("difficulty archive lookup signature mismatch".into());
                }
            }
            let thunk=self.map_thunks(&Self::difficulty_archive_lookup_code())?;
            for (site,_) in sites{
                let mut patch=[0xe8,0,0,0,0];
                patch[1..].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
                let page=(site&!4095) as *mut c_void;
                if unsafe{mprotect(page,4096,3)}!=0{return Err("difficulty archive code protection failed".into());}
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,patch.len());}
                if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            }
            Ok(())
        }
        // The script's scroll-off routine passed NULL as the output of the
        // node-to-model getter. Use the verified model field and setter's
        // scroll bit/rate fields instead, without changing unrelated flags.
        const SCROLL_OFF_ORIGINAL:[u8;32]=[
            0x8b,0x4c,0x24,0x04,0x85,0xc9,0x74,0x07,0x33,0xd2,0xe8,0x31,0x26,0xf8,0xff,
            0x32,0xc0,0xc2,0x04,0x00,0x90,0x90,0x90,0x90,0x90,0x90,0x90,0x90,0x90,0x90,0x90,0x90];
        const SCROLL_SETTER_SIGNATURE:[u8;32]=[
            0x8b,0x41,0x04,0x83,0xe2,0x01,0xc1,0xe2,0x05,0x24,0xdf,0x0b,0xd0,0x8b,0x44,0x24,
            0x08,0x89,0x51,0x04,0x8b,0x54,0x24,0x04,0x89,0x41,0x28,0x89,0x51,0x24,0x33,0xc0];
        const SCROLL_OFF_REPLACEMENT:[u8;32]=[
            0x8b,0x4c,0x24,0x04, // mov ecx,[esp+4]
            0x85,0xc9,0x74,0x13, // skip null node
            0x8b,0x49,0x3c,0x85,0xc9,0x74,0x0c, // skip null model
            0x80,0x61,0x04,0xdf, // clear only scroll-enable bit
            0x31,0xc0,0x89,0x41,0x24,0x89,0x41,0x28, // zero both rates
            0x31,0xc0,0xc2,0x04,0x00]; // original callee cleanup
        pub(crate) fn install_script_scroll_off_fix(&mut self)->Result<(),String>{
            let site=0x004c58c0u32;
            for (addr,expected) in [
                (site,Self::SCROLL_OFF_ORIGINAL.as_slice()),
                (0x004760f8,Self::SCROLL_SETTER_SIGNATURE.as_slice()),
                (0x00447f26,&[0x8b,0x41,0x3c,0x89,0x02,0x33,0xc0,0xc3][..]),
                (0x004c4009,&[0xe8,0xb2,0x18,0,0][..]),
                (0x004c40d8,&[0xe8,0xe3,0x17,0,0][..]),
            ]{
                let (&base,(len,pages))=self.images.range(..=addr).next_back().ok_or("script scroll image missing")?;
                let off=(addr-base) as usize;
                if off.checked_add(expected.len()).is_none_or(|end|end>*len)||off%4096+expected.len()>4096||
                    pages[off/4096]!=5||unsafe{std::slice::from_raw_parts(addr as *const u8,expected.len())}!=expected{
                    return Err("script scroll-off signature mismatch".into());
                }
            }
            let page=(site&!4095) as *mut c_void;
            if unsafe{mprotect(page,4096,3)}!=0{return Err("script scroll code protection failed".into());}
            unsafe{std::ptr::copy_nonoverlapping(Self::SCROLL_OFF_REPLACEMENT.as_ptr(),site as *mut u8,32);}
            if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            Ok(())
        }
        // Names are pu + three type digits + a variable decimal instance.
        // Decode the two fields independently instead of atoi(name+2)/100.
        fn pickup_name_parser_code()->[u8;119]{
            [0x53,0x56,0x57,0x89,0xce,0x89,0xd7,0x31,0xdb,0x85,0xf6,0x74,0x61,0x66,0x81,0x3e,0x70,0x75,0x75,0x5a,0x8d,0x4e,0x02,0xba,0x03,0x00,0x00,0x00,0x0f,0xb6,0x01,0x83,0xe8,0x30,0x83,0xf8,0x09,0x77,0x47,0x6b,0xdb,0x0a,0x01,0xc3,0x41,0x4a,0x75,0xec,0x83,0xfb,0x28,0x73,0x39,0x31,0xc0,0x8d,0x56,0x18,0x80,0x39,0x00,0x74,0x2f,0x39,0xd1,0x73,0x2b,0x0f,0xb6,0x31,0x85,0xf6,0x74,0x20,0x83,0xee,0x30,0x83,0xfe,0x09,0x77,0x1c,0x3d,0xcc,0xcc,0xcc,0x0c,0x77,0x15,0x6b,0xc0,0x0a,0x01,0xf0,0x70,0x0e,0x3d,0xff,0xff,0xff,0x7f,0x74,0x07,0x41,0xeb,0xd5,0x89,0x1f,0xeb,0x05,0xb8,0xff,0xff,0xff,0xff,0x5f,0x5e,0x5b,0xc3]
        }
        pub(crate) fn install_pickup_instance_parser(&mut self)->Result<(),String>{
            let site=0x0041db98u32;
            let expected=[
                0x8d,0x46,0x02,0x50,0xff,0x15,0xd8,0xc4,0x4c,0x00,0x8b,0xf8,0xb8,0x1f,0x85,0xeb,0x51,
                0xf7,0xef,0xc1,0xfa,0x05,0x8b,0xca,0x83,0xc4,0x04,0xc1,0xe9,0x1f,0x03,0xd1,0x8b,0xca,0x8b,
                0xc1,0xf7,0xd8,0xc1,0xe0,0x02,0x2b,0xc1,0x83,0xf9,0x28,0x8d,0x14,0x80,0x8d,0x3c,0x97,0x7e,
                0x06,0x33,0xc0,0x5f,0x5e,0x5b,0xc3];
            for (addr,signature) in [(site,expected.as_slice()),
                (0x0041dae8,&[0x68,0xe0,0xc1,0x4d,0,0x52,0xff,0x15,0xc4,0xc5,0x4c,0][..]),
                (0x0041dbd4,&[0x89,0x4e,0x1c,0xa1,0x30,0x33,0x4f,0][..]),
                (0x0041dbf5,&[0x8b,0x50,0x14,0x8d,0x4f,0x01,0x3b,0xca,0x7e,0x03,0x89,0x48,0x14][..]) ]{
                let (&base,(len,pages))=self.images.range(..=addr).next_back().ok_or("pickup parser image missing")?;
                let off=(addr-base) as usize;
                if off.checked_add(signature.len()).is_none_or(|end|end>*len)||off%4096+signature.len()>4096||
                    pages[off/4096]!=5||unsafe{std::slice::from_raw_parts(addr as *const u8,signature.len())}!=signature{
                    return Err("pickup instance parser signature mismatch".into());
                }
            }
            // Guard the original generator format too; never change stored names.
            if self.read_bytes(0x004dc1e0,11)?!=b"pu%03d%02d\0"{return Err("pickup name format mismatch".into());}
            let parser=self.map_thunks(&Self::pickup_name_parser_code())?;
            // ESI is the node, ECX type and EDI instance at the original
            // success continuation; retain original object/id/counter logic.
            let mut adapter=vec![0x6a,0,0x89,0xe2,0x89,0xf1,0xb8];
            adapter.extend(parser.to_le_bytes());
            adapter.extend([0xff,0xd0,0x59,0x89,0xc7,0x83,0xf8,0xff,0x75,0x06,0x68]);
            adapter.extend(0x0041dbceu32.to_le_bytes());adapter.push(0xc3);
            adapter.push(0x68);adapter.extend(0x0041dbd4u32.to_le_bytes());adapter.push(0xc3);
            let thunk=self.map_thunks(&adapter)?;
            let mut patch=[0xe9,0,0,0,0];
            patch[1..].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
            let page=(site&!4095) as *mut c_void;
            if unsafe{mprotect(page,4096,3)}!=0{return Err("pickup parser code protection failed".into());}
            unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,5);}
            if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            Ok(())
        }
        // 46fa10 reads one buffered event; the scene controller then drains
        // the rest through normal gameplay input. Retry non-key events only
        // for that exact caller, stopping immediately at an empty queue.
        fn scene_skip_retry_code(caller:u32,done:u32,retry:u32)->Vec<u8>{
            let mut code=vec![0x85,0xf6,0x75,0x1e, // nonzero key -> done
                0x83,0x7c,0x24,0x14,0,0x75,0x11, // original blocking mode -> retry
                0x81,0x7c,0x24,0x18];
            code.extend(caller.to_le_bytes());
            code.extend([0x75,0x0d,0x83,0x7c,0x24,0x10,0,0x74,0x06,0x68]);
            code.extend(retry.to_le_bytes());code.push(0xc3);
            code.push(0x68);code.extend(done.to_le_bytes());code.push(0xc3);
            code
        }
        pub(crate) fn install_scene_skip_input_fix(&mut self)->Result<(),String>{
            let sites:[(u32,&[u8]);2]=[
                (0x0046fb5b,&[0x85,0xf6,0x75,0x28,0x8b,0x44,0x24,0x14,0x85,0xc0,0x74,0x20,0xe9,0xc5,0xfe,0xff,0xff]),
                (0x00463026,&[0x8b,0x4e,0x1c,0x8b,0x01,0xff,0x50,0x0c]),
            ];
            for (addr,expected) in sites.iter().copied().chain([
                (0x0046301b,&[0x33,0xc9,0xe8,0xee,0xc9,0,0,0x85,0xc0,0x74,0x23][..]),
                (0x0046fa10,&[0x83,0xec,0x08,0x53,0x55,0x56,0x57,0x89,0x4c,0x24,0x14,0xc7,0x44,0x24,0x10,1,0,0,0][..]),
                (0x0046f59c,&[0xb8,0xd4,0x1c,0x56,0,0xc7,0,0,0,0,0,0x83,0xc0,0x08,0x3d,0xc4,0x5b,0x56,0,0x72,0xf0][..])
            ]){
                let (&base,(len,pages))=self.images.range(..=addr).next_back().ok_or("scene skip image missing")?;
                let off=(addr-base) as usize;
                if off.checked_add(expected.len()).is_none_or(|end|end>*len)||off%4096+expected.len()>4096||
                    pages[off/4096]!=5||unsafe{std::slice::from_raw_parts(addr as *const u8,expected.len())}!=expected{
                    return Err("scene skip signature mismatch".into());
                }
            }
            let retry=self.map_thunks(&Self::scene_skip_retry_code(0x00463022,0x0046fb87,0x0046fa31))?;
            // Consume the scene's skip press/release through the original
            // keyboard reset routine, then perform the original scene cleanup.
            let cleanup=self.map_thunks(&[0xb8,0x50,0xf4,0x46,0,0xff,0xd0,
                0x8b,0x4e,0x1c,0x8b,0x01,0xff,0x50,0x0c,0x68,0x2e,0x30,0x46,0,0xc3])?;
            for ((site,expected),target) in sites.into_iter().zip([retry,cleanup]){
                let mut patch=vec![0x90;expected.len()];patch[0]=0xe9;
                patch[1..5].copy_from_slice(&target.wrapping_sub(site+5).to_le_bytes());
                let page=(site&!4095) as *mut c_void;
                if unsafe{mprotect(page,4096,3)}!=0{return Err("scene skip code protection failed".into());}
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,patch.len());}
                if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            }
            Ok(())
        }
        const FINALE_SKIP_SITE:[u8;40]=[
            0x6a,0,0x68,0xb0,0xcc,0x4d,0,0x68,0xd0,0xcb,0x4d,0,0x8d,0x4c,0x24,0x24,
            0xe8,0x83,0x2e,0x03,0,0x6a,0,0x8d,0x4c,0x24,0x1c,0xc7,0x44,0x24,0x74,0,0,0,0,
            0xe8,0xe0,0x37,0x03,0];
        pub(crate) fn install_finale_skip(&mut self)->Result<(),String>{
            let site=0x0042f748u32;
            let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("finale image missing")?;
            let off=(site-base) as usize;
            if off.checked_add(Self::FINALE_SKIP_SITE.len()).is_none_or(|end|end>*len)||
                off%4096+Self::FINALE_SKIP_SITE.len()>4096||pages[off/4096]!=5||
                unsafe{std::slice::from_raw_parts(site as *const u8,Self::FINALE_SKIP_SITE.len())}!=Self::FINALE_SKIP_SITE||
                self.read_bytes(0x004dccb0,11)?!=b"GRANDPRIZE\0"||
                self.read_bytes(0x004dcbd0,8)?!=b"fmv.zrd\0"{
                return Err("finale scene signature mismatch".into());
            }
            // Only the skip flag of the GRANDPRIZE controller is changed.
            // Its caller proceeds directly into the existing credits sequence.
            let page=(site&!4095) as *mut c_void;
            if unsafe{mprotect(page,4096,3)}!=0{return Err("finale code protection failed".into());}
            unsafe{*((site+22) as *mut u8)=1;}
            if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            Ok(())
        }
        // Startup-only code fixup, before any guest thread executes.
        pub(crate) fn install_sprite_offset_fix(&mut self)->Result<(),String>{
            let site=0x004b9911u32;
            let expected=[0xe8,0x2a,0xcf,0xfe,0xff];
            let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("sprite image missing")?;
            let off=(site-base) as usize;
            if off+5>*len || off%4096>4091 || pages[off/4096]!=5 ||
                unsafe{std::slice::from_raw_parts(site as *const u8,5)}!=expected.as_slice(){
                return Err("sprite call signature mismatch".into());
            }
            // MOV preserves flags and registers. Tail transfer preserves the
            // original CALL return address and the callee's stack layout.
            let code=[0xc7,0x85,0x44,0xa9,0,0,0,0,0,0,
                      0xc7,0x85,0x48,0xa9,0,0,0,0,0,0,
                      0x68,0x40,0x68,0x4a,0,0xc3];
            let thunk=self.map_thunks(&code)?;
            let mut patch=[0xe8,0,0,0,0];
            patch[1..].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
            let page=(site & !4095) as *mut c_void;
            if unsafe{mprotect(page,4096,3)}!=0{return Err("sprite code protection change failed".into());}
            unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,5);}
            if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            Ok(())
        }
        fn font_atlas_code(scale:u32,allow_indexed:bool,overrides:Option<[u32;3]>)->Result<Vec<u8>,String>{
            unsafe extern "C" {
                static recoil_font_atlas_start:u8;
                static recoil_font_atlas_end:u8;
                static recoil_font_atlas_scale:u8;
                static recoil_font_atlas_indexed:u8;
                static recoil_font_atlas_loader:u8;
                static recoil_font_atlas_malloc:u8;
                static recoil_font_atlas_free:u8;
            }
            if !(100..=300).contains(&scale){return Err("font atlas scale out of range".into());}
            let start=core::ptr::addr_of!(recoil_font_atlas_start) as usize;
            let end=core::ptr::addr_of!(recoil_font_atlas_end) as usize;
            let len=end.checked_sub(start).ok_or("font atlas thunk bounds")?;
            if len==0 || len>4096{return Err("font atlas thunk size".into());}
            let mut code=unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec();
            let mut patch=|symbol:*const u8,value:u32|->Result<(),String>{
                let off=(symbol as usize).checked_sub(start).ok_or("font atlas operand bounds")?;
                code.get_mut(off..off.checked_add(4).ok_or("font atlas operand overflow")?)
                    .ok_or("font atlas operand outside thunk")?.copy_from_slice(&value.to_le_bytes());
                Ok(())
            };
            patch(core::ptr::addr_of!(recoil_font_atlas_scale),scale)?;
            patch(core::ptr::addr_of!(recoil_font_atlas_indexed),u32::from(allow_indexed))?;
            if let Some([loader,malloc,release])=overrides {
                patch(core::ptr::addr_of!(recoil_font_atlas_loader),loader)?;
                patch(core::ptr::addr_of!(recoil_font_atlas_malloc),malloc)?;
                patch(core::ptr::addr_of!(recoil_font_atlas_free),release)?;
            }
            Ok(code)
        }

        // At the verified font loader site EBP is the private font record;
        // its +4 space advance is not read until the subsequent parser call.
        // Use that field to pass the resize result, avoiding shared scratch
        // state and leaving the old loader/reticle ABI unchanged elsewhere.
        fn font_record_load_code(loader:u32)->Vec<u8>{
            let mut code=vec![0xb8]; // mov eax, loader
            code.extend_from_slice(&loader.to_le_bytes());
            code.extend_from_slice(&[0xff,0xd0,0x89,0x55,0x04,0xc3]); // call eax; mov [ebp+4],edx; ret
            code
        }

        fn font_record_parse_code(parser:u32)->Vec<u8>{
            let mut code=vec![0x51,0xff,0x71,0x04,0xb8]; // push ecx; push [ecx+4]; mov eax,parser
            code.extend_from_slice(&parser.to_le_bytes());
            // Call the original parser. Restore only a successful scaled
            // advance and only if all 95 entries (space + 94 glyphs) parsed.
            code.extend_from_slice(&[0xff,0xd0,0x5a,0x59,0x83,0xf8,0x5f,0x75,0x07,
                0x85,0xd2,0x78,0x03,0x89,0x51,0x04,0xc3]);
            code
        }

        // Bitmap fonts, reticle states and the five TARGET markers use the
        // same owned image loader. The retail marker placement reads the
        // selected image's dimensions after binding, including edge clamps.
        pub(crate) fn install_font_atlas_scale(&mut self,scale:u32)->Result<(),String>{
            if scale==100{return Ok(());}
            let sites=[
                (0x0046f0abu32,[0xe8,0x50,0xe8,0xff,0xff]),
                (0x0046f0c7u32,[0xe8,0x64,0x00,0x00,0x00]),
                (0x004107eeu32,[0xe8,0x0d,0xd1,0x05,0x00]),
                (0x004107feu32,[0xe8,0xfd,0xd0,0x05,0x00]),
                (0x0041080eu32,[0xe8,0xed,0xd0,0x05,0x00]),
                (0x00410b8au32,[0xe8,0x71,0xcd,0x05,0x00]),
                (0x00410b9au32,[0xe8,0x61,0xcd,0x05,0x00]),
                (0x00410baau32,[0xe8,0x51,0xcd,0x05,0x00]),
                (0x00410bbau32,[0xe8,0x41,0xcd,0x05,0x00]),
                (0x00410bcau32,[0xe8,0x31,0xcd,0x05,0x00]),
            ];
            // Preflight every call before touching any executable byte.
            for (site,expected) in sites {
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("UI image missing")?;
                let off=(site-base) as usize;
                if off+5>*len || off%4096>4091 || pages[off/4096]!=5 ||
                    unsafe{std::slice::from_raw_parts(site as *const u8,5)}!=expected.as_slice(){
                    return Err(format!("UI image loader call signature mismatch at {site:#x}"));
                }
            }
            let atlas=self.map_thunks(&Self::font_atlas_code(scale,false,None)?)?;
            let font=self.map_thunks(&Self::font_record_load_code(atlas))?;
            let parser=self.map_thunks(&Self::font_record_parse_code(0x0046f130))?;
            let reticle=self.map_thunks(&Self::font_atlas_code(scale,true,None)?)?;
            let pages=[0x0046f000u32,0x00410000u32];
            for (i,page) in pages.into_iter().enumerate() {
                if unsafe{mprotect(page as *mut c_void,4096,3)}!=0{
                    for prior in &pages[..i] {
                        if unsafe{mprotect(*prior as *mut c_void,4096,5)}!=0{std::process::abort();}
                    }
                    return Err("UI image loader protection failed".into());
                }
            }
            for (index,(site,_)) in sites.into_iter().enumerate() {
                let thunk=match index {0=>font,1=>parser,_=>reticle};
                let mut patch=[0xe8,0,0,0,0];
                patch[1..].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,5);}
            }
            for page in pages {
                if unsafe{mprotect(page as *mut c_void,4096,5)}!=0{std::process::abort();}
            }
            Ok(())
        }

        fn ui_group_code(scale:u32,count:u32,anchor:u32,layouts:[u32;2],allocators:Option<[u32;2]>)->Result<Vec<u8>,String>{
            unsafe extern "C" {
                static recoil_ui_group_start:u8; static recoil_ui_group_end:u8;
                static recoil_ui_group_count:u8; static recoil_ui_group_scale:u8;
                static recoil_ui_group_anchor:u8; static recoil_ui_group_layout_original:u8;
                static recoil_ui_group_layout_scaled:u8;
                static recoil_ui_group_malloc:u8; static recoil_ui_group_free:u8;
            }
            if !(101..=300).contains(&scale) ||
                !(matches!((count,anchor),(3,0xd8)|(7,0x388)) && !layouts.contains(&0) ||
                  matches!((count,anchor),(4,0)|(21,0)) && layouts==[0,0]) {
                return Err("unsupported UI group configuration".into());
            }
            let start=core::ptr::addr_of!(recoil_ui_group_start) as usize;
            let end=core::ptr::addr_of!(recoil_ui_group_end) as usize;
            let len=end.checked_sub(start).ok_or("UI group bounds")?;
            if len==0 || len>4096{return Err("UI group size".into());}
            let mut code=unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec();
            let mut patch=|symbol:*const u8,value:u32| ->Result<(),String>{
                let off=(symbol as usize).checked_sub(start).ok_or("UI group operand")?;
                code.get_mut(off..off.checked_add(4).ok_or("UI group operand overflow")?)
                    .ok_or("UI group operand bounds")?.copy_from_slice(&value.to_le_bytes());
                Ok(())
            };
            patch(core::ptr::addr_of!(recoil_ui_group_count),count)?;
            patch(core::ptr::addr_of!(recoil_ui_group_scale),scale)?;
            patch(core::ptr::addr_of!(recoil_ui_group_anchor),anchor)?;
            patch(core::ptr::addr_of!(recoil_ui_group_layout_original),layouts[0])?;
            patch(core::ptr::addr_of!(recoil_ui_group_layout_scaled),layouts[1])?;
            if let Some([malloc,free])=allocators {
                patch(core::ptr::addr_of!(recoil_ui_group_malloc),malloc)?;
                patch(core::ptr::addr_of!(recoil_ui_group_free),free)?;
            }
            Ok(code)
        }

        // This straight-line retail layout uses absolute data addresses and
        // indirect virtual calls only. Copy it from the user's verified
        // mapped image at startup, never from bundled executable bytes.
        // The original remains intact for an unsupported or failed group.
        fn weapon_layout_insets(scale:u32,code:&mut [u8])->Result<(),String>{
            if !(101..=300).contains(&scale) || code.len()!=0x10c{return Err("weapon layout bounds".into());}
            let sites:[(usize,&[u8],i32);5]=[
                (0x86,&[0x83,0xc7,0x03],3),
                (0x8d,&[0x8d,0x42,0xfe],-2),
                (0x90,&[0x8d,0x51,0x0c],12),
                (0xed,&[0x8d,0x44,0x05,0xff],-1),
                (0xfc,&[0x8d,0x44,0x03,0xff],-1),
            ];
            for (off,expected,_) in sites{
                if code.get(off..off+expected.len())!=Some(expected){return Err("weapon layout inset signature mismatch".into());}
            }
            for (off,expected,pixels) in sites{
                let mag=(pixels.unsigned_abs()*scale+50)/100;
                let value=if pixels<0{-(mag as i32)}else{mag as i32};
                code[off+expected.len()-1]=value as i8 as u8;
            }
            Ok(())
        }
        fn map_scaled_weapon_layout(&mut self,scale:u32)->Result<u32,String>{
            let site=0x00414070u32;
            let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("weapon layout image missing")?;
            let off=(site-base) as usize;
            if off+0x10c>*len || off%4096+0x10c>4096 || pages[off/4096]!=5{
                return Err("weapon layout image bounds".into());
            }
            let mut code=unsafe{std::slice::from_raw_parts(site as *const u8,0x10c)}.to_vec();
            // Full routine fingerprint in addition to the bootstrap's
            // SHA-256 gate: reject any unverified relocation/control flow.
            let hash=code.iter().fold(0xcbf29ce484222325u64,|h,&b|(h^u64::from(b)).wrapping_mul(0x100000001b3));
            if hash!=0xd8e26c5a7b13b755{return Err("weapon layout fingerprint mismatch".into());}
            Self::weapon_layout_insets(scale,&mut code)?;
            self.map_thunks(&code)
        }
        pub(crate) fn install_ui_group_scale(&mut self,scale:u32)->Result<(),String>{
            if scale==100{return Ok(());}
            // Initializers have already loaded all owned states and offsets.
            // The original layout routines consume those dimensions and
            // position the objects before any rendering or hit testing.
            let sites=[(0x0040f0c4u32,[0xe8,0x67,0,0,0],3,0xd8,0x0040f130),
                       (0x00413f4du32,[0xe8,0x1e,0x01,0,0],7,0x388,0x00414070)];
            for (site,expected,_,_,_) in sites {
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("UI group image missing")?;
                let off=(site-base) as usize;
                if off+5>*len || off%4096>4091 || pages[off/4096]!=5 ||
                    unsafe{std::slice::from_raw_parts(site as *const u8,5)}!=expected.as_slice(){
                    return Err(format!("UI group call signature mismatch at {site:#x}"));
                }
            }
            let scaled_weapon=self.map_scaled_weapon_layout(scale)?;
            let mut thunks=Vec::with_capacity(sites.len());
            for (_,_,count,anchor,layout) in sites {
                let scaled=if count==7{scaled_weapon}else{layout};
                thunks.push(self.map_thunks(&Self::ui_group_code(scale,count,anchor,[layout,scaled],None)?)?);
            }
            let pages=[0x0040f000u32,0x00413000u32];
            for (i,page) in pages.into_iter().enumerate(){
                if unsafe{mprotect(page as *mut c_void,4096,3)}!=0{
                    for prior in &pages[..i]{
                        if unsafe{mprotect(*prior as *mut c_void,4096,5)}!=0{std::process::abort();}
                    }
                    return Err("UI group code protection failed".into());
                }
            }
            for ((site,_,_,_,_),thunk) in sites.into_iter().zip(thunks) {
                let mut patch=[0xe8,0,0,0,0];
                patch[1..].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,5);}
            }
            for page in pages{
                if unsafe{mprotect(page as *mut c_void,4096,5)}!=0{std::process::abort();}
            }
            Ok(())
        }

        fn nanite_code(scale:u32,resize:u32,overrides:Option<[u32;2]>)->Result<Vec<u8>,String>{
            unsafe extern "C" {
                static recoil_nanite_start:u8;static recoil_nanite_end:u8;
                static recoil_nanite_init:u8;static recoil_nanite_delta:u8;
                static recoil_nanite_scale:u8;static recoil_nanite_resize:u8;
            }
            if !(101..=300).contains(&scale)||resize==0{return Err("nanite parameters".into());}
            let start=core::ptr::addr_of!(recoil_nanite_start) as usize;
            let end=core::ptr::addr_of!(recoil_nanite_end) as usize;
            let len=end.checked_sub(start).ok_or("nanite thunk bounds")?;
            if len==0||len>4096{return Err("nanite thunk size".into());}
            let mut code=unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec();
            let [init,delta]=overrides.unwrap_or([0x0040f2e0,0x004e61f0]);
            if init==0||delta==0{return Err("nanite targets".into());}
            for (symbol,value) in [(core::ptr::addr_of!(recoil_nanite_init),init),
                (core::ptr::addr_of!(recoil_nanite_delta),delta),
                (core::ptr::addr_of!(recoil_nanite_scale),scale),
                (core::ptr::addr_of!(recoil_nanite_resize),resize)] {
                let offset=(symbol as usize).checked_sub(start).ok_or("nanite operand")?;
                code.get_mut(offset..offset.checked_add(4).ok_or("nanite operand overflow")?)
                    .ok_or("nanite operand bounds")?.copy_from_slice(&value.to_le_bytes());
            }
            Ok(code)
        }
        pub(crate) fn install_nanite_ui_scale(&mut self,scale:u32)->Result<(),String>{
            if scale==100{return Ok(());}
            let site=0x00410331u32;
            let expected=[0xe8,0xaa,0xef,0xff,0xff];
            let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("nanite image missing")?;
            let off=(site-base) as usize;
            if off+5>*len||off%4096>4091||pages[off/4096]!=5||
                unsafe{std::slice::from_raw_parts(site as *const u8,5)}!=expected.as_slice(){
                return Err("nanite call signature mismatch".into());
            }
            let identity=self.map_thunks(&[0x89,0xc8,0xc3])?;
            let resize=self.map_thunks(&Self::font_atlas_code(scale,true,Some([identity,0x004cc5dc,0x004cc5b4]))?)?;
            let thunk=self.map_thunks(&Self::nanite_code(scale,resize,None)?)?;
            let mut patch=[0xe8,0,0,0,0];
            patch[1..].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
            let page=(site&!4095) as *mut c_void;
            if unsafe{mprotect(page,4096,3)}!=0{return Err("nanite code protection failed".into());}
            unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,5);}
            if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            Ok(())
        }

        fn menu_anim_code(scale:u32,width:u32,height:u32,scratch:u32,draw:u32)->Result<(Vec<u8>,u32),String>{
            unsafe extern "C" {
                static recoil_menu_anim_start:u8;static recoil_menu_anim_end:u8;static recoil_menu_anim_bounds:u8;
                static recoil_menu_anim_scale:u8;static recoil_menu_anim_width:u8;static recoil_menu_anim_height:u8;
                static recoil_menu_anim_scratch:u8;static recoil_menu_anim_draw:u8;
            }
            if !(101..=300).contains(&scale)||width==0||height==0||scratch==0||draw==0{return Err("menu animation parameters".into());}
            let start=core::ptr::addr_of!(recoil_menu_anim_start) as usize;
            let end=core::ptr::addr_of!(recoil_menu_anim_end) as usize;
            let len=end.checked_sub(start).ok_or("menu animation thunk bounds")?;
            let bounds=(core::ptr::addr_of!(recoil_menu_anim_bounds) as usize).checked_sub(start).ok_or("menu animation bounds entry")?;
            if len==0||len>4096||bounds>=len{return Err("menu animation thunk size".into());}
            let mut code=unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec();
            for (symbol,value) in [(core::ptr::addr_of!(recoil_menu_anim_scale),scale),
                (core::ptr::addr_of!(recoil_menu_anim_width),width),(core::ptr::addr_of!(recoil_menu_anim_height),height),
                (core::ptr::addr_of!(recoil_menu_anim_scratch),scratch),(core::ptr::addr_of!(recoil_menu_anim_draw),draw)]{
                let off=(symbol as usize).checked_sub(start).ok_or("menu animation operand")?;
                code.get_mut(off..off.checked_add(4).ok_or("menu animation operand overflow")?)
                    .ok_or("menu animation operand bounds")?.copy_from_slice(&value.to_le_bytes());
            }
            Ok((code,bounds as u32))
        }
        pub(crate) fn install_menu_animation_scale(&mut self,scale:u32,width:u32,height:u32)->Result<(),String>{
            if scale==100{return Ok(());}
            let draw_site=0x004bfeadu32;
            let bounds_site=0x004bff94u32;
            // 4bfead calls the shared image draw; 4bff94 passes the local
            // RECT to the virtual bounds setter. Both must be installed.
            for (site,expected) in [(draw_site,&[0xe8,0x4e,0xf6,0xfc,0xff][..]),
                (bounds_site,&[0x8d,0x44,0x24,0x0c,0x50,0x8b,0xce,0xff,0x52,0x1c][..])]{
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("menu animation image missing")?;
                let off=(site-base) as usize;
                if off+expected.len()>*len||off%4096+expected.len()>4096||pages[off/4096]!=5||
                    unsafe{std::slice::from_raw_parts(site as *const u8,expected.len())}!=expected{
                    return Err("menu animation signature mismatch".into());
                }
            }
            // The raster routine only accepts dimensions <=2048. One shared
            // scratch buffer serves the synchronous custom-screen draw path.
            let len=((width.min(2048) as usize)*(height.min(2048) as usize)*2+4095)&!4095;
            if len==0{return Err("empty menu animation scratch".into());}
            let p=unsafe{mmap(std::ptr::null_mut(),len,3,0x22,-1,0)};
            if p as usize==usize::MAX{eprintln!("NATIVE_MENU_ANIMATION_SCALE unavailable: scratch allocation failed");return Ok(());}
            let scratch=p as u32;
            if scratch==0||scratch.checked_add(len as u32).is_none(){
                unsafe{munmap(p,len);}eprintln!("NATIVE_MENU_ANIMATION_SCALE unavailable: scratch address");return Ok(());
            }
            self.images.insert(scratch,(len,vec![3;len/4096]));
            let (code,bounds)=Self::menu_anim_code(scale,width,height,scratch,0x0048f500)?;
            let thunk=self.map_thunks(&code)?;
            // Both callsites lie in the same verified executable page.
            let page=(draw_site&!4095) as *mut c_void;
            let mut draw_patch=[0xe8,0,0,0,0];
            draw_patch[1..].copy_from_slice(&thunk.wrapping_sub(draw_site+5).to_le_bytes());
            let mut bounds_patch=[0x8d,0x44,0x24,0x0c,0x50,0xe8,0,0,0,0];
            bounds_patch[6..].copy_from_slice(&thunk.wrapping_add(bounds).wrapping_sub(bounds_site+10).to_le_bytes());
            if unsafe{mprotect(page,4096,3)}!=0{return Err("menu animation code protection failed".into());}
            unsafe{std::ptr::copy_nonoverlapping(draw_patch.as_ptr(),draw_site as *mut u8,5);
                std::ptr::copy_nonoverlapping(bounds_patch.as_ptr(),bounds_site as *mut u8,10);}
            if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            Ok(())
        }


        fn menu_canvas_fits(scale:u32,width:u32,height:u32)->bool{
            (101..=300).contains(&scale) && width<=8192 && height<=8192 &&
                u64::from(width)*100>=640*u64::from(scale) &&
                u64::from(height)*100>=480*u64::from(scale)
        }

        fn menu_layout_code(scale:u32,width:u32,height:u32)->Result<Vec<u8>,String>{
            unsafe extern "C" {
                static recoil_menu_layout_start:u8;static recoil_menu_layout_end:u8;
                static recoil_menu_layout_scale:u8;static recoil_menu_layout_center_sub:u8;
                static recoil_menu_layout_center_add:u8;
            }
            let start=core::ptr::addr_of!(recoil_menu_layout_start) as usize;
            let end=core::ptr::addr_of!(recoil_menu_layout_end) as usize;
            let len=end.checked_sub(start).ok_or("menu layout thunk bounds")?;
            if len==0||len>4096{return Err("menu layout thunk size".into());}
            let mut code=unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec();
            let scale=if Self::menu_canvas_fits(scale,width,height){scale}else{100};
            for (symbol,value) in [(core::ptr::addr_of!(recoil_menu_layout_scale),scale),
                (core::ptr::addr_of!(recoil_menu_layout_center_sub),height/2),
                (core::ptr::addr_of!(recoil_menu_layout_center_add),height/2)]{
                let off=(symbol as usize).checked_sub(start).ok_or("menu layout operand")?;
                code.get_mut(off..off+4).ok_or("menu layout operand bounds")?.copy_from_slice(&value.to_le_bytes());
            }
            Ok(code)
        }

        pub(crate) fn install_menu_layout_positions(&mut self,scale:u32,width:u32,height:u32)->Result<(),String>{
            if !Self::menu_canvas_fits(scale,width,height){return Ok(());}
            unsafe extern "C" {
                static recoil_menu_position_start:u8;static recoil_menu_position_end:u8;
                static recoil_menu_position_layout:u8;
            }
            // The y argument is already pushed at these three sites;
            // retain the original x calculation and push before CALL.
            let sites:[(u32,&[u8],&[u8]);3]=[
                (0x004b9d08,&[0x8b,0xce,0x50,0xff,0x52,0x0c],&[0x50]),
                (0x004b9e14,&[0x03,0xc1,0x8b,0xce,0x50,0xff,0x52,0x0c],&[0x03,0xc1,0x50]),
                (0x004ba17a,&[0x51,0x8b,0xce,0xff,0x52,0x0c],&[0x51]),
            ];
            for (site,expected,_) in sites{
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("menu layout image missing")?;
                let off=(site-base) as usize;
                if off+expected.len()>*len||off%4096+expected.len()>4096||pages[off/4096]!=5||
                    unsafe{std::slice::from_raw_parts(site as *const u8,expected.len())}!=expected{
                    return Err("menu layout signature mismatch".into());
                }
            }
            let layout=self.map_thunks(&Self::menu_layout_code(scale,width,height)?)?;
            let start=core::ptr::addr_of!(recoil_menu_position_start) as usize;
            let end=core::ptr::addr_of!(recoil_menu_position_end) as usize;
            let len=end.checked_sub(start).ok_or("menu position thunk bounds")?;
            if len==0||len>4096{return Err("menu position thunk size".into());}
            let mut code=unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec();
            let off=(core::ptr::addr_of!(recoil_menu_position_layout) as usize).checked_sub(start).ok_or("menu position operand")?;
            code.get_mut(off..off+4).ok_or("menu position operand bounds")?.copy_from_slice(&layout.to_le_bytes());
            let thunk=self.map_thunks(&code)?;
            let pages=[0x004b9000u32,0x004ba000u32];
            for (i,page) in pages.into_iter().enumerate(){
                if unsafe{mprotect(page as *mut c_void,4096,3)}!=0{
                    for p in &pages[..i]{if unsafe{mprotect(*p as *mut c_void,4096,5)}!=0{std::process::abort();}}
                    return Err("menu position protection failed".into());
                }
            }
            for (site,expected,prefix) in sites{
                let mut patch=prefix.to_vec();
                patch.push(0xe8);
                patch.extend_from_slice(&thunk.wrapping_sub(site+expected.len() as u32).to_le_bytes());
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,patch.len());}
            }
            for page in pages{if unsafe{mprotect(page as *mut c_void,4096,5)}!=0{std::process::abort();}}
            self.install_text_only_layout(scale,width,height)
        }

        fn menu_button_code(scale:u32,width:u32,height:u32,group:u32,layout:u32)->Result<Vec<u8>,String>{
            unsafe extern "C" {
                static recoil_menu_button_start:u8;static recoil_menu_button_end:u8;
                static recoil_menu_button_scale:u8;static recoil_menu_button_width:u8;
                static recoil_menu_button_height:u8;static recoil_menu_button_group:u8;static recoil_menu_button_layout:u8;
                static recoil_menu_preview_layout:u8;static recoil_menu_preview_width:u8;static recoil_menu_preview_height:u8;
            }
            if !(101..=300).contains(&scale)||width==0||height==0||group==0{return Err("menu button parameters".into());}
            let start=core::ptr::addr_of!(recoil_menu_button_start) as usize;
            let end=core::ptr::addr_of!(recoil_menu_button_end) as usize;
            let len=end.checked_sub(start).ok_or("menu button thunk bounds")?;
            if len==0||len>4096{return Err("menu button thunk size".into());}
            let mut code=unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec();
            for (symbol,value) in [(core::ptr::addr_of!(recoil_menu_button_scale),scale),
                (core::ptr::addr_of!(recoil_menu_button_width),width),
                (core::ptr::addr_of!(recoil_menu_button_height),height),
                (core::ptr::addr_of!(recoil_menu_button_group),group),
                (core::ptr::addr_of!(recoil_menu_button_layout),layout),
                (core::ptr::addr_of!(recoil_menu_preview_layout),layout),(core::ptr::addr_of!(recoil_menu_preview_width),width),
                (core::ptr::addr_of!(recoil_menu_preview_height),height)]{
                let off=(symbol as usize).checked_sub(start).ok_or("menu button operand")?;
                code.get_mut(off..off.checked_add(4).ok_or("menu button operand overflow")?).ok_or("menu button operand bounds")?.copy_from_slice(&value.to_le_bytes());
            }
            Ok(code)
        }
        // RADIO groups construct each child through a separate virtual binder
        // rather than the top-level postbind callback. Replay both original
        // arguments, run the same owned-image transaction, and reproduce
        // the original load of [esi] before the parent sets selection data.
        fn menu_radio_child_code(button:u32)->Vec<u8>{
            let mut code=vec![0xff,0x74,0x24,0x08,0xff,0x74,0x24,0x08,
                0xff,0x52,0x7c,0x8b,0x0e,0xb8];
            code.extend_from_slice(&button.to_le_bytes());
            code.extend_from_slice(&[0xff,0xd0,0x8b,0x06,0xc2,0x08,0x00]);
            code
        }
        pub(crate) fn install_menu_button_scale(&mut self,scale:u32,width:u32,height:u32)->Result<(),String>{
            if scale==100{return Ok(());}
            let sites=[(0x004ba0a6u32,&[0xff,0x90,0x80,0,0,0][..]),
                (0x004b8c9cu32,&[0xff,0x52,0x7c,0x8b,0x06][..])];
            for (site,expected) in sites{
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("menu button image missing")?;
                let off=(site-base) as usize;
                if off+expected.len()>*len||off%4096+expected.len()>4096||pages[off/4096]!=5||
                    unsafe{std::slice::from_raw_parts(site as *const u8,expected.len())}!=expected{
                    return Err("menu button/radio postbind signature mismatch".into());
                }
            }
            let group=self.map_thunks(&Self::ui_group_code(scale,21,0,[0,0],None)?)?;
            let layout=self.map_thunks(&Self::menu_layout_code(scale,width,height)?)?;
            let thunk=self.map_thunks(&Self::menu_button_code(scale,width,height,group,layout)?)?;
            let radio=self.map_thunks(&Self::menu_radio_child_code(thunk))?;
            let pages=sites.map(|(site,_)|(site&!4095) as *mut c_void);
            for (i,page) in pages.into_iter().enumerate(){
                if unsafe{mprotect(page,4096,3)}!=0{
                    for p in &pages[..i]{if unsafe{mprotect(*p,4096,5)}!=0{std::process::abort();}}
                    return Err("menu button/radio code protection failed".into());
                }
            }
            for ((site,expected),target) in sites.into_iter().zip([thunk,radio]){
                let mut patch=[0xe8,0,0,0,0,0x90];
                patch[1..5].copy_from_slice(&target.wrapping_sub(site+5).to_le_bytes());
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,expected.len());}
            }
            for page in pages{if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}}
            Ok(())
        }

        fn menu_list_code(scale:u32,width:u32,height:u32,group:u32,layout:u32)->Result<Vec<u8>,String>{
            unsafe extern "C"{
                static recoil_menu_list_start:u8;static recoil_menu_list_end:u8;
                static recoil_menu_list_layout:u8;static recoil_menu_list_scale:u8;
                static recoil_menu_list_width:u8;static recoil_menu_list_height:u8;
                static recoil_menu_list_art_width:u8;static recoil_menu_list_art_height:u8;
                static recoil_menu_list_group:u8;
            }
            if !Self::menu_canvas_fits(scale,width,height)||group==0||layout==0{return Err("menu list parameters".into());}
            let start=core::ptr::addr_of!(recoil_menu_list_start) as usize;
            let len=(core::ptr::addr_of!(recoil_menu_list_end) as usize).checked_sub(start).ok_or("menu list bounds")?;
            if len==0||len>4096{return Err("menu list length".into());}
            let mut code=unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec();
            for (symbol,value) in [(core::ptr::addr_of!(recoil_menu_list_layout),layout),
                (core::ptr::addr_of!(recoil_menu_list_scale),scale),(core::ptr::addr_of!(recoil_menu_list_width),width),
                (core::ptr::addr_of!(recoil_menu_list_height),height),(core::ptr::addr_of!(recoil_menu_list_art_width),width),
                (core::ptr::addr_of!(recoil_menu_list_art_height),height),(core::ptr::addr_of!(recoil_menu_list_group),group)]{
                let off=(symbol as usize).checked_sub(start).ok_or("menu list operand")?;
                code.get_mut(off..off+4).ok_or("menu list operand bounds")?.copy_from_slice(&value.to_le_bytes());
            }
            Ok(code)
        }
        pub(crate) fn install_menu_list_scale(&mut self,scale:u32,width:u32,height:u32)->Result<(),String>{
            if !Self::menu_canvas_fits(scale,width,height){return Ok(());}
            let site=0x004b8f54u32;
            let expected=[0xe8,0x87,0x01,0x00,0x00];
            let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("menu list image missing")?;
            let off=(site-base) as usize;
            if off+5>*len||off%4096>4091||pages[off/4096]!=5||
                unsafe{std::slice::from_raw_parts(site as *const u8,5)}!=expected.as_slice(){
                return Err("menu list allocator signature mismatch".into());
            }
            let group=self.map_thunks(&Self::ui_group_code(scale,3,0,[0,0],None)?)?;
            let layout=self.map_thunks(&Self::menu_layout_code(scale,width,height)?)?;
            let prepare=self.map_thunks(&Self::menu_list_code(scale,width,height,group,layout)?)?;
            // Keep the original allocator's stack arguments and return address.
            // Only the verified seven-row, two-above configuration is supported.
            let mut wrapper=vec![0x83,0x7c,0x24,0x04,0x07,0x75,0x13,0x83,0x7c,0x24,0x08,0x02,0x75,0x0c,
                0x51,0xb8];
            wrapper.extend_from_slice(&prepare.to_le_bytes());
            wrapper.extend_from_slice(&[0xff,0xd0,0x59,0x90,0x90,0x90,0xb8,0xe0,0x90,0x4b,0x00,0xff,0xe0]);
            let thunk=self.map_thunks(&wrapper)?;
            let mut patch=[0xe8,0,0,0,0];patch[1..5].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
            let page=(site&!4095) as *mut c_void;
            if unsafe{mprotect(page,4096,3)}!=0{return Err("menu list protection failed".into());}
            unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,5);}
            if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            Ok(())
        }

        fn text_button_code()->Result<(Vec<u8>,[u32;2]),String>{
            unsafe extern "C" {
                static recoil_text_button_start:u8;static recoil_text_button_end:u8;
                static recoil_text_button_getter:u8;static recoil_text_button_binder:u8;
            }
            let start=core::ptr::addr_of!(recoil_text_button_start) as usize;
            let end=core::ptr::addr_of!(recoil_text_button_end) as usize;
            let len=end.checked_sub(start).ok_or("text button thunk bounds")?;
            if len==0||len>4096{return Err("text button thunk size".into());}
            let mut offsets=[0;2];
            for (i,symbol) in [core::ptr::addr_of!(recoil_text_button_getter),core::ptr::addr_of!(recoil_text_button_binder)].into_iter().enumerate(){
                let off=(symbol as usize).checked_sub(start).ok_or("text button entry")?;
                if off>=len{return Err("text button entry bounds".into());}
                offsets[i]=off as u32;
            }
            Ok((unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec(),offsets))
        }

        pub(crate) fn install_text_button_bounds(&mut self,scale:u32)->Result<(),String>{
            if scale==100{return Ok(());}
            let sites=[(0x004b539fu32,[0x8b,0x8f,0x10,0x01,0,0]),
                (0x004b890eu32,[0x8b,0x86,0x10,0x01,0,0])];
            for (site,expected) in sites{
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("text button image missing")?;
                let off=(site-base) as usize;
                if off+6>*len||off%4096>4090||pages[off/4096]!=5||
                    unsafe{std::slice::from_raw_parts(site as *const u8,6)}!=expected.as_slice(){
                    return Err("text button bounds signature mismatch".into());
                }
            }
            let (code,offsets)=Self::text_button_code()?;
            let thunk=self.map_thunks(&code)?;
            let pages=sites.map(|(site,_)|(site&!4095) as *mut c_void);
            for (i,page) in pages.into_iter().enumerate(){
                if unsafe{mprotect(page,4096,3)}!=0{
                    for p in &pages[..i]{if unsafe{mprotect(*p,4096,5)}!=0{std::process::abort();}}
                    return Err("text button code protection failed".into());
                }
            }
            for (i,(site,_)) in sites.into_iter().enumerate(){
                let mut patch=[0xe9,0,0,0,0,0x90];
                patch[1..5].copy_from_slice(&thunk.wrapping_add(offsets[i]).wrapping_sub(site+5).to_le_bytes());
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,6);}
            }
            for page in pages{if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}}
            Ok(())
        }

        fn menu_wrap_code(scale:u32,width:u32,height:u32)->Result<Vec<u8>,String>{
            unsafe extern "C" {static recoil_menu_wrap_start:u8;static recoil_menu_wrap_end:u8;
                static recoil_menu_wrap_scale:u8;static recoil_menu_wrap_width:u8;static recoil_menu_wrap_height:u8;}
            let start=core::ptr::addr_of!(recoil_menu_wrap_start) as usize;
            let len=(core::ptr::addr_of!(recoil_menu_wrap_end) as usize).checked_sub(start).ok_or("menu wrap bounds")?;
            if len==0||len>4096{return Err("menu wrap size".into());}
            let mut code=unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec();
            for (sym,v) in [(core::ptr::addr_of!(recoil_menu_wrap_scale),scale),
                (core::ptr::addr_of!(recoil_menu_wrap_width),width),(core::ptr::addr_of!(recoil_menu_wrap_height),height)]{
                let off=(sym as usize).checked_sub(start).ok_or("menu wrap operand")?;
                code.get_mut(off..off+4).ok_or("menu wrap operand bounds")?.copy_from_slice(&v.to_le_bytes());
            }
            Ok(code)
        }
        fn locator_code(scale:u32,draw:u32)->Result<(Vec<u8>,[u32;2]),String>{
            unsafe extern "C" {static recoil_locator_start:u8;static recoil_locator_end:u8;
                static recoil_locator_bounds:u8;static recoil_locator_hit:u8;
                static recoil_locator_scale:u8;static recoil_locator_draw:u8;}
            let start=core::ptr::addr_of!(recoil_locator_start) as usize;
            let len=(core::ptr::addr_of!(recoil_locator_end) as usize).checked_sub(start).ok_or("locator bounds")?;
            if len==0||len>4096||!(101..=300).contains(&scale)||draw==0{return Err("locator parameters".into());}
            let mut code=unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec();
            let mut entries=[0;2];
            for (i,sym) in [core::ptr::addr_of!(recoil_locator_bounds),core::ptr::addr_of!(recoil_locator_hit)].into_iter().enumerate(){
                let off=(sym as usize).checked_sub(start).ok_or("locator entry")?;
                if off>=len{return Err("locator entry bounds".into());}entries[i]=off as u32;
            }
            for (sym,v) in [(core::ptr::addr_of!(recoil_locator_scale),scale),(core::ptr::addr_of!(recoil_locator_draw),draw)]{
                let off=(sym as usize).checked_sub(start).ok_or("locator operand")?;
                code.get_mut(off..off+4).ok_or("locator operand bounds")?.copy_from_slice(&v.to_le_bytes());
            }
            Ok((code,entries))
        }
        pub(crate) fn install_menu_briefing_geometry(&mut self,scale:u32,width:u32,height:u32)->Result<(),String>{
            if !Self::menu_canvas_fits(scale,width,height){return Ok(());}
            let sites:[(u32,&[u8]);4]=[
                (0x004ba1ad,&[0x8d,0x44,0x24,0x10,0x50,0xff,0x52,0x6c]),
                (0x00403c80,&[0xe9,0x3b,0x88,0x0b,0]),
                (0x00403cc0,&[0x8b,0x16,0x57,0x8b,0x7e,0x34]),
                (0x00404e6a,&[0xe8,0x71,0x76,0x0b,0]),
            ];
            for (site,expected) in sites{
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("briefing geometry image missing")?;
                let off=(site-base) as usize;
                if off+expected.len()>*len||off%4096+expected.len()>4096||pages[off/4096]!=5||
                    unsafe{std::slice::from_raw_parts(site as *const u8,expected.len())}!=expected{
                    return Err("briefing geometry signature mismatch".into());
                }
            }
            // Replace PUSH rect + virtual CALL using the already computed
            // caller-local pointer. The wrapper consumes the same argument.
            // The eight-byte site is too short for LEA+PUSH+CALL, so call
            // an adapter that reconstructs the pointer from the old frame.
            let wrap=self.map_thunks(&Self::menu_wrap_code(scale,width,height)?)?;
            let mut adapter=vec![0x8d,0x44,0x24,0x14,0x87,0x04,0x24,0x50,0xb8];
            // Entry stack: return, caller locals. XCHG places rect in the
            // argument slot; PUSH restores the original return on top.
            adapter.extend_from_slice(&wrap.to_le_bytes());adapter.extend_from_slice(&[0xff,0xe0]);
            let wrap_entry=self.map_thunks(&adapter)?;
            let (code,entries)=Self::locator_code(scale,0x004bc4c0)?;
            let locator=self.map_thunks(&code)?;
            let pages=[0x004ba000u32,0x00403000,0x00404000];
            for (i,page) in pages.into_iter().enumerate(){
                if unsafe{mprotect(page as *mut c_void,4096,3)}!=0{
                    for p in &pages[..i]{if unsafe{mprotect(*p as *mut c_void,4096,5)}!=0{std::process::abort();}}
                    return Err("briefing geometry protection failed".into());
                }
            }
            for (i,((site,expected),target)) in sites.into_iter().zip([wrap_entry,locator,locator.wrapping_add(entries[0]),locator.wrapping_add(entries[1])]).enumerate(){
                let mut patch=vec![0x90;expected.len()];patch[0]=if i==0||i==3{0xe8}else{0xe9};
                patch[1..5].copy_from_slice(&target.wrapping_sub(site+5).to_le_bytes());
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,patch.len());}
            }
            for page in pages{if unsafe{mprotect(page as *mut c_void,4096,5)}!=0{std::process::abort();}}
            Ok(())
        }

        fn brief_picture_code(scale:u32,width:u32,height:u32,scratch:u32,draw:u32)->Result<(Vec<u8>,u32),String>{
            unsafe extern "C" {static recoil_brief_picture_start:u8;static recoil_brief_picture_end:u8;
                static recoil_brief_picture_bounds:u8;static recoil_brief_picture_scale:u8;
                static recoil_brief_picture_width:u8;static recoil_brief_picture_height:u8;
                static recoil_brief_picture_scratch:u8;static recoil_brief_picture_draw:u8;}
            let start=core::ptr::addr_of!(recoil_brief_picture_start) as usize;
            let len=(core::ptr::addr_of!(recoil_brief_picture_end) as usize).checked_sub(start).ok_or("brief picture bounds")?;
            let entry=(core::ptr::addr_of!(recoil_brief_picture_bounds) as usize).checked_sub(start).ok_or("brief picture entry")?;
            if len==0||len>4096||entry>=len||!(101..=300).contains(&scale)||scratch==0||draw==0{return Err("brief picture parameters".into());}
            let mut code=unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec();
            for (sym,v) in [(core::ptr::addr_of!(recoil_brief_picture_scale),scale),
                (core::ptr::addr_of!(recoil_brief_picture_width),width),(core::ptr::addr_of!(recoil_brief_picture_height),height),
                (core::ptr::addr_of!(recoil_brief_picture_scratch),scratch),(core::ptr::addr_of!(recoil_brief_picture_draw),draw)]{
                let off=(sym as usize).checked_sub(start).ok_or("brief picture operand")?;
                code.get_mut(off..off+4).ok_or("brief picture operand bounds")?.copy_from_slice(&v.to_le_bytes());
            }
            Ok((code,entry as u32))
        }
        pub(crate) fn install_brief_picture_scale(&mut self,scale:u32,width:u32,height:u32)->Result<(),String>{
            if !Self::menu_canvas_fits(scale,width,height){return Ok(());}
            let sites:[(u32,&[u8]);2]=[(0x004038a0,&[0x83,0xec,0x10,0x56,0x8b,0xf1]),
                (0x00404977,&[0x8b,0x4e,0x08,0x8b,0x11,0xff,0x52,0x74])];
            for (site,expected) in sites{
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("brief picture image missing")?;
                let off=(site-base) as usize;
                if off+expected.len()>*len||off%4096+expected.len()>4096||pages[off/4096]!=5||
                    unsafe{std::slice::from_raw_parts(site as *const u8,expected.len())}!=expected{
                    return Err("brief picture signature mismatch".into());
                }
            }
            let len=((width.min(2048) as usize)*(height.min(2048) as usize)*2+4095)&!4095;
            let p=unsafe{mmap(std::ptr::null_mut(),len,3,0x22,-1,0)};
            if p as usize==usize::MAX{eprintln!("NATIVE_BRIEF_PICTURE_SCALE unavailable: scratch allocation failed");return Ok(());}
            let scratch=p as u32;
            if scratch==0||scratch.checked_add(len as u32).is_none(){unsafe{munmap(p,len);}return Ok(());}
            self.images.insert(scratch,(len,vec![3;len/4096]));
            // Preserve the exact retail prologue, then resume at its first
            // call. No copied relative instruction or bundled image.
            let original=self.map_thunks(&[0x83,0xec,0x10,0x56,0x8b,0xf1,0x68,0xa6,0x38,0x40,0,0xc3])?;
            let (code,bounds)=Self::brief_picture_code(scale,width,height,scratch,original)?;
            let thunk=self.map_thunks(&code)?;
            let pages=[0x00403000u32,0x00404000];
            for (i,page) in pages.into_iter().enumerate(){
                if unsafe{mprotect(page as *mut c_void,4096,3)}!=0{
                    for p in &pages[..i]{if unsafe{mprotect(*p as *mut c_void,4096,5)}!=0{std::process::abort();}}
                    return Err("brief picture protection failed".into());
                }
            }
            let mut draw_patch=[0xe9,0,0,0,0,0x90];
            draw_patch[1..5].copy_from_slice(&thunk.wrapping_sub(sites[0].0+5).to_le_bytes());
            let mut bounds_patch=[0x8b,0x4e,0x08,0xe8,0,0,0,0];
            bounds_patch[4..8].copy_from_slice(&thunk.wrapping_add(bounds).wrapping_sub(sites[1].0+8).to_le_bytes());
            unsafe{
                std::ptr::copy_nonoverlapping(draw_patch.as_ptr(),sites[0].0 as *mut u8,6);
                std::ptr::copy_nonoverlapping(bounds_patch.as_ptr(),sites[1].0 as *mut u8,8);
            }
            for page in pages{if unsafe{mprotect(page as *mut c_void,4096,5)}!=0{std::process::abort();}}
            Ok(())
        }

        fn text_layout_code(width:u32,height:u32,layout:u32)->Result<(Vec<u8>,u32),String>{
            unsafe extern "C" {
                static recoil_text_layout_start:u8;static recoil_text_layout_end:u8;
                static recoil_text_layout_entry:u8;static recoil_text_layout_coords:u8;
                static recoil_text_layout_width:u8;static recoil_text_layout_height:u8;
            }
            if width==0||height==0||layout==0{return Err("text layout parameters".into());}
            let start=core::ptr::addr_of!(recoil_text_layout_start) as usize;
            let end=core::ptr::addr_of!(recoil_text_layout_end) as usize;
            let len=end.checked_sub(start).ok_or("text layout thunk bounds")?;
            let entry=(core::ptr::addr_of!(recoil_text_layout_entry) as usize).checked_sub(start).ok_or("text layout entry")?;
            if len==0||len>4096||entry>=len{return Err("text layout thunk size".into());}
            let mut code=unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec();
            for (symbol,value) in [(core::ptr::addr_of!(recoil_text_layout_coords),layout),
                (core::ptr::addr_of!(recoil_text_layout_width),width),(core::ptr::addr_of!(recoil_text_layout_height),height)]{
                let off=(symbol as usize).checked_sub(start).ok_or("text layout operand")?;
                code.get_mut(off..off+4).ok_or("text layout operand bounds")?.copy_from_slice(&value.to_le_bytes());
            }
            Ok((code,entry as u32))
        }
        fn install_text_only_layout(&mut self,scale:u32,width:u32,height:u32)->Result<(),String>{
            if !Self::menu_canvas_fits(scale,width,height){return Ok(());}
            let site=0x004b6fa1u32;
            let expected=[0x8b,0x4c,0x24,0x34,0x5b,0x5d,0x5f];
            let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("text layout image missing")?;
            let off=(site-base) as usize;
            if off+7>*len||off%4096>4089||pages[off/4096]!=5||
                unsafe{std::slice::from_raw_parts(site as *const u8,7)}!=expected.as_slice(){
                return Err("text layout binder signature mismatch".into());
            }
            let layout=self.map_thunks(&Self::menu_layout_code(scale,width,height)?)?;
            let (code,entry)=Self::text_layout_code(width,height,layout)?;
            let thunk=self.map_thunks(&code)?;
            let mut patch=[0xe9,0,0,0,0,0x90,0x90];
            patch[1..5].copy_from_slice(&thunk.wrapping_add(entry).wrapping_sub(site+5).to_le_bytes());
            let page=(site&!4095) as *mut c_void;
            if unsafe{mprotect(page,4096,3)}!=0{return Err("text layout code protection failed".into());}
            unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,7);}
            if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            Ok(())
        }

        fn menu_image_code(scale:u32,width:u32,height:u32,resize:u32,layout:u32)->Result<Vec<u8>,String>{
            unsafe extern "C" {
                static recoil_menu_image_start:u8;static recoil_menu_image_end:u8;
                static recoil_menu_image_scale:u8;static recoil_menu_image_width:u8;
                static recoil_menu_image_height:u8;static recoil_menu_image_resize:u8;
                static recoil_menu_image_layout:u8;static recoil_menu_image_strip_y:u8;
            }
            if !(101..=300).contains(&scale)||width==0||height==0||resize==0{return Err("menu image parameters".into());}
            let start=core::ptr::addr_of!(recoil_menu_image_start) as usize;
            let end=core::ptr::addr_of!(recoil_menu_image_end) as usize;
            let len=end.checked_sub(start).ok_or("menu image thunk bounds")?;
            if len==0||len>4096{return Err("menu image thunk size".into());}
            let mut code=unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec();
            for (symbol,value) in [(core::ptr::addr_of!(recoil_menu_image_scale),scale),
                (core::ptr::addr_of!(recoil_menu_image_width),width),
                (core::ptr::addr_of!(recoil_menu_image_height),height),
                (core::ptr::addr_of!(recoil_menu_image_resize),resize),
                (core::ptr::addr_of!(recoil_menu_image_layout),layout),
                (core::ptr::addr_of!(recoil_menu_image_strip_y),
                    if Self::menu_canvas_fits(scale,width,height){(height as i32/2-384) as u32}else{0x80000000})]{
                let off=(symbol as usize).checked_sub(start).ok_or("menu image operand")?;
                code.get_mut(off..off.checked_add(4).ok_or("menu image operand overflow")?).ok_or("menu image operand bounds")?.copy_from_slice(&value.to_le_bytes());
            }
            Ok(code)
        }
        pub(crate) fn install_menu_image_scale(&mut self,scale:u32,width:u32,height:u32)->Result<(),String>{
            if scale==100{return Ok(());}
            let site=0x004b9c3cu32;
            let expected=[0x50,0x51,0x8b,0xce,0xff,0x52,0x0c];
            let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("menu image missing")?;
            let off=(site-base) as usize;
            if off+7>*len||off%4096>4089||pages[off/4096]!=5||
                unsafe{std::slice::from_raw_parts(site as *const u8,7)}!=expected.as_slice(){
                return Err("menu image position signature mismatch".into());
            }
            let identity=self.map_thunks(&[0x89,0xc8,0xc3])?;
            let resize=self.map_thunks(&Self::font_atlas_code(scale,true,Some([identity,0x004cc5dc,0x004cc5b4]))?)?;
            let layout=self.map_thunks(&Self::menu_layout_code(scale,width,height)?)?;
            let thunk=self.map_thunks(&Self::menu_image_code(scale,width,height,resize,layout)?)?;
            let mut patch=[0x50,0x51,0xe8,0,0,0,0];
            patch[3..].copy_from_slice(&thunk.wrapping_sub(site+7).to_le_bytes());
            let page=(site&!4095) as *mut c_void;
            if unsafe{mprotect(page,4096,3)}!=0{return Err("menu image code protection failed".into());}
            unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,7);}
            if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            Ok(())
        }

        fn sensor_edges_code(overrides:Option<[u32;3]>)->Result<Vec<u8>,String>{
            unsafe extern "C" {
                static recoil_sensor_edges_start:u8;static recoil_sensor_edges_end:u8;
                static recoil_sensor_edges_mode:u8;static recoil_sensor_edges_original:u8;static recoil_sensor_edges_rect:u8;
            }
            let start=core::ptr::addr_of!(recoil_sensor_edges_start) as usize;
            let end=core::ptr::addr_of!(recoil_sensor_edges_end) as usize;
            let len=end.checked_sub(start).ok_or("sensor edge thunk bounds")?;
            if len==0||len>4096{return Err("sensor edge thunk size".into());}
            let mut code=unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec();
            let values=overrides.unwrap_or([0x00408380,0x00410d10,0x004e6ab0]);
            for (symbol,value) in [core::ptr::addr_of!(recoil_sensor_edges_mode),core::ptr::addr_of!(recoil_sensor_edges_original),core::ptr::addr_of!(recoil_sensor_edges_rect)].into_iter().zip(values){
                if value==0{return Err("sensor edge thunk target".into());}
                let off=(symbol as usize).checked_sub(start).ok_or("sensor edge operand")?;
                code.get_mut(off..off.checked_add(4).ok_or("sensor edge operand overflow")?).ok_or("sensor edge operand bounds")?.copy_from_slice(&value.to_le_bytes());
            }
            Ok(code)
        }
        pub(crate) fn install_sensor_half_edges(&mut self)->Result<(),String>{
            // Both calls to 410d10 use full-resolution x/y/width/height.
            // The second one is the map-bounds rebuild, reached after
            // initial SENSOR setup; leaving it unpatched undoes the fix.
            let sites=[(0x004103ffu32,[0xe8,0x0c,0x09,0,0]),
                       (0x004100a9u32,[0xe8,0x62,0x0c,0,0])];
            for (site,expected) in sites {
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("sensor image missing")?;
                let off=(site-base) as usize;
                if off+5>*len||off%4096>4091||pages[off/4096]!=5||
                    unsafe{std::slice::from_raw_parts(site as *const u8,5)}!=expected.as_slice(){
                    return Err(format!("sensor edge call signature mismatch at {site:#x}"));
                }
            }
            let thunk=self.map_thunks(&Self::sensor_edges_code(None)?)?;
            // The two checked call sites share the same executable page.
            let page=0x00410000usize as *mut c_void;
            if unsafe{mprotect(page,4096,3)}!=0{return Err("sensor edge code protection failed".into());}
            for (site,_) in sites {
                let mut patch=[0xe8,0,0,0,0];
                patch[1..].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,5);}
            }
            if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            Ok(())
        }

        fn sensor_layout_code(scale:u32,width:u32,height:u32,group:u32,edges:u32,binders:[u32;2])->Result<(Vec<u8>,u32),String>{
            unsafe extern "C" {
                static recoil_sensor_layout_start:u8;static recoil_sensor_layout_end:u8;
                static recoil_sensor_objective:u8;static recoil_sensor_layout_scale:u8;
                static recoil_sensor_layout_width:u8;static recoil_sensor_layout_height:u8;
                static recoil_sensor_layout_group:u8;static recoil_sensor_layout_edges:u8;
                static recoil_sensor_layout_bind:u8;static recoil_sensor_objective_scale:u8;
                static recoil_sensor_objective_bind:u8;
                static recoil_sensor_tab_height:u8;static recoil_sensor_tab_width:u8;static recoil_sensor_tab_group:u8;
            }
            if !(101..=300).contains(&scale)||width==0||height==0||group==0||edges==0||binders.contains(&0){return Err("sensor layout parameters".into());}
            let start=core::ptr::addr_of!(recoil_sensor_layout_start) as usize;
            let end=core::ptr::addr_of!(recoil_sensor_layout_end) as usize;
            let len=end.checked_sub(start).ok_or("sensor layout bounds")?;
            let objective=(core::ptr::addr_of!(recoil_sensor_objective) as usize).checked_sub(start).ok_or("sensor objective entry")?;
            if len==0||len>4096||objective>=len{return Err("sensor layout thunk size".into());}
            let mut code=unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec();
            for (symbol,value) in [(core::ptr::addr_of!(recoil_sensor_layout_scale),scale),
                (core::ptr::addr_of!(recoil_sensor_layout_width),width),(core::ptr::addr_of!(recoil_sensor_layout_height),height),
                (core::ptr::addr_of!(recoil_sensor_layout_group),group),(core::ptr::addr_of!(recoil_sensor_layout_edges),edges),
                (core::ptr::addr_of!(recoil_sensor_layout_bind),binders[0]),(core::ptr::addr_of!(recoil_sensor_objective_scale),scale),
                (core::ptr::addr_of!(recoil_sensor_objective_bind),binders[1]),
                (core::ptr::addr_of!(recoil_sensor_tab_height),height),(core::ptr::addr_of!(recoil_sensor_tab_width),width),
                (core::ptr::addr_of!(recoil_sensor_tab_group),group)]{
                let off=(symbol as usize).checked_sub(start).ok_or("sensor layout operand")?;
                code.get_mut(off..off+4).ok_or("sensor layout operand bounds")?.copy_from_slice(&value.to_le_bytes());
            }
            Ok((code,objective as u32))
        }
        pub(crate) fn install_sensor_ui_scale(&mut self,scale:u32,width:u32,height:u32)->Result<(),String>{
            if !Self::menu_canvas_fits(scale,width,height){return Ok(());}
            let sites=[(0x00410465u32,[0xe8,0xa6,0x37,0,0]),(0x00410512u32,[0xe8,0x19,0x38,0,0])];
            for (site,expected) in sites{
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("sensor layout image missing")?;
                let off=(site-base) as usize;
                if off+5>*len||off%4096>4091||pages[off/4096]!=5||
                    unsafe{std::slice::from_raw_parts(site as *const u8,5)}!=expected.as_slice(){
                    return Err("sensor layout signature mismatch".into());
                }
            }
            let group=self.map_thunks(&Self::ui_group_code(scale,4,0,[0,0],None)?)?;
            let edges=self.map_thunks(&Self::sensor_edges_code(None)?)?;
            let (code,objective)=Self::sensor_layout_code(scale,width,height,group,edges,[0x00413c10,0x00413d30])?;
            let thunk=self.map_thunks(&code)?;
            let page=0x00410000usize as *mut c_void;
            if unsafe{mprotect(page,4096,3)}!=0{return Err("sensor layout code protection failed".into());}
            for ((site,_),target) in sites.into_iter().zip([thunk,thunk.wrapping_add(objective)]){
                let mut patch=[0xe8,0,0,0,0];
                patch[1..].copy_from_slice(&target.wrapping_sub(site+5).to_le_bytes());
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,5);}
            }
            if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            Ok(())
        }

        fn objective_layout_code(scale:u32,width:u32,binders:[u32;3])->Result<(Vec<u8>,[u32;5]),String>{
            unsafe extern "C" {
                static recoil_objective_layout_start:u8;
                static recoil_objective_layout_end:u8;
                static recoil_ol_panel:u8;
                static recoil_ol_title:u8;
                static recoil_ol_body:u8;
                static recoil_ol_primitive:u8;
                static recoil_ol_notice:u8;
                static recoil_ol_panel_bind:u8;
                static recoil_ol_title_bind:u8;
                static recoil_ol_body_bind:u8;
                static recoil_ol_primitive_bind:u8;
                static recoil_ol_notice_bind:u8;
                static recoil_ol_panel_0:u8;
                static recoil_ol_panel_1:u8;
                static recoil_ol_panel_2:u8;
                static recoil_ol_panel_3:u8;
                static recoil_ol_title_0:u8;
                static recoil_ol_title_1:u8;
                static recoil_ol_body_0:u8;
                static recoil_ol_body_1:u8;
                static recoil_ol_primitive_0:u8;
                static recoil_ol_primitive_1:u8;
                static recoil_ol_primitive_2:u8;
                static recoil_ol_primitive_3:u8;
                static recoil_ol_notice_0:u8;
                static recoil_ol_notice_1:u8;
                static recoil_ol_sensor_width:u8;
                static recoil_ol_total_width:u8;
                static recoil_ol_target_width:u8;
            }
            if !(101..=300).contains(&scale)||width==0||binders.contains(&0){return Err("objective layout parameters".into());}
            let start=core::ptr::addr_of!(recoil_objective_layout_start) as usize;
            let len=(core::ptr::addr_of!(recoil_objective_layout_end) as usize).checked_sub(start).ok_or("objective layout bounds")?;
            if len==0||len>4096{return Err("objective layout length".into());}
            let mut code=unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec();
            let round=|n:u32|(n*scale+50)/100;
            let entries=[core::ptr::addr_of!(recoil_ol_panel),core::ptr::addr_of!(recoil_ol_title),core::ptr::addr_of!(recoil_ol_body),core::ptr::addr_of!(recoil_ol_primitive),core::ptr::addr_of!(recoil_ol_notice)].map(|v|(v as usize-start) as u32);
            for (symbol,value) in [
                (core::ptr::addr_of!(recoil_ol_panel_bind),binders[0]),
                (core::ptr::addr_of!(recoil_ol_title_bind),binders[1]),
                (core::ptr::addr_of!(recoil_ol_body_bind),binders[1]),
                (core::ptr::addr_of!(recoil_ol_primitive_bind),binders[2]),
                (core::ptr::addr_of!(recoil_ol_notice_bind),binders[1]),
                (core::ptr::addr_of!(recoil_ol_panel_0),round(0)),
                (core::ptr::addr_of!(recoil_ol_panel_1),round(0)),
                (core::ptr::addr_of!(recoil_ol_panel_2),round(386)),
                (core::ptr::addr_of!(recoil_ol_panel_3),round(55)),
                (core::ptr::addr_of!(recoil_ol_title_0),round(3)),
                (core::ptr::addr_of!(recoil_ol_title_1),round(2)),
                (core::ptr::addr_of!(recoil_ol_body_0),round(3)),
                (core::ptr::addr_of!(recoil_ol_body_1),round(17)),
                (core::ptr::addr_of!(recoil_ol_primitive_0),round(5)),
                (core::ptr::addr_of!(recoil_ol_primitive_1),round(6)),
                (core::ptr::addr_of!(recoil_ol_primitive_2),round(11)-1),
                (core::ptr::addr_of!(recoil_ol_primitive_3),round(49)-1),
                (core::ptr::addr_of!(recoil_ol_notice_0),round(3)),
                (core::ptr::addr_of!(recoil_ol_notice_1),480-round(130)),
                (core::ptr::addr_of!(recoil_ol_sensor_width),round(134)),
                (core::ptr::addr_of!(recoil_ol_total_width),round(134)+round(386)),
                (core::ptr::addr_of!(recoil_ol_target_width),width)]{
                let off=(symbol as usize).checked_sub(start).ok_or("objective layout operand")?;
                code.get_mut(off..off+4).ok_or("objective layout operand bounds")?.copy_from_slice(&value.to_le_bytes());
            }
            Ok((code,entries))
        }
        pub(crate) fn install_objective_layout(&mut self,scale:u32,width:u32,height:u32)->Result<(),String>{
            if !Self::menu_canvas_fits(scale,width,height){return Ok(());}
            let sites=[(0x0041054bu32,[0xe8,0xc0,0x35,0,0]),(0x004105a1,[0xe8,0x2a,0x35,0,0]),
                (0x004105d1,[0xe8,0xfa,0x34,0,0]),(0x0041063b,[0xe8,0xd0,0x35,0,0]),(0x00410698,[0xe8,0x33,0x34,0,0])];
            for (site,expected) in sites{
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("objective layout image missing")?;
                let off=(site-base) as usize;
                if off+5>*len||off%4096>4091||pages[off/4096]!=5||
                    unsafe{std::slice::from_raw_parts(site as *const u8,5)}!=expected.as_slice(){
                    return Err("objective layout signature mismatch".into());
                }
            }
            let (code,entries)=Self::objective_layout_code(scale,width,[0x00413b10,0x00413ad0,0x00413c10])?;
            let thunk=self.map_thunks(&code)?;
            let page=0x00410000usize as *mut c_void;
            if unsafe{mprotect(page,4096,3)}!=0{return Err("objective layout code protection failed".into());}
            for ((site,_),entry) in sites.into_iter().zip(entries){
                let mut patch=[0xe8,0,0,0,0];patch[1..].copy_from_slice(&thunk.wrapping_add(entry).wrapping_sub(site+5).to_le_bytes());
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,5);}
            }
            if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            Ok(())
        }

        fn objective_motion_code(scale:u32,original:u32)->Result<Vec<u8>,String>{
            unsafe extern "C" {
                static recoil_objective_motion_start:u8;static recoil_objective_motion_end:u8;
                static recoil_objective_motion_original:u8;static recoil_objective_motion_width:u8;
                static recoil_objective_motion_height:u8;static recoil_objective_motion_left_delta:u8;
                static recoil_objective_motion_right_delta:u8;
            }
            if !(101..=300).contains(&scale)||original==0{return Err("objective motion parameters".into());}
            let start=core::ptr::addr_of!(recoil_objective_motion_start) as usize;
            let len=(core::ptr::addr_of!(recoil_objective_motion_end) as usize).checked_sub(start).ok_or("objective motion bounds")?;
            if len==0||len>4096{return Err("objective motion length".into());}
            let mut code=unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec();
            let r=|n:u32|(n*scale+50)/100;
            for (symbol,value) in [(core::ptr::addr_of!(recoil_objective_motion_original),original),
                (core::ptr::addr_of!(recoil_objective_motion_width),r(11)-r(5)),
                (core::ptr::addr_of!(recoil_objective_motion_height),r(49)-r(6)),
                (core::ptr::addr_of!(recoil_objective_motion_left_delta),r(5)-5),
                (core::ptr::addr_of!(recoil_objective_motion_right_delta),r(12)-12)]{
                let off=(symbol as usize).checked_sub(start).ok_or("objective motion operand")?;
                code.get_mut(off..off+4).ok_or("objective motion operand bounds")?.copy_from_slice(&value.to_le_bytes());
            }
            Ok(code)
        }
        pub(crate) fn install_objective_motion_scale(&mut self,scale:u32,width:u32,height:u32)->Result<(),String>{
            if !Self::menu_canvas_fits(scale,width,height){return Ok(());}
            let site=0x004118b0u32;
            let expected=[0x51,0xa1,0x7c,0x65,0x4e,0];
            let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("objective motion image missing")?;
            let off=(site-base) as usize;
            if off+6>*len||off%4096>4090||pages[off/4096]!=5||
                unsafe{std::slice::from_raw_parts(site as *const u8,6)}!=expected.as_slice(){
                return Err("objective motion signature mismatch".into());
            }
            // The original prefix contains no relative instruction.
            let original=self.map_thunks(&[0x51,0xa1,0x7c,0x65,0x4e,0,0x68,0xb6,0x18,0x41,0,0xc3])?;
            let thunk=self.map_thunks(&Self::objective_motion_code(scale,original)?)?;
            let page=(site&!4095) as *mut c_void;
            if unsafe{mprotect(page,4096,3)}!=0{return Err("objective motion protection failed".into());}
            let mut patch=[0xe9,0,0,0,0,0x90];patch[1..5].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
            unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,6);}
            if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            Ok(())
        }

        fn shield_parent_code(scale:u32,resize:u32,overrides:Option<[u32;2]>)->Result<Vec<u8>,String>{
            unsafe extern "C" {
                static recoil_shield_parent_start:u8; static recoil_shield_parent_end:u8;
                static recoil_shield_parent_scale:u8; static recoil_shield_parent_resize:u8;
                static recoil_shield_parent_bind:u8; static recoil_shield_parent_font:u8;
            }
            if !(101..=300).contains(&scale) || resize==0{return Err("shield parent parameters".into());}
            let start=core::ptr::addr_of!(recoil_shield_parent_start) as usize;
            let end=core::ptr::addr_of!(recoil_shield_parent_end) as usize;
            let len=end.checked_sub(start).ok_or("shield parent bounds")?;
            if len==0 || len>4096{return Err("shield parent length".into());}
            let mut code=unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec();
            let [bind,font]=overrides.unwrap_or([0x00413d30,0x004babb0]);
            if bind==0 || font==0{return Err("shield parent targets".into());}
            for (symbol,value) in [(core::ptr::addr_of!(recoil_shield_parent_scale),scale),
                                  (core::ptr::addr_of!(recoil_shield_parent_resize),resize),
                                  (core::ptr::addr_of!(recoil_shield_parent_bind),bind),
                                  (core::ptr::addr_of!(recoil_shield_parent_font),font)]{
                let off=(symbol as usize).checked_sub(start).ok_or("shield parent operand bounds")?;
                code.get_mut(off..off.checked_add(4).ok_or("shield parent operand overflow")?)
                    .ok_or("shield parent operand outside thunk")?.copy_from_slice(&value.to_le_bytes());
            }
            Ok(code)
        }

        fn shield_child_code(gauge:bool,target:u32)->Result<Vec<u8>,String>{
            unsafe extern "C" {
                static recoil_shield_child_start:u8; static recoil_shield_child_end:u8;
                static recoil_shield_child_gauge:u8; static recoil_shield_child_target:u8;
            }
            if target==0{return Err("shield child target".into());}
            let start=core::ptr::addr_of!(recoil_shield_child_start) as usize;
            let end=core::ptr::addr_of!(recoil_shield_child_end) as usize;
            let len=end.checked_sub(start).ok_or("shield child bounds")?;
            if len==0 || len>4096{return Err("shield child length".into());}
            let mut code=unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec();
            for (symbol,value) in [(core::ptr::addr_of!(recoil_shield_child_gauge),u32::from(gauge)),
                                  (core::ptr::addr_of!(recoil_shield_child_target),target)]{
                let off=(symbol as usize).checked_sub(start).ok_or("shield child operand bounds")?;
                code.get_mut(off..off.checked_add(4).ok_or("shield child operand overflow")?)
                    .ok_or("shield child operand outside thunk")?.copy_from_slice(&value.to_le_bytes());
            }
            Ok(code)
        }

        pub(crate) fn install_shield_ui_scale(&mut self,scale:u32)->Result<(),String>{
            if scale==100{return Ok(());}
            if !(101..=300).contains(&scale){return Err("shield UI scale out of range".into());}
            let site=0x0040eb00u32;
            let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("shield initializer missing")?;
            let off=(site-base) as usize;
            // The entire initializer establishes the exact call ABI and
            // lifetime of the caller's last local dword.
            let size=0x18b;
            if off+size>*len || off%4096+size>4096 || pages[off/4096]!=5{
                return Err("shield initializer bounds".into());
            }
            let bytes=unsafe{std::slice::from_raw_parts(site as *const u8,size)};
            let hash=bytes.iter().fold(0xcbf29ce484222325u64,|h,&b|(h^u64::from(b)).wrapping_mul(0x100000001b3));
            if hash!=0xdbfa851d44b2196c{return Err("shield initializer fingerprint mismatch".into());}
            // Adapt the existing packed-image resize thunk to an already
            // loaded, exclusively owned image (identity loader, ECX -> EAX).
            let identity=self.map_thunks(&[0x89,0xc8,0xc3])?;
            let resize=self.map_thunks(&Self::font_atlas_code(scale,true,Some([identity,0x004cc5dc,0x004cc5b4]))?)?;
            let parent=self.map_thunks(&Self::shield_parent_code(scale,resize,None)?)?;
            let text=self.map_thunks(&Self::shield_child_code(false,0x00413990)?)?;
            let gauge=self.map_thunks(&Self::shield_child_code(true,0x00413c10)?)?;
            let page=(site&!4095) as *mut c_void;
            if unsafe{mprotect(page,4096,3)}!=0{return Err("shield code protection failed".into());}
            for (call,target) in [(0x0040eb2du32,parent),(0x0040eb72u32,text),(0x0040ec20u32,gauge)]{
                let mut patch=[0xe8,0,0,0,0];
                patch[1..].copy_from_slice(&target.wrapping_sub(call+5).to_le_bytes());
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),call as *mut u8,5);}
            }
            if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            Ok(())
        }

        fn timer_layout_code(scale:u32,anchor:u32,parser:Option<u32>)->Result<Vec<u8>,String>{
            unsafe extern "C" {
                static recoil_timer_layout_start:u8; static recoil_timer_layout_end:u8;
                static recoil_timer_parser:u8; static recoil_timer_scale_x:u8; static recoil_timer_scale_y:u8;
                static recoil_timer_anchor_sub:u8; static recoil_timer_anchor_add:u8;
            }
            if !(101..=300).contains(&scale) || !matches!(anchor,320|640){return Err("stats UI scale or anchor out of range".into());}
            let start=core::ptr::addr_of!(recoil_timer_layout_start) as usize;
            let end=core::ptr::addr_of!(recoil_timer_layout_end) as usize;
            let len=end.checked_sub(start).ok_or("timer thunk bounds")?;
            if len==0 || len>4096{return Err("timer thunk size".into());}
            let mut code=unsafe{std::slice::from_raw_parts(start as *const u8,len)}.to_vec();
            let mut patch=|symbol:*const u8,value:u32| ->Result<(),String>{
                let off=(symbol as usize).checked_sub(start).ok_or("timer operand")?;
                code.get_mut(off..off.checked_add(4).ok_or("timer operand overflow")?)
                    .ok_or("timer operand bounds")?.copy_from_slice(&value.to_le_bytes());
                Ok(())
            };
            patch(core::ptr::addr_of!(recoil_timer_scale_x),scale)?;
            patch(core::ptr::addr_of!(recoil_timer_scale_y),scale)?;
            patch(core::ptr::addr_of!(recoil_timer_anchor_sub),anchor)?;
            patch(core::ptr::addr_of!(recoil_timer_anchor_add),anchor)?;
            if let Some(parser)=parser{patch(core::ptr::addr_of!(recoil_timer_parser),parser)?;}
            Ok(code)
        }
        fn timer_bounds_code(scale:u32,continuation_slot:u32)->Result<Vec<u8>,String>{
            if !(101..=300).contains(&scale){return Err("timer UI scale out of range".into());}
            let w=(60*scale+50)/100;let h=(15*scale+50)/100;
            // Preserve EAX and flags; update only measured right/bottom using
            // the existing left/top. Tail call keeps the original argument.
            let mut code=vec![0x9c,0x50,0x8b,0x41,0x20,0x05];
            code.extend(w.to_le_bytes());
            code.extend([0x89,0x41,0x28,0x8b,0x41,0x24,0x05]);
            code.extend(h.to_le_bytes());
            code.extend([0x89,0x41,0x2c,0x58,0x9d,0xff,0x25]);
            code.extend(continuation_slot.to_le_bytes());
            Ok(code)
        }
        // The STATS initializer reuses its previous RECT, writing only
        // left/top for the timer before virtual slot 0x18 copies all four
        // fields (retail 0x4bcd40). Complete the rectangle before that call,
        // preserving the original thiscall stack layout and virtual target.
        fn timer_rect_code(scale:u32)->Result<Vec<u8>,String>{
            if !(101..=300).contains(&scale){return Err("timer UI scale out of range".into());}
            let w=(60*scale+50)/100;let h=(15*scale+50)/100;
            // EAX = caller RECT, EDX = original vtable; save EDX while
            // constructing the right/bottom from the already anchored origin.
            let mut code=vec![0x8b,0x44,0x24,0x04,0x52,0x8b,0x10,0x81,0xc2];
            code.extend(w.to_le_bytes());
            code.extend([0x89,0x50,0x08,0x8b,0x50,0x04,0x81,0xc2]);
            code.extend(h.to_le_bytes());
            code.extend([0x89,0x50,0x0c,0x5a,0x58,0x6a,0x00,0x50,0xff,0x62,0x18]);
            Ok(code)
        }
        pub(crate) fn install_timer_ui_scale(&mut self,scale:u32)->Result<(),String>{
            if scale==100{return Ok(());}
            let sites:[(u32,&[u8]);3]=[(0x0041097c,&[0xe8,0x4f,0x31,0,0]),
                (0x0040f020,&[0xff,0x15,0x38,0xe8,0x4c,0]),
                (0x004109bf,&[0x6a,0x00,0xff,0x52,0x18])];
            for (site,expected) in sites {
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("timer image missing")?;
                let off=(site-base) as usize;
                if off+expected.len()>*len || off%4096+expected.len()>4096 || pages[off/4096]!=5 ||
                    unsafe{std::slice::from_raw_parts(site as *const u8,expected.len())}!=expected{
                    return Err(format!("timer UI signature mismatch at {site:#x}"));
                }
            }
            let thunks=[self.map_thunks(&Self::timer_layout_code(scale,640,None)?)?,
                self.map_thunks(&Self::timer_bounds_code(scale,0x004ce838)?)?,
                self.map_thunks(&Self::timer_rect_code(scale)?)?];
            let pages=[0x00410000u32,0x0040f000u32];
            for (i,page) in pages.into_iter().enumerate(){
                if unsafe{mprotect(page as *mut c_void,4096,3)}!=0{
                    for prior in &pages[..i]{
                        if unsafe{mprotect(*prior as *mut c_void,4096,5)}!=0{std::process::abort();}
                    }
                    return Err("timer UI code protection failed".into());
                }
            }
            for ((site,expected),thunk) in sites.into_iter().zip(thunks){
                let mut patch=vec![0x90;expected.len()];
                patch[0]=0xe8;
                patch[1..5].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,patch.len());}
            }
            for page in pages{
                if unsafe{mprotect(page as *mut c_void,4096,5)}!=0{std::process::abort();}
            }
            Ok(())
        }

        pub(crate) fn install_hud_stats_text_scale(&mut self,scale:u32)->Result<(),String>{
            if scale==100{return Ok(());}
            if !(101..=300).contains(&scale){return Err("stats UI scale out of range".into());}
            // First STATS label is centered by adding half of the existing
            // width delta. Its text rectangle has fixed +/-20 and +10.
            // Weapon count and icon insets now belong to the successful
            // seven-state image transaction, not these independent stats.
            let sites:[(u32,&[u8],i32);4]=[
                (0x004108c4,&[0xe8,0x07,0x32,0,0],0),
                (0x004108fe,&[0x8d,0x47,0xec],-20),
                (0x00410901,&[0x83,0xc7,0x14],20),
                (0x0041091d,&[0x83,0xc0,0x0a],10),
            ];
            for (site,expected,_) in sites{
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("stats image missing")?;
                let off=(site-base) as usize;
                if off+expected.len()>*len || off%4096+expected.len()>4096 || pages[off/4096]!=5 ||
                    unsafe{std::slice::from_raw_parts(site as *const u8,expected.len())}!=expected{
                    return Err(format!("stats text signature mismatch at {site:#x}"));
                }
            }
            let thunk=self.map_thunks(&Self::timer_layout_code(scale,320,None)?)?;
            let pages=[0x00410000u32];
            for (i,page) in pages.into_iter().enumerate(){
                if unsafe{mprotect(page as *mut c_void,4096,3)}!=0{
                    for prior in &pages[..i]{
                        if unsafe{mprotect(*prior as *mut c_void,4096,5)}!=0{std::process::abort();}
                    }
                    return Err("stats code protection failed".into());
                }
            }
            for (site,expected,pixels) in sites {
                if pixels==0 {
                    let mut patch=[0xe8,0,0,0,0];
                    patch[1..].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
                    unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,5);}
                } else {
                    let mag=(pixels.unsigned_abs()*scale+50)/100;
                    let value=if pixels<0{-(mag as i32)}else{mag as i32};
                    // Max magnitude 60 at 300%, fits signed imm8.
                    unsafe{*((site+expected.len() as u32-1) as *mut u8)=value as i8 as u8;}
                }
            }
            for page in pages{
                if unsafe{mprotect(page as *mut c_void,4096,5)}!=0{std::process::abort();}
            }
            Ok(())
        }

        // Startup-only interception of the verified named-image loader CALL.
        // The supplied guest thunk must implement the original fastcall ABI.
        #[allow(dead_code)]
        fn install_hud_loader_thunks(&mut self,code:&[u8],loader_offset:usize)->Result<(),String>{
            // The shared retail loader first tries the archive, then its
            // other registered source. Preserve the original order and null
            // result behavior; widen successful owned images on either path.
            let sites=[(0x0046d904u32,[0xe8,0x27,0x04,0x00,0x00]),
                (0x0046d911u32,[0xe8,0x2a,0x00,0x00,0x00])];
            for (site,expected) in sites {
                let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("HUD loader image missing")?;
                let off=(site-base) as usize;
                if off+5>*len || off%4096>4091 || pages[off/4096]!=5 ||
                    unsafe{std::slice::from_raw_parts(site as *const u8,5)}!=expected.as_slice(){
                    return Err("HUD loader call signature mismatch".into());
                }
            }
            let mut fallback=code.to_vec();
            let operand=fallback.get_mut(loader_offset..loader_offset.checked_add(4).ok_or("HUD operand overflow")?)
                .ok_or("HUD fallback loader operand bounds")?;
            if &*operand!=0x0046dd30u32.to_le_bytes().as_slice(){
                return Err("HUD loader thunk operand mismatch".into());
            }
            operand.copy_from_slice(&0x0046d940u32.to_le_bytes());
            let targets=[self.map_thunks(code)?,self.map_thunks(&fallback)?];
            // Both checked sites occupy the same retail code page.
            let page=(sites[0].0 & !4095) as *mut c_void;
            if unsafe{mprotect(page,4096,3)}!=0{return Err("HUD loader protection change failed".into());}
            for ((site,_),thunk) in sites.into_iter().zip(targets) {
                let mut patch=[0xe8,0,0,0,0];
                patch[1..].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,5);}
            }
            if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            Ok(())
        }
        // Guest-only fastcall wrapper: both original loaders, exact
        // case-insensitive asset names, owned packed 8/16-bit pixels,
        // nearest-neighbor rows and the same guest CRT allocator.
        #[allow(dead_code)]
        pub(crate) fn install_hud_background_resize(&mut self,scale:u32,height:u32)->Result<(),String>{
            unsafe extern "C" {
                static recoil_hud_resize_start: u8;
                static recoil_hud_resize_end: u8;
                static recoil_hud_loader_operand: u8;
            }
            let start=core::ptr::addr_of!(recoil_hud_resize_start);
            let end=core::ptr::addr_of!(recoil_hud_resize_end);
            let len=(end as usize).checked_sub(start as usize).ok_or("HUD thunk bounds")?;
            if len==0 || len>4096{return Err("HUD thunk size".into());}
            let operand=(core::ptr::addr_of!(recoil_hud_loader_operand) as usize)
                .checked_sub(start as usize).ok_or("HUD loader operand bounds")?;
            let mut code=unsafe{core::slice::from_raw_parts(start,len)}.to_vec();
            Self::patch_hud_background_scale(&mut code,start as usize,scale,height)?;
            self.install_hud_loader_thunks(&code,operand)
        }

        fn patch_hud_background_scale(code:&mut [u8],start:usize,scale:u32,height:u32)->Result<(),String>{
            if !(100..=300).contains(&scale) || !(480..=4096).contains(&height) {return Err("HUD scale/height bounds".into());}
            unsafe extern "C" {static recoil_hud_scale_operand:u8; static recoil_hud_height_limit:u8;}
            for (operand,expected,value) in [(core::ptr::addr_of!(recoil_hud_scale_operand),100u32,scale),(core::ptr::addr_of!(recoil_hud_height_limit),4096u32,height)] {
                let offset=(operand as usize).checked_sub(start).ok_or("HUD scale operand bounds")?;
                let bytes=code.get_mut(offset..offset+4).ok_or("HUD scale operand bounds")?;
                if &*bytes!=expected.to_le_bytes().as_slice(){return Err("HUD scale operand mismatch".into());}
                bytes.copy_from_slice(&value.to_le_bytes());
            }
            Ok(())
        }

        #[cfg(test)]
        fn hud_test_thunk(&mut self, values:[u32;4],scale:u32,height:u32)->Result<u32,String>{
            unsafe extern "C" {
                static recoil_hud_resize_start:u8;
                static recoil_hud_resize_end:u8;
                static recoil_hud_loader_operand:u8;
                static recoil_hud_width_operand:u8;
                static recoil_hud_malloc_operand:u8;
                static recoil_hud_free_operand:u8;
            }
            let start=core::ptr::addr_of!(recoil_hud_resize_start) as usize;
            let end=core::ptr::addr_of!(recoil_hud_resize_end) as usize;
            let mut code=unsafe{core::slice::from_raw_parts(start as *const u8,end-start)}.to_vec();
            let operands=[core::ptr::addr_of!(recoil_hud_loader_operand),core::ptr::addr_of!(recoil_hud_width_operand),core::ptr::addr_of!(recoil_hud_malloc_operand),core::ptr::addr_of!(recoil_hud_free_operand)];
            for (operand,value) in operands.into_iter().zip(values){
                let off=(operand as usize).checked_sub(start).ok_or("HUD operand bounds")?;
                code.get_mut(off..off+4).ok_or("HUD operand bounds")?.copy_from_slice(&value.to_le_bytes());
            }
            Self::patch_hud_background_scale(&mut code,start,scale,height)?;
            self.map_thunks(&code)
        }
        // Selector 7 initializes the shared origin (0,144); graphics,
        // animated buttons, text and nested controls all consume both
        // fields before positioning. Keep left anchoring (also the
        // reference compatibility changelog's stated intent) and center
        // the original 480-high layout vertically. Verify the adjacent
        // x store as well before modifying only the y immediate.
        pub(crate) fn install_custom_screen_origin(&mut self,width:u32,height:u32)->Result<(),String>{
            let (_,extended)=render_mode_plan(width,height).ok_or("unsupported custom screen mode")?;
            if !extended{return Ok(());}
            let site=0x004b96c6u32;
            let expected=[0x89,0xbe,0x44,0xa9,0,0,0xc7,0x86,0x48,0xa9,0,0,0x90,0,0,0];
            let (&base,(len,pages))=self.images.range(..=site).next_back().ok_or("custom screen image missing")?;
            let off=(site-base) as usize;
            if off+expected.len()>*len || off%4096+expected.len()>4096 || pages[off/4096]!=5 ||
                unsafe{std::slice::from_raw_parts(site as *const u8,expected.len())}!=expected.as_slice(){
                return Err("custom screen origin signature mismatch".into());
            }
            let origin=(height-480)/2;
            let page=(site & !4095) as *mut c_void;
            if unsafe{mprotect(page,4096,3)}!=0{return Err("custom screen origin protection failed".into());}
            unsafe{std::ptr::copy_nonoverlapping(origin.to_le_bytes().as_ptr(),(site+12) as *mut u8,4);}
            if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            Ok(())
        }

        // Verified retail image only; replace video parameter initialization.
        pub(crate) fn install_render_resolution(&mut self,width:u32,height:u32)->Result<(),String>{
            let (mode,extended)=render_mode_plan(width,height).ok_or("unsupported video mode")?;
            // Both retail setters dispatch only IDs 2..7. A synthetic ID
            // falls through the layout setter and clears the selection.
            // Intercept the second setter as well for extended modes, or
            // retail's valid mode-7 path would restore its 1024x768 geometry.
            let sites:&[u32]=if extended {&[0x004a7990,0x00408720]} else {&[0x004a7990]};
            let (&base,_)=self.images.range(..=sites[0]).next_back().ok_or("video image missing")?;
            for &site in sites {
                let (&b,(len,pages))=self.images.range(..=site).next_back().ok_or("video image missing")?;
                let off=(site-b) as usize;
                if b!=base || off+6>*len || off%4096>4090 || pages[off/4096]!=5 {
                    return Err("video hook outside executable image".into());
                }
                let signature=unsafe{std::slice::from_raw_parts(site as *const u8,6)};
                if signature!=[0x8d,0x41,0xfe,0x83,0xf8,0x05] {
                    return Err(format!("unexpected retail video setter at {site:#x}"));
                }
            }
            let values=[(0x00632200u32,width),(0x00632204,height),
                (0x00632220,width),(0x00632224,height),(0x00632240,width),
                (0x00632244,height),(0x00632128,0),(0x00632150,16)];
            let mut code=Vec::new();
            for (address,value) in values {
                let (&b,(n,p))=self.images.range(..=address).next_back().ok_or("video global missing")?;
                let o=(address-b) as usize;
                if b!=base || o+4>*n || p[o/4096]&2==0 {
                    return Err("video global not writable".into());
                }
                code.extend_from_slice(&[0xc7,0x05]);
                code.extend_from_slice(&address.to_le_bytes());
                code.extend_from_slice(&value.to_le_bytes());
            }
            // The retail mode identifier is a pointer to the selected option.
            // Preserve EAX and flags; update the selection when initialized.
            code.extend_from_slice(&[0x9c,0x50,0xa1,0x30,0x5d,0x4e,0x00,
                0x85,0xc0,0x74,0x06,0xc7,0x00]);
            code.extend_from_slice(&mode.to_le_bytes());
            code.extend_from_slice(&[0x58,0x9d]);
            // Retail fastcall setters maintain derived dimensions and origins.
            // Save caller registers and flags around the complete sequence.
            code.extend_from_slice(&[0x9c,0x60]);
            for (target,x,y) in [(0x00408530u32,0u32,0u32),
                (0x00408500,width,height),(0x00408700,0,0),
                (0x004086e0,width,height),(0x004085e0,0,0),
                (0x00408620,width,height),(0x00408680,16,0),
                (0x00408300,0,0)] {
                code.push(0xb9);
                code.extend_from_slice(&x.to_le_bytes());
                code.push(0xba);
                code.extend_from_slice(&y.to_le_bytes());
                code.push(0xb8);
                code.extend_from_slice(&target.to_le_bytes());
                code.extend_from_slice(&[0xff,0xd0]);
            }
            code.extend_from_slice(&[0x61,0x9d,0xc3]);
            let thunk=self.map_thunks(&code)?;
            for &site in sites {
                let mut patch=[0xe9,0,0,0,0];
                patch[1..].copy_from_slice(&thunk.wrapping_sub(site+5).to_le_bytes());
                let page=(site & !4095) as *mut c_void;
                if unsafe{mprotect(page,4096,3)}!=0{return Err("video code protection change failed".into());}
                unsafe{std::ptr::copy_nonoverlapping(patch.as_ptr(),site as *mut u8,5);}
                if unsafe{mprotect(page,4096,5)}!=0{std::process::abort();}
            }
            Ok(())
        }
        // Loader-only fixup: temporarily remove execute permission and restore original protection.
        pub(crate) fn patch_iat(&mut self,address:u32,target:u32)->Result<(),String>{
            if address%4!=0 || target==0{return Err("invalid native IAT fixup".into());}
            self.write_iat(address,target)
        }
        pub(crate) fn clear_iat(&mut self,address:u32)->Result<(),String>{self.write_iat(address,0)}
        fn write_iat(&mut self,address:u32,target:u32)->Result<(),String>{
            if address%4!=0{return Err("unaligned IAT slot".into());}
            let (&base,(len,pages))=self.images.range(..=address).next_back().ok_or("IAT image missing")?;
            let off=(address-base) as usize;
            if off.checked_add(4).is_none_or(|end|end>*len){return Err("IAT slot outside image".into());}
            let flags=pages[off/4096];
            if flags&1==0 || flags&4!=0{return Err("IAT must be readable non-code memory".into());}
            let page=(address & !4095) as *mut c_void;
            if unsafe{mprotect(page,4096,3)}!=0{return Err("IAT protection change failed".into());}
            unsafe{(address as *mut u32).write(target);}
            if unsafe{mprotect(page,4096,flags as i32)}!=0{
                // A failed restore must never leave an executable worker running.
                std::process::abort();
            }
            Ok(())
        }
        pub(crate) fn map_image(&mut self,base:u32,bytes:&[u8],pages:&[u8])->Result<(),String>{
            let len=bytes.len();
            if base==0 || base%4096!=0 || len==0 || len%4096!=0 || len>512*1024*1024 ||
                base.checked_add(len as u32).is_none() || pages.len()!=len/4096 ||
                pages.iter().any(|p|*p>7 || p&6==6) {return Err("invalid native image layout".into());}
            let p=unsafe{mmap(base as *mut c_void,len,3,0x100022,-1,0)};
            if p as usize==usize::MAX{return Err("fixed native image mapping failed".into());}
            if p as u32!=base {unsafe{munmap(p,len);}return Err("unexpected image address".into());}
            unsafe{std::ptr::copy_nonoverlapping(bytes.as_ptr(),p.cast::<u8>(),len);}
            let mut first=0;
            while first<pages.len(){
                let flags=pages[first];
                let mut end=first+1;
                while end<pages.len() && pages[end]==flags{end+=1;}
                if unsafe{mprotect(p.cast::<u8>().add(first*4096).cast(),(end-first)*4096,flags as i32)}!=0{
                    unsafe{munmap(p,len);}return Err("image protection failed".into());
                }
                first=end;
            }
            self.images.insert(base,(len,pages.to_vec()));
            Ok(())
        }
        pub(super) fn check(&self,a:u32,n:usize,write:bool)->Result<(),String>{
            if let Some((&b,(len,pages)))=self.images.range(..=a).next_back(){
                let off=(a-b) as usize;
                if off<*len {
                    let end=off.checked_add(n).ok_or("image access overflow")?;
                    if end>*len{return Err("image access bounds".into());}
                    let required=if write{2}else{1};
                    if n!=0 && pages[off/4096..=(end-1)/4096].iter().any(|p|p&required==0){return Err("image permission denied".into());}
                    return Ok(());
                }
            }
            let (&b,&(_,size))=self.regions.range(..=a).next_back().ok_or("unmapped native address")?;
            if ((a-b) as usize).checked_add(n).is_none_or(|end|end>size as usize){
                return Err("native allocation bounds".into());
            }
            Ok(())
        }
    }
    impl GuestIo for LiveMemory {
        fn read_u32(&self,a:u32)->Result<u32,String>{
            self.check(a,4,false)?;
            Ok(u32::from_le(unsafe { std::ptr::read_unaligned(a as *const u32) }))
        }
        fn write_u32(&mut self,a:u32,v:u32)->Result<(),String>{self.write_bytes(a,&v.to_le_bytes())}
        fn write_provider_pointer(&mut self,a:u32,provider:u32)->Result<(),String>{
            let target=self.provider_pointers.get(&provider).copied().ok_or("native COM provider thunk missing")?;
            self.write_u32(a,target)
        }
        fn read_bytes(&self,a:u32,n:usize)->Result<Vec<u8>,String>{
            self.check(a,n,false)?;
            let mut out=vec![0;n];
            unsafe {std::ptr::copy_nonoverlapping(a as *const u8,out.as_mut_ptr(),n);}
            Ok(out)
        }
        fn read_bytes_view(&self,a:u32,n:usize)->Result<std::borrow::Cow<'_,[u8]>,String>{
            self.check(a,n,false)?;
            if n==0 {return Ok(std::borrow::Cow::Borrowed(&[]));}
            // Native guest workers are cooperative on this same host thread.
            // No guest code executes while a synchronous provider holds this view.
            if n>isize::MAX as usize{return self.read_bytes(a,n).map(std::borrow::Cow::Owned);}
            Ok(std::borrow::Cow::Borrowed(unsafe{std::slice::from_raw_parts(a as *const u8,n)}))
        }
        fn update_bytes(&mut self,a:u32,n:usize,update:&mut dyn FnMut(&mut [u8])->Result<(),String>)->Result<(),String>{
            self.check(a,n,false)?;
            self.check(a,n,true)?;
            if n==0{return update(&mut []);}
            if n>isize::MAX as usize{return Err("native update span too large".into());}
            // All bounds and permissions are checked before mutation. Callers must
            // not reenter guest code and must validate before modifying the span.
            update(unsafe{std::slice::from_raw_parts_mut(a as *mut u8,n)})
        }
        fn write_bytes(&mut self,a:u32,v:&[u8])->Result<(),String>{
            self.check(a,v.len(),true)?;
            unsafe {std::ptr::copy_nonoverlapping(v.as_ptr(),a as *mut u8,v.len());}
            Ok(())
        }
        fn copy_rows(&mut self,source:u32,destination:u32,source_pitch:usize,destination_pitch:usize,row_bytes:usize,rows:usize)->Result<(),String>{
            if rows==0 || row_bytes==0 {return Ok(());}
            if row_bytes>source_pitch || row_bytes>destination_pitch{return Err("invalid native row copy pitch".into());}
            let span=|pitch:usize| (rows-1).checked_mul(pitch).and_then(|n|n.checked_add(row_bytes))
                .filter(|&n|n<=isize::MAX as usize).ok_or("native row copy span overflow");
            let source_span=span(source_pitch)?;
            let destination_span=span(destination_pitch)?;
            let source_end=u64::from(source)+source_span as u64;
            let destination_end=u64::from(destination)+destination_span as u64;
            if u64::from(source)<destination_end && u64::from(destination)<source_end {
                return Err("overlapping native row copy".into());
            }
            self.check(source,source_span,false)?;
            self.check(destination,destination_span,true)?;
            // Full-surface flips typically have identical tight pitch. One checked
            // memcpy replaces hundreds of per-row allocations and lookups.
            unsafe {
                if source_pitch==row_bytes && destination_pitch==row_bytes {
                    std::ptr::copy_nonoverlapping(source as *const u8,destination as *mut u8,source_span);
                }else{
                    for y in 0..rows {
                        std::ptr::copy_nonoverlapping((source as *const u8).add(y*source_pitch),
                            (destination as *mut u8).add(y*destination_pitch),row_bytes);
                    }
                }
            }
            Ok(())
        }
        fn allocate(&mut self,size:u32)->Result<u32,String>{self.allocate_aligned(size,16)}
        fn allocate_aligned(&mut self,size:u32,alignment:u32)->Result<u32,String>{
            if size==0 || !alignment.is_power_of_two() || alignment>65536 {return Err("unsupported native allocation layout".into());}
            let len=size.checked_add(4095).ok_or("allocation overflow")? as usize & !4095;
            let align=alignment.max(4096) as usize;
            let total=len.checked_add(align-4096).ok_or("allocation overflow")?;
            let raw=unsafe{mmap(std::ptr::null_mut(),total,3,0x22,-1,0)};
            if raw as usize==usize::MAX{return Err("native mmap failed".into());}
            let start=raw as usize;
            let Some(aligned)=start.checked_add(align-1).map(|v|v & !(align-1)) else{
                unsafe{munmap(raw,total);}return Err("alignment overflow".into());
            };
            let prefix=aligned-start;
            let suffix=total-prefix-len;
            if prefix!=0 && unsafe{munmap(raw,prefix)}!=0{std::process::abort();}
            if suffix!=0 && unsafe{munmap((aligned+len) as *mut c_void,suffix)}!=0{std::process::abort();}
            let p=aligned as *mut c_void;
            let a=p as u32;
            if a==0 || a.checked_add(size).is_none(){
                unsafe{munmap(p,len);}
                return Err("native allocation address overflow".into());
            }
            self.regions.insert(a,(len,size));
            Ok(a)
        }
        fn free(&mut self,a:u32)->Result<(),String>{
            let &(len,_)=self.regions.get(&a).ok_or("unknown native allocation")?;
            if unsafe{munmap(a as *mut c_void,len)}!=0{return Err("native munmap failed".into());}
            self.regions.remove(&a);
            Ok(())
        }
        fn allocation_size(&self,a:u32)->Result<u32,String>{self.regions.get(&a).map(|r|r.1).ok_or("unknown native allocation".into())}
    }
    impl Drop for LiveMemory {
        fn drop(&mut self){for (&a,&(len,_)) in &self.regions{unsafe{munmap(a as *mut c_void,len);}} for (&a,(len,_)) in &self.images{unsafe{munmap(a as *mut c_void,*len);}}}
    }

    #[test]
    fn finale_skip_changes_only_grandprize_controller_flag(){
        let mut memory=LiveMemory::default();
        let mut code=vec![0u8;4096];
        code[0x748..0x770].copy_from_slice(&LiveMemory::FINALE_SKIP_SITE);
        code[0x974..0x976].copy_from_slice(&[0x6a,1]);
        memory.map_image(0x0042f000,&code,&[5]).unwrap();
        assert!(memory.install_finale_skip().is_err());
        assert_eq!(memory.read_bytes(0x0042f748,40).unwrap(),LiveMemory::FINALE_SKIP_SITE);
        let mut data=vec![0u8;4096];
        data[0xcb0..0xcbb].copy_from_slice(b"GRANDPRIZE\0");
        data[0xbd0..0xbd8].copy_from_slice(b"fmv.zrd\0");
        memory.map_image(0x004dc000,&data,&[1]).unwrap();
        memory.install_finale_skip().unwrap();
        let mut expected=LiveMemory::FINALE_SKIP_SITE;expected[22]=1;
        assert_eq!(memory.read_bytes(0x0042f748,40).unwrap(),expected);
        assert_eq!(memory.read_bytes(0x0042f974,2).unwrap(),[0x6a,1]);
    }

    #[test]
    fn scene_skip_drains_nonpress_events_only_for_scene_caller(){
        let mut memory=LiveMemory::default();
        // Synthetic endpoints unwind the mock 28-byte frame and ESI save.
        let done=memory.map_thunks(&[0x83,0xc4,0x1c,0x5e,0x31,0xc0,0xc3]).unwrap();
        let retry=memory.map_thunks(&[0x83,0xc4,0x1c,0x5e,0xb8,1,0,0,0,0xc3]).unwrap();
        let scene=0x00463022u32;
        let thunk=memory.map_thunks(&LiveMemory::scene_skip_retry_code(scene,done,retry)).unwrap();
        for (key,caller,blocking,count,again) in [
            (0u32,scene,0u32,1u32,true),(0,scene,0,0,false),
            (1,scene,0,1,false),(0,0x12345678,0,1,false),
            (0,0x12345678,1,0,true),(1,0x12345678,1,1,false)]{
            let mut wrapper=vec![0x56,0x68];wrapper.extend(caller.to_le_bytes());
            wrapper.push(0x68);wrapper.extend(blocking.to_le_bytes());
            wrapper.push(0x68);wrapper.extend(count.to_le_bytes());
            wrapper.extend([0x83,0xec,0x10,0xbe]);wrapper.extend(key.to_le_bytes());
            wrapper.push(0x68);wrapper.extend(thunk.to_le_bytes());wrapper.push(0xc3);
            let run:extern "C" fn()->u32=unsafe{std::mem::transmute(memory.map_thunks(&wrapper).unwrap())};
            assert_eq!(run(),u32::from(again));
        }
        assert!(memory.install_scene_skip_input_fix().is_err());
    }

    #[test]
    fn pickup_parser_keeps_type_after_ninety_nine_instances(){
        let mut memory=LiveMemory::default();
        let entry=memory.map_thunks(&LiveMemory::pickup_name_parser_code()).unwrap();
        let parse:extern "fastcall" fn(*const u8,*mut u32)->u32=unsafe{std::mem::transmute(entry)};
        for (name,kind,instance) in [
            ("pu00000",0,0),("pu00799",7,99),("pu007100",7,100),
            ("pu039999999",39,999999),("pu0122147483646",12,2147483646)]{
            let mut node=[0u8;24];node[..name.len()].copy_from_slice(name.as_bytes());
            let mut ty=u32::MAX;assert_eq!(parse(node.as_ptr(),&mut ty),instance);assert_eq!(ty,kind);
        }
        for name in ["pu04000","pu0x001","pu003","xx00200","pu001-1","pu0012147483647","pu00199999999999"]{
            let mut node=[0u8;24];node[..name.len()].copy_from_slice(name.as_bytes());
            let mut ty=123;assert_eq!(parse(node.as_ptr(),&mut ty),u32::MAX);assert_eq!(ty,123);
        }
        let mut node=[b'1';24];node[..5].copy_from_slice(b"pu001");
        let mut ty=123;assert_eq!(parse(node.as_ptr(),&mut ty),u32::MAX);assert_eq!(ty,123);
        assert!(memory.install_pickup_instance_parser().is_err());
    }

    #[test]
    fn script_scroll_off_ignores_null_and_preserves_unrelated_model_fields(){
        let mut memory=LiveMemory::default();
        let entry=memory.map_thunks(&LiveMemory::SCROLL_OFF_REPLACEMENT).unwrap();
        let off:extern "thiscall" fn(u32,*const u32)->u32=unsafe{std::mem::transmute(entry)};
        assert_eq!(off(0,std::ptr::null()),0);
        let mut node=[0u32;16];
        assert_eq!(off(0,node.as_ptr()),0);
        let mut model=[0x12345678u32;12];
        model[1]=0xabcdefef;
        model[9]=1.0f32.to_bits();model[10]=(-2.0f32).to_bits();
        node[15]=model.as_mut_ptr() as u32;
        let mut expected=model;
        expected[1]&=!0x20;expected[9]=0;expected[10]=0;
        assert_eq!(off(0,node.as_ptr()),0);
        assert_eq!(model,expected);
        assert_eq!(off(0,node.as_ptr()),0);
        assert_eq!(model,expected);
        let mut page=vec![0u8;4096];
        page[0x8c0..0x8e0].copy_from_slice(&LiveMemory::SCROLL_OFF_ORIGINAL);
        memory.map_image(0x004c5000,&page,&[5]).unwrap();
        assert!(memory.install_script_scroll_off_fix().is_err());
        assert_eq!(memory.read_bytes(0x004c58c0,32).unwrap(),LiveMemory::SCROLL_OFF_ORIGINAL);
    }

    #[test]
    fn difficulty_archive_lookup_uses_loader_search_and_miss_sentinel(){
        let mut memory=LiveMemory::default();
        for value in [0u32,7,u32::MAX]{
            // Map only synthetic loader code at the known address. Execute
            // the emitted thunk, not the retail executable.
            let base=0x0048d000u32;
            let mut page=vec![0u8;4096];
            page[0x1c0]=0xb8;page[0x1c1..0x1c5].copy_from_slice(&value.to_le_bytes());page[0x1c5]=0xc3;
            // Each mock image has its own lifetime and no shared file cursor.
            let mut mock=LiveMemory::default();
            mock.map_image(base,&page,&[5]).unwrap();
            let thunk=mock.map_thunks(&LiveMemory::difficulty_archive_lookup_code()).unwrap();
            let callback:extern "C" fn()->u32=unsafe{std::mem::transmute(thunk as usize)};
            assert_eq!(callback(),u32::from(value!=u32::MAX));
        }
        let base=0x0041d000u32;
        let mut page=vec![0u8;4096];
        page[0xe1a..0xe1f].copy_from_slice(&[0xe8,0x21,0xef,0x06,0]);
        memory.map_image(base,&page,&[5]).unwrap();
        assert!(memory.install_difficulty_archive_lookup().is_err());
        assert_eq!(memory.read_bytes(0x0041de1a,5).unwrap(),[0xe8,0x21,0xef,0x06,0]);
    }

    #[test]
    fn movie_error_guards_preflight_and_branch_to_cleanup(){
        let base=0x00463000u32;
        let mut image=vec![0u8;8192];
        let signatures:[(u32,&[u8]);9]=[
            (0x0046409e,&[0x8b,0x3d,0xac,0xc4,0x4c,0]),
            (0x004640ea,&[0x8b,0x4d,0x68,0x8b,0x75,0x64]),
            (0x0046445a,&[0x33,0xc0,0x5f,0x5e,0xc2,4,0]),
            (0x004636f4,&[0x8b,0x5e,0x10,0xdd,0x44,0x24,0x18,0xdc,0x66,0x18,0xda,0x8b,0xec,0,0,0]),
            (0x00464099,&[0xe8,0x10,0x23,0x06,0]),
            (0x004640e5,&[0xe8,0xb8,0x22,0x06,0]),
            (0x00463fcc,&[0x5f,0x5e,0x5d,0x5b,0x59,0xc3]),
            (0x0046440f,&[0x57,0xff,0x15,0xd0,0xc0,0x4c,0]),
            (0x00464461,&[0x57,0xff,0x15,0xc4,0xc0,0x4c,0]),
        ];
        for (site,bytes) in signatures{let off=(site-base) as usize;image[off..off+bytes.len()].copy_from_slice(bytes);}
        for begin in [false,true]{
            let code=LiveMemory::movie_init_guard_code(begin);
            assert_eq!(code[3],if begin{0x75}else{0x74});
            let failure=5+code[4] as usize;
            assert_eq!(code[failure],0x9d);
            assert_eq!(code[failure-1],0xc3);
            assert!(code.ends_with(&[0x68,0xcc,0x3f,0x46,0,0xc3]));
        }
        let mut loop_page=vec![0u8;4096];
        loop_page[0xe54..0xe5a].copy_from_slice(&[0xdb,0x86,0xec,0,0,0]);
        {
            let mut memory=LiveMemory::default();
            memory.map_image(0x004bf000,&loop_page,&[5]).unwrap();
            let mut bad=image.clone();bad[(0x00464461-base) as usize]=0x90;
            memory.map_image(base,&bad,&[5,5]).unwrap();
            assert!(memory.install_movie_error_guards().is_err());
            assert_eq!(memory.read_bytes(0x0046409e,6).unwrap().as_slice(),signatures[0].1);
        }
        let mut memory=LiveMemory::default();
        memory.map_image(base,&image,&[5,5]).unwrap();
        memory.map_image(0x004bf000,&loop_page,&[5]).unwrap();
        memory.install_movie_error_guards().unwrap();
        assert_eq!(memory.read_bytes(0x004bfe54,1).unwrap(),[0xe9]);
        for (site,_) in signatures.into_iter().take(4){
            assert_eq!(memory.read_bytes(site,1).unwrap(),[0xe9]);
        }
    }


    #[test]
    fn movie_allocation_guards_release_partial_state_and_end_only_after_begin(){
        let base=0x00463000u32;
        let mut image=vec![0u8;8192];
        for (site,bytes) in LiveMemory::MOVIE_ALLOCATION_SITES.into_iter().chain([
            (0x00463fcc,&[0x5f,0x5e,0x5d,0x5b,0x59,0xc3][..]),
            (0x004640b3,&[0xff,0xd7][..]),(0x0046413d,&[0xff,0xd7][..]),
            (0x00463d71,&[0x89,0x46,0x44,0x89,0x46,0x48,0x89,0x86,0xe4,0,0,0][..]),
        ]){
            let off=(site-base) as usize;image[off..off+bytes.len()].copy_from_slice(bytes);
        }
        for stage in 1..6{
            let (site,original)=LiveMemory::MOVIE_ALLOCATION_SITES[stage];
            let code=LiveMemory::movie_allocation_guard_code(stage,site,original);
            let cleanup=LiveMemory::movie_allocation_cleanup_code(stage==5);
            assert!(code.ends_with(&cleanup));
            assert_eq!(cleanup.windows(5).any(|w|w==[0x68,0x0e,0x40,0,0]),stage==5);
            assert!(cleanup.ends_with(&[0x68,0xcc,0x3f,0x46,0,0xc3]));
            if stage>=4{assert_eq!(&code[code.len()-cleanup.len()-3..code.len()-cleanup.len()],&[0x83,0xc4,8]);}
        }
        {
            let mut m=LiveMemory::default();
            let mut bad=image.clone();bad[(0x0046413d-base) as usize]=0;
            m.map_image(base,&bad,&[5,5]).unwrap();
            assert!(m.install_movie_allocation_guards().is_err());
            assert_eq!(m.read_bytes(0x00463efa,6).unwrap().as_slice(),LiveMemory::MOVIE_ALLOCATION_SITES[0].1);
        }
        let mut m=LiveMemory::default();
        m.map_image(base,&image,&[5,5]).unwrap();
        m.install_movie_allocation_guards().unwrap();
        for (site,_) in LiveMemory::MOVIE_ALLOCATION_SITES{assert_eq!(m.read_bytes(site,1).unwrap(),[0xe9]);}
    }


    #[test]
    fn movie_output_guards_skip_failed_frames_and_advance_wrapped_second_length(){
        let clock=LiveMemory::movie_output_guard_code(0);
        let failure=clock.len()-14;
        assert_eq!(6+clock[5] as usize,failure);
        assert_eq!(11+clock[10] as usize,failure);
        assert_eq!(15+clock[14] as usize,21);
        for stage in 1..=2{
            let code=LiveMemory::movie_output_guard_code(stage);
            assert_eq!(&code[..4],&[0x85,0xc0,0x74,6]);
            assert_eq!(code.windows(7).any(|w|w==[0xb8,0xd0,0x68,0x4a,0,0xff,0xd0]),stage==2);
            assert!(code.ends_with(&[0xc7,0x44,0x24,0x10,0,0,0,0,0x68,0x79,0x37,0x46,0,0xc3]));
        }
        for stage in 4..=6 {
            let code=LiveMemory::movie_output_guard_code(stage);
            assert_eq!(&code[..5],&[0xb8,1,0,0,0]);
            assert_eq!(u32::from_le_bytes(code[6..10].try_into().unwrap()),LiveMemory::MOVIE_OUTPUT_SITES[stage].0+6);
        }
        let ring=LiveMemory::movie_output_guard_code(3);
        // The two distinct stack offsets are retained for unequal segments.
        assert_eq!(ring,&[0x8b,0x4c,0x24,0x14,0x8b,0x44,0x24,0x10,0x33,0xd2,
            0x68,0x30,0x46,0x46,0,0xc3]);
        let base=0x00463000u32;let mut image=vec![0u8;8192];
        for (site,bytes) in LiveMemory::MOVIE_OUTPUT_SITES.into_iter().chain([
            (0x0046371b,&[0xe8,0x80,0x0c,0,0][..]),
            (0x0046373d,&[0xe8,0xfe,0x30,4,0][..]),
            (0x00463746,&[0xe8,0x55,0x0c,0,0][..]),
            (0x00463753,&[0xe8,0x78,0x31,4,0][..]),
            (0x00463779,&[0x8b,0x44,0x24,0x10,0x5f,0x5e][..]),
            (0x00464603,&[0xe8,0xc4,0x1d,6,0][..]),
            (0x00464630,&[0xf7,0xb6,0x68,1,0,0][..]),
            (0x00464648,&[0x8b,0x54,0x24,4,0x50,0x51][..]),
        ]){
            let off=(site-base) as usize;image[off..off+bytes.len()].copy_from_slice(bytes);
        }
        let mut m=LiveMemory::default();m.map_image(base,&image,&[5,5]).unwrap();
        m.install_movie_output_guards().unwrap();
        for (site,_) in LiveMemory::MOVIE_OUTPUT_SITES{assert_eq!(m.read_bytes(site,1).unwrap(),[0xe9]);}
    }


    #[test]
    fn movie_audio_guards_leave_unpublished_audio_silent_on_init_failure(){
        let cleanup=LiveMemory::movie_audio_cleanup_code();
        assert!(cleanup.ends_with(&[0xc7,0x86,0x30,1,0,0,0,0,0,0,0x5f,0x5e,0x5b,0x59,0xc3]));
        for stage in (1..8).chain(9..12){assert!(LiveMemory::movie_audio_guard_code(stage).ends_with(&cleanup));}
        let prime=LiveMemory::movie_audio_guard_code(3);
        assert!(prime.windows(8).any(|w|w==[0x89,0x86,0xcc,1,0,0,0x01,0xc9]));
        let cursor=LiveMemory::movie_audio_guard_code(12);
        assert_eq!(&cursor[..10],&[0x8b,0x86,0xc8,1,0,0,0x01,0xc0,0x33,0xd2]);
        assert_eq!(&cursor[10..20],&[0xc7,0x86,0xdc,1,0,0,0,0,0,0]);
        let format=LiveMemory::movie_audio_guard_code(9);
        assert!(format.windows(3).any(|w|w==[0x83,0xf8,16]));
        let ring=LiveMemory::movie_audio_guard_code(10);
        assert!(ring.windows(5).any(|w|w==[0x3d,0,0,0x80,0]));
        assert!(ring.windows(8).any(|w|w==[0xf7,0xb6,0x68,1,0,0,0x85,0xd2]));
        let full=LiveMemory::movie_audio_guard_code(11);
        assert_eq!(full[7],0x70);
        assert!(full.windows(5).any(|w|w==[0x3d,0,0,0,1]));
        assert!(LiveMemory::movie_audio_guard_code(2).starts_with(&[0x9c,0x83,0xbe,0x68,1,0,0,0,0x7e]));
        let base=0x00464000u32;let mut image=vec![0u8;4096];
        for (site,bytes) in LiveMemory::MOVIE_AUDIO_SITES.into_iter().filter(|(site,_)|*site!=0x004a387f).chain([
            (0x00464202,&[0x83,0xc4,8][..]),(0x0046427b,&[0x83,0xc4,8][..]),
            (0x004642c7,&[0xe8,0x84,0xf5,3,0][..]),
            (0x00464284,&[0x33,0xd2,0x6a,0,0x6a,0,0x51,0x50,0x8b,0xc1,0xf7,0xb6,0x68,1,0,0][..]),
            (0x004642e4,&[0xf7,0xb6,0x68,1,0,0][..]),(0x00464325,&[0x83,0xc4,8][..]),
            (0x0046435c,&[0x83,0xc4,0x10][..]),(0x00464377,&[0xe8,0xd4,0xf4,3,0][..]),
        ]){
            let off=(site-base) as usize;image[off..off+bytes.len()].copy_from_slice(bytes);
        }
        let mut m=LiveMemory::default();m.map_image(base,&image,&[5]).unwrap();
        let mut factory=vec![0u8;4096];factory[0x87f..0x885].copy_from_slice(LiveMemory::MOVIE_AUDIO_SITES[8].1);
        m.map_image(0x004a3000,&factory,&[5]).unwrap();
        m.install_movie_audio_guards().unwrap();
        for (site,_) in LiveMemory::MOVIE_AUDIO_SITES{assert_eq!(m.read_bytes(site,1).unwrap(),[0xe9]);}
    }


    #[test]
    fn simulation_tick_delta_retains_milliseconds_and_wraps_without_fake_time(){
        let mut m=LiveMemory::default();
        let data=m.allocate(16).unwrap();
        let (previous,scale,delta)=(data,data+4,data+8);
        m.write_u32(scale,0.001f32.to_bits()).unwrap();
        let resume=m.map_thunks(&[0x83,0xc4,8,0xc3]).unwrap();
        let thunk=m.map_thunks(&LiveMemory::simulation_tick_delta_code(previous,scale,delta,resume)).unwrap();
        let mut code=vec![0x8b,0x44,0x24,4,0x83,0xec,8,0x89,4,0x24,0xc7,0x44,0x24,4,0,0,0,0,0x68];
        code.extend(thunk.to_le_bytes());code.push(0xc3);
        let run:extern "C" fn(u32)->u32=unsafe{std::mem::transmute(m.map_thunks(&code).unwrap() as usize)};
        for (old,now,expected) in [(100,100,0.0f32),(100,116,0.016),
            (4_000_000_000,4_000_000_001,0.001),(u32::MAX-5,4,0.010)]{
            m.write_u32(previous,old).unwrap();
            assert_eq!(run(now),now);
            assert_eq!(m.read_u32(previous).unwrap(),now);
            let elapsed=f32::from_bits(m.read_u32(delta).unwrap());
            assert!((elapsed-expected).abs()<1e-8,"delta {elapsed}");
        }
    }

    #[test]
    fn paletted_uniform_alpha_uses_texel_not_destination_for_rgb565(){
        let base=0x0049c000u32;
        let mut image=vec![0u8;4096];
        for (site,original,_) in LiveMemory::PALETTED_ALPHA_PATCHES{
            let off=(site-base) as usize;
            image[off..off+original.len()].copy_from_slice(original);
        }
        // Reject a missing second-path signature before modifying first path.
        {
            let mut bad=image.clone();bad[0x2b2]=0x90;
            let mut m=LiveMemory::default();m.map_image(base,&bad,&[5]).unwrap();
            assert!(m.install_paletted_uniform_alpha_fix().is_err());
            let (site,original,_)=LiveMemory::PALETTED_ALPHA_PATCHES[0];
            assert_eq!(m.read_bytes(site,original.len()).unwrap(),original);
        }
        let mut m=LiveMemory::default();m.map_image(base,&image,&[5]).unwrap();
        m.install_paletted_uniform_alpha_fix().unwrap();
        for (site,_,replacement) in LiveMemory::PALETTED_ALPHA_PATCHES{
            assert_eq!(m.read_bytes(site,replacement.len()).unwrap(),replacement);
        }
        // Exercise the installed instruction pairs in a synthetic cdecl
        // fixture. EAX initially contains the full source address; ECX
        // returns the destination word, EAX the actual palette color.
        for pair in LiveMemory::PALETTED_ALPHA_PATCHES.chunks_exact(2){
            let mut code=vec![0x55,0x56,0x57,0x8b,0x44,0x24,0x10,
                0x8b,0x74,0x24,0x14,0x8b,0x6c,0x24,0x18,0x33,0xc9];
            for &(site,_,replacement) in pair{
                code.extend(m.read_bytes(site,replacement.len()).unwrap());
            }
            code.extend([0xc1,0xe1,0x10,0x09,0xc8,0x5f,0x5e,0x5d,0xc3]);
            let thunk=m.map_thunks(&code).unwrap();
            let run:extern "C" fn(*const u8,*const u16,*const u16)->u32=
                unsafe{std::mem::transmute(thunk as usize)};
            let mut palette=[0u16;256];palette[7]=0x07e0;palette[255]=0xf81f;
            for (texel,color) in [(7u8,0x07e0u16),(255,0xf81f)]{
                for dest in [0u16,0xffff,0xf800,0x001f,0x07e0]{
                    assert_eq!(run(&texel,palette.as_ptr(),&dest),
                        (u32::from(dest)<<16)|u32::from(color));
                }
            }
        }
    }

    #[test]
    fn palette_attachment_guards_preserve_alpha_flags_and_shared_storage(){
        for fallback in [false,true]{
            let code=LiveMemory::palette_attach_code(fallback);
            let reg=if fallback{3}else{6};
            assert!(code.windows(4).any(|w|w==[0xf6,0x40|reg,9,0x80]));
            assert!(code.windows(4).any(|w|w==[0xf6,0x40|reg,9,0x10]));
            assert!(code.windows(4).any(|w|w==[0x80,0x60|reg,9,0x7f]));
            assert!(code.windows(6).any(|w|w==[0x66,0xc7,0x40|reg,0x0e,0,1]));
            assert!(!code.windows(4).any(|w|w==[0x80,0x60|reg,9,0xbf]));
        }
        let base=0x0046d000u32;let mut image=vec![0u8;8192];
        for (site,bytes) in LiveMemory::PALETTE_ATTACH_SITES.into_iter().chain([
            (0x0046ddc1,&[0xe8,0xaa,0x11,0,0][..]),
            (0x0046ddf0,&[0x66,0xc7,0x46,0x0e,0,1][..]),
            (0x0046de09,&[0x89,0x4e,0x18][..]),
            (0x0046d9d3,&[0xe8,0x98,0x15,0,0][..]),
            (0x0046ed23,&[0xf6,0x46,9,0x40][..]),
            (0x0046ed45,&[0x8a,0x4e,9,0xf6,0xc1,0x80,0x74,0x1a,0xf6,0xc1,0x10][..]),
        ]){
            let off=(site-base) as usize;image[off..off+bytes.len()].copy_from_slice(bytes);
        }
        let mut m=LiveMemory::default();m.map_image(base,&image,&[5,5]).unwrap();
        m.install_palette_attachment_fix().unwrap();
        for (site,_) in LiveMemory::PALETTE_ATTACH_SITES{assert_eq!(m.read_bytes(site,1).unwrap(),[0xe9]);}
    }


    #[test]
    fn sound_resume_gain_uses_log_delta_and_bounded_directsound_volume(){
        let code=LiveMemory::sound_resume_gain_code();
        let legacy=9+code[8] as usize;
        assert_eq!(&code[legacy..legacy+10],LiveMemory::SOUND_RESUME_GAIN_SITES[0].1);
        assert_eq!(code.windows(7).filter(|w|*w==[0xb8,0xa0,0xf9,0x49,0,0xff,0xd0]).count(),2);
        assert!(code.windows(6).any(|w|w==[0xd8,0x35,0xc0,0x2e,0x4d,0]));
        let resume=LiveMemory::sound_resume_source_code(0x12345678);
        assert!(resume.windows(4).any(|w|w==[0x89,0x44,0x24,0x18]));
        assert!(resume.windows(13).any(|w|w==[0x81,0xf9,0xf0,0xd8,0xff,0xff,0x7d,5,0xb9,0xf0,0xd8,0xff,0xff]));
        for offset in [24,28]{
            let play=LiveMemory::sound_capture_play_code(0x12345678,offset);
            assert!(play.windows(3).any(|w|w==[0x8b,0x45,offset]));
            assert!(play.ends_with(&[0xc2,0x0c,0]));
        }
        let set=LiveMemory::sound_capture_set_code(0x12345678);
        assert!(set.windows(4).any(|w|w==[0xff,0x74,0x24,0x38]));
        assert!(set.ends_with(&[0x68,0x30,0x2a,0x4a,0,0xc3]));
    }

    #[test]
    fn sound_snapshot_cleanup_only_releases_consumed_lists(){
        for stage in 0..8{
            let code=LiveMemory::sound_snapshot_code(stage);
            assert_eq!(code.windows(7).filter(|w|*w==[0xb8,0xf0,5,0x4a,0,0xff,0xd0]).count(),1);
            if stage<6{
                assert_eq!(&code[..3],&[0x85,0xc9,0x74]);
                let null=4+code[3] as usize;
                assert_eq!(&code[null..],&[0x33,0xc0,0xc3]);
                let resume=if stage<4{0x004a0500u32}else{0x004a0590};
                assert_eq!(u32::from_le_bytes(code[6..10].try_into().unwrap()),resume);
                if stage>=4{assert!(code.windows(7).any(|w|w==[0xc7,0x46,if stage==4{0x0c}else{0x18},0,0,0,0]));}
            }else{
                assert!(code.windows(6).any(|w|w==[0x8b,0x44,0x24,0x10,0x5b,0x68]));
                assert_eq!(u32::from_le_bytes(code[code.len()-5..code.len()-1].try_into().unwrap()),LiveMemory::SOUND_SNAPSHOT_SITES[stage].0+5);
            }
        }
    }

    #[test]
    fn cd_selection_guard_handles_single_audio_track_and_no_audio(){
        for (site,_) in LiveMemory::CD_SELECTION_SITES{
            let code=LiveMemory::cd_selection_guard_code(site);
            assert_eq!(&code[..7],&[0x83,0xf9,2,0x72,21,0x74,11]);
            assert_eq!(&code[7..12],&[0x83,0xe9,2,0xf7,0xf9]);
            assert_eq!(&code[18..20],&[0x33,0xd2]);
            assert_eq!(u32::from_le_bytes(code[27..31].try_into().unwrap()),if site==0x0042f1ea{0x0042f1fe}else{0x0042f8d4});
        }
        let base=0x0042f000u32;let mut page=vec![0u8;4096];
        for (site,bytes) in LiveMemory::CD_SELECTION_SITES.into_iter().chain([
            (0x0042f1e0,&[0xe8,0x4b,0x37,7,0,0x8b,0xc8,0x8b,0xc6,0x99][..]),
            (0x0042f8b6,&[0xe8,0x75,0x30,7,0,0x8b,0xc8,0x8b,0xc6,0x99][..]),
            (0x0042f1ef,&[0x8b,0xca,0xba,5,0,0,0,0x83,0xc1,2,0xe8,0xe2,0x33,7,0][..]),
            (0x0042f8c5,&[0x8b,0xca,0xba,5,0,0,0,0x83,0xc1,2,0xe8,0x0c,0x2d,7,0][..]),
        ]){
            let off=(site-base) as usize;page[off..off+bytes.len()].copy_from_slice(bytes);
        }
        let mut m=LiveMemory::default();m.map_image(base,&page,&[5]).unwrap();
        m.install_cd_selection_guard().unwrap();
        for (site,_) in LiveMemory::CD_SELECTION_SITES{assert_eq!(m.read_bytes(site,1).unwrap(),[0xe9]);}
    }


    #[test]
    fn movie_audio_clock_thunk_preserves_original_conversion(){
        let mut m=LiveMemory::default();let mut page=vec![0u8;4096];
        page[0x704..0x709].copy_from_slice(&[0xe8,0x9d,0x29,6,0]);
        m.map_image(0x00463000,&page,&[5]).unwrap();
        m.install_movie_audio_clock_thunk(0x10000000).unwrap();
        let p=m.read_bytes(0x00463704,5).unwrap();
        assert_eq!(p[0],0xe9);
        let target=0x00463709u32.wrapping_add(u32::from_le_bytes(p[1..5].try_into().unwrap()));
        assert_eq!(m.read_bytes(target,23).unwrap(),[0xb8,0xa6,0x60,0x4c,0,0xff,0xd0,0x57,0x50,0x53,0xb8,
            0,0,0,0x10,0xff,0xd0,0x68,9,0x37,0x46,0,0xc3]);
    }

    #[test]
    fn movie_clock_guards_use_fraction_and_skip_before_x87(){
        for looping in [false,true]{
            let code=LiveMemory::movie_clock_guard_code(looping);
            let failure=if looping{code.len()-7}else{code.len()-15};
            assert_eq!(code[failure],0x9d);
            let mut at=if looping{1}else{4};
            if !looping{assert_eq!(at+4+code[at+3] as usize,failure);at+=4;}
            for _ in 0..if looping{4}else{3}{
                assert_eq!(at+6+code[at+5] as usize,failure);at+=6;
            }
            assert_eq!(code[at],0x9d);
            assert!(code.windows(3).any(|w|w==if looping{[0xda,0x76,0x64]}else{[0xda,0x73,0x64]}));
        }
    }

    #[test]
    fn hud_loader_patches_both_paths_only_after_signature_validation() {
        let mut page=vec![0u8;4096];
        let primary=[0xe8,0x27,0x04,0,0];
        let fallback=[0xe8,0x2a,0,0,0];
        let thunk=[0xb8,0x30,0xdd,0x46,0,0xc3];
        page[0x904..0x909].copy_from_slice(&primary);
        {
            let mut memory=LiveMemory::default();
            memory.map_image(0x0046d000,&page,&[5]).unwrap();
            assert!(memory.install_hud_loader_thunks(&thunk,1).is_err());
            assert_eq!(unsafe{std::slice::from_raw_parts(0x0046d904 as *const u8,5)},&primary);
        }
        page[0x911..0x916].copy_from_slice(&fallback);
        let mut memory=LiveMemory::default();
        memory.map_image(0x0046d000,&page,&[5]).unwrap();
        memory.install_hud_loader_thunks(&thunk,1).unwrap();
        for (site,expected) in [(0x0046d904u32,0x0046dd30u32),(0x0046d911,0x0046d940)] {
            let bytes=unsafe{std::slice::from_raw_parts(site as *const u8,5)};
            assert_eq!(bytes[0],0xe8);
            let target=(site+5).wrapping_add(u32::from_le_bytes(bytes[1..5].try_into().unwrap()));
            let code=unsafe{std::slice::from_raw_parts(target as *const u8,6)};
            assert_eq!(code[0],0xb8);
            assert_eq!(u32::from_le_bytes(code[1..5].try_into().unwrap()),expected);
            assert_eq!(code[5],0xc3);
        }
    }

    #[test]
    fn custom_screen_origin_matches_extended_render_height(){
        let expected=[0x89,0xbe,0x44,0xa9,0,0,0xc7,0x86,0x48,0xa9,0,0,0x90,0,0,0];
        for (w,h,y) in [(800,600,144u32),(1024,768,144),(1280,720,120),
                           (1280,800,160),(1920,1080,300),(3840,2160,840)]{
            let mut m=LiveMemory::default();
            let mut page=vec![0x90u8;4096];
            page[0x6c6..0x6d6].copy_from_slice(&expected);
            m.map_image(0x004b9000,&page,&[5]).unwrap();
            m.install_custom_screen_origin(w,h).unwrap();
            let code=unsafe{std::slice::from_raw_parts(0x004b9000 as *const u8,4096)};
            page[0x6d2..0x6d6].copy_from_slice(&y.to_le_bytes());
            // The left-anchor store, all surrounding bytes and original
            // selectors must remain byte-for-byte identical.
            assert_eq!(code,page.as_slice());
        }
        for corrupt in [0x6c6,0x6cc]{
            let mut m=LiveMemory::default();
            let mut page=vec![0x90u8;4096];
            page[0x6c6..0x6d6].copy_from_slice(&expected);
            page[corrupt]^=1;
            m.map_image(0x004b9000,&page,&[5]).unwrap();
            assert!(m.install_custom_screen_origin(1920,1080).is_err());
            assert_eq!(unsafe{std::slice::from_raw_parts(0x004b9000 as *const u8,4096)},page.as_slice());
        }
    }

    #[test]
    fn ui_image_loader_checks_all_reticle_sites_before_patching(){
        let mut font=vec![0u8;4096];
        let mut reticle=vec![0u8;4096];
        let font_call=[0xe8,0x50,0xe8,0xff,0xff];
        let sites=[(0x7ee,[0xe8,0x0d,0xd1,0x05,0x00]),
            (0x7fe,[0xe8,0xfd,0xd0,0x05,0x00]),
            (0x80e,[0xe8,0xed,0xd0,0x05,0x00]),
            (0xb8a,[0xe8,0x71,0xcd,0x05,0x00]),
            (0xb9a,[0xe8,0x61,0xcd,0x05,0x00]),
            (0xbaa,[0xe8,0x51,0xcd,0x05,0x00]),
            (0xbba,[0xe8,0x41,0xcd,0x05,0x00]),
            (0xbca,[0xe8,0x31,0xcd,0x05,0x00])];
        font[0xab..0xb0].copy_from_slice(&font_call);
        let parser_call=[0xe8,0x64,0x00,0x00,0x00];
        font[0xc7..0xcc].copy_from_slice(&parser_call);
        for (off,call) in sites[..sites.len()-1].iter(){reticle[*off..*off+5].copy_from_slice(call);}
        {
            let mut m=LiveMemory::default();
            m.map_image(0x0046f000,&font,&[5]).unwrap();
            m.map_image(0x00410000,&reticle,&[5]).unwrap();
            assert!(m.install_font_atlas_scale(150).is_err());
            assert_eq!(unsafe{std::slice::from_raw_parts(0x0046f0ab as *const u8,5)},&font_call);
            assert_eq!(unsafe{std::slice::from_raw_parts(0x004107ee as *const u8,5)},&sites[0].1);
        }
        let (off,call)=sites[sites.len()-1];
        reticle[off..off+5].copy_from_slice(&call);
        {
            let mut wrong_parser=font.clone();
            wrong_parser[0xc7]=0x90;
            let mut m=LiveMemory::default();
            m.map_image(0x0046f000,&wrong_parser,&[5]).unwrap();
            m.map_image(0x00410000,&reticle,&[5]).unwrap();
            assert!(m.install_font_atlas_scale(150).is_err());
            assert_eq!(unsafe{std::slice::from_raw_parts(0x0046f0ab as *const u8,5)},&font_call);
            assert_eq!(unsafe{std::slice::from_raw_parts(0x004107ee as *const u8,5)},&sites[0].1);
        }
        let mut m=LiveMemory::default();
        m.map_image(0x0046f000,&font,&[5]).unwrap();
        m.map_image(0x00410000,&reticle,&[5]).unwrap();
        m.install_font_atlas_scale(100).unwrap();
        assert_eq!(unsafe{std::slice::from_raw_parts(0x0046f0ab as *const u8,5)},&font_call);
        m.install_font_atlas_scale(150).unwrap();
        let target=|site:u32|{
            let bytes=unsafe{std::slice::from_raw_parts(site as *const u8,5)};
            assert_eq!(bytes[0],0xe8);
            (site+5).wrapping_add(u32::from_le_bytes(bytes[1..5].try_into().unwrap()))
        };
        let thunk=target(0x0046f0ab);
        assert_ne!(thunk,0x0046d900);
        assert_ne!(target(0x0046f0c7),0x0046f130);
        assert_ne!(target(0x0046f0c7),thunk);
        let reticle=target(0x004107ee);
        assert_ne!(reticle,thunk);
        for (off,_) in sites {assert_eq!(target(0x00410000+off as u32),reticle);}
    }

    #[test]
    fn hud_stats_text_patch_checks_signatures_before_writes(){
        let mut stats=vec![0u8;4096];
        stats[0x8c4..0x8c9].copy_from_slice(&[0xe8,0x07,0x32,0,0]);
        stats[0x8fe..0x901].copy_from_slice(&[0x8d,0x47,0xec]);
        stats[0x901..0x904].copy_from_slice(&[0x83,0xc7,0x14]);
        {
            let mut m=LiveMemory::default();
            m.map_image(0x00410000,&stats,&[5]).unwrap();
            assert!(m.install_hud_stats_text_scale(200).is_err());
            assert_eq!(unsafe{*(0x00410903 as *const u8)},20);
        }
        stats[0x91d..0x920].copy_from_slice(&[0x83,0xc0,0x0a]);
        let mut m=LiveMemory::default();
        m.map_image(0x00410000,&stats,&[5]).unwrap();
        m.install_hud_stats_text_scale(300).unwrap();
        assert_eq!(unsafe{*(0x00410900 as *const i8)},-60);
        assert_eq!(unsafe{*(0x00410903 as *const u8)},60);
        assert_eq!(unsafe{*(0x0041091f as *const u8)},30);
    }

    #[test]
    fn weapon_layout_insets_are_atomic_on_private_copy(){
        let mut original=vec![0u8;0x10c];
        original[0x86..0x89].copy_from_slice(&[0x83,0xc7,0x03]);
        original[0x8d..0x90].copy_from_slice(&[0x8d,0x42,0xfe]);
        original[0x90..0x93].copy_from_slice(&[0x8d,0x51,0x0c]);
        original[0xed..0xf1].copy_from_slice(&[0x8d,0x44,0x05,0xff]);
        let mut copy=original.clone();
        assert!(LiveMemory::weapon_layout_insets(300,&mut copy).is_err());
        assert_eq!(copy,original);
        original[0xfc..0x100].copy_from_slice(&[0x8d,0x44,0x03,0xff]);
        let mut copy=original.clone();
        LiveMemory::weapon_layout_insets(300,&mut copy).unwrap();
        assert_eq!((copy[0x88],copy[0x8f] as i8,copy[0x92],copy[0xf0] as i8,copy[0xff] as i8),
                   (9,-6,36,-3,-3));
        assert_eq!((original[0x88],original[0x8f] as i8,original[0x92]),(3,-2,12));
        // A synthetic image is never treated as the verified retail routine.
        let mut m=LiveMemory::default();
        let mut page=vec![0u8;4096];
        page[0x70..0x17c].copy_from_slice(&original);
        m.map_image(0x00414000,&page,&[5]).unwrap();
        assert!(m.map_scaled_weapon_layout(300).is_err());
    }

    #[test]
    fn timer_ui_layout_scales_measured_bounds_and_anchor(){
        extern "fastcall" fn parser(_:u32,x:*mut i32,y:*mut i32,_:u32)->u32{
            unsafe{*x=570;*y=12;}1
        }
        extern "fastcall" fn finish(_:u32)->u32{77}
        let mut m=LiveMemory::default();
        let code=LiveMemory::timer_layout_code(200,640,Some(parser as *const () as u32)).unwrap();
        let run:extern "fastcall" fn(u32,*mut i32,*mut i32,u32)->u32=unsafe{std::mem::transmute(m.map_thunks(&code).unwrap())};
        let (mut x,mut y)=(0,0);
        assert_eq!(run(0,&mut x,&mut y,0),1);
        assert_eq!((x,y),(500,24));
        let center=LiveMemory::timer_layout_code(200,320,Some(parser as *const () as u32)).unwrap();
        let center_call:extern "fastcall" fn(u32,*mut i32,*mut i32,u32)->u32=unsafe{std::mem::transmute(m.map_thunks(&center).unwrap())};
        assert_eq!(center_call(0,&mut x,&mut y,0),1);
        assert_eq!((x,y),(820,24));
        let slot=finish as *const () as u32;
        let bounds=LiveMemory::timer_bounds_code(300,&slot as *const u32 as u32).unwrap();
        let finish_call:extern "fastcall" fn(u32)->u32=unsafe{std::mem::transmute(m.map_thunks(&bounds).unwrap())};
        let mut obj=[0i32;16];
        obj[0x20/4]=5;obj[0x24/4]=7;
        assert_eq!(finish_call(obj.as_mut_ptr() as u32),77);
        assert_eq!((obj[0x28/4],obj[0x2c/4]),(185,52));
        extern "thiscall" fn set_rect(this:u32,flags:u32,rect:*const [i32;4])->u32{
            assert_eq!(this,0x1234);
            assert_eq!(flags,0);
            assert_eq!(unsafe{*rect},[500,24,620,54]);
            88
        }
        let mut vtable=[0u32;7];
        vtable[6]=set_rect as *const () as u32;
        let entry=m.map_thunks(&LiveMemory::timer_rect_code(200).unwrap()).unwrap();
        let call:extern "fastcall" fn(u32,u32,*mut [i32;4])->u32=unsafe{std::mem::transmute(entry)};
        let mut rect=[500,24,111,222]; // stale previous STATS label bounds
        assert_eq!(call(0x1234,vtable.as_ptr() as u32,&mut rect),88);
        assert_eq!(rect,[500,24,620,54]);
    }

    #[test]
    fn timer_ui_scale_preflights_reused_rect_call(){
        let mut stats=vec![0u8;4096];let mut timer=vec![0u8;4096];
        let parser=[0xe8,0x4f,0x31,0,0];
        let constructor=[0xff,0x15,0x38,0xe8,0x4c,0];
        stats[0x97c..0x981].copy_from_slice(&parser);
        timer[0x20..0x26].copy_from_slice(&constructor);
        {
            let mut m=LiveMemory::default();
            m.map_image(0x00410000,&stats,&[5]).unwrap();
            m.map_image(0x0040f000,&timer,&[5]).unwrap();
            assert!(m.install_timer_ui_scale(200).is_err());
            assert_eq!(unsafe{std::slice::from_raw_parts(0x0041097c as *const u8,5)},&parser);
            assert_eq!(unsafe{std::slice::from_raw_parts(0x0040f020 as *const u8,6)},&constructor);
        }
        let layout=[0x6a,0x00,0xff,0x52,0x18];
        stats[0x9bf..0x9c4].copy_from_slice(&layout);
        let mut m=LiveMemory::default();
        m.map_image(0x00410000,&stats,&[5]).unwrap();
        m.map_image(0x0040f000,&timer,&[5]).unwrap();
        m.install_timer_ui_scale(100).unwrap();
        assert_eq!(unsafe{std::slice::from_raw_parts(0x004109bf as *const u8,5)},&layout);
        m.install_timer_ui_scale(200).unwrap();
        assert_eq!(unsafe{*(0x004109bf as *const u8)},0xe8);
    }

    #[test]
    fn ui_group_transaction_keeps_pixels_and_anchor_atomic(){
        use std::cell::{Cell,RefCell};
        thread_local!{
            static BUFFERS:RefCell<Vec<u32>>=const{RefCell::new(Vec::new())};
            static FREED:RefCell<Vec<u32>>=const{RefCell::new(Vec::new())};
            static CALLS:Cell<u32>=const{Cell::new(0)};
        }
        extern "C" fn alloc(_:u32)->u32{BUFFERS.with(|b|b.borrow_mut().pop().unwrap_or(0))}
        extern "C" fn release(p:u32){FREED.with(|b|b.borrow_mut().push(p));}
        extern "fastcall" fn layout(_:u32)->u32{CALLS.with(|v|v.set(v.get()+1));123}
        let mut memory=LiveMemory::default();
        let malloc=alloc as *const () as u32;
        let free=release as *const () as u32;
        let code=LiveMemory::ui_group_code(200,3,0xd8,[layout as *const () as u32;2],
            Some([&malloc as *const u32 as u32,&free as *const u32 as u32])).unwrap();
        let entry=memory.map_thunks(&code).unwrap();
        let run:extern "fastcall" fn(u32)->u32=unsafe{std::mem::transmute(entry)};
        let mut object=[0u32;64];
        let old=[[1u8,2],[3,4],[5,6]];
        let mut headers=[[0u8;56];3];
        let mut new=[[0u8;8];3];
        for i in 0..3 {
            let h=&mut headers[i];
            h[0..4].copy_from_slice(&2u32.to_le_bytes());
            h[4..6].copy_from_slice(&2u16.to_le_bytes());
            h[6..8].copy_from_slice(&1u16.to_le_bytes());
            h[9]=0x20;
            h[16..20].copy_from_slice(&(old[i].as_ptr() as u32).to_le_bytes());
            h[52..56].copy_from_slice(&2u32.to_le_bytes());
            object[0xbc/4+i]=h.as_mut_ptr() as u32;
        }
        object[0xd8/4]=638;
        object[0xdc/4]=479;
        let original=headers;
        let original_object=object;
        let first=new[0].as_mut_ptr() as u32;
        BUFFERS.with(|b|*b.borrow_mut()=vec![first]);
        assert_eq!(run(object.as_mut_ptr() as u32),123);
        assert_eq!(headers,original);
        assert_eq!(object,original_object);
        FREED.with(|b|assert_eq!(&*b.borrow(),&[first]));
        FREED.with(|b|b.borrow_mut().clear());
        BUFFERS.with(|b|*b.borrow_mut()=new.iter_mut().rev().map(|p|p.as_mut_ptr() as u32).collect());
        assert_eq!(run(object.as_mut_ptr() as u32),123);
        assert_eq!(object[0xd8/4],636);
        assert_eq!(object[0xdc/4],478);
        for i in 0..3 {
            assert_eq!(&headers[i][4..6],&4u16.to_le_bytes());
            assert_eq!(&headers[i][6..8],&2u16.to_le_bytes());
            assert_eq!(new[i],[old[i][0],old[i][0],old[i][1],old[i][1],old[i][0],old[i][0],old[i][1],old[i][1]]);
        }
        FREED.with(|b|assert_eq!(&*b.borrow(),&[old[2].as_ptr() as u32,old[1].as_ptr() as u32,old[0].as_ptr() as u32]));
        CALLS.with(|v|assert_eq!(v.get(),2));

        // Seven-state weapon layout skips two embedded fields, and anchors
        // relative to the center/top rather than the modes' right/bottom.
        extern "fastcall" fn scaled_layout(_:u32)->u32{CALLS.with(|v|v.set(v.get()+1));456}
        let code=LiveMemory::ui_group_code(150,7,0x388,[layout as *const () as u32,scaled_layout as *const () as u32],
            Some([&malloc as *const u32 as u32,&free as *const u32 as u32])).unwrap();
        let run:extern "fastcall" fn(u32)->u32=unsafe{std::mem::transmute(memory.map_thunks(&code).unwrap())};
        let mut weapon=[0u32;0x390/4];
        let old=[[1u8,2,3,4];7];
        let mut headers=[[0u8;56];7];
        let mut new=[[0u8;12];7];
        for i in 0..7 {
            let h=&mut headers[i];
            h[0..4].copy_from_slice(&2u32.to_le_bytes());
            h[4..6].copy_from_slice(&2u16.to_le_bytes());
            h[6..8].copy_from_slice(&1u16.to_le_bytes());
            h[9]=if i%2==0 {0x21} else {0x20};
            h[16..20].copy_from_slice(&(old[i].as_ptr() as u32).to_le_bytes());
            h[52..56].copy_from_slice(&2u32.to_le_bytes());
            weapon[0xbc/4+i+if i>=5 {2}else{0}]=h.as_mut_ptr() as u32;
        }
        weapon[0xd0/4]=0x12345678;weapon[0xd4/4]=0x23456789;
        weapon[0x388/4]=318;weapon[0x38c/4]=3;
        let before=weapon;
        let original=headers;
        FREED.with(|b|b.borrow_mut().clear());
        BUFFERS.with(|b|*b.borrow_mut()=new[..6].iter_mut().rev().map(|p|p.as_mut_ptr() as u32).collect());
        assert_eq!(run(weapon.as_mut_ptr() as u32),123);
        assert_eq!(weapon,before);
        assert_eq!(headers,original);
        FREED.with(|b|assert_eq!(b.borrow().len(),6));
        FREED.with(|b|b.borrow_mut().clear());
        BUFFERS.with(|b|*b.borrow_mut()=new.iter_mut().rev().map(|p|p.as_mut_ptr() as u32).collect());
        assert_eq!(run(weapon.as_mut_ptr() as u32),456);
        assert_eq!(weapon[0x388/4],317);
        assert_eq!(weapon[0x38c/4],5);
        assert_eq!(&weapon[0xd0/4..0xd8/4],&before[0xd0/4..0xd8/4]);
        for i in 0..7 {
            assert_eq!(&headers[i][4..8],&[3,0,2,0]);
            if i%2==0 {
                assert_eq!(new[i],[1,2,1,2,3,4,1,2,1,2,3,4]);
            }else{
                assert_eq!(&new[i][..6],&[1,1,2,1,1,2]);
            }
        }
        FREED.with(|b|assert_eq!(b.borrow().len(),7));
        CALLS.with(|v|assert_eq!(v.get(),4));
    }

    #[test]
    fn shield_child_geometry_uses_committed_dpi_and_preserves_source_config() {
        // Synthetic original binders only capture the fields they consume.
        extern "fastcall" fn text(cfg:*const u32,out:*mut i32,a:u32,b:u32,c:u32)->u32 {
            assert_eq!((a,b,c),(0,0,0));
            unsafe {
                let data=*cfg.add(1) as *const i32;
                *out=*data.add(3);
                *out.add(1)=*data.add(5);
                *out.add(2)=*data.add(7);
            }
            1
        }
        extern "fastcall" fn gauge(cfg:*const u32,out:*mut i32,a:u32,b:u32,c:u32,d:u32)->u32 {
            assert_eq!((a,b,c,d),(0,0,0,0));
            unsafe {
                let data=*cfg.add(1) as *const i32;
                for (i,field) in [3,5,7,9].into_iter().enumerate(){*out.add(i)=*data.add(field);}
            }
            1
        }
        let mut memory=LiveMemory::default();
        let mut data=[0i32;10];
        data[1]=4;data[3]=-3;data[5]=5;data[7]=9;data[9]=14;
        let before=data;
        let cfg=[4u32,data.as_ptr() as u32];
        let mut out=[0i32;4];
        for (is_gauge,target) in [(false,text as *const () as u32),(true,gauge as *const () as u32)] {
            let child=memory.map_thunks(&LiveMemory::shield_child_code(is_gauge,target).unwrap()).unwrap();
            for scale in [100u32,150,200] {
                // Reproduce the outer initializer's stack local and ABI.
                let mut shim=vec![0x83,0xec,0x20,0xc7,0x44,0x24,0x1c];
                shim.extend_from_slice(&scale.to_le_bytes());
                for _ in 0..(if is_gauge{4}else{3}){shim.extend_from_slice(&[0x6a,0]);}
                shim.push(0xb8);shim.extend_from_slice(&child.to_le_bytes());
                shim.extend_from_slice(&[0xff,0xd0,0x83,0xc4,0x20,0xc3]);
                let invoke:extern "fastcall" fn(*const u32,*mut i32)->u32=unsafe{
                    std::mem::transmute(memory.map_thunks(&shim).unwrap())
                };
                assert_eq!(invoke(cfg.as_ptr(),out.as_mut_ptr()),1);
                let expected=match (is_gauge,scale) {
                    (false,100)=>[-3,5,9], (false,150)=>[-3,8,14], (false,200)=>[-3,10,18],
                    (true,100)=>[-3,5,9], (true,150)=>[-5,8,14], (true,200)=>[-6,10,19],
                    _=>unreachable!(),
                };
                assert_eq!(&out[..3],&expected);
                if is_gauge{assert_eq!(out[3],match scale{100=>14,150=>22,200=>29,_=>unreachable!()});}
                assert_eq!(data,before);
            }
        }
    }

    #[test]
    fn decoded_menu_animation_uses_same_scaled_restore_bounds_and_pixels(){
        use std::cell::RefCell;
        thread_local!{static FRAME:RefCell<(i32,i32,u32,u32,Vec<u16>)>=RefCell::new((0,0,0,0,Vec::new()));}
        extern "fastcall" fn draw(p:u32,x:i32,y:i32,key:u32,rect:u32)->u32{
            assert_eq!((key,rect),(0,0));
            let h=unsafe{std::slice::from_raw_parts(p as *const u32,14)};
            let w=h[1]&0xffff;let hgt=h[1]>>16;
            assert_eq!(h[13],w);
            let pixels=unsafe{std::slice::from_raw_parts(h[4] as *const u16,(w*hgt) as usize)}.to_vec();
            FRAME.with(|f|*f.borrow_mut()=(x,y,w,hgt,pixels));
            77
        }
        extern "thiscall" fn bounds(p:u32,r:*const [i32;4]){
            let o=unsafe{std::slice::from_raw_parts_mut(p as *mut i32,16)};
            o[8..12].copy_from_slice(unsafe{&*r});
        }
        let mut m=LiveMemory::default();
        let mut v=vec![0u8;4096];
        v[0x264..0x268].copy_from_slice(&(bounds as *const () as u32).to_le_bytes());
        m.map_image(0x004d4000,&v,&[1]).unwrap();
        let mut scratch=[0u16;24];
        let (code,off)=LiveMemory::menu_anim_code(200,1000,800,scratch.as_mut_ptr() as u32,draw as *const () as u32).unwrap();
        let thunk=m.map_thunks(&code).unwrap();
        // ECX=object, EDX=animation, stack=x,y: match 4bfead's ESI
        // object, ECX decoded header, EDX x and three stack arguments.
        let mut a=vec![0x56,0x89,0xce,0x89,0xd1,0x8b,0x54,0x24,0x08,0x6a,0,0x6a,0,0xff,0x74,0x24,0x14,0xb8];
        a.extend_from_slice(&thunk.to_le_bytes());
        a.extend_from_slice(&[0xff,0xd0,0x5e,0xc2,8,0]);
        let run:extern "fastcall" fn(u32,u32,i32,i32)->u32=unsafe{std::mem::transmute(m.map_thunks(&a).unwrap())};
        let mut b=vec![0x56,0x89,0xce,0x52,0xb8];
        b.extend_from_slice(&(thunk+off).to_le_bytes());
        b.extend_from_slice(&[0xff,0xd0,0x5e,0xc3]);
        let set:extern "fastcall" fn(u32,*mut [i32;4])=unsafe{std::mem::transmute(m.map_thunks(&b).unwrap())};
        let mut info=[0u16;20];info[7]=16;
        let pixels=[1u16,2,3,4,5,6];
        let mut header=[0u32;20];header[0]=12;header[1]=3|(2<<16);
        header[4]=pixels.as_ptr() as u32;header[13]=3;header[18]=info.as_mut_ptr() as u32;
        let before=header;
        let mut object=[0u32;81];object[0]=0x004d4248;object[13]=header.as_mut_ptr() as u32;
        let addr=object.as_mut_ptr() as u32;
        for (x,y,enabled) in [(10,20,true),(995,20,false),(10,797,false)]{
            object[5]=x as u32;object[6]=y as u32;
            let mut rect=[x,y,x+3,y+2];
            set(addr,&mut rect);
            let (w,h)=if enabled{(6,4)}else{(3,2)};
            assert_eq!(rect,[x,y,x+w,y+h]);
            assert_eq!(run(addr,header.as_mut_ptr() as u32,x,y),77);
            FRAME.with(|f|{
                let f=f.borrow();
                assert_eq!((f.0,f.1,f.2,f.3),(x,y,w as u32,h as u32));
                if enabled{assert_eq!(f.4,[1,1,2,2,3,3,1,1,2,2,3,3,4,4,5,5,6,6,4,4,5,5,6,6]);}
                else{assert_eq!(f.4,pixels);}
            });
            assert_eq!(header,before);
        }
        // A different decoded frame must be read afresh, not cached.
        let pixels2=[6u16,5,4,3,2,1];header[4]=pixels2.as_ptr() as u32;
        object[5]=10;object[6]=20;
        assert_eq!(run(addr,header.as_mut_ptr() as u32,10,20),77);
        FRAME.with(|f|assert_eq!(&f.borrow().4[..6],&[6,6,5,5,4,4]));
    }


    #[test]
    fn leaf_button_scales_all_bitmap_states_and_restore_bounds_atomically(){
        use std::cell::{Cell,RefCell};
        thread_local!{
            static BUFFERS:RefCell<Vec<u32>>=const{RefCell::new(Vec::new())};
            static FREED:RefCell<Vec<u32>>=const{RefCell::new(Vec::new())};
            static REFRESH:Cell<u32>=const{Cell::new(0)};
        }
        extern "C" fn alloc(_:u32)->u32{BUFFERS.with(|b|b.borrow_mut().pop().unwrap_or(0))}
        extern "C" fn release(p:u32){FREED.with(|b|b.borrow_mut().push(p));}
        extern "fastcall" fn refresh(p:u32){
            REFRESH.with(|v|v.set(v.get()+1));
            let o=unsafe{std::slice::from_raw_parts_mut(p as *mut u32,0x14c/4)};
            let h=unsafe{std::slice::from_raw_parts(o[0x3c/4] as *const u16,4)};
            o[0xcc/4]=o[0x14/4];o[0xd0/4]=o[0x18/4];
            o[0xd4/4]=o[0xcc/4]+u32::from(h[2]);
            o[0xd8/4]=o[0xd0/4]+u32::from(h[3]);
        }
        let mut m=LiveMemory::default();
        // Original +0x80 is a no-op, so the relocated hook must still tail
        // dispatch there for rejected states and successful transactions.
        let mut page=vec![0u8;4096];
        page[0xe80..0xe83].copy_from_slice(&[0x31,0xc0,0xc3]);
        m.map_image(0x00404000,&page,&[5]).unwrap();
        let mut vt=[0u32;33];
        vt[0x7c/4]=0x004b59f0;vt[0x80/4]=0x00404e80;
        vt[0x2c/4]=0x004b5350;vt[0xc/4]=0x004b3dd0;
        vt[0x20/4]=refresh as *const () as u32;
        let malloc=alloc as *const () as u32;
        let free=release as *const () as u32;
        let code=LiveMemory::ui_group_code(200,4,0,[0,0],
            Some([&malloc as *const u32 as u32,&free as *const u32 as u32])).unwrap();
        let group=m.map_thunks(&code).unwrap();
        let layout=m.map_thunks(&LiveMemory::menu_layout_code(200,100,80).unwrap()).unwrap();
        let code=LiveMemory::menu_button_code(200,100,80,group,layout).unwrap();
        let run:extern "fastcall" fn(u32)->u32=unsafe{std::mem::transmute(m.map_thunks(&code).unwrap())};
        let mut object=[0u32;0x17c/4];
        object[0]=vt.as_ptr() as u32;
        object[0x34/4]=1;
        object[0x14/4]=10;object[0x18/4]=20;
        let mut parent=[0u16;28];parent[2]=100;parent[3]=80;
        object[0x1c/4]=parent.as_ptr() as u32;
        object[0x20/4]=10;object[0x24/4]=20;object[0x28/4]=12;object[0x2c/4]=21;
        let old=[[1u8,2],[3,4],[5,6],[7,8]];
        let mut headers=[[0u32;14];4];
        let mut new=[[0u8;8];4];
        for (i,offset) in [0xdc,0xe0,0xe4,0xf4].into_iter().enumerate(){
            let h=&mut headers[i];
            h[0]=2;h[1]=0x00010002;h[2]=0x2000;
            h[4]=old[i].as_ptr() as u32;h[13]=2;
            object[offset/4]=h.as_mut_ptr() as u32;
        }
        object[0x3c/4]=object[0xdc/4];
        let original=headers;
        let original_object=object;
        let first=new[0].as_mut_ptr() as u32;
        BUFFERS.with(|b|*b.borrow_mut()=vec![first]);
        assert_eq!(run(object.as_mut_ptr() as u32),0);
        assert_eq!(headers,original);assert_eq!(object,original_object);
        FREED.with(|b|assert_eq!(&*b.borrow(),&[first]));
        REFRESH.with(|v|assert_eq!(v.get(),0));
        FREED.with(|b|b.borrow_mut().clear());
        // Unequal state dimensions and a too-small parent are rejected
        // before allocation. No partially enlarged clickable control.
        headers[1][1]=0x00010003;
        run(object.as_mut_ptr() as u32);
        headers[1]=original[1];
        parent[2]=13;
        run(object.as_mut_ptr() as u32);
        parent[2]=100;
        assert_eq!(object,original_object);assert_eq!(headers,original);
        FREED.with(|b|assert!(b.borrow().is_empty()));
        BUFFERS.with(|b|*b.borrow_mut()=new.iter_mut().rev().map(|p|p.as_mut_ptr() as u32).collect());
        assert_eq!(run(object.as_mut_ptr() as u32),0);
        for i in 0..4{
            assert_eq!(headers[i][1],0x00020004);
            assert_eq!(headers[i][4],new[i].as_ptr() as u32);
            assert_eq!(new[i],[old[i][0],old[i][0],old[i][1],old[i][1],old[i][0],old[i][0],old[i][1],old[i][1]]);
        }
        assert_eq!(&object[0x20/4..0x30/4],&[10,20,14,22]);
        assert_eq!(&object[0xcc/4..0xdc/4],&[10,20,14,22]);
        assert_eq!(object[0x3c/4],original_object[0x3c/4]);
        REFRESH.with(|v|assert_eq!(v.get(),1));
        FREED.with(|b|assert_eq!(&*b.borrow(),&[old[3].as_ptr() as u32,old[2].as_ptr() as u32,old[1].as_ptr() as u32,old[0].as_ptr() as u32]));

        // Cached explicit MOUSERECT variant retains non-owning state aliases.
        headers=original;object=original_object;
        vt[0x7c/4]=0x004b8850;vt[0x2c/4]=0x004b8af0;
        object[0x158/4]=1;
        object[0x16c/4]=object[0xf4/4];
        object[0x170/4]=object[0x3c/4];
        object[0x174/4]=object[0xf4/4];
        object[0x178/4]=object[0xe4/4];
        object[0x15c/4]=9;object[0x160/4]=20;object[0x164/4]=12;object[0x168/4]=21;
        FREED.with(|b|b.borrow_mut().clear());
        BUFFERS.with(|b|*b.borrow_mut()=new.iter_mut().rev().map(|p|p.as_mut_ptr() as u32).collect());
        assert_eq!(run(object.as_mut_ptr() as u32),0);
        assert_eq!(headers,original);
        assert_eq!(object[0x15c/4],9);
        FREED.with(|b|assert!(b.borrow().is_empty()));
        object[0x15c/4]=11;
        assert_eq!(run(object.as_mut_ptr() as u32),0);
        assert_eq!(&object[0x15c/4..0x16c/4],&[12,20,14,22]);
        assert_eq!(&object[0x20/4..0x30/4],&[10,20,14,22]);
        assert_eq!(object[0x16c/4],object[0xf4/4]);
        assert_eq!(object[0x170/4],object[0x3c/4]);
        for h in &headers {assert_eq!(h[1],0x00020004);}
        REFRESH.with(|v|assert_eq!(v.get(),2));

        // Centered explicit variant: preserve center=(11,20) and move
        // the explicit hit rectangle and background restore in lockstep.
        headers=original;object=original_object;
        object[0x48/4]=1;
        object[0x158/4]=1;
        object[0x16c/4]=object[0xf4/4];
        object[0x170/4]=object[0x3c/4];
        object[0x174/4]=object[0xf4/4];
        object[0x178/4]=object[0xe4/4];
        object[0x15c/4]=11;object[0x160/4]=20;
        object[0x164/4]=12;object[0x168/4]=21;
        let centered=object;
        FREED.with(|b|b.borrow_mut().clear());
        BUFFERS.with(|b|*b.borrow_mut()=vec![first]);
        run(object.as_mut_ptr() as u32);
        assert_eq!(object,centered);
        assert_eq!(headers,original);
        REFRESH.with(|v|assert_eq!(v.get(),2));
        FREED.with(|b|b.borrow_mut().clear());
        BUFFERS.with(|b|*b.borrow_mut()=new.iter_mut().rev().map(|p|p.as_mut_ptr() as u32).collect());
        run(object.as_mut_ptr() as u32);
        assert_eq!(&object[0x14/4..0x1c/4],&[9,19]);
        assert_eq!(&object[0x20/4..0x30/4],&[9,19,13,21]);
        assert_eq!(&object[0xcc/4..0xdc/4],&[9,19,13,21]);
        assert_eq!(&object[0x15c/4..0x16c/4],&[11,19,13,21]);
        REFRESH.with(|v|assert_eq!(v.get(),3));

        // Center too close to the canvas edge: refuse the whole batch,
        // including the restored background and hit rectangle.
        headers=original;object=original_object;
        vt[0x7c/4]=0x004b59f0;vt[0x2c/4]=0x004b5350;
        object[0x48/4]=1;
        object[0x14/4]=0;object[0x20/4]=0;object[0x28/4]=2;
        let edge=object;
        FREED.with(|b|b.borrow_mut().clear());
        run(object.as_mut_ptr() as u32);
        assert_eq!(object,edge);
        assert_eq!(headers,original);
        FREED.with(|b|assert!(b.borrow().is_empty()));

        // The fourth (disabled) label vector used to bypass the empty
        // label guard. Exercise it with a verified text-object layout,
        // already scaled font metrics and a real position callback.
        extern "thiscall" fn label_position(p:u32,x:i32,y:i32){
            let o=unsafe{std::slice::from_raw_parts_mut(p as *mut i32,0x2c0/4)};
            o[0x14/4]=x;o[0x18/4]=y;
        }
        extern "fastcall" fn label_measure(p:u32){
            let o=unsafe{std::slice::from_raw_parts_mut(p as *mut u32,0x2c0/4)};
            o[0x25c/4]=2;o[0x260/4]=2;o[0x270/4]=0;
        }
        let mut page=vec![0u8;4096];
        page[0x388+0xc..0x388+0x10].copy_from_slice(&(label_position as *const () as u32).to_le_bytes());
        page[0x388+0x90..0x388+0x94].copy_from_slice(&(label_measure as *const () as u32).to_le_bytes());
        m.map_image(0x004cd000,&page,&[1]).unwrap();
        let mut label=[0u32;0x2c0/4];label[0]=0x004cd388;
        label[0x14/4]=11;label[0x18/4]=20;label[0x270/4]=1;
        let mut labels=[label.as_mut_ptr() as u32];
        let begin=labels.as_mut_ptr() as u32;
        headers=original;object=original_object;
        object[0x140/4]=begin;object[0x144/4]=begin+4;object[0x148/4]=begin+4;
        let labelled=object;
        BUFFERS.with(|b|*b.borrow_mut()=vec![first]);
        run(object.as_mut_ptr() as u32);
        assert_eq!(headers,original);assert_eq!(object,labelled);
        assert_eq!(&label[0x14/4..0x1c/4],&[11,20]);
        assert_eq!(label[0x270/4],0);
        REFRESH.with(|v|assert_eq!(v.get(),3));
        FREED.with(|b|b.borrow_mut().clear());
        // An oversized rendered label cannot fit the enlarged artwork.
        label[0x25c/4]=3;
        BUFFERS.with(|b|*b.borrow_mut()=new.iter_mut().rev().map(|p|p.as_mut_ptr() as u32).collect());
        run(object.as_mut_ptr() as u32);
        assert_eq!(headers,original);assert_eq!(object,labelled);
        FREED.with(|b|assert!(b.borrow().is_empty()));
        label[0x25c/4]=2;
        run(object.as_mut_ptr() as u32);
        assert_eq!(&label[0x14/4..0x1c/4],&[12,20]);
        assert_eq!(&object[0x20/4..0x30/4],&[10,20,14,22]);
        assert_eq!(&object[0xcc/4..0xdc/4],&[10,20,14,22]);
        REFRESH.with(|v|assert_eq!(v.get(),4));

        // A right-aligned label ends at the anchor, not anchor+width.
        // The bitmap-backed alternate binder uses the same placement,
        // and its independently configured pointer rectangle scales once.
        headers=original;object=labelled;
        vt[0x7c/4]=0x004b8850;vt[0x2c/4]=0x004b8af0;
        object[0x158/4]=1;
        object[0x16c/4]=object[0xf4/4];
        object[0x170/4]=object[0x3c/4];
        object[0x174/4]=object[0xf4/4];
        object[0x178/4]=object[0xe4/4];
        object[0x15c/4]=10;object[0x160/4]=20;object[0x164/4]=12;object[0x168/4]=21;
        label[0x144/4]=2;label[0x14/4]=11;label[0x25c/4]=3;
        let before=object;
        FREED.with(|b|b.borrow_mut().clear());
        BUFFERS.with(|b|*b.borrow_mut()=new.iter_mut().rev().map(|p|p.as_mut_ptr() as u32).collect());
        run(object.as_mut_ptr() as u32);
        assert_eq!(object,before);assert_eq!(headers,original);
        FREED.with(|b|assert!(b.borrow().is_empty()));
        label[0x14/4]=12;label[0x25c/4]=2;
        run(object.as_mut_ptr() as u32);
        assert_eq!(&label[0x14/4..0x1c/4],&[14,20]);
        assert_eq!(&object[0x15c/4..0x16c/4],&[10,20,14,22]);
        REFRESH.with(|v|assert_eq!(v.get(),5));

        headers=original;object=labelled;
        vt[0x7c/4]=0x004b59f0;vt[0x2c/4]=0x004b5350;
        label[0x144/4]=1;label[0x14/4]=11;label[0x25c/4]=3;
        BUFFERS.with(|b|*b.borrow_mut()=new.iter_mut().rev().map(|p|p.as_mut_ptr() as u32).collect());
        run(object.as_mut_ptr() as u32);
        assert_eq!(&label[0x14/4..0x1c/4],&[12,20]);
        assert_eq!(&object[0xcc/4..0xdc/4],&[10,20,14,22]);
        REFRESH.with(|v|assert_eq!(v.get(),6));
    }

    #[test]
    fn text_only_menu_labels_share_canvas_and_commit_all_states(){
        extern "thiscall" fn set_position(p:u32,x:i32,y:i32){
            let o=unsafe{std::slice::from_raw_parts_mut(p as *mut i32,0x2c0/4)};
            o[0x14/4]=x;o[0x18/4]=y;
        }
        let mut m=LiveMemory::default();
        let mut page=vec![0u8;4096];
        page[0x388+0xc..0x388+0x10].copy_from_slice(&(set_position as *const () as u32).to_le_bytes());
        m.map_image(0x004cd000,&page,&[1]).unwrap();
        let mut vt=[0u32;33];vt[0x7c/4]=0x004b59f0;vt[0x80/4]=0x00404e80;
        let mut obj=[0u32;0x17c/4];obj[0]=vt.as_ptr() as u32;
        let mut a=[0u32;0x2c0/4];a[0]=0x004cd388;a[0x14/4]=120;a[0x18/4]=400;
        a[0x25c/4]=30;a[0x260/4]=12;a[0x144/4]=2;
        let mut b=a;b[0x14/4]=150;b[0x18/4]=420;b[0x144/4]=1;b[0x25c/4]=31;
        let va=[a.as_mut_ptr() as u32];let vb=[b.as_mut_ptr() as u32];
        for (off,ptr) in [(0x110,va.as_ptr() as u32),(0x140,vb.as_ptr() as u32)]{
            obj[off/4]=ptr;obj[off/4+1]=ptr+4;obj[off/4+2]=ptr+4;
        }
        let layout=m.map_thunks(&LiveMemory::menu_layout_code(200,1920,1080).unwrap()).unwrap();
        let (code,_)=LiveMemory::text_layout_code(1920,1080,layout).unwrap();
        let run:extern "fastcall" fn(u32)=unsafe{std::mem::transmute(m.map_thunks(&code).unwrap())};
        b[0x25c/4]=1000;
        run(obj.as_mut_ptr() as u32);
        assert_eq!(&a[0x14/4..0x1c/4],&[120,400]);
        assert_eq!(&b[0x14/4..0x1c/4],&[150,420]);
        b[0x25c/4]=31;
        run(obj.as_mut_ptr() as u32);
        assert_eq!(&a[0x14/4..0x1c/4],&[240,260]);
        assert_eq!(&b[0x14/4..0x1c/4],&[300,300]);
        obj[0xe0/4]=1; // Mixed bitmap states belong to the bitmap transaction.
        run(obj.as_mut_ptr() as u32);
        assert_eq!(&a[0x14/4..0x1c/4],&[240,260]);
    }

    #[test]
    fn command_set_future_labels_and_name_caret_follow_committed_button_layout(){
        use std::cell::RefCell;
        thread_local!{static BUFS:RefCell<Vec<u32>>=const{RefCell::new(Vec::new())};}
        extern "C" fn alloc(_:u32)->u32{BUFS.with(|b|b.borrow_mut().pop().unwrap_or(0))}
        extern "C" fn free(_:u32){}
        extern "fastcall" fn refresh(_:u32){}
        extern "thiscall" fn position(p:u32,x:u32,y:u32){unsafe{*(p as *mut u32).add(5)=x;*(p as *mut u32).add(6)=y;}}
        let mut m=LiveMemory::default();let mut code_page=[0u8;4096];code_page[0xe80]=0xc3;
        m.map_image(0x00404000,&code_page,&[5]).unwrap();
        let mut page=[0u8;4096];
        for (off,val) in [(0xc,0x004b3dd0u32),(0x20,refresh as *const () as u32),(0x2c,0x004b5350),
            (0x78,0x004b5740),(0x7c,0x004b82e0),(0x80,0x00404e80)]{
            page[0x640+off..0x644+off].copy_from_slice(&val.to_le_bytes());
        }
        page[0x394..0x398].copy_from_slice(&(position as *const () as u32).to_le_bytes());
        m.map_image(0x004cd000,&page,&[1]).unwrap();
        let mut page=[0u8;4096];
        for (off,val) in [(0xc,0x004b3dd0u32),(0x20,refresh as *const () as u32),(0x2c,0x004b5350),
            (0x7c,0x004b59f0),(0x80,0x00404e80)]{
            page[0x290+off..0x294+off].copy_from_slice(&val.to_le_bytes());
        }
        m.map_image(0x004d0000,&page,&[1]).unwrap();
        let malloc=alloc as *const () as u32;let release=free as *const () as u32;
        let group=m.map_thunks(&LiveMemory::ui_group_code(200,21,0,[0,0],
            Some([&malloc as *const u32 as u32,&release as *const u32 as u32])).unwrap()).unwrap();
        let layout=m.map_thunks(&LiveMemory::menu_layout_code(200,1920,1080).unwrap()).unwrap();
        let code=LiveMemory::menu_button_code(200,1920,1080,group,layout).unwrap();
        let run:extern "fastcall" fn(u32)->u32=unsafe{std::mem::transmute(m.map_thunks(&code).unwrap())};
        let old=[vec![4u8;80*24],vec![8u8;80*24]];
        let mut new=[vec![0u8;160*48],vec![0u8;160*48]];
        let mut hdr=[[0u32;14];2];
        let mut obj=[0u32;0x374/4];obj[0]=0x004cd640;
        obj[5]=156;obj[6]=345;obj[0xbc/4]=156;obj[0xc0/4]=345;obj[0x34/4]=1;
        obj[0x160/4]=10;obj[0x164/4]=6;
        for (i,off) in [0xdc,0xe4].into_iter().enumerate(){
            let h=&mut hdr[i];h[0]=80*24;h[1]=80|(24<<16);h[2]=0x2000;h[4]=old[i].as_ptr() as u32;h[13]=80;
            obj[off/4]=h.as_mut_ptr() as u32;
        }
        obj[0x3c/4]=obj[0xdc/4];
        let before=obj;let original=hdr;
        BUFS.with(|b|*b.borrow_mut()=vec![new[0].as_mut_ptr() as u32]);
        run(obj.as_mut_ptr() as u32);assert_eq!(obj,before);assert_eq!(hdr,original);
        BUFS.with(|b|*b.borrow_mut()=new.iter_mut().rev().map(|p|p.as_mut_ptr() as u32).collect());
        run(obj.as_mut_ptr() as u32);
        assert_eq!(&obj[5..7],&[312,150]);assert_eq!(&obj[0xbc/4..0xc4/4],&[312,150]);
        assert_eq!(&obj[0x160/4..0x168/4],&[20,12]);assert_eq!(obj[0x150/4],0);
        assert_eq!(obj[0xbc/4]+obj[0x160/4],332);assert_eq!(obj[0xc0/4]+obj[0x164/4],162);
        for h in &hdr{assert_eq!(h[1],160|(48<<16));}
        // NAME's existing empty label is positioned before character entry
        // begins. The later caret draws at the provider-measured endpoint.
        hdr=original;obj=before;obj[0]=0x004d0290;obj[5]=180;obj[6]=383;
        obj[0xbc/4]=180;obj[0xc0/4]=383;obj[0x260/4]=0x004d3500;
        obj[0x14c/4]=0x004d3608;
        let mut label=[0u32;0x2c0/4];label[0]=0x004cd388;label[5]=194;label[6]=387;
        let labels=[label.as_mut_ptr() as u32];
        obj[0x110/4]=labels.as_ptr() as u32;obj[0x114/4]=obj[0x110/4]+4;obj[0x118/4]=obj[0x114/4];
        let before=obj;let initial=label;
        run(obj.as_mut_ptr() as u32);assert_eq!(obj,before);assert_eq!(label,initial);assert_eq!(hdr,original);
        BUFS.with(|b|*b.borrow_mut()=new.iter_mut().rev().map(|p|p.as_mut_ptr() as u32).collect());
        run(obj.as_mut_ptr() as u32);
        assert_eq!(&obj[5..7],&[360,226]);assert_eq!(&label[5..7],&[388,234]);
        assert_eq!(obj[0x368/4],1);assert_eq!(obj[0x14c/4],before[0x14c/4]);
        assert_eq!(obj[0x370/4],before[0x370/4]);assert_eq!(obj[0x260/4],before[0x260/4]);
    }

    #[test]
    fn command_list_scales_owned_states_anchor_and_row_spacing_together(){
        use std::cell::RefCell;
        thread_local!{static BUFS:RefCell<Vec<u32>>=const{RefCell::new(Vec::new())};}
        extern "C" fn alloc(_:u32)->u32{BUFS.with(|b|b.borrow_mut().pop().unwrap_or(0))}
        extern "C" fn free(_:u32){}
        let mut m=LiveMemory::default();
        let mut vt=[0u32;34];vt[0xc/4]=0x004b3dd0;vt[0x2c/4]=0x004b70b0;vt[0x7c/4]=0x004b8de0;
        let malloc=alloc as *const () as u32;let release=free as *const () as u32;
        let group=m.map_thunks(&LiveMemory::ui_group_code(200,3,0,[0,0],
            Some([&malloc as *const u32 as u32,&release as *const u32 as u32])).unwrap()).unwrap();
        let layout=m.map_thunks(&LiveMemory::menu_layout_code(200,1920,1080).unwrap()).unwrap();
        let code=LiveMemory::menu_list_code(200,1920,1080,group,layout).unwrap();
        let run:extern "fastcall" fn(u32)->u32=unsafe{std::mem::transmute(m.map_thunks(&code).unwrap())};
        let mut obj=[0u32;0x44c/4];obj[0]=vt.as_ptr() as u32;obj[0x34/4]=1;
        obj[0xbc/4]=259;obj[0xc0/4]=441;obj[5]=252;obj[6]=438;
        obj[0x42c/4]=15;obj[0x438/4]=(-25f32).to_bits();obj[0x440/4]=18f32.to_bits();
        obj[0x164/4]=7;obj[0x168/4]=2;
        let old=[[1u8,2],[3,4],[5,6]];let mut headers=[[0u32;14];3];let mut new=[[0u8;8];3];
        for (i,offset) in [0xdc,0xe4,0xf4].into_iter().enumerate(){
            let h=&mut headers[i];h[0]=2;h[1]=0x00010002;h[2]=0x2000;h[4]=old[i].as_ptr() as u32;h[13]=2;
            obj[offset/4]=h.as_mut_ptr() as u32;
        }
        obj[0x3c/4]=obj[0xdc/4];obj[0x158/4]=obj[0xdc/4];
        obj[0xcc/4..0xdc/4].copy_from_slice(&[252,438,254,439]);
        let mut restore=[0u16;28];restore[2]=1920;restore[3]=1080;obj[0x1c/4]=restore.as_ptr() as u32;
        let before=obj;let original=headers;
        BUFS.with(|b|*b.borrow_mut()=vec![new[0].as_mut_ptr() as u32]);
        assert_eq!(run(obj.as_mut_ptr() as u32),0);assert_eq!(obj,before);assert_eq!(headers,original);
        BUFS.with(|b|*b.borrow_mut()=new.iter_mut().rev().map(|p|p.as_mut_ptr() as u32).collect());
        assert_eq!(run(obj.as_mut_ptr() as u32),1);
        assert_eq!(&obj[0xbc/4..0xc4/4],&[518,342]);assert_eq!(&obj[5..7],&[504,336]);
        assert_eq!(&obj[0xcc/4..0xdc/4],&[504,336,508,338]);
        assert_eq!(&obj[0x20/4..0x30/4],&[504,336,508,338]);
        assert_eq!(obj[0x42c/4],30);assert_eq!(f32::from_bits(obj[0x438/4]),-50.0);
        assert_eq!(f32::from_bits(obj[0x440/4]),36.0);
        assert_eq!(obj[0x164/4],7);assert_eq!(obj[0x168/4],2);
        assert_eq!(obj[0x3c/4],before[0x3c/4]);assert_eq!(obj[0x158/4],before[0x158/4]);
        for i in 0..3{assert_eq!(headers[i][1],0x00020004);assert_eq!(new[i],[old[i][0],old[i][0],old[i][1],old[i][1],old[i][0],old[i][0],old[i][1],old[i][1]]);}
        // Text-only command column, no art to allocate or cache to invent.
        obj=before;
        for off in [0x3c,0xdc,0xe4,0xf4,0x158,0x1c]{obj[off/4]=0;}
        obj[5]=165;obj[6]=441;obj[0xbc/4]=165;obj[0xc0/4]=441;
        obj[0xcc/4..0xdc/4].fill(0);
        let text_original=obj;
        obj[0x438/4]=(-24f32).to_bits();
        assert_eq!(run(obj.as_mut_ptr() as u32),0);
        obj[0x438/4]=(-25f32).to_bits();assert_eq!(obj,text_original);
        assert_eq!(run(obj.as_mut_ptr() as u32),1);
        assert_eq!(&obj[5..7],&[330,342]);assert_eq!(&obj[0xbc/4..0xc4/4],&[330,342]);
        assert_eq!(obj[0x42c/4],30);assert_eq!(&obj[0xcc/4..0xdc/4],&[0;4]);
        BUFS.with(|b|assert!(b.borrow().is_empty()));
    }

    #[test]
    fn radio_child_binder_runs_owned_art_transaction_before_selection(){
        use std::cell::{Cell,RefCell};
        thread_local!{
            static BUFS:RefCell<Vec<u32>>=const{RefCell::new(Vec::new())};
            static CALLS:Cell<u32>=const{Cell::new(0)};
        }
        extern "C" fn alloc(_:u32)->u32{BUFS.with(|b|b.borrow_mut().pop().unwrap_or(0))}
        extern "C" fn free(_:u32){}
        extern "fastcall" fn refresh(_:u32){}
        extern "thiscall" fn bind(p:u32,a:u32,b:u32)->u32{
            assert_eq!((a,b),(0x1234,0x5678));
            CALLS.with(|c|c.set(c.get()+1));
            // Parent and child index are still unpublished at the bind site.
            unsafe{assert_eq!(*(p as *const u32).add(0x150/4),0);}
            1
        }
        let mut m=LiveMemory::default();
        let mut page=[0u8;4096];page[0xe80]=0xc3;
        m.map_image(0x00404000,&page,&[5]).unwrap();
        let mut vt=[0u32;33];
        vt[0xc/4]=0x004b3dd0;vt[0x20/4]=refresh as *const () as u32;
        vt[0x2c/4]=0x004b8af0;vt[0x7c/4]=0x004b8850;vt[0x80/4]=0x00404e80;
        let mut call_vt=vt;call_vt[0x7c/4]=bind as *const () as u32;
        let malloc=alloc as *const () as u32;let release=free as *const () as u32;
        let group=m.map_thunks(&LiveMemory::ui_group_code(200,21,0,[0,0],
            Some([&malloc as *const u32 as u32,&release as *const u32 as u32])).unwrap()).unwrap();
        let layout=m.map_thunks(&LiveMemory::menu_layout_code(200,1920,1080).unwrap()).unwrap();
        let button=m.map_thunks(&LiveMemory::menu_button_code(200,1920,1080,group,layout).unwrap()).unwrap();
        let radio=m.map_thunks(&LiveMemory::menu_radio_child_code(button)).unwrap();
        // The actual hook has ESI=address of the parent's child slot,
        // ECX=child, EDX=virtual binder table, and two stacked arguments.
        let mut shim=vec![0x56,0x89,0xce,0x8b,0x0e,0x68,0x78,0x56,0,0,0x68,0x34,0x12,0,0,0xb8];
        shim.extend_from_slice(&radio.to_le_bytes());
        shim.extend_from_slice(&[0xff,0xd0,0x5e,0xc3]);
        let run:extern "fastcall" fn(u32,u32)->u32=unsafe{std::mem::transmute(m.map_thunks(&shim).unwrap())};
        let mut obj=[0u32;0x17c/4];obj[0]=vt.as_ptr() as u32;obj[0x34/4]=1;obj[5]=205;obj[6]=610;
        obj[0x158/4]=1;
        obj[0x15c/4..0x16c/4].copy_from_slice(&[205,610,207,611]);
        let old=[[1u8,2],[3,4],[5,6]];let mut headers=[[0u32;14];3];let mut new=[[0u8;8];3];
        for (i,offset) in [0xdc,0xe4,0xf4].into_iter().enumerate(){
            let h=&mut headers[i];h[0]=2;h[1]=0x00010002;h[2]=0x2000;h[4]=old[i].as_ptr() as u32;h[13]=2;
            obj[offset/4]=h.as_mut_ptr() as u32;
        }
        obj[0x3c/4]=obj[0xdc/4];obj[0x170/4]=obj[0xdc/4];obj[0x178/4]=obj[0xe4/4];
        obj[0x16c/4]=obj[0xf4/4];obj[0x174/4]=obj[0xf4/4];
        let slot=obj.as_mut_ptr() as u32;let arg=&slot as *const u32 as u32;
        let before=obj;let original=headers;
        BUFS.with(|b|*b.borrow_mut()=vec![new[0].as_mut_ptr() as u32]);
        assert_eq!(run(arg,call_vt.as_ptr() as u32),slot);
        assert_eq!(obj,before);assert_eq!(headers,original);
        BUFS.with(|b|*b.borrow_mut()=new.iter_mut().rev().map(|p|p.as_mut_ptr() as u32).collect());
        assert_eq!(run(arg,call_vt.as_ptr() as u32),slot);
        assert_eq!(&obj[5..7],&[410,680]);
        assert_eq!(&obj[0x15c/4..0x16c/4],&[410,680,414,682]);
        for i in 0..3{assert_eq!(headers[i][1],0x00020004);assert_eq!(new[i],[old[i][0],old[i][0],old[i][1],old[i][1],old[i][0],old[i][0],old[i][1],old[i][1]]);}
        assert_eq!(&obj[0x16c/4..0x17c/4],&before[0x16c/4..0x17c/4]);
        assert_eq!(obj[0x150/4],0);CALLS.with(|c|assert_eq!(c.get(),2));
    }

    #[test]
    fn resolution_cycle_previews_commit_all_owned_images_and_positions(){
        use std::cell::RefCell;
        thread_local!{static BUFS:RefCell<Vec<u32>>=const{RefCell::new(Vec::new())};}
        extern "C" fn alloc(_:u32)->u32{BUFS.with(|v|v.borrow_mut().pop().unwrap_or(0))}
        extern "C" fn free(_:u32){}
        extern "fastcall" fn refresh(_:u32){}
        extern "fastcall" fn init(_:u32)->u32{7}
        extern "thiscall" fn position(p:u32,x:u32,y:u32){unsafe{*(p as *mut u32).add(5)=x;*(p as *mut u32).add(6)=y;}}
        let mut m=LiveMemory::default();let mut page=[0u8;4096];
        for (off,val) in [(0xc,0x004b3dd0u32),(0x20,refresh as *const () as u32),
            (0x2c,0x004b5350),(0x78,0x004b5740),(0x7c,0x004b82e0),(0x80,init as *const () as u32)]{
            page[0x640+off..0x644+off].copy_from_slice(&val.to_le_bytes());
        }
        m.map_image(0x004cd000,&page,&[1]).unwrap();
        let mut page=[0u8;4096];page[0x434..0x438].copy_from_slice(&(position as *const () as u32).to_le_bytes());
        m.map_image(0x004d3000,&page,&[1]).unwrap();
        let malloc=alloc as *const () as u32;let release=free as *const () as u32;
        let group=m.map_thunks(&LiveMemory::ui_group_code(200,21,0,[0,0],
            Some([&malloc as *const u32 as u32,&release as *const u32 as u32])).unwrap()).unwrap();
        let layout=m.map_thunks(&LiveMemory::menu_layout_code(200,1920,1080).unwrap()).unwrap();
        let code=LiveMemory::menu_button_code(200,1920,1080,group,layout).unwrap();
        let run:extern "fastcall" fn(u32)->u32=unsafe{std::mem::transmute(m.map_thunks(&code).unwrap())};
        let old:Vec<Vec<u8>>=(0..7).map(|i|vec![i as u8+1;if i==0{50*20}else{3*2}]).collect();
        let mut new:Vec<Vec<u8>>=old.iter().map(|v|vec![0;v.len()*4]).collect();
        let mut hdr=[[0u32;14];7];let mut children=[[0u32;0xbc/4];6];
        let mut obj=[0u32;0x208/4];obj[0]=0x004cd640;obj[5]=205;obj[6]=560;obj[0xbc/4]=205;obj[0xc0/4]=560;
        obj[0xe4/4]=hdr[0].as_mut_ptr() as u32;obj[0x150/4]=6;obj[0x14c/4]=3;
        for (i,h) in hdr.iter_mut().enumerate(){
            let (w,hgt)=if i==0{(50,20)}else{(3,2)};
            h[0]=w*hgt;h[1]=w|(hgt<<16);h[2]=0x2000;h[4]=old[i].as_ptr() as u32;h[13]=w;
            if i>0{
                let c=&mut children[i-1];c[0]=0x004d3428;c[5]=20;c[6]=540;c[0x34/4]=1;c[0x3c/4]=h.as_mut_ptr() as u32;
                obj[0x1b8/4+i-1]=c.as_mut_ptr() as u32;
            }
        }
        let before=obj;let original=hdr;let originals=children;
        BUFS.with(|v|*v.borrow_mut()=new.iter_mut().take(5).rev().map(|p|p.as_mut_ptr() as u32).collect());
        assert_eq!(run(obj.as_mut_ptr() as u32),7);
        assert_eq!(obj,before);assert_eq!(hdr,original);assert_eq!(children,originals);
        BUFS.with(|v|*v.borrow_mut()=new.iter_mut().rev().map(|p|p.as_mut_ptr() as u32).collect());
        assert_eq!(run(obj.as_mut_ptr() as u32),7);
        assert_eq!(&obj[0xcc/4..0xdc/4],&[410,580,510,620]);assert_eq!(obj[0x14c/4],3);
        for (i,c) in children.iter().enumerate(){
            assert_eq!(&c[5..7],&[40,540]);assert_eq!(c[0x3c/4],hdr[i+1].as_ptr() as u32);
            assert_eq!(hdr[i+1][1],0x00040006);
        }
        for (i,n) in new.iter().enumerate(){assert!(n.iter().all(|&v|v==i as u8+1));}
    }

    #[test]
    fn text_cycle_scales_every_option_and_idle_rollover_hitbox(){
        use std::cell::Cell;
        thread_local!{static BUF:Cell<u32>=const{Cell::new(0)};}
        extern "C" fn alloc(_:u32)->u32{BUF.with(|b|b.replace(0))}
        extern "C" fn free(_:u32){}
        extern "fastcall" fn refresh(_:u32){}
        extern "fastcall" fn init(p:u32)->u32{unsafe{*(p as *mut u32).add(0x14c/4)=1;}7}
        extern "thiscall" fn position(p:u32,x:u32,y:u32){unsafe{*(p as *mut u32).add(5)=x;*(p as *mut u32).add(6)=y;}}
        let mut m=LiveMemory::default();let mut page=[0u8;4096];
        for (off,val) in [(0xc,0x004b3dd0u32),(0x20,refresh as *const () as u32),
            (0x2c,0x004b5350),(0x78,0x004b5740),(0x7c,0x004b82e0),(0x80,init as *const () as u32)]{
            page[0x640+off..0x644+off].copy_from_slice(&val.to_le_bytes());
        }
        page[0x394..0x398].copy_from_slice(&(position as *const () as u32).to_le_bytes());
        m.map_image(0x004cd000,&page,&[1]).unwrap();
        // Return stubs let the exact getter entry be invoked with a
        // synthetic EDI rather than the complete retail caller frame.
        let mut p=[0u8;4096];p[0x621]=0xc3;p[0x3a5]=0xc3;
        m.map_image(0x004b5000,&p,&[5]).unwrap();
        let malloc=alloc as *const () as u32;let release=free as *const () as u32;
        let group=m.map_thunks(&LiveMemory::ui_group_code(200,4,0,[0,0],
            Some([&malloc as *const u32 as u32,&release as *const u32 as u32])).unwrap()).unwrap();
        let layout=m.map_thunks(&LiveMemory::menu_layout_code(200,1920,1080).unwrap()).unwrap();
        let code=LiveMemory::menu_button_code(200,1920,1080,group,layout).unwrap();
        let run:extern "fastcall" fn(u32)->u32=unsafe{std::mem::transmute(m.map_thunks(&code).unwrap())};
        let (code,entries)=LiveMemory::text_button_code().unwrap();
        let get=m.map_thunks(&code).unwrap()+entries[0];
        let mut shim=vec![0x57,0x89,0xcf,0xb8];shim.extend_from_slice(&get.to_le_bytes());
        shim.extend_from_slice(&[0xff,0xd0,0x5f,0xc3]);
        let hit:extern "fastcall" fn(u32)->u32=unsafe{std::mem::transmute(m.map_thunks(&shim).unwrap())};
        let old=vec![4u8;50*20];let mut new=vec![0u8;100*40];
        let mut hdr=[0u32;14];hdr[0]=50*20;hdr[1]=0x00140032;hdr[2]=0x2000;hdr[4]=old.as_ptr() as u32;hdr[13]=50;
        let mut labels=[[0u32;0x2c0/4];2];
        for l in &mut labels{l[0]=0x004cd388;l[5]=230;l[6]=566;l[0x144/4]=1;l[0x25c/4]=32;l[0x260/4]=12;}
        let mut obj=[0u32;0x208/4];obj[0]=0x004cd640;obj[5]=205;obj[6]=560;obj[0xbc/4]=205;obj[0xc0/4]=560;
        obj[0xe4/4]=hdr.as_mut_ptr() as u32;obj[0x150/4]=2;
        for (i,l) in labels.iter_mut().enumerate(){obj[0x168/4+i]=l.as_mut_ptr() as u32;}
        let ptr=obj.as_mut_ptr() as u32;
        assert_eq!(hit(ptr),0);
        let original=hdr;let original_labels=labels;
        assert_eq!(run(ptr),7);assert_eq!(hdr,original);assert_eq!(labels,original_labels);
        BUF.with(|b|b.set(new.as_mut_ptr() as u32));
        assert_eq!(run(ptr),7);
        assert_eq!(&obj[0xcc/4..0xdc/4],&[410,580,510,620]);assert_eq!(hit(ptr),ptr+0xcc);
        for l in labels{assert_eq!(&l[5..7],&[460,592]);}
        assert_eq!(obj[0x14c/4],1);assert_eq!(obj[0x150/4],2);
        assert!(new.iter().all(|&v|v==4));
        obj[0xd4/4]-=1;assert_eq!(hit(ptr),0);
    }

    #[test]
    fn checkbox_rollover_checked_label_and_hitbox_commit_together(){
        use std::cell::Cell;
        thread_local!{
            static BUF:Cell<u32>=const{Cell::new(0)};
            static CALLBACKS:Cell<u32>=const{Cell::new(0)};
        }
        extern "C" fn alloc(_:u32)->u32{BUF.with(|b|b.replace(0))}
        extern "C" fn free(_:u32){}
        extern "fastcall" fn refresh(_:u32){}
        extern "fastcall" fn init(_p:u32)->u32{CALLBACKS.with(|v|v.set(v.get()+1));7}
        extern "thiscall" fn position(p:u32,x:u32,y:u32){
            unsafe{*(p as *mut u32).add(5)=x;*(p as *mut u32).add(6)=y;}
        }
        let mut m=LiveMemory::default();
        let mut page=[0u8;4096];
        for (off,val) in [(0xc,0x004b3dd0u32),(0x20,refresh as *const () as u32),
            (0x2c,0x004b70b0),(0x78,0x004b70c0),(0x7c,0x004b7340),(0x80,init as *const () as u32)]{
            page[0xc50+off..0xc54+off].copy_from_slice(&val.to_le_bytes());
        }
        page[0x394..0x398].copy_from_slice(&(position as *const () as u32).to_le_bytes());
        m.map_image(0x004cd000,&page,&[1]).unwrap();
        let malloc=alloc as *const () as u32;let release=free as *const () as u32;
        let group=m.map_thunks(&LiveMemory::ui_group_code(200,4,0,[0,0],
            Some([&malloc as *const u32 as u32,&release as *const u32 as u32])).unwrap()).unwrap();
        let layout=m.map_thunks(&LiveMemory::menu_layout_code(200,1920,1080).unwrap()).unwrap();
        let code=LiveMemory::menu_button_code(200,1920,1080,group,layout).unwrap();
        let run:extern "fastcall" fn(u32)->u32=unsafe{std::mem::transmute(m.map_thunks(&code).unwrap())};
        let old:Vec<u8>=(0..33*23).map(|i|i as u8).collect();
        let mut new=vec![0u8;66*46];
        let mut hdr=[0u32;14];hdr[0]=33*23;hdr[1]=0x00170021;hdr[2]=0x2000;hdr[4]=old.as_ptr() as u32;hdr[13]=33;
        let mut label=[0u32;0x2c0/4];label[0]=0x004cd388;label[5]=522;label[6]=568;
        label[0x25c/4]=12;label[0x260/4]=18;
        let mut obj=[0u32;0x164/4];obj[0]=0x004cdc50;obj[5]=513;obj[6]=566;
        obj[0xbc/4]=513;obj[0xc0/4]=566;
        obj[0xe4/4]=hdr.as_mut_ptr() as u32;obj[0x160/4]=label.as_mut_ptr() as u32;
        let before=obj;let original=hdr;let original_label=label;
        assert_eq!(run(obj.as_mut_ptr() as u32),7);
        assert_eq!(obj,before);assert_eq!(hdr,original);assert_eq!(label,original_label);
        BUF.with(|b|b.set(new.as_mut_ptr() as u32));
        assert_eq!(run(obj.as_mut_ptr() as u32),7);
        assert_eq!(&obj[0xcc/4..0xdc/4],&[1026,592,1092,638]);
        assert_eq!(&label[5..7],&[1044,596]);
        assert_eq!(obj[0x3c/4],0);assert_eq!(obj[0x158/4],0);
        assert_eq!(hdr[1],0x002e0042);
        for y in 0..46{for x in 0..66{assert_eq!(new[y*66+x],old[(y/2)*33+x/2]);}}
        assert_eq!(CALLBACKS.with(|v|v.get()),2);
    }

    #[test]
    fn briefing_progress_pair_resizes_and_recomputes_fraction(){
        use std::cell::RefCell;
        thread_local!{static BUFS:RefCell<Vec<u32>>=const{RefCell::new(Vec::new())};}
        extern "C" fn alloc(_:u32)->u32{BUFS.with(|b|b.borrow_mut().pop().unwrap_or(0))}
        extern "C" fn free(_:u32){}
        extern "fastcall" fn refresh(p:u32){
            let o=unsafe{std::slice::from_raw_parts_mut(p as *mut u32,0x188/4)};
            let h=unsafe{std::slice::from_raw_parts(o[0x3c/4] as *const u16,4)};
            o[0xcc/4]=o[0x14/4];o[0xd0/4]=o[0x18/4];
            o[0xd4/4]=o[0x14/4]+u32::from(h[2]);
            o[0xd8/4]=o[0x18/4]+u32::from(h[3]);
        }
        extern "thiscall" fn fraction(p:u32,f:u32){
            let o=unsafe{std::slice::from_raw_parts_mut(p as *mut u32,0x188/4)};
            let h=unsafe{std::slice::from_raw_parts(o[0x150/4] as *const u16,4)};
            o[0x15c/4]=(f32::from_bits(f)*f32::from(h[2])) as u32;
            o[0x160/4]=u32::from(h[3]);
        }
        let mut m=LiveMemory::default();
        let mut page=vec![0u8;4096];page[0xe80..0xe83].copy_from_slice(&[0x31,0xc0,0xc3]);
        m.map_image(0x00404000,&page,&[5]).unwrap();
        // The original options callback initializes the fraction after
        // scaling. Stub it to a different saved volume and recompute clip.
        extern "fastcall" fn volume_init(p:u32)->u32{
            let o=unsafe{std::slice::from_raw_parts_mut(p as *mut u32,0x188/4)};
            o[0x14c/4]=0.75f32.to_bits();fraction(p,o[0x14c/4]);7
        }
        let mut page=vec![0u8;4096];
        for off in [0xcc0usize,0xc10]{
            page[off]=0xb8;page[off+1..off+5].copy_from_slice(&(volume_init as *const () as u32).to_le_bytes());
            page[off+5..off+7].copy_from_slice(&[0xff,0xe0]);
        }
        m.map_image(0x0040c000,&page,&[5]).unwrap();
        let mut page=vec![0u8;4096];page[0x6b0]=0xb8;
        page[0x6b1..0x6b5].copy_from_slice(&(fraction as *const () as u32).to_le_bytes());
        page[0x6b5..0x6b7].copy_from_slice(&[0xff,0xe0]);
        m.map_image(0x004b8000,&page,&[5]).unwrap();
        let mut page=vec![0u8;4096];
        for (off,val) in [(0xc,0x004b3dd0),(0x20,refresh as *const () as u32),
            (0x2c,0x004b5350),(0x7c,0x004b85c0),(0x80,0x00404e80),(0x84,0x004b86b0)]{
            page[0x910+off..0x914+off].copy_from_slice(&val.to_le_bytes());
        }
        m.map_image(0x004cc000,&page,&[1]).unwrap();
        let mut page=vec![0u8;4096];
        for (base,init) in [(0xbc8usize,0x0040ccc0u32),(0xcd8,0x0040cc10)]{
            for (off,val) in [(0xc,0x004b3dd0),(0x20,refresh as *const () as u32),
                (0x2c,0x004b5350),(0x7c,0x004b85c0),(0x80,init),(0x84,0x004b86b0)]{
                page[base+off..base+off+4].copy_from_slice(&val.to_le_bytes());
            }
        }
        m.map_image(0x004cd000,&page,&[1]).unwrap();
        let malloc=alloc as *const () as u32;let release=free as *const () as u32;
        let group=m.map_thunks(&LiveMemory::ui_group_code(200,4,0,[0,0],
            Some([&malloc as *const u32 as u32,&release as *const u32 as u32])).unwrap()).unwrap();
        let layout=m.map_thunks(&LiveMemory::menu_layout_code(200,1920,1080).unwrap()).unwrap();
        let code=LiveMemory::menu_button_code(200,1920,1080,group,layout).unwrap();
        let run:extern "fastcall" fn(u32)->u32=unsafe{std::mem::transmute(m.map_thunks(&code).unwrap())};
        let old=[[1u8,2],[3,4]];
        let mut hdr=[[0u32;14];2];
        for (i,h) in hdr.iter_mut().enumerate(){
            h[0]=2;h[1]=0x00010002;h[2]=0x2000;h[4]=old[i].as_ptr() as u32;h[13]=2;
        }
        let mut obj=[0u32;0x188/4];
        obj[0]=0x004cc910;obj[0x34/4]=1;obj[0x14/4]=133;obj[0x18/4]=716;
        obj[0x3c/4]=hdr[0].as_mut_ptr() as u32;obj[0xdc/4]=obj[0x3c/4];obj[0x16c/4]=obj[0x3c/4];
        obj[0x150/4]=hdr[1].as_mut_ptr() as u32;obj[0x14c/4]=0.5f32.to_bits();
        let before=obj;let original=hdr;
        let mut new=[[0u8;8];2];
        BUFS.with(|b|*b.borrow_mut()=vec![new[0].as_mut_ptr() as u32]);
        run(obj.as_mut_ptr() as u32);
        assert_eq!(obj,before);assert_eq!(hdr,original);
        BUFS.with(|b|*b.borrow_mut()=new.iter_mut().rev().map(|p|p.as_mut_ptr() as u32).collect());
        run(obj.as_mut_ptr() as u32);
        assert_eq!(&obj[0xcc/4..0xdc/4],&[266,892,270,894]);
        assert_eq!(obj[0x15c/4],2);assert_eq!(obj[0x160/4],2);
        assert_eq!(obj[0x16c/4],obj[0x3c/4]);assert_eq!(obj[0x14c/4],0.5f32.to_bits());
        assert_eq!(new,[[1,1,2,2,1,1,2,2],[3,3,4,4,3,3,4,4]]);
        for class in [0x004cdbc8,0x004cdcd8]{
            hdr=original;obj=before;obj[0]=class;
            BUFS.with(|b|*b.borrow_mut()=new.iter_mut().rev().map(|p|p.as_mut_ptr() as u32).collect());
            assert_eq!(run(obj.as_mut_ptr() as u32),7);
            assert_eq!(&obj[0xcc/4..0xdc/4],&[266,892,270,894]);
            assert_eq!(obj[0x14c/4],0.75f32.to_bits());
            assert_eq!(obj[0x15c/4],3);
        }
    }

    #[test]
    fn briefing_wrap_and_locator_scale_raster_geometry_not_animation_state(){
        use std::cell::Cell;
        thread_local!{
            static WRAP:Cell<[i32;4]>=const{Cell::new([0;4])};
            static RADIUS:Cell<u32>=const{Cell::new(0)};
        }
        extern "thiscall" fn wrap(_p:u32,rect:u32){
            let r=unsafe{std::slice::from_raw_parts(rect as *const i32,4)};
            WRAP.with(|v|v.set(r.try_into().unwrap()));
        }
        extern "fastcall" fn draw(p:u32){RADIUS.with(|v|v.set(unsafe{*(p as *const u32).add(0x34/4)}));}
        extern "fastcall" fn x(p:u32)->i32{unsafe{*(p as *const i32).add(0x14/4)}}
        extern "fastcall" fn y(p:u32)->i32{unsafe{*(p as *const i32).add(0x18/4)}}
        let mut m=LiveMemory::default();
        let mut page=vec![0u8;4096];page[0xec0]=0xb8;
        page[0xec1..0xec5].copy_from_slice(&(wrap as *const () as u32).to_le_bytes());
        page[0xec5..0xec7].copy_from_slice(&[0xff,0xe0]);m.map_image(0x0040b000,&page,&[5]).unwrap();
        let mut vt=[0u32;33];vt[0x6c/4]=0x0040bec0;
        vt[0x64/4]=x as *const () as u32;vt[0x68/4]=y as *const () as u32;
        let mut obj=[0u32;0x40/4];obj[0]=vt.as_ptr() as u32;
        let w=m.map_thunks(&LiveMemory::menu_wrap_code(200,1920,1080).unwrap()).unwrap();
        let do_wrap:extern "thiscall" fn(u32,u32)=unsafe{std::mem::transmute(w)};
        let mut rect=[0i32,0,160,134];let ptr=obj.as_mut_ptr() as u32;
        do_wrap(ptr,rect.as_mut_ptr() as u32);
        WRAP.with(|v|assert_eq!(v.get(),[0,0,320,268]));
        let mut huge=[0i32,0,1000,134];
        do_wrap(ptr,huge.as_mut_ptr() as u32);
        WRAP.with(|v|assert_eq!(v.get(),[0,0,1000,134]));
        let (code,entries)=LiveMemory::locator_code(200,draw as *const () as u32).unwrap();
        let p=m.map_thunks(&code).unwrap();
        let run:extern "fastcall" fn(u32)=unsafe{std::mem::transmute(p)};
        let hit:extern "thiscall" fn(u32,i32,i32)->u32=unsafe{std::mem::transmute(p+entries[1])};
        obj[0x14/4]=100;obj[0x18/4]=200;obj[0x34/4]=30;obj[0x38/4]=900;
        run(ptr);RADIUS.with(|v|assert_eq!(v.get(),60));
        assert_eq!(obj[0x34/4],30);assert_eq!(obj[0x38/4],900);
        assert_eq!(hit(ptr,159,200),1);assert_eq!(hit(ptr,160,200),0);
        assert_eq!(hit(ptr,150,250),0);assert_eq!(hit(ptr,i32::MIN,200),0);
        // The original continuation stores the bottom bound and resumes
        // logical decay. Stub only that continuation to inspect the hook.
        let mut page=vec![0u8;4096];
        page[0xcfc..0xd01].copy_from_slice(&[0x89,0x46,0x2c,0x5f,0xc3]);
        m.map_image(0x00403000,&page,&[5]).unwrap();
        let mut shim=vec![0x56,0x89,0xce,0xb8];
        shim.extend_from_slice(&(p+entries[0]).to_le_bytes());
        shim.extend_from_slice(&[0xff,0xd0,0x5e,0xc3]);
        let bounds:extern "fastcall" fn(u32)=unsafe{std::mem::transmute(m.map_thunks(&shim).unwrap())};
        bounds(ptr);
        assert_eq!(&obj[0x20/4..0x30/4],&[40,140,161,261]);
        assert_eq!(obj[0x34/4],30);
        obj[0x34/4]=3;run(ptr);RADIUS.with(|v|assert_eq!(v.get(),6));
        assert_eq!(obj[0x34/4],3);
    }

    #[test]
    fn custom_menu_coordinates_share_scaled_logical_canvas(){
        let mut m=LiveMemory::default();
        for (scale,w,h,point,expected) in [
            (200,1920,1080,(269,386),(538,232)),
            (200,1920,1080,(145,561),(290,582)),
            (200,1920,1080,(0,156),(0,-228)),
            (150,1920,1080,(1,539),(2,538)),
            (200,1000,800,(269,386),(269,386)),
            (100,1920,1080,(269,386),(269,386)),
        ]{
            let code=LiveMemory::menu_layout_code(scale,w,h).unwrap();
            let run:extern "fastcall" fn(i32,i32)->u64=unsafe{std::mem::transmute(m.map_thunks(&code).unwrap())};
            let got=run(point.0,point.1);
            assert_eq!((got as i32,(got>>32) as i32),expected);
        }
    }

    #[test]
    fn text_button_bounds_use_aligned_raster_union(){
        extern "fastcall" fn measure(p:u32){
            let o=unsafe{std::slice::from_raw_parts_mut(p as *mut u32,0x2c0/4)};
            o[0x25c/4]=5;o[0x260/4]=7;o[0x270/4]=0;
        }
        let mut m=LiveMemory::default();
        let mut page=vec![0u8;4096];
        page[0x388+0x90..0x388+0x94].copy_from_slice(&(measure as *const () as u32).to_le_bytes());
        m.map_image(0x004cd000,&page,&[1]).unwrap();
        let (code,_)=LiveMemory::text_button_code().unwrap();
        let run:extern "fastcall" fn(u32)->u32=unsafe{std::mem::transmute(m.map_thunks(&code).unwrap())};
        let mut a=[0u32;0x2c0/4];a[0]=0x004cd388;
        a[0x14/4]=20;a[0x18/4]=10;a[0x144/4]=1;a[0x270/4]=1;
        let mut b=a;b[0x14/4]=12;b[0x18/4]=30;b[0x144/4]=2;
        let mut labels=[a.as_mut_ptr() as u32,b.as_mut_ptr() as u32];
        let mut button=[0u32;0x17c/4];
        let base=labels.as_mut_ptr() as u32;
        button[0x110/4]=base;button[0x114/4]=base+8;button[0x118/4]=base+8;
        let ptr=button.as_mut_ptr() as u32;
        assert_eq!(run(ptr),ptr+0xcc);
        assert_eq!(&button[0xcc/4..0xdc/4],&[7,10,23,37]);
        assert_eq!(a[0x270/4],0);assert_eq!(b[0x270/4],0);
        let before=button;
        b[0x144/4]=3;
        assert_eq!(run(ptr),0);assert_eq!(button,before);
        b[0x144/4]=0;b[0x14/4]=i32::MAX as u32;
        assert_eq!(run(ptr),0);assert_eq!(button,before);
        b[0x14/4]=(-5i32) as u32;
        assert_eq!(run(ptr),ptr+0xcc);
        assert_eq!(button[0xcc/4] as i32,-5);
        assert_eq!(button[0xd4/4],23);
    }

    #[test]
    fn objective_tab_art_and_moving_primitive_keep_scaled_anchor(){
        use std::cell::Cell;
        thread_local!{static ACCEPT:Cell<bool>=const{Cell::new(false)};}
        extern "fastcall" fn group(p:u32)->u32{
            if !ACCEPT.with(|v|v.get()){return 0;}
            unsafe{
                let p=p as *const u32;assert_eq!(*p,1);
                let h=*p.add(0xbc/4) as *mut u32;*h.add(1)=0x006e001e;
            }
            1
        }
        extern "fastcall" fn noop()->u32{1}
        extern "fastcall" fn tab(_node:u32,target:u32,_x:i32,_y:i32,root:u32,_image:u32,_r:u32)->u32{
            unsafe{
                let p=root as *const u32;let o=target as *mut u32;
                *o.add(5)=*p+119;*o.add(6)=*p.add(1);*o.add(0x3c/4)
            }
        }
        extern "thiscall" fn position(p:u32,x:u32,y:u32){unsafe{*(p as *mut u32).add(5)=x;*(p as *mut u32).add(6)=y;}}
        extern "fastcall" fn original_motion(){
            unsafe{for (a,v) in [(0x004e6730u32,105f32),(0x004e673c,105f32),
                (0x004e6748,112f32),(0x004e6754,112f32)]{*(a as *mut f32)=v;}}
        }
        let mut m=LiveMemory::default();
        m.map_image(0x004e6000,&[0;4096],&[3]).unwrap();
        let mut page=[0u8;4096];page[0x434..0x438].copy_from_slice(&(position as *const () as u32).to_le_bytes());
        m.map_image(0x004d3000,&page,&[1]).unwrap();
        let mut header=[0u32;14];header[1]=0x0037000f;
        let obj=0x004e657c as *mut u32;
        unsafe{
            *obj=0x004d3428;*obj.add(0x34/4)=1;*obj.add(0x3c/4)=header.as_mut_ptr() as u32;
            *(0x004e6ac4 as *mut u32)=844;*(0x004e6ac8 as *mut u32)=268;
        }
        let (code,entry)=LiveMemory::sensor_layout_code(200,1920,1080,group as *const () as u32,
            noop as *const () as u32,[noop as *const () as u32,tab as *const () as u32]).unwrap();
        let thunk=m.map_thunks(&code).unwrap();
        let run:extern "fastcall" fn(u32,u32,i32,i32,u32,u32,u32)->u32=unsafe{std::mem::transmute(thunk+entry)};
        let mut cfg=[0u32;10];cfg[5]=119;let node=[4,cfg.as_ptr() as u32];let root=[0u32,844];
        let invoke=||run(node.as_ptr() as u32,obj as u32,0,0,root.as_ptr() as u32,0,0);
        assert_eq!(invoke(),header.as_mut_ptr() as u32);
        assert_eq!(unsafe{*obj.add(5)},253);assert_eq!(header[1],0x0037000f);
        ACCEPT.with(|v|v.set(true));
        assert_eq!(invoke(),header.as_mut_ptr() as u32);
        assert_eq!(unsafe{*obj.add(5)},238);assert_eq!(header[1],0x006e001e);
        assert_eq!(root,[0,844]);
        let code=LiveMemory::objective_motion_code(200,original_motion as *const () as u32).unwrap();
        let run:extern "fastcall" fn()=unsafe{std::mem::transmute(m.map_thunks(&code).unwrap())};
        unsafe{
            *(0x004e6838 as *mut u32)=6;*(0x004e6834 as *mut u32)=43;run();
            assert_eq!(*(0x004e6730 as *const f32),105.);assert_eq!(*(0x004e6754 as *const f32),112.);
            *(0x004e6838 as *mut u32)=12;*(0x004e6834 as *mut u32)=86;run();
            assert_eq!(*(0x004e6730 as *const f32),110.);assert_eq!(*(0x004e673c as *const f32),110.);
            assert_eq!(*(0x004e6748 as *const f32),124.);assert_eq!(*(0x004e6754 as *const f32),124.);
        }
    }

    #[test]
    fn objective_layout_scales_panel_text_and_crop_only_with_committed_sensor(){
        use std::cell::Cell;
        thread_local!{static VALUES:Cell<[u32;4]>=const{Cell::new([0;4])};}
        extern "fastcall" fn read(p:u32,_target:u32,_a:u32,_b:u32)->u32{
            unsafe{
                let v=*(p as *const u32).add(1) as *const u32;
                let n=*v.add(1);
                let mut out=[0;4];
                for i in 0..n.min(4) as usize{out[i]=*v.add(3+i*2);}
                VALUES.with(|cell|cell.set(out));
            }
            1
        }
        extern "fastcall" fn crop(p:u32,target:u32,a:u32,b:u32,_c:u32,_d:u32)->u32{read(p,target,a,b)}
        let mut m=LiveMemory::default();
        m.map_image(0x004e6000,&[0;4096],&[3]).unwrap();
        let mut configs=[[0u32;10];5];
        let mut group=[0u32;12];
        for (i,(offset,vals)) in [(0,[0,0,386,55]),(4,[3,2,0,0]),(6,[3,17,0,0]),(8,[5,6,10,48]),(10,[3,350,0,0])].into_iter().enumerate(){
            configs[i][1]=if i==0||i==3{4}else{2};
            for (j,v) in vals.into_iter().enumerate(){configs[i][3+j*2]=v;}
            group[offset]=4;group[offset+1]=configs[i].as_ptr() as u32;
        }
        let before=configs;
        let (code,entries)=LiveMemory::objective_layout_code(200,1920,[read as *const () as u32,read as *const () as u32,crop as *const () as u32]).unwrap();
        let thunk=m.map_thunks(&code).unwrap();
        let run=|i:usize|{
            let off=[0,4,6,8,10][i];
            let p=unsafe{group.as_ptr().add(off)} as u32;
            if i==3{
                let f:extern "fastcall" fn(u32,u32,u32,u32,u32,u32)->u32=unsafe{std::mem::transmute(thunk+entries[i])};
                f(p,0,0,0,0,0);
            }else{
                let f:extern "fastcall" fn(u32,u32,u32,u32)->u32=unsafe{std::mem::transmute(thunk+entries[i])};
                f(p,0,0,0);
            }
            VALUES.with(|v|v.get())
        };
        unsafe{*(0x004e6ac8 as *mut u32)=134;}
        assert_eq!(run(0),[0,0,386,55]);
        unsafe{*(0x004e6ac8 as *mut u32)=268;}
        for (i,want) in [[0,0,772,110],[6,4,0,0],[6,34,0,0],[10,12,21,97],[6,220,0,0]].into_iter().enumerate(){
            assert_eq!(run(i),want);
        }
        assert_eq!(configs,before);
        configs[2][5]=18;
        assert_eq!(run(0),[0,0,386,55]);assert_eq!(run(1),[3,2,0,0]);
    }

    #[test]
    fn borrowed_brief_picture_scales_pixels_bounds_and_restores_header(){
        use std::cell::{Cell,RefCell};
        thread_local!{
            static BOUNDS:Cell<[u32;4]>=const{Cell::new([0;4])};
            static PIXELS:RefCell<Vec<u8>>=const{RefCell::new(Vec::new())};
            static DIMS:Cell<u32>=const{Cell::new(0)};
        }
        extern "thiscall" fn bounds(_p:u32,r:u32){
            BOUNDS.with(|v|v.set(unsafe{*(r as *const [u32;4])}));
        }
        extern "fastcall" fn original_bounds(_p:u32){BOUNDS.with(|v|v.set([0;4]));}
        extern "fastcall" fn draw(p:u32){
            unsafe{
                let h=*((p as *const u32).add(0x3c/4)) as *const u32;
                DIMS.with(|v|v.set(*h.add(1)));
                let bpp=if *h.add(2)&0x100!=0{2}else{1};
                let pix=std::slice::from_raw_parts(*h.add(4) as *const u8,*h as usize*bpp);
                PIXELS.with(|v|*v.borrow_mut()=pix.to_vec());
            }
        }
        let mut m=LiveMemory::default();
        let mut page=[0u8;4096];
        page[0x898+0x1c..0x898+0x20].copy_from_slice(&(bounds as *const () as u32).to_le_bytes());
        page[0x898+0x74..0x898+0x78].copy_from_slice(&(original_bounds as *const () as u32).to_le_bytes());
        m.map_image(0x004cc000,&page,&[1]).unwrap();
        let mut scratch=[0u8;48];
        let (code,entry)=LiveMemory::brief_picture_code(200,1920,1080,scratch.as_mut_ptr() as u32,
            draw as *const () as u32).unwrap();
        let thunk=m.map_thunks(&code).unwrap();
        let render:extern "fastcall" fn(u32)=unsafe{std::mem::transmute(thunk)};
        let measure:extern "fastcall" fn(u32)=unsafe{std::mem::transmute(thunk+entry)};
        let mut obj=[0u32;48];obj[0]=0x004cc898;obj[5]=10;obj[6]=20;
        let mut header=[0u32;14];header[0]=6;header[1]=0x00020003;header[13]=3;
        obj[0x3c/4]=header.as_mut_ptr() as u32;
        let ptr=obj.as_mut_ptr() as u32;
        for bpp in [1usize,2]{
            let source:Vec<u8>=(0..6*bpp as u8).collect();
            header[4]=source.as_ptr() as u32;header[2]=if bpp==1{0x2000}else{0x2100};
            let before=header;
            measure(ptr);render(ptr);
            assert_eq!(DIMS.with(|v|v.get()),0x00040006);
            assert_eq!(BOUNDS.with(|v|v.get()),[10,20,16,24]);
            let expected:Vec<u8>=(0..4).flat_map(|y|(0..6).flat_map(move |x|{let i=(y/2*3+x/2)*bpp;i..i+bpp})).map(|i|source[i]).collect();
            PIXELS.with(|v|assert_eq!(*v.borrow(),expected));
            assert_eq!(header,before);assert_eq!(obj[0x3c/4],header.as_mut_ptr() as u32);
            // Out-of-bounds image retains its original unscaled draw and bounds.
            obj[5]=1919;measure(ptr);render(ptr);
            assert_eq!(DIMS.with(|v|v.get()),before[1]);
            assert_eq!(BOUNDS.with(|v|v.get()),[0;4]);
            PIXELS.with(|v|assert_eq!(*v.borrow(),source));obj[5]=10;
        }
    }

    #[test]
    fn static_menu_image_scales_only_owned_fitting_images(){
        use std::cell::Cell;
        thread_local!{static CALLS:Cell<u32>=const{Cell::new(0)};}
        extern "fastcall" fn resize(p:u32)->u32{
            CALLS.with(|v|v.set(v.get()+1));
            let h=unsafe{std::slice::from_raw_parts_mut(p as *mut u16,4)};
            h[2]*=2;h[3]*=2;
            p
        }
        extern "thiscall" fn position(p:u32,x:i32,y:i32){
            let o=unsafe{std::slice::from_raw_parts_mut(p as *mut i32,12)};
            o[5]=x;o[6]=y;
        }
        let mut m=LiveMemory::default();
        let mut vt=vec![0u8;4096];
        vt[0x434..0x438].copy_from_slice(&(position as *const () as u32).to_le_bytes());
        m.map_image(0x004d3000,&vt,&[1]).unwrap();
        let layout=m.map_thunks(&LiveMemory::menu_layout_code(200,1000,800).unwrap()).unwrap();
        let code=LiveMemory::menu_image_code(200,1000,800,resize as *const () as u32,layout).unwrap();
        let thunk=m.map_thunks(&code).unwrap();
        // Rust fastcall ECX=object, EDX=x, stack=y. Recreate retail ESI and
        // the original two pushed coordinates before invoking the real hook.
        let mut shim=vec![0x56,0x89,0xce,0xff,0x74,0x24,0x08,0x52,0xb8];
        shim.extend_from_slice(&thunk.to_le_bytes());
        shim.extend_from_slice(&[0xff,0xd0,0x5e,0xc2,0x04,0x00]);
        let run:extern "fastcall" fn(u32,i32,i32)=unsafe{std::mem::transmute(m.map_thunks(&shim).unwrap())};
        let mut header=[0u16;28];
        let mut obj=[0u32;47];
        obj[0]=0x004d3428;obj[0x3c/4]=header.as_mut_ptr() as u32;
        for (owner,x,y,expected) in [(1,100,200,true),(0,100,200,false),
            (1,850,200,false),(1,100,750,false),(1,-1,200,false)]{
            obj[0x34/4]=owner;header[2]=100;header[3]=50;
            CALLS.with(|v|v.set(0));
            run(obj.as_mut_ptr() as u32,x,y);
            assert_eq!((obj[5] as i32,obj[6] as i32),(x,y));
            assert_eq!(CALLS.with(|v|v.get()),u32::from(expected));
            assert_eq!((header[2],header[3]),if expected{(200,100)}else{(100,50)});
        }
    }

    #[test]
    fn sensor_hud_moves_monitor_overlay_viewport_crop_and_objective_together(){
        use std::cell::Cell;
        thread_local!{
            static ACCEPT:Cell<bool>=const{Cell::new(false)};
            static EDGE:Cell<[i32;4]>=const{Cell::new([0;4])};
            static CROP:Cell<[i32;4]>=const{Cell::new([0;4])};
            static TAB:Cell<[i32;2]>=const{Cell::new([0;2])};
        }
        extern "fastcall" fn group(p:u32)->u32{
            if !ACCEPT.with(|v|v.get()){return 0;}
            unsafe{
                let p=p as *const u32;
                assert_eq!(*p,2);
                for (i,dims) in [0x00ec010cu32,0x002a002a].into_iter().enumerate(){
                    let h=*p.add(0xbc/4+i) as *mut u32;*h.add(1)=dims;
                }
            }
            1
        }
        extern "fastcall" fn edge(x:i32,y:i32,w:i32,h:i32)->u32{EDGE.with(|v|v.set([x,y,w,h]));1}
        extern "fastcall" fn bind(node:u32,_target:u32,_x:i32,_y:i32,_root:u32,_r:u32)->u32{
            let p=unsafe{*(node as *const u32).add(1)} as *const i32;
            CROP.with(|v|v.set(unsafe{[*p.add(3),*p.add(5),*p.add(7),*p.add(9)]}));1
        }
        extern "fastcall" fn tab(_node:u32,_target:u32,_x:i32,_y:i32,root:u32,_image:u32,_r:u32)->u32{
            let p=root as *const i32;TAB.with(|v|v.set(unsafe{[*p,*p.add(1)]}));1
        }
        extern "thiscall" fn position(p:u32,x:i32,y:i32){
            let p=p as *mut i32;unsafe{*p.add(0x14/4)=x;*p.add(0x18/4)=y;}
        }
        let mut m=LiveMemory::default();
        m.map_image(0x004e6000,&[0u8;4096],&[3]).unwrap();
        m.map_image(0x004ed000,&[0u8;4096],&[3]).unwrap();
        let mut page=[0u8;4096];
        page[0x428+0xc..0x428+0x10].copy_from_slice(&(position as *const () as u32).to_le_bytes());
        m.map_image(0x004d3000,&page,&[1]).unwrap();
        let mut headers=[[0u32;14];2];headers[0][1]=0x00760086;headers[1][1]=0x00150015;
        unsafe{
            for (i,(addr,x,y)) in [(0x004e6af4u32,0,962),(0x004e6bb0,50,1010)].into_iter().enumerate(){
                let o=std::slice::from_raw_parts_mut(addr as *mut u32,0xbc/4);
                o[0]=0x004d3428;o[0x14/4]=x;o[0x18/4]=y;o[0x34/4]=1;o[0x3c/4]=headers[i].as_mut_ptr() as u32;
            }
            std::slice::from_raw_parts_mut(0x004e6ac0 as *mut i32,4).copy_from_slice(&[0,962,134,1080]);
            std::slice::from_raw_parts_mut(0x004edb58 as *mut i32,6).copy_from_slice(&[10,970,110,1070,100,100]);
        }
        let mut cfg=[0u32;10];cfg[1]=4;cfg[3]=121;cfg[5]=63;cfg[7]=126;cfg[9]=105;
        let node=[4u32,cfg.as_ptr() as u32];
        let mut origin=[0i32,962];let mut crop=[0i32;4];
        let (code,objective)=LiveMemory::sensor_layout_code(200,1920,1080,
            group as *const () as u32,edge as *const () as u32,[bind as *const () as u32,tab as *const () as u32]).unwrap();
        let p=m.map_thunks(&code).unwrap();
        let run:extern "fastcall" fn(u32,u32,i32,i32,u32,u32)->u32=unsafe{std::mem::transmute(p)};
        run(node.as_ptr() as u32,0x004e6c6c,0,0,origin.as_mut_ptr() as u32,crop.as_mut_ptr() as u32);
        assert_eq!(origin,[0,962]);assert_eq!(headers[0][1],0x00760086);
        CROP.with(|v|assert_eq!(v.get(),[121,63,126,105]));
        EDGE.with(|v|assert_eq!(v.get(),[0;4]));
        ACCEPT.with(|v|v.set(true));
        run(node.as_ptr() as u32,0x004e6c6c,0,0,origin.as_mut_ptr() as u32,crop.as_mut_ptr() as u32);
        assert_eq!(origin,[0,844]);
        assert_eq!(unsafe{std::slice::from_raw_parts(0x004e6ac0 as *const i32,4)},&[0,844,268,1080]);
        assert_eq!(unsafe{std::slice::from_raw_parts(0x004edb58 as *const i32,6)},&[20,860,220,1060,200,200]);
        assert_eq!(unsafe{std::slice::from_raw_parts(0x004e6bc4 as *const i32,2)},&[99,939]);
        CROP.with(|v|assert_eq!(v.get(),[242,126,253,211]));
        EDGE.with(|v|assert_eq!(v.get(),[20,860,200,200]));
        assert_eq!((cfg[3],cfg[5],cfg[7],cfg[9]),(121,63,126,105));
        let mut tab_cfg=[0u32;10];tab_cfg[5]=119;
        let node=[4u32,tab_cfg.as_ptr() as u32];
        let draw_tab:extern "fastcall" fn(u32,u32,i32,i32,u32,u32,u32)->u32=unsafe{std::mem::transmute(p+objective)};
        draw_tab(node.as_ptr() as u32,0x004e657c,0,0,origin.as_ptr() as u32,0,0);
        TAB.with(|v|assert_eq!(v.get(),[134,844]));
        assert_eq!(origin,[0,844]);
    }

    #[test]
    fn sensor_edge_installation_covers_initial_and_rebuild_call_atomically(){
        let mut page=vec![0u8;4096];
        let first=[0xe8,0x0c,0x09,0,0];
        let second=[0xe8,0x62,0x0c,0,0];
        page[0x3ff..0x404].copy_from_slice(&first);
        page[0xa9..0xae].copy_from_slice(&second);
        // A bad second signature must not leave the initial call patched.
        {
            let mut m=LiveMemory::default();
            let mut bad=page.clone();bad[0xa9]=0x90;
            m.map_image(0x00410000,&bad,&[5]).unwrap();
            assert!(m.install_sensor_half_edges().is_err());
            assert_eq!(unsafe{std::slice::from_raw_parts(0x004103ff as *const u8,5)},&first);
        }
        let mut m=LiveMemory::default();
        m.map_image(0x00410000,&page,&[5]).unwrap();
        m.install_sensor_half_edges().unwrap();
        let destination=|site:u32|{
            let bytes=unsafe{std::slice::from_raw_parts(site as *const u8,5)};
            assert_eq!(bytes[0],0xe8);
            (site+5).wrapping_add(u32::from_le_bytes(bytes[1..5].try_into().unwrap()))
        };
        let dst=destination(0x004103ff);
        assert_ne!(dst,0x00410d10);
        assert_eq!(dst,destination(0x004100a9));
    }

    #[test]
    fn sensor_half_edges_keep_full_rect_and_agree_with_endpoint_clip(){
        use std::cell::Cell;
        thread_local!{
            static HALF:Cell<u32>=const{Cell::new(0)};
            static RECT:Cell<*mut i32>=const{Cell::new(std::ptr::null_mut())};
            static INNER:Cell<[i32;4]>=const{Cell::new([0;4])};
        }
        extern "C" fn mode()->u32{HALF.with(|v|v.get())}
        extern "fastcall" fn original(x:i32,y:i32,w:i32,h:i32)->u32{
            RECT.with(|v|unsafe{std::slice::from_raw_parts_mut(v.get(),4).copy_from_slice(&[x,y,x+w,y+h]);});
            INNER.with(|v|v.set([x/2,y/2,x/2+w/2,y/2+h/2]));
            42
        }
        let mut rect=[0i32;4];
        RECT.with(|v|v.set(rect.as_mut_ptr()));
        let mut m=LiveMemory::default();
        let code=LiveMemory::sensor_edges_code(Some([mode as *const () as u32,original as *const () as u32,rect.as_mut_ptr() as u32])).unwrap();
        let run:extern "fastcall" fn(i32,i32,i32,i32)->u32=unsafe{std::mem::transmute(m.map_thunks(&code).unwrap())};
        for (x,y,w,h) in [(11,21,13,15),(10,20,13,15),(11,21,12,14),(10,20,12,14)]{
            HALF.with(|v|v.set(1));
            assert_eq!(run(x,y,w,h),42);
            assert_eq!(rect,[x,y,x+w,y+h]);
            assert_eq!(INNER.with(|v|v.get()),[x/2,y/2,(x+w)/2,(y+h)/2]);
        }
        HALF.with(|v|v.set(0));
        assert_eq!(run(11,21,13,15),42);
        assert_eq!(rect,[11,21,24,36]);
        assert_eq!(INNER.with(|v|v.get()),[5,10,11,17]);
    }

    #[test]
    fn nanite_shared_image_scales_positions_and_rect_transactionally(){
        extern "thiscall" fn init(_:u32,_:u32)->u32{77}
        extern "fastcall" fn resize(p:u32)->u32{
            let header=unsafe{std::slice::from_raw_parts_mut(p as *mut u32,14)};
            if header[4]==0x1000{header[4]=0x2000;}
            p
        }
        extern "thiscall" fn position(p:u32,x:i32,y:i32){
            let obj=unsafe{std::slice::from_raw_parts_mut(p as *mut i32,12)};
            obj[0x14/4]=x;obj[0x18/4]=y;
        }
        extern "thiscall" fn rect(p:u32,flag:u32,rect:*const [i32;4]){
            assert_eq!(flag,0);
            let obj=unsafe{std::slice::from_raw_parts_mut(p as *mut i32,12)};
            obj[0x20/4..0x30/4].copy_from_slice(unsafe{&*rect});
        }
        let mut m=LiveMemory::default();
        for (page,offset) in [(0x004ce000,0x870usize),(0x004d3000,0x428)]{
            let mut bytes=vec![0u8;4096];
            bytes[offset+0xc..offset+0x10].copy_from_slice(&(position as *const () as u32).to_le_bytes());
            bytes[offset+0x18..offset+0x1c].copy_from_slice(&(rect as *const () as u32).to_le_bytes());
            m.map_image(page,&bytes,&[1]).unwrap();
        }
        let delta=1280u32; // 1920-wide target, center 960.
        let code=LiveMemory::nanite_code(150,resize as *const () as u32,
            Some([init as *const () as u32,&delta as *const u32 as u32])).unwrap();
        let run:extern "thiscall" fn(u32,u32)->u32=unsafe{std::mem::transmute(m.map_thunks(&code).unwrap())};
        let mut image=[0u32;14];
        image[4]=0x1000;
        let mut root=vec![0u32;0x270/4];
        root[0]=0x004ce870;
        root[0x14/4]=920;root[0x18/4]=8;
        root[0x20/4..0x30/4].copy_from_slice(&[900,4,970,24]);
        for (i,offset) in [0x3c,0xf8,0x1b4].into_iter().enumerate(){
            let child=&mut root[offset/4..];
            child[0]=0x004d3428;
            child[0x34/4]=u32::from(i==0);
            child[0x3c/4]=image.as_mut_ptr() as u32;
            child[0x14/4]=900+20*i as u32;
            child[0x18/4]=10;
        }
        let original=root.clone();
        // Refuse a shared header with inconsistent ownership before resizing.
        root[(0xf8+0x34)/4]=1;
        assert_eq!(run(root.as_mut_ptr() as u32,0),77);
        assert_eq!(image[4],0x1000);
        root=original.clone();
        // Allocation failure leaves geometry and pixel pointer unchanged.
        image[4]=0x3000;
        assert_eq!(run(root.as_mut_ptr() as u32,0),77);
        assert_eq!(root,original);
        assert_eq!(image[4],0x3000);
        image[4]=0x1000;
        assert_eq!(run(root.as_mut_ptr() as u32,0),77);
        assert_eq!(image[4],0x2000);
        assert_eq!(&root[0x20/4..0x30/4],&[870,6,975,36]);
        assert_eq!((root[0x14/4],root[0x18/4]),(900,12));
        for (i,offset) in [0x3c,0xf8,0x1b4].into_iter().enumerate(){
            let child=&root[offset/4..];
            assert_eq!(child[0x3c/4],image.as_ptr() as u32);
            assert_eq!((child[0x14/4],child[0x18/4]),(870+30*i as u32,15));
        }
    }

    #[test]
    fn shield_parent_transaction_controls_child_marker_and_font() {
        use std::cell::Cell;
        thread_local! {
            static REPLACEMENT:Cell<u32>=const{Cell::new(0)};
            static FONT_CALLS:Cell<u32>=const{Cell::new(0)};
        }
        extern "fastcall" fn bind(_:u32,parent:*mut u32,_a:u32,_b:u32,_c:u32,_d:u32,_e:u32)->u32{
            unsafe{*parent.add(0x3c/4)}
        }
        extern "fastcall" fn resize(image:*mut u32)->u32{
            let replacement=REPLACEMENT.with(Cell::get);
            if replacement!=0{unsafe{*image.add(4)=replacement;}}
            image as u32
        }
        extern "fastcall" fn position(parent:*mut u32,_edx:u32,x:u32,y:u32){
            unsafe{*parent.add(0x14/4)=x;*parent.add(0x18/4)=y;}
        }
        extern "fastcall" fn font(_:u32,_edx:u32,_face:u32,_h:u32,_w:u32,_weight:u32,_e:u32,_f:u32,_g:u32){
            FONT_CALLS.with(|v|v.set(v.get()+1));
        }
        let mut memory=LiveMemory::default();
        let mut vtable=vec![0u8;4096];
        vtable[0x434..0x438].copy_from_slice(&(position as *const () as u32).to_le_bytes());
        memory.map_image(0x004d3000,&vtable,&[1]).unwrap();
        let mut image=[0u32;14];image[4]=0x1234;
        let mut parent=[0u32;0x4c4/4];
        parent[0]=0x004d3428;parent[0x34/4]=1;parent[0x3c/4]=image.as_mut_ptr() as u32;
        parent[0xbc/4]=0x004ce610;parent[0x360/4]=0x004ce320;
        parent[0x14/4]=1820;parent[0x18/4]=980;
        let mut text=[0u32;10];text[1]=3;text[5]=6;text[7]=7;
        let mut gauge=[0u32;10];gauge[1]=4;gauge[3]=4;gauge[5]=5;gauge[7]=10;gauge[9]=20;
        let config=[4,0,4,text.as_ptr() as u32,4,gauge.as_ptr() as u32];
        let entry=memory.map_thunks(&LiveMemory::shield_parent_code(200,resize as *const () as u32,
            Some([bind as *const () as u32,font as *const () as u32])).unwrap()).unwrap();
        // Original caller: 32 bytes of locals/saved regs, then five
        // arguments. Return the marker at local +0x1c for inspection.
        let mut shim=vec![0x83,0xec,0x20,0x6a,0,0x6a,0,0x6a,0,0x68];
        shim.extend_from_slice(&600u32.to_le_bytes());shim.push(0x68);shim.extend_from_slice(&1280u32.to_le_bytes());
        shim.push(0xb8);shim.extend_from_slice(&entry.to_le_bytes());
        shim.extend_from_slice(&[0xff,0xd0,0x8b,0x44,0x24,0x1c,0x83,0xc4,0x20,0xc3]);
        let run:extern "fastcall" fn(*const u32,*mut u32)->u32=unsafe{
            std::mem::transmute(memory.map_thunks(&shim).unwrap())
        };
        let original=parent;
        FONT_CALLS.with(|v|v.set(0));REPLACEMENT.with(|v|v.set(0));
        assert_eq!(run(config.as_ptr(),parent.as_mut_ptr()),100);
        assert_eq!(parent,original);assert_eq!(image[4],0x1234);
        assert_eq!(FONT_CALLS.with(Cell::get),0);
        REPLACEMENT.with(|v|v.set(0x5678));
        // Invalid gauge bounds prevent even the parent image replacement.
        gauge[9]=3;
        assert_eq!(run(config.as_ptr(),parent.as_mut_ptr()),100);
        assert_eq!(parent,original);assert_eq!(image[4],0x1234);
        gauge[9]=20;
        assert_eq!(run(config.as_ptr(),parent.as_mut_ptr()),200);
        assert_eq!(image[4],0x5678);
        assert_eq!((parent[0x14/4],parent[0x18/4]),(1720,880));
        assert_eq!(FONT_CALLS.with(Cell::get),1);
    }

    #[test]
    fn font_space_advance_follows_successful_atlas_resize() {
        use std::cell::Cell;
        thread_local! {
            static IMAGE:Cell<u32>=const{Cell::new(0)};
            static BUFFER:Cell<u32>=const{Cell::new(0)};
            static COUNT:Cell<u32>=const{Cell::new(95)};
        }
        extern "fastcall" fn loader(_:u32)->u32{IMAGE.with(Cell::get)}
        extern "C" fn alloc(_:u32)->u32{BUFFER.with(Cell::get)}
        extern "C" fn release(_:u32){}
        extern "fastcall" fn parser(record:*mut u32)->u32 {
            unsafe {
                let image=*record as *const u8;
                let width=u16::from_le_bytes([*image.add(4),*image.add(5)]) as u32;
                *record.add(1)=width/95-1;
            }
            COUNT.with(Cell::get)
        }
        let mut memory=LiveMemory::default();
        let old=[0u16;190];
        let mut output=[0u16;760];
        let mut header=[0u8;56];
        header[0..4].copy_from_slice(&190u32.to_le_bytes());
        header[4..6].copy_from_slice(&190u16.to_le_bytes());
        header[6..8].copy_from_slice(&1u16.to_le_bytes());
        header[9]=0x21;
        header[16..20].copy_from_slice(&(old.as_ptr() as u32).to_le_bytes());
        header[52..56].copy_from_slice(&190u32.to_le_bytes());
        let original=header;
        let image=header.as_mut_ptr() as u32;
        IMAGE.with(|v|v.set(image));
        let malloc=alloc as *const () as u32;
        let free=release as *const () as u32;
        let atlas=memory.map_thunks(&LiveMemory::font_atlas_code(200,false,Some([
            loader as *const () as u32,&malloc as *const u32 as u32,&free as *const u32 as u32
        ])).unwrap()).unwrap();
        let load=memory.map_thunks(&LiveMemory::font_record_load_code(atlas)).unwrap();
        // Test-call shim reproduces the verified caller's EBP record pointer.
        let mut shim=vec![0x55,0x89,0xcd,0x31,0xc9,0xb8];
        shim.extend_from_slice(&load.to_le_bytes());
        shim.extend_from_slice(&[0xff,0xd0,0x5d,0xc3]);
        let load:extern "fastcall" fn(*mut u32)->u32=unsafe{
            std::mem::transmute(memory.map_thunks(&shim).unwrap())
        };
        let parse:extern "fastcall" fn(*mut u32)->u32=unsafe{
            std::mem::transmute(memory.map_thunks(&LiveMemory::font_record_parse_code(parser as *const () as u32)).unwrap())
        };
        let mut record=[image,0];
        BUFFER.with(|v|v.set(0));
        assert_eq!(load(record.as_mut_ptr()),image);
        assert_eq!(header,original);
        assert_eq!(record[1],u32::MAX);
        assert_eq!(parse(record.as_mut_ptr()),95);
        assert_eq!(record[1],1);
        BUFFER.with(|v|v.set(output.as_mut_ptr() as u32));
        assert_eq!(load(record.as_mut_ptr()),image);
        assert_eq!(u16::from_le_bytes(header[4..6].try_into().unwrap()),380);
        assert_eq!(record[1],2);
        assert_eq!(parse(record.as_mut_ptr()),95);
        assert_eq!(record[1],2); // not the resized parser's unscaled subtraction (3)
        record[1]=2;
        COUNT.with(|v|v.set(94));
        assert_eq!(parse(record.as_mut_ptr()),94);
        assert_eq!(record[1],3); // failed parse is left to original error handling
    }

    #[test]
    fn font_atlas_native_thunk_scales_both_axes_and_preserves_failed_load() {
        use std::cell::Cell;
        thread_local! {
            static IMAGE:Cell<u32>=const{Cell::new(0)};
            static BUFFER:Cell<u32>=const{Cell::new(0)};
            static SIZE:Cell<u32>=const{Cell::new(0)};
            static FREED:Cell<u32>=const{Cell::new(0)};
        }
        extern "fastcall" fn loader(_:u32)->u32{IMAGE.with(Cell::get)}
        extern "C" fn alloc(n:u32)->u32{SIZE.with(|v|v.set(n));BUFFER.with(Cell::get)}
        extern "C" fn release(p:u32){FREED.with(|v|v.set(p))}
        let mut memory=LiveMemory::default();
        let mut header=[0u8;56];
        // Two rows, including an all-key column that the retail parser can
        // still detect after scaling. No retail data is used in the fixture.
        let old=[1u16,0,2,3,0,4];
        let mut output=[0u16;15];
        let old_ptr=old.as_ptr() as u32;
        let image=header.as_mut_ptr() as u32;
        let malloc=alloc as *const () as u32;
        let free=release as *const () as u32;
        let stubs=[loader as *const () as u32,&malloc as *const u32 as u32,&free as *const u32 as u32];
        header[0..4].copy_from_slice(&6u32.to_le_bytes());
        header[4..6].copy_from_slice(&3u16.to_le_bytes());
        header[6..8].copy_from_slice(&2u16.to_le_bytes());
        header[9]=0x21;
        header[16..20].copy_from_slice(&old_ptr.to_le_bytes());
        header[52..56].copy_from_slice(&3u32.to_le_bytes());
        IMAGE.with(|v|v.set(image));
        let unchanged=header;
        let entry=memory.map_thunks(&LiveMemory::font_atlas_code(150,false,Some(stubs)).unwrap()).unwrap();
        let run:extern "fastcall" fn(u32)->u32=unsafe{std::mem::transmute(entry)};
        BUFFER.with(|v|v.set(0));
        assert_eq!(run(0),image);
        assert_eq!(header,unchanged);
        assert_eq!(FREED.with(Cell::get),0);
        assert_eq!(SIZE.with(Cell::get),30);
        SIZE.with(|v|v.set(0));
        BUFFER.with(|v|v.set(output.as_mut_ptr() as u32));
        let original=memory.map_thunks(&LiveMemory::font_atlas_code(100,false,Some(stubs)).unwrap()).unwrap();
        let run_original:extern "fastcall" fn(u32)->u32=unsafe{std::mem::transmute(original)};
        assert_eq!(run_original(0),image);
        assert_eq!(header,unchanged);
        assert_eq!(SIZE.with(Cell::get),0);
        header[9]=0x23; // unsupported auxiliary/keyed form before parsing
        assert_eq!(run(0),image);
        assert_eq!(SIZE.with(Cell::get),0);
        header[9]=0x21;
        assert_eq!(run(0),image);
        assert_eq!(u32::from_le_bytes(header[0..4].try_into().unwrap()),15);
        assert_eq!(u16::from_le_bytes(header[4..6].try_into().unwrap()),5);
        assert_eq!(u16::from_le_bytes(header[6..8].try_into().unwrap()),3);
        assert_eq!(u32::from_le_bytes(header[52..56].try_into().unwrap()),5);
        assert_eq!(FREED.with(Cell::get),old_ptr);
        assert_eq!(output,[1,1,0,0,2,1,1,0,0,2,3,3,0,0,4]);
        IMAGE.with(|v|v.set(0));
        assert_eq!(run(0),0);
        // The sprite path accepts indices, but the font parser still refuses
        // the very same header. Palette bytes and ownership do not change.
        let mut indexed=[0u8;56];
        let indices=[1u8,0,2,3];
        let palette=[0u16;256];
        let mut enlarged=[0u8;16];
        indexed[0..4].copy_from_slice(&4u32.to_le_bytes());
        indexed[4..6].copy_from_slice(&2u16.to_le_bytes());
        indexed[6..8].copy_from_slice(&2u16.to_le_bytes());
        indexed[9]=0x20;
        indexed[14..16].copy_from_slice(&256u16.to_le_bytes());
        indexed[16..20].copy_from_slice(&(indices.as_ptr() as u32).to_le_bytes());
        indexed[24..28].copy_from_slice(&(palette.as_ptr() as u32).to_le_bytes());
        indexed[52..56].copy_from_slice(&2u32.to_le_bytes());
        let original=indexed;
        let image=indexed.as_mut_ptr() as u32;
        IMAGE.with(|v|v.set(image));
        BUFFER.with(|v|v.set(enlarged.as_mut_ptr() as u32));
        SIZE.with(|v|v.set(0));
        FREED.with(|v|v.set(0));
        assert_eq!(run(0),image);
        assert_eq!(indexed,original);
        assert_eq!(SIZE.with(Cell::get),0);
        let sprite:extern "fastcall" fn(u32)->u32=unsafe{std::mem::transmute(
            memory.map_thunks(&LiveMemory::font_atlas_code(200,true,Some(stubs)).unwrap()).unwrap())};
        BUFFER.with(|v|v.set(0));
        assert_eq!(sprite(0),image);
        assert_eq!(indexed,original);
        assert_eq!(FREED.with(Cell::get),0);
        BUFFER.with(|v|v.set(enlarged.as_mut_ptr() as u32));
        assert_eq!(sprite(0),image);
        assert_eq!(SIZE.with(Cell::get),16);
        assert_eq!(FREED.with(Cell::get),indices.as_ptr() as u32);
        assert_eq!(&indexed[4..8],&[4,0,4,0]);
        assert_eq!(&indexed[14..16],&original[14..16]);
        assert_eq!(&indexed[24..28],&original[24..28]);
        assert_eq!(enlarged,[1,1,0,0,1,1,0,0,2,2,3,3,2,2,3,3]);
    }

    #[test]
    fn hud_native_thunk_executes_indexed_copy_and_oom() {
        use std::cell::Cell;
        thread_local! {
            static IMAGE: Cell<u32> = const { Cell::new(0) };
            static BUFFER: Cell<u32> = const { Cell::new(0) };
            static SIZE: Cell<u32> = const { Cell::new(0) };
            static FREED: Cell<u32> = const { Cell::new(0) };
        }
        extern "fastcall" fn loader(_:u32)->u32 { IMAGE.with(Cell::get) }
        extern "C" fn alloc(n:u32)->u32 { SIZE.with(|v|v.set(n)); BUFFER.with(Cell::get) }
        extern "C" fn release(p:u32) { FREED.with(|v|v.set(p)); }
        let mut memory=LiveMemory::default();
        let mut header=[0u8;56];
        let old=[1u8,2,3,4];
        let mut new=vec![0u8;2560];
        let width=1280u32;
        let malloc=alloc as *const () as u32;
        let free=release as *const () as u32;
        let image=header.as_mut_ptr() as u32;
        let old_ptr=old.as_ptr() as u32;
        let new_ptr=new.as_mut_ptr() as u32;
        header[0..4].copy_from_slice(&4u32.to_le_bytes());
        header[4..6].copy_from_slice(&2u16.to_le_bytes());
        header[6..8].copy_from_slice(&2u16.to_le_bytes());
        header[9]=0x20;
        header[16..20].copy_from_slice(&old_ptr.to_le_bytes());
        header[52..56].copy_from_slice(&2u32.to_le_bytes());
        IMAGE.with(|v|v.set(image));
        let entry=memory.hud_test_thunk([loader as *const () as u32,&width as *const u32 as u32,&malloc as *const u32 as u32,&free as *const u32 as u32],100,1080).unwrap();
        let run:extern "fastcall" fn(u32)->u32=unsafe{std::mem::transmute(entry)};
        let original=header;
        BUFFER.with(|v|v.set(0));
        assert_eq!(run(b"topstrip\0".as_ptr() as u32),image);
        assert_eq!(header,original);
        assert_eq!(FREED.with(Cell::get),0);
        BUFFER.with(|v|v.set(new_ptr));
        assert_eq!(run(b"other\0".as_ptr() as u32),image);
        assert_eq!(header,original);
        // An original-sized override never widens even if the name matches.
        let original_width=1024u32;
        let original_entry=memory.hud_test_thunk([loader as *const () as u32,&original_width as *const u32 as u32,&malloc as *const u32 as u32,&free as *const u32 as u32],100,1080).unwrap();
        let run_original:extern "fastcall" fn(u32)->u32=unsafe{std::mem::transmute(original_entry)};
        SIZE.with(|v|v.set(0));
        assert_eq!(run_original(b"TOPSTRIP\0".as_ptr() as u32),image);
        assert_eq!(header,original);
        assert_eq!(SIZE.with(Cell::get),0);
        assert_eq!(run(b"ToPsTrIp\0".as_ptr() as u32),image);
        assert_eq!(SIZE.with(Cell::get),2560);
        assert_eq!(FREED.with(Cell::get),old_ptr);
        assert_eq!(&header[4..6],&1280u16.to_le_bytes());
        assert_eq!(&header[16..20],&new_ptr.to_le_bytes());
        for (i,value) in [1u8,2,3,4].into_iter().enumerate(){
            assert!(new[i*640..(i+1)*640].iter().all(|&p|p==value));
        }
        // Repeated load at the requested width must not allocate or free.
        SIZE.with(|v|v.set(0));
        FREED.with(|v|v.set(0));
        let widened=header;
        assert_eq!(run(b"topstrip\0".as_ptr() as u32),image);
        assert_eq!(header,widened);
        assert_eq!(SIZE.with(Cell::get),0);
        assert_eq!(FREED.with(Cell::get),0);

        // Edge artwork uses the actual native thunk, not only the Rust oracle.
        let strip=[10u8,11,12,13,14,15,16,17];
        let mut expanded=vec![0u8;1280];
        header=original;
        header[0..4].copy_from_slice(&8u32.to_le_bytes());
        header[4..6].copy_from_slice(&8u16.to_le_bytes());
        header[6..8].copy_from_slice(&1u16.to_le_bytes());
        header[16..20].copy_from_slice(&(strip.as_ptr() as u32).to_le_bytes());
        header[52..56].copy_from_slice(&8u32.to_le_bytes());
        BUFFER.with(|v|v.set(expanded.as_mut_ptr() as u32));
        assert_eq!(run(b"topstrip\0".as_ptr() as u32),image);
        assert_eq!(&expanded[..2],&[10,11]);
        assert_eq!(&expanded[1278..],&[16,17]);
        assert!(expanded[2..321].iter().all(|&p|p==12));
        assert!(expanded[959..1278].iter().all(|&p|p==15));

        // Each independent load's failure checks start with empty allocator logs.
        SIZE.with(|v|v.set(0));
        FREED.with(|v|v.set(0));
        // Direct-color image: two rows of two packed 16-bit pixels.
        let old16=[0x12u8,0x34,0x56,0x78,0x9a,0xbc,0xde,0xf0];
        let mut new16=vec![0u8;5120];
        header=original;
        header[9]=0x21;
        let old16_ptr=old16.as_ptr() as u32;
        header[16..20].copy_from_slice(&old16_ptr.to_le_bytes());
        BUFFER.with(|v|v.set(new16.as_mut_ptr() as u32));
        let valid=header;
        // Reject inconsistent pixel counts and auxiliary ownership.
        header[0..4].copy_from_slice(&3u32.to_le_bytes());
        let malformed=header;
        assert_eq!(run(b"iconback\0".as_ptr() as u32),image);
        assert_eq!(header,malformed);
        header=valid;
        header[20..24].copy_from_slice(&1u32.to_le_bytes());
        let auxiliary=header;
        assert_eq!(run(b"iconback\0".as_ptr() as u32),image);
        assert_eq!(header,auxiliary);
        assert_eq!(SIZE.with(Cell::get),0);
        assert_eq!(FREED.with(Cell::get),0);
        header=valid;
        assert_eq!(run(b"iconback_extra\0".as_ptr() as u32),image);
        assert_eq!(header,valid);
        assert_eq!(run(b"ICONBACK\0".as_ptr() as u32),image);
        assert_eq!(SIZE.with(Cell::get),5120);
        assert_eq!(FREED.with(Cell::get),old16_ptr);
        assert_eq!(&header[4..6],&1280u16.to_le_bytes());
        assert_eq!(&header[0..4],&2560u32.to_le_bytes());
        assert_eq!(&header[52..56],&1280u32.to_le_bytes());
        for (i,pixel) in old16.chunks_exact(2).enumerate(){
            assert!(new16[i*1280..(i+1)*1280].chunks_exact(2).all(|p|p==pixel));
        }

        // At 200% the edge art increases uniformly in both directions;
        // the middle fills the remaining width without changing the palette.
        let strip2=[10u8,11,12,13,14,15,16,17,20,21,22,23,24,25,26,27];
        let mut enlarged=vec![0u8;1280*4];
        header=original;
        header[0..4].copy_from_slice(&16u32.to_le_bytes());
        header[4..6].copy_from_slice(&8u16.to_le_bytes());
        header[16..20].copy_from_slice(&(strip2.as_ptr() as u32).to_le_bytes());
        header[52..56].copy_from_slice(&8u32.to_le_bytes());
        let initial=header;
        let scaled=memory.hud_test_thunk([loader as *const () as u32,&width as *const u32 as u32,
            &malloc as *const u32 as u32,&free as *const u32 as u32],200,1080).unwrap();
        let run_scaled:extern "fastcall" fn(u32)->u32=unsafe{std::mem::transmute(scaled)};
        SIZE.with(|v|v.set(0));
        FREED.with(|v|v.set(0));
        BUFFER.with(|v|v.set(0));
        assert_eq!(run_scaled(b"topstrip\0".as_ptr() as u32),image);
        assert_eq!(header,initial);
        assert_eq!(SIZE.with(Cell::get),5120);
        assert_eq!(FREED.with(Cell::get),0);
        BUFFER.with(|v|v.set(enlarged.as_mut_ptr() as u32));
        assert_eq!(run_scaled(b"topstrip\0".as_ptr() as u32),image);
        assert_eq!(&header[4..6],&1280u16.to_le_bytes());
        assert_eq!(&header[6..8],&4u16.to_le_bytes());
        assert_eq!(&header[0..4],&5120u32.to_le_bytes());
        assert_eq!(FREED.with(Cell::get),strip2.as_ptr() as u32);
        for y in 0..4 {
            let add=if y<2 {0}else{10};
            let row=&enlarged[y*1280..(y+1)*1280];
            assert_eq!(&row[..4],&[10+add,10+add,11+add,11+add]);
            assert_eq!(&row[1276..],&[16+add,16+add,17+add,17+add]);
            for (x,&pixel) in row[4..1276].iter().enumerate() {
                assert_eq!(pixel,12+add+(x*4/1272) as u8);
            }
        }
        // Vertical overflow falls back before allocating or changing ownership.
        let tall=vec![0u8;8*600];
        header=initial;
        header[0..4].copy_from_slice(&4800u32.to_le_bytes());
        header[6..8].copy_from_slice(&600u16.to_le_bytes());
        header[16..20].copy_from_slice(&(tall.as_ptr() as u32).to_le_bytes());
        let too_tall=header;
        SIZE.with(|v|v.set(0));FREED.with(|v|v.set(0));
        assert_eq!(run_scaled(b"topstrip\0".as_ptr() as u32),image);
        assert_eq!(header,too_tall);
        assert_eq!(SIZE.with(Cell::get),0);
        assert_eq!(FREED.with(Cell::get),0);
    }
    #[test]
    fn native_memory_live_roundtrip(){
        let mut m=LiveMemory::default();
        let a=m.allocate_aligned(17,16).unwrap();
        m.write_u32(a,42).unwrap();
        assert_eq!(unsafe{(a as *const u32).read()},42);
        unsafe{(a as *mut u32).write(99);}
        assert_eq!(m.read_u32(a).unwrap(),99);
        assert!(m.write_u32(a+15,0).is_err());
        assert_eq!(m.allocation_size(a).unwrap(),17);
        m.free(a).unwrap();
        assert!(m.read_u32(a).is_err());
    }
 }

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_real_provider_roundtrip() {
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut crt=CrtState::default();
    let mut memory=live::LiveMemory::default();
    let address=memory.allocate(4).unwrap();
    memory.write_u32(address,41).unwrap();
    let identity=ImportIdentity::new("kernel32.dll",ImportSymbol::Name("InterlockedIncrement".into()));
    let target=registry.target_address(&identity).unwrap();
    let frame=GuestCallFrame{return_address:1,ecx:0,argument_base:0,arguments:vec![address]};
    let result=registry.invoke_with_io(&identity,target,&frame,&mut crt,&mut memory).unwrap();
    assert_eq!(result,ProviderReturn::U32(42));
    assert_eq!(unsafe{(address as *const u32).read()},42);
    memory.free(address).unwrap();
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_thunk_provider_roundtrip() {
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    use std::cell::RefCell;
    use std::ffi::c_void;
    struct Context { registry:GuestCallRegistry, crt:CrtState, memory:live::LiveMemory }
    thread_local! { static CTX:RefCell<Option<Context>>=const{RefCell::new(None)}; }
    extern "C" fn dispatch(id:u32,frame:*const u32,ecx:u32)->u32 {
        if id!=1 || frame.is_null(){return 0;}
        // Test-only trusted frame from our generated thunk.
        let result=std::panic::catch_unwind(||CTX.with(|cell|{
            let mut guard=cell.borrow_mut();
            let c=guard.as_mut().unwrap();
            let identity=ImportIdentity::new("kernel32.dll",ImportSymbol::Name("InterlockedIncrement".into()));
            let target=c.registry.target_address(&identity).unwrap();
            let f=GuestCallFrame{return_address:unsafe{frame.read()},ecx,
                argument_base:unsafe{frame.add(1)} as u32,arguments:vec![unsafe{frame.add(1).read()}]};
            match c.registry.invoke_with_io(&identity,target,&f,&mut c.crt,&mut c.memory){
                Ok(ProviderReturn::U32(v))=>v,_=>0,
            }
        }));
        result.unwrap_or(0)
    }
    unsafe extern "C" {
        fn mmap(a:*mut c_void,n:usize,p:i32,f:i32,fd:i32,o:i32)->*mut c_void;
        fn mprotect(a:*mut c_void,n:usize,p:i32)->i32;
        fn munmap(a:*mut c_void,n:usize)->i32;
    }
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut memory=live::LiveMemory::default();
    let address=memory.allocate(4).unwrap();
    memory.write_u32(address,41).unwrap();
    CTX.with(|c|*c.borrow_mut()=Some(Context{registry,crt:CrtState::default(),memory}));
    let code=emit_provider_thunk(1,dispatch as *const () as u32,CallingConvention::Stdcall{argument_count:1}).unwrap();
    unsafe {
        let p=mmap(std::ptr::null_mut(),4096,3,0x22,-1,0);
        assert_ne!(p as usize,usize::MAX);
        std::ptr::copy_nonoverlapping(code.as_ptr(),p.cast::<u8>(),code.len());
        assert_eq!(mprotect(p,4096,5),0);
        let call:extern "stdcall" fn(u32)->u32=std::mem::transmute(p);
        for expected in 42..142 {assert_eq!(call(address),expected);}
        assert_eq!((address as *const u32).read(),141);
        assert_eq!(munmap(p,4096),0);
    }
    CTX.with(|c|*c.borrow_mut()=None);
}

#[cfg(all(target_os="linux",target_arch="x86"))]
pub(crate) fn emit_provider_thunk(id:u32, dispatcher:u32, convention:crate::dispatch::CallingConvention)->Result<Vec<u8>,String>{
    if dispatcher==0 || id==0{return Err("null native dispatcher or binding".into());}
    let bytes=convention.argument_count().checked_mul(4).ok_or("argument size overflow")?;
    let pop=u16::try_from(bytes).map_err(|_|"native argument frame too large")?;
    let mut code=vec![0x55,0x89,0xe5,0x83,0xe4,0xf0,0x83,0xec,0x04,0x51,0x8d,0x45,0x04,0x50,0x68];
    code.extend_from_slice(&id.to_le_bytes());
    code.push(0xb8);
    code.extend_from_slice(&dispatcher.to_le_bytes());
    code.extend_from_slice(&[0xff,0xd0,0xc9]);
    if convention.callee_pops_arguments() && pop!=0 {
        code.push(0xc2);code.extend_from_slice(&pop.to_le_bytes());
    }else{code.push(0xc3);}
    Ok(code)
}
// RaiseException needs the guest register image before the normal thunk
// changes EBP, EAX and ESP. PUSHFD/PUSHAD save the entry state on guest stack.
#[cfg(all(target_os="linux",target_arch="x86"))]
fn emit_exception_thunk(id:u32,dispatcher:u32)->Result<Vec<u8>,String>{
    if id==0 || dispatcher==0{return Err("invalid exception thunk".into());}
    let mut code=vec![0x9c,0x60,0x89,0xe5,0x83,0xe4,0xf0,0x55,0xff,0x75,0x18,0x8d,0x45,0x24,0x50,0x68];
    code.extend_from_slice(&id.to_le_bytes());
    code.push(0xb8);code.extend_from_slice(&dispatcher.to_le_bytes());
    // Restore the saved register image and return from the four-argument stdcall.
    code.extend_from_slice(&[0xff,0xd0,0x89,0xec,0x61,0x9d,0xc2,0x10,0]);
    Ok(code)
}

#[cfg(all(target_os="linux",target_arch="x86"))]
fn native_exception_context(saved:[u32;9],return_address:u32,frame:u32,cs:u16,ss:u16)->Result<Vec<u8>,String>{
    let mut context=vec![0u8;716];
    let esp=frame.checked_add(20).ok_or("exception resume ESP overflow")?;
    for (offset,value) in [(0,0x10003),(156,saved[0]),(160,saved[1]),(164,saved[4]),
        (168,saved[5]),(172,saved[6]),(176,saved[7]),(180,saved[2]),(184,return_address),
        (188,u32::from(cs)),(192,saved[8]),(196,esp),(200,u32::from(ss))]{
        context[offset..offset+4].copy_from_slice(&value.to_le_bytes());
    }
    Ok(context)
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_thunk_metadata(){
    use crate::dispatch::CallingConvention::*;
    let a=emit_provider_thunk(7,0x12345678,Stdcall{argument_count:3}).unwrap();
    assert_eq!(&a[a.len()-3..],&[0xc2,12,0]);
    let b=emit_provider_thunk(8,0x12345678,Cdecl{argument_count:3}).unwrap();
    assert_eq!(b.last(),Some(&0xc3));
    assert!(emit_provider_thunk(0,0,Cdecl{argument_count:0}).is_err());
    assert!(emit_provider_thunk(1,1,Stdcall{argument_count:16384}).is_err());
}

#[cfg(all(target_os="linux",target_arch="x86"))]
const NATIVE_GAME_APIS:&[(&str,&str,usize)]=&[
    ("kernel32.dll","CreateEventA",4),
    ("kernel32.dll","SetEvent",1),
    ("kernel32.dll","ResetEvent",1),
    ("kernel32.dll","WaitForSingleObject",2),
    ("kernel32.dll","WaitForMultipleObjects",4),
    ("kernel32.dll","CompareFileTime",2),
    ("kernel32.dll","GetSystemDefaultLangID",0),
    ("advapi32.dll","RegCreateKeyExA",9),
    ("advapi32.dll","RegQueryValueExA",6),
    ("advapi32.dll","RegSetValueExA",6),
    ("kernel32.dll","SetCurrentDirectoryA",1),
    ("kernel32.dll","GetExitCodeThread",2),
    ("advapi32.dll","RegOpenKeyA",3),
    ("advapi32.dll","RegCreateKeyA",3),
    ("advapi32.dll","RegSetValueA",5),
    ("advapi32.dll","RegQueryValueA",4),
    ("advapi32.dll","RegDeleteKeyA",2),
    ("advapi32.dll","RegDeleteValueA",2),
    ("advapi32.dll","RegEnumKeyExA",8),
    ("kernel32.dll","CreateFileMappingA",6),
    ("kernel32.dll","OpenFileMappingA",3),
    ("kernel32.dll","MapViewOfFile",5),
    ("kernel32.dll","UnmapViewOfFile",1),
    ("kernel32.dll","CreateSemaphoreA",4),
    ("kernel32.dll","ReleaseSemaphore",3),
    // Startup-only thunk, not a Win32 module export.
    ("recoil.internal","MovieAudioClock",3),
    ("recoil.internal","RetailWarning",1),
    ("recoil.internal","RetailCaptureSourceGain",3),
    ("recoil.internal","RetailResumeSourceGain",1),
];

#[cfg(all(target_os="linux",target_arch="x86"))]
pub(crate) fn register_native_game_providers(registry:&mut crate::dispatch::GuestCallRegistry)->Result<(),String>{
    use crate::dispatch::*;
    for (index,(dll,name,count)) in NATIVE_GAME_APIS.iter().enumerate(){
        let identity=ImportIdentity::new(dll,crate::compat::ImportSymbol::Name((*name).into()));
        if registry.registration(&identity).is_some(){return Err(format!("native game provider already registered: {name}"));}
        registry.register_internal(identity,ProviderRegistration{
            address:GuestFunctionAddress(0x7ffe_0f40+index as u32*4),
            convention:CallingConvention::Stdcall{argument_count:*count},
            implementation:InternalProvider::NativeGuest,
        })?;
    }
    Ok(())
}

#[cfg(all(target_os="linux",target_arch="x86"))]
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct NativeUnwindRequest {
    target:u32,
    target_ip:u32,
    record_ptr:u32,
    value:u32,
    caller:u32,
    stack:u32,
    teb:Option<u32>,
    search_active:bool,
}
#[cfg(all(target_os="linux",target_arch="x86"))]
impl NativeUnwindRequest {
    fn same_stack_teb(self)->Result<u32,String>{
        if self.search_active{return Err("unwind during native SEH search unsupported".into());}
        if self.target_ip!=self.caller{return Err("native unwind context transfer unsupported".into());}
        self.teb.ok_or_else(||"native unwind requires active TEB".into())
    }
}
#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_unwind_request_rejects_unsupported_transfers(){
    let request=NativeUnwindRequest{target:1,target_ip:2,record_ptr:0,value:3,caller:2,stack:4,teb:Some(5),search_active:false};
    assert_eq!(request.same_stack_teb().unwrap(),5);
    assert!(NativeUnwindRequest{target_ip:6,..request}.same_stack_teb().is_err());
    assert!(NativeUnwindRequest{search_active:true,..request}.same_stack_teb().is_err());
    assert!(NativeUnwindRequest{teb:None,..request}.same_stack_teb().is_err());
}
// Owned, single-consumption transfer state carried across the provider boundary.
#[cfg(all(target_os="linux",target_arch="x86"))]
struct PendingNativeUnwind {
    request:NativeUnwindRequest,
    context:Vec<u8>,
    chain:Vec<(u32,u32)>,
}
#[cfg(all(target_os="linux",target_arch="x86"))]
impl PendingNativeUnwind {
    fn validate_stack(&self,low:u32,top:u32)->Result<(),String>{
        let frame=self.request.stack;
        let resume=frame.checked_add(20).ok_or("native unwind stack overflow")?;
        let capture=frame.checked_sub(36).ok_or("native unwind capture underflow")?;
        if low>=top||frame%4!=0||capture<low||resume>top{
            return Err("native unwind stack outside TEB bounds".into());
        }
        if self.context.len()!=716||self.context[196..200]!=resume.to_le_bytes(){
            return Err("native unwind context stack mismatch".into());
        }
        Ok(())
    }
    fn validate_owner(&self,active_teb:Option<u32>)->Result<u32,String>{
        let teb=self.request.same_stack_teb()?;
        if active_teb!=Some(teb){return Err("pending native unwind TEB changed".into());}
        Ok(teb)
    }
}
#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn pending_native_unwind_checks_stack_bounds(){
    let mut pending=PendingNativeUnwind{
        request:NativeUnwindRequest{target:0x1800,target_ip:2,record_ptr:0,value:3,caller:2,stack:0x1100,teb:Some(5),search_active:false},
        context:vec![0;716],chain:vec![],
    };
    pending.context[196..200].copy_from_slice(&0x1114u32.to_le_bytes());
    assert!(pending.validate_stack(0x1000,0x2000).is_ok());
    assert!(pending.validate_stack(0x1100,0x2000).is_err());
    assert!(pending.validate_stack(0x1000,0x1110).is_err());
    assert!(pending.validate_stack(0x2000,0x1000).is_err());
    pending.context[196]=0;
    assert!(pending.validate_stack(0x1000,0x2000).is_err());
    pending.request.stack=u32::MAX-3;
    assert!(pending.validate_stack(0,u32::MAX).is_err());
}
#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn pending_native_unwind_rejects_changed_owner(){
    let pending=PendingNativeUnwind{
        request:NativeUnwindRequest{target:1,target_ip:2,record_ptr:0,value:3,caller:2,stack:4,teb:Some(5),search_active:false},
        context:vec![0;716],chain:vec![],
    };
    assert_eq!(pending.validate_owner(Some(5)).unwrap(),5);
    assert!(pending.validate_owner(Some(6)).is_err());
    assert!(pending.validate_owner(None).is_err());
}
#[cfg(all(target_os="linux",target_arch="x86"))]
enum NativeBoundaryResult {
    Value(u32),
    #[cfg(feature="interactive")]
    FramePace(u32,std::time::Instant),
    Calls(Vec<crate::dispatch::GuestCall>,Option<u32>),
    DialogInit(crate::dispatch::GuestCall,u32),
    #[cfg(feature="interactive")]
    Modal(crate::dispatch::GuestCall),
    Vfw(crate::vfw::VfwDriverCall),
    VfwOpen(u32),
    VfwClose(u32),
    VfwFrame(crate::vfw::VfwFrameCall),
    Window(crate::dispatch::WindowCreation),
    Exit(u32),
    Exception{record:[u32;20],context:Vec<u8>,chain:Vec<(u32,u32)>},
    Unwind(PendingNativeUnwind),
    Sleep(u32),
    Join(u32,u32),
    Acquire(u32),
    ThreadExit(u32),
    WaitMessage,
    WaitEvents(Vec<u32>,bool,u32),
}

#[cfg(all(target_os="linux",target_arch="x86"))]
#[derive(Clone,Copy,Debug)]
enum NativeThreadState{Suspended,Ready,Running,Waiting(NativeWait),Finished(u32)}
 
#[cfg(all(target_os="linux",target_arch="x86"))]
#[derive(Clone,Copy,Debug)]
enum NativeWait {
    Sleep(std::time::Instant),
    Join(u32,Option<std::time::Instant>),
    Critical(u32),
    Message,
}
#[cfg(all(target_os="linux",target_arch="x86"))]
impl NativeWait {
    fn ready(self,d:&NativeDispatch,now:std::time::Instant)->bool{
        match self{
            Self::Sleep(deadline)=>now>=deadline,
            Self::Join(id,deadline)=>matches!(d.threads.get(&id).map(|t|t.state),Some(NativeThreadState::Finished(_)))
                || deadline.is_some_and(|deadline|now>=deadline),
            Self::Critical(ptr)=>d.critical_sections.get(&ptr).is_none_or(|&(_,depth)|depth==0),
            Self::Message=>!d.crt.message_queue.is_empty(),
        }
    }
    fn timer(self)->bool{
        matches!(self,Self::Sleep(_)|Self::Join(_,Some(_)))
    }
}

#[cfg(all(target_os="linux",target_arch="x86"))]
#[repr(C,align(16))]
struct NativeFiberContext {
    // FXSAVE requires a 16-byte aligned 512-byte area. ESP is at byte 512.
    fx:[u8;512],
    esp:u32,
}
#[cfg(all(target_os="linux",target_arch="x86"))]
impl NativeFiberContext {
    fn new()->Self{
        let mut fx=[0;512];
        fx[..2].copy_from_slice(&0x037fu16.to_le_bytes());
        fx[24..28].copy_from_slice(&0x1f80u32.to_le_bytes());
        Self{fx,esp:0}
    }
}
#[cfg(all(target_os="linux",target_arch="x86"))]
struct NativeFiber {
    context:NativeFiberContext,
    stack:u32,
    teb:u32,
}

#[cfg(all(target_os="linux",target_arch="x86"))]
#[derive(Clone,Copy)]
struct NativeThread{entry:u32,parameter:u32,stack_size:u32,state:NativeThreadState}

#[cfg(all(target_os="linux",target_arch="x86"))]
struct MovieSync {
    controller:u32,
    wall:u32,
    target:u32,
    audio:Option<u32>,
    had_audio:bool,
}
#[cfg(all(target_os="linux",target_arch="x86"))]
impl MovieSync {
    fn select(state:&mut Option<Self>,controller:u32,wall:u32,previous:u32,audio:Option<u32>)->u32 {
        let valid=|v:u32|v<=i32::MAX as u32;
        let previous_valid=valid(previous);
        let wall=if valid(wall){wall}else{state.as_ref().filter(|s|s.controller==controller&&previous_valid).map_or(0,|s|s.wall)};
        let audio=audio.filter(|v|valid(*v));
        let reset=!previous_valid||state.as_ref().map_or(true,|s|s.controller!=controller);
        if reset {
            let target=audio.unwrap_or(wall).max(if previous_valid{previous}else{0});
            *state=Some(Self{controller,wall,target,audio,had_audio:audio.is_some()});
            return target;
        }
        let s=state.as_mut().unwrap();
        let base=s.target.max(previous);
        let target=match (s.audio,audio) {
            (Some(old),Some(now))=>base.saturating_add(now.saturating_sub(old)),
            (None,Some(now)) if !s.had_audio=>base.max(now),
            (None,Some(_))=>base,
            (_,None) if s.had_audio=>base.saturating_add(wall.saturating_sub(s.wall)),
            (_,None)=>base.max(wall),
        }.min(i32::MAX as u32);
        s.wall=wall;
        s.target=target;
        s.audio=audio;
        s.had_audio|=audio.is_some();
        target
    }
}
#[cfg(all(target_os="linux",target_arch="x86"))]
pub(crate) struct NativeDispatch {
    registry:crate::dispatch::GuestCallRegistry,
    crt:crate::dispatch::CrtState,
    pub(crate) memory:live::LiveMemory,
    bindings: BTreeMap<u32,crate::dispatch::ImportIdentity>,
    active_teb:Option<u32>,
    critical_sections:BTreeMap<u32,(u32,u32)>,
    command_lines:[u32;2],
    global_blocks:BTreeMap<u32,(u32,u32,u32,bool)>,
    local_blocks:BTreeMap<u32,(u32,u32,u32,bool)>,
    provider_modules:BTreeMap<u32,String>,
    provider_exports:BTreeMap<crate::dispatch::ImportIdentity,u32>,
    next_dynamic_id:u32,
    registry_keys:BTreeMap<(u32,String),BTreeMap<String,(u32,Vec<u8>)>>,
    registry_handles:BTreeMap<u32,(u32,String)>,
    events:BTreeMap<u32,(bool,bool)>,
    // Named objects are confined to this guest process, never host-global.
    mapping_objects:BTreeMap<u32,(Option<String>,u32,u32)>, // backing VA -> (name, size, view refs)
    mapping_handles:BTreeMap<u32,u32>, // handle -> backing VA
    semaphore_objects:BTreeMap<u32,(Option<String>,u32,u32)>, // object -> (name, count, maximum)
    semaphore_handles:BTreeMap<u32,u32>,
    guest_cwd:Vec<u8>,
    seh_search_active:bool,
    dialog_counts:BTreeMap<(String,String,u32),u32>,
    movie_sync:Option<MovieSync>,
    cooperative_threads:bool,
    threads:BTreeMap<u32,NativeThread>,
    next_thread_id:u32,
    fibers:BTreeMap<u32,Box<NativeFiber>>,
    main_context:*mut NativeFiberContext,
    main_teb:Option<u32>,
    active_selector:Option<u16>,
    last_worker:u32,
    #[cfg(feature="interactive")]
    frontend_image_verified:bool,
    #[cfg(feature="interactive")]
    frontend_seen_stack:Option<Vec<u32>>,
    #[cfg(feature="interactive")]
    window:Option<crate::live::Window>,
    #[cfg(feature="interactive")]
    next_window_pump:std::time::Instant,
}
#[cfg(all(target_os="linux",target_arch="x86"))]
impl NativeDispatch {
    pub(crate) fn new(registry:crate::dispatch::GuestCallRegistry)->Self{
        Self{registry,crt:Default::default(),memory:Default::default(),bindings:BTreeMap::new(),active_teb:None,critical_sections:BTreeMap::new(),command_lines:[0;2],global_blocks:BTreeMap::new(),local_blocks:BTreeMap::new(),
            provider_modules:BTreeMap::new(),provider_exports:BTreeMap::new(),next_dynamic_id:0x4000_0000,
            registry_keys:BTreeMap::new(),registry_handles:BTreeMap::new(),events:BTreeMap::new(),mapping_objects:BTreeMap::new(),mapping_handles:BTreeMap::new(),semaphore_objects:BTreeMap::new(),semaphore_handles:BTreeMap::new(),guest_cwd:b"C:\\".to_vec(),seh_search_active:false,dialog_counts:BTreeMap::new(),movie_sync:None,cooperative_threads:std::env::var_os("RECOIL_NATIVE_COOPERATIVE_THREADS").is_some(),threads:BTreeMap::new(),next_thread_id:2,
            fibers:BTreeMap::new(),main_context:std::ptr::null_mut(),main_teb:None,active_selector:None,last_worker:0,
            #[cfg(feature="interactive")] frontend_image_verified:false,
            #[cfg(feature="interactive")] frontend_seen_stack:None,
            #[cfg(feature="interactive")] window:None,
            #[cfg(feature="interactive")] next_window_pump:std::time::Instant::now(),
        }
    }
    #[cfg(feature="interactive")]
    pub(crate) fn set_frontend_image_verified(&mut self,verified:bool){self.frontend_image_verified=verified;}
    pub(crate) fn set_retail_ui_scale(&mut self,scale:u32){self.crt.retail_ui_scale=scale; }
    #[cfg(feature="interactive")]
    pub(crate) fn enable_window(&mut self,fullscreen:bool)->Result<(),String>{
        self.window=Some(crate::live::Window::open(fullscreen)?);
        self.crt.live=Some(crate::live::Input::default());
        self.next_window_pump=std::time::Instant::now();
        Ok(())
    }
    fn primary_frame(crt:&crate::dispatch::CrtState,memory:&live::LiveMemory)->Result<Option<(u32,u32,Vec<u8>)>,String>{
        let Some(surface)=crt.ddraw.surfaces.get(&crt.ddraw.primary) else{return Ok(None);};
        if surface.lost || surface.locked || surface.dc_count!=0{return Ok(None);}
        let palette=crt.ddraw.palettes.get(&surface.palette);
        #[cfg(feature="d3d2-gpu-test")]
        let _timing=crate::hw_profile::NativeTimer::new(crate::hw_profile::Phase::Convert);
        let pixels=crate::dispatch::ddraw_surface_to_bgra(memory,surface,palette).map_err(|e|format!("native frame conversion: {e:?}"))?;
        Ok(Some((surface.width,surface.height,pixels)))
    }
    #[cfg(feature="interactive")]
    fn service_window(window:&mut Option<crate::live::Window>,crt:&mut crate::dispatch::CrtState,
        memory:&live::LiveMemory,next:&mut std::time::Instant)->Result<bool,String>{
        let Some(window)=window.as_mut() else{return Ok(true);};
        // Modal loop owns the SDL queue and presentation while callbacks run.
        if crt.modal_dialog.is_some(){return Ok(true);}
        let now=std::time::Instant::now();
        if now<*next{return Ok(true);}
        *next=now+std::time::Duration::from_millis(2);
        #[cfg(feature="d3d2-gpu-test")]
        let _timing=crate::hw_profile::NativeTimer::new(crate::hw_profile::Phase::NativePump);
        if !window.pump(crt)?{return Ok(false);}
        if window.frame_due() && window.primary_refresh_needed(crt.ddraw.primary,crt.ddraw.primary_copies,now){
            // A fresh primary copy after the queued load is the presentation
            // signal; retail manager and save-pointer lifetimes are unrelated.
            let ready=window.load_frame_ready(crt.ddraw.primary_copies);
            let frame=if !window.frontend_visible() || ready {Self::primary_frame(crt,memory)?}else{None};
            if ready && frame.as_ref().is_some_and(|(_,_,pixels)|crate::frontend::nonuniform_frame(pixels) && !crate::frontend::green_loading_frame(pixels)){
                window.reveal_load_frame();
            }
            // Keep the previous displayed image during a guest surface lock.
            if window.frontend_visible() || frame.is_some() || crt.ddraw.primary==0{
                window.present(crt,frame)?;
                window.note_primary_present(crt.ddraw.primary,crt.ddraw.primary_copies);
            }
        }
        Ok(true)
    }
    pub(crate) fn bind(&mut self,id:u32,identity:crate::dispatch::ImportIdentity,dispatcher:u32)->Result<Vec<u8>,String>{
        if id==0 || self.bindings.contains_key(&id){return Err("duplicate or zero native binding".into());}
        let r=self.registry.registration(&identity).ok_or("not a callable provider")?;
        // Initially admit only the provider whose native behavior has been tested.
        if !self.approved(&identity) {
            return Err("provider not yet approved for native dispatch".into());
        }
        let code=if r.implementation==crate::dispatch::InternalProvider::KernelRaiseException && dispatcher==bridge_address(){
            emit_exception_thunk(id,bridge::exception_address())?
        }else if r.implementation==crate::dispatch::InternalProvider::KernelRtlUnwind && dispatcher==bridge_address(){
            let mut code=emit_exception_thunk(id,bridge::exception_address())?;
            // POPAD restores EAX, so publish the actual unwind return value
            // in its saved slot before restoring the remaining registers.
            let tail=code.len()-7;
            code.splice(tail..tail,[0x89,0x45,0x1c]);
            code
        }else{emit_provider_thunk(id,dispatcher,r.convention)?};
        self.bindings.insert(id,identity);
        Ok(code)
    }
    pub(crate) fn install_missing(&mut self,slot:u32)->Result<u32,String>{
        // UD2 is deliberately non-returning; the fault EIP identifies the import.
        let address=self.memory.map_thunks(&[0x0f,0x0b])?;
        self.memory.patch_iat(slot,address)?;
        Ok(address)
    }
    pub(crate) fn probe_dll_attach(&mut self,base:u32,path:&str,dll_base:u32,entry:u32)->Result<(),String>{
        self.probe_dll_sequence(base,path,&[(dll_base,entry)])
    }
    pub(crate) fn probe_dll_sequence(&mut self,base:u32,path:&str,entries:&[(u32,u32)])->Result<(),String>{
        self.probe_process_sequence(base,path,entries,None).map(|_|())
    }
    pub(crate) fn probe_game_entry(&mut self,base:u32,path:&str,entries:&[(u32,u32)],entry:u32)->Result<u32,String>{
        self.probe_process_sequence(base,path,entries,Some(entry))?.ok_or("game entry result missing".into())
    }
    fn probe_process_sequence(&mut self,base:u32,path:&str,entries:&[(u32,u32)],game_entry:Option<u32>)->Result<Option<u32>,String>{
        if entries.iter().any(|&(_,entry)|!self.memory.is_executable(entry))
            || game_entry.is_some_and(|entry|!self.memory.is_executable(entry)){
            return Err("native entry point is not executable".into());
        }
        let stack=self.memory.allocate(1024*1024)?;
        let teb=teb::Teb::new(&mut self.memory,stack,1024*1024)?;
        let peb=teb.attach_peb(&mut self.memory,base)?;
        self.publish_process_heap(peb)?;
        teb.process_parameters(&mut self.memory,peb,path)?;
        for &(dll_base,entry) in entries {
        // stdcall DllMain(hModule, DLL_PROCESS_ATTACH, NULL).
        // Reserve alignment padding, push arguments, call, restore padding, return.
        let mut code=vec![0x83,0xec,0x08,0x6a,0,0x6a,1,0x68];
        code.extend_from_slice(&dll_base.to_le_bytes());
        code.push(0xb8);
        code.extend_from_slice(&entry.to_le_bytes());
        code.extend_from_slice(&[0xff,0xd0,0x83,0xc4,0x08,0xc3]);
        let wrapper=self.memory.map_thunks(&code)?;
        println!("NATIVE_ATTACH_BEGIN base={dll_base:08x} entry={entry:08x} wrapper={wrapper:08x}");
        use std::io::Write;
        std::io::stdout().flush().map_err(|e|e.to_string())?;
        let result=unsafe{bridge::run_with_teb(self,wrapper,stack+1024*1024,&teb)}?;
        println!("NATIVE_ATTACH_RETURN eax={result:08x}");
        if result==0{return Err(format!("DLL process attach returned FALSE: {dll_base:08x}"));}
        self.crt.msvfw.mark_module_attached(dll_base);
        }
        let result=if let Some(entry)=game_entry{
            println!("NATIVE_GAME_ENTRY_BEGIN base={base:08x} entry={entry:08x}");
            use std::io::Write;
            std::io::stdout().flush().map_err(|e|e.to_string())?;
            let result=unsafe{bridge::run_with_teb(self,entry,stack+1024*1024,&teb)}?;
            println!("NATIVE_GAME_ENTRY_RETURN eax={result:08x}");
            Some(result)
        }else{None};
        drop(teb);
        Ok(result)
    }
    fn publish_process_heap(&mut self,peb:u32)->Result<(),String>{
        let heap=self.crt.ensure_process_heap().ok_or("native process heap handle exhausted")?;
        self.memory.write_u32(peb+0x18,heap)
    }
    pub(crate) fn prepare_process(&mut self,base:u32,path:&str)->Result<(),String>{
        let stack=self.memory.allocate(1024*1024)?;
        let teb=teb::Teb::new(&mut self.memory,stack,1024*1024)?;
        let peb=teb.attach_peb(&mut self.memory,base)?;
        self.publish_process_heap(peb)?;
        let params=teb.process_parameters(&mut self.memory,peb,path)?;
        println!("NATIVE_PROCESS teb={:08x} peb={peb:08x} params={params:08x} stack={stack:08x}",teb.base);
        drop(teb);
        Ok(())
    }
    pub(crate) fn set_asset_root(&mut self,root:std::path::PathBuf){self.crt.asset_root=Some(root);}
    pub(crate) fn import_registry_file(&mut self,path:&std::path::Path)->Result<(),String>{
        use std::io::Read;
        let mut bytes=Vec::new();
        std::fs::File::open(path).map_err(|e|format!("registry import: {e}"))?
            .take(4*1024*1024+1).read_to_end(&mut bytes).map_err(|e|format!("registry import: {e}"))?;
        let keys=config::parse_registry(&bytes)?;
        for (key,values) in keys{self.registry_keys.entry(key).or_default().extend(values);}
        Ok(())
    }
    // Runtime-owned modules expose only explicitly approved function thunks.
    // Their handles are opaque tokens, not fabricated PE image headers.
    pub(crate) fn register_provider_modules(&mut self)->Result<(),String>{
        let mut names=vec!["kernel32.dll","user32.dll","gdi32.dll","ddraw.dll","dinput.dll","winmm.dll","dsound.dll","ole32.dll","advapi32.dll","avifil32.dll","msvfw32.dll","msvcp50.dll"];
        if self.registry.registration(&crate::dispatch::ImportIdentity::new("ucrtbase.dll",crate::compat::ImportSymbol::Name("malloc".into()))).is_some(){names.extend(["ucrtbase.dll","ntdll.dll"]);}
        for name in names{
            if self.crt.modules.contains_key(name){continue;}
            let token=self.memory.allocate(1)?;
            self.provider_modules.insert(token,name.to_owned());
            self.register_image(name,&format!("C:\\Windows\\System32\\{name}"),token,false);
        }
        Ok(())
    }
    pub(crate) fn provider_export_by_module(&mut self,name:&str,key:&str)->Result<u32,String>{
        let module=self.crt.modules.get(name).copied().unwrap_or(0);
        self.provider_export(module,key)
    }
    fn provider_export(&mut self,module:u32,key:&str)->Result<u32,String>{
        use crate::compat::ImportSymbol;
        let Some(name)=self.provider_modules.get(&module) else{return Ok(0);};
        let symbol=if let Some(ordinal)=key.strip_prefix("\0#"){
            let Ok(ordinal)=ordinal.parse::<u16>() else{return Ok(0);};
            ImportSymbol::Ordinal(ordinal)
        }else{
            if key.starts_with("__com_") || key.is_empty(){return Ok(0);}
            ImportSymbol::Name(key.to_owned())
        };
        let identity=crate::dispatch::ImportIdentity::new(name,symbol);
        if !self.approved(&identity){return Ok(0);}
        if let Some(&address)=self.provider_exports.get(&identity){return Ok(address);}
        let id=self.next_dynamic_id;
        if id>=0x8000_0000{return Err("dynamic provider ID space exhausted".into());}
        self.next_dynamic_id+=1;
        let code=self.bind(id,identity.clone(),bridge_address())?;
        let address=match self.memory.map_thunks(&code){
            Ok(address)=>address,
            Err(error)=>{self.bindings.remove(&id);return Err(error);}
        };
        self.provider_exports.insert(identity,address);
        Ok(address)
    }
    fn bounded_native_string(&self,ptr:u32)->Result<String,String>{
        if ptr==0{return Err("null native string".into());}
        let mut bytes=Vec::new();
        for i in 0..4096u32{
            let byte=self.memory.read_bytes(ptr.checked_add(i).ok_or("native string overflow")?,1)?[0];
            if byte==0{return Ok(String::from_utf8_lossy(&bytes).into_owned());}
            bytes.push(byte);
        }
        Err("unterminated native string".into())
    }
    pub(crate) fn register_export(&mut self,base:u32,name:String,address:u32){self.crt.module_exports.entry(base).or_default().insert(name,address);}
    pub(crate) fn register_image(&mut self,name:&str,path:&str,base:u32,main:bool){
        self.crt.modules.insert(name.to_ascii_lowercase(),base);
        self.crt.module_file_names.insert(base,path.to_owned());
        if main{self.crt.main_module_base=base;}
    }
    /// Explicit opt-in registration of an already-mapped codec module's
    /// direct DriverProc export. Never loads modules or invokes driver code.
    pub(crate) fn register_msvfw_codec_export(
        &mut self,
        module_name: &str,
        export_name: &str,
        stream_type: u32,
        handler: u32,
    ) -> Result<(), String> {
        let base = self
            .crt
            .modules
            .get(&module_name.to_ascii_lowercase())
            .copied()
            .ok_or("MSVFW32 codec module is not mapped")?;
        let address = self
            .crt
            .module_exports
            .get(&base)
            .and_then(|exports| exports.get(export_name))
            .copied()
            .ok_or("MSVFW32 codec DriverProc export is missing or not direct")?;
        if address == 0 || !self.memory.is_executable(address) {
            return Err("MSVFW32 codec DriverProc is not executable".into());
        }
        self.crt
            .msvfw
            .register_codec(stream_type, handler, address, base, |candidate| {
                candidate == address
            })
            .map_err(|error| format!("MSVFW32 codec registration rejected: {error:?}"))
    }
    pub(crate) fn approved(&self,identity:&crate::dispatch::ImportIdentity)->bool{
        // Only explicitly registered, bounded Cinepak CRT imports. Do not
        // expose arbitrary UCRT/NTDLL functions or side DLLs.
        if matches!(identity.module.as_str(),"ucrtbase.dll"|"ntdll.dll"){
            return self.registry.registration(identity).is_some_and(|r|matches!(r.implementation,
                crate::dispatch::InternalProvider::CodecCrtIob|crate::dispatch::InternalProvider::CodecCrtCommonVsprintf|
                crate::dispatch::InternalProvider::CodecCrtVsnprintf|crate::dispatch::InternalProvider::CodecCrtGetenv|
                crate::dispatch::InternalProvider::CodecCrtFwrite|crate::dispatch::InternalProvider::CodecCrtStrcspn|
                crate::dispatch::InternalProvider::CrtStrdup|crate::dispatch::InternalProvider::CrtFree|
                crate::dispatch::InternalProvider::CrtCtype(_)|crate::dispatch::InternalProvider::CrtMalloc|
                crate::dispatch::InternalProvider::CrtMemcmp|crate::dispatch::InternalProvider::CrtMemcpy|
                crate::dispatch::InternalProvider::CrtMemmove|crate::dispatch::InternalProvider::CrtStrChr|
                crate::dispatch::InternalProvider::CrtStrcmp|crate::dispatch::InternalProvider::CrtStrlen));
        }
        if self.registry.registration(identity).is_some_and(|r|r.implementation==crate::dispatch::InternalProvider::NativeGuest){
            return NATIVE_GAME_APIS.iter().any(|(dll,name,_)|identity.module==*dll &&
                matches!(&identity.symbol,crate::compat::ImportSymbol::Name(symbol) if symbol.as_str()==*name));
        }
        #[cfg(feature="d3d2-prototype")]
        if self.registry.registration(identity).is_some_and(|r|matches!(r.implementation,crate::dispatch::InternalProvider::D3d2Method)){
            return true;
        }
        self.registry.registration(identity).is_some_and(|r|matches!(r.implementation,
            crate::dispatch::InternalProvider::KernelIsBadPtr
            | crate::dispatch::InternalProvider::KernelInterlockedIncrement
            | crate::dispatch::InternalProvider::KernelInterlockedDecrement
            | crate::dispatch::InternalProvider::KernelInterlockedExchange
            | crate::dispatch::InternalProvider::KernelInterlockedCompareExchange
            | crate::dispatch::InternalProvider::KernelInterlockedExchangeAdd
            | crate::dispatch::InternalProvider::KernelGetCurrentProcessId
            | crate::dispatch::InternalProvider::KernelGetCurrentThreadId
            | crate::dispatch::InternalProvider::KernelGetCurrentProcess
            | crate::dispatch::InternalProvider::KernelGetCurrentThread
            | crate::dispatch::InternalProvider::KernelGetLastError
            | crate::dispatch::InternalProvider::KernelSetLastError
            | crate::dispatch::InternalProvider::KernelHeapCreate
            | crate::dispatch::InternalProvider::KernelHeapDestroy
            | crate::dispatch::InternalProvider::KernelHeapAlloc
            | crate::dispatch::InternalProvider::KernelHeapReAlloc
            | crate::dispatch::InternalProvider::KernelHeapFree
            | crate::dispatch::InternalProvider::KernelGetVersion
            | crate::dispatch::InternalProvider::KernelGetSystemInfo
            | crate::dispatch::InternalProvider::KernelWritePrivateProfileStringA
            | crate::dispatch::InternalProvider::KernelGetShortPathNameA
            | crate::dispatch::InternalProvider::UserWinHelpA
            | crate::dispatch::InternalProvider::KernelGetLocaleInfoA
            | crate::dispatch::InternalProvider::KernelGetLocaleInfoW
            | crate::dispatch::InternalProvider::KernelTerminateProcess
            | crate::dispatch::InternalProvider::UserWvsprintfA
            | crate::dispatch::InternalProvider::UserMoveWindow
            | crate::dispatch::InternalProvider::UserSetDlgItemInt
            | crate::dispatch::InternalProvider::UserGetDlgItemInt
            | crate::dispatch::InternalProvider::UserCheckDlgButton
            | crate::dispatch::InternalProvider::UserIsDlgButtonChecked
            | crate::dispatch::InternalProvider::UserCheckRadioButton
            | crate::dispatch::InternalProvider::WinmmDefDriverProc
            | crate::dispatch::InternalProvider::KernelLocalHandle
            | crate::dispatch::InternalProvider::KernelFreeResource
            | crate::dispatch::InternalProvider::KernelFlushFileBuffers
            | crate::dispatch::InternalProvider::OleCoTaskMemAlloc
            | crate::dispatch::InternalProvider::OleCoTaskMemFree
            | crate::dispatch::InternalProvider::OleCoFreeUnusedLibraries
            | crate::dispatch::InternalProvider::OleStringFromGUID2
            | crate::dispatch::InternalProvider::UserIsRectEmpty
            | crate::dispatch::InternalProvider::UserMapWindowPoints
            | crate::dispatch::InternalProvider::UserLoadStringW
            | crate::dispatch::InternalProvider::KernelGetOEMCP
            | crate::dispatch::InternalProvider::KernelGetACP
            | crate::dispatch::InternalProvider::KernelGetCPInfo
            | crate::dispatch::InternalProvider::KernelGetProcessVersion
            | crate::dispatch::InternalProvider::KernelGetTickCount
            | crate::dispatch::InternalProvider::KernelExitProcess
            | crate::dispatch::InternalProvider::KernelSleep
            | crate::dispatch::InternalProvider::KernelCreateThread
            | crate::dispatch::InternalProvider::KernelResumeThread
            | crate::dispatch::InternalProvider::KernelExitThread
            | crate::dispatch::InternalProvider::KernelCreateFileA
            | crate::dispatch::InternalProvider::KernelReadFile
            | crate::dispatch::InternalProvider::KernelWriteFile
            | crate::dispatch::InternalProvider::KernelCloseHandle
            | crate::dispatch::InternalProvider::KernelSetFilePointer
            | crate::dispatch::InternalProvider::KernelGetFileSize
            | crate::dispatch::InternalProvider::KernelFindFirstFileA
            | crate::dispatch::InternalProvider::KernelFindNextFileA
            | crate::dispatch::InternalProvider::KernelFindClose
            | crate::dispatch::InternalProvider::KernelGetFileAttributesA
            | crate::dispatch::InternalProvider::KernelGetCurrentDirectoryA
            | crate::dispatch::InternalProvider::KernelGetFullPathNameA
            | crate::dispatch::InternalProvider::KernelGetSystemDirectoryA
            | crate::dispatch::InternalProvider::KernelGetTempPathA
            | crate::dispatch::InternalProvider::KernelGetDriveTypeA
            | crate::dispatch::InternalProvider::KernelGetStartupInfoA
            | crate::dispatch::InternalProvider::KernelGetVersionExA
            | crate::dispatch::InternalProvider::KernelMultiByteToWideChar
            | crate::dispatch::InternalProvider::KernelWideCharToMultiByte
            | crate::dispatch::InternalProvider::KernelGetTimeZoneInformation
            | crate::dispatch::InternalProvider::KernelGetLocalTime
            | crate::dispatch::InternalProvider::KernelGetSystemTime
            | crate::dispatch::InternalProvider::KernelFileTimeToSystemTime
            | crate::dispatch::InternalProvider::KernelFileTimeToLocalFileTime
            | crate::dispatch::InternalProvider::KernelLocalFileTimeToFileTime
            | crate::dispatch::InternalProvider::KernelSystemTimeToFileTime
            | crate::dispatch::InternalProvider::KernelInitializeCriticalSection
            | crate::dispatch::InternalProvider::KernelEnterCriticalSection
            | crate::dispatch::InternalProvider::KernelLeaveCriticalSection
            | crate::dispatch::InternalProvider::KernelDeleteCriticalSection
            | crate::dispatch::InternalProvider::KernelTlsAlloc
            | crate::dispatch::InternalProvider::KernelTlsFree
            | crate::dispatch::InternalProvider::KernelTlsGetValue
            | crate::dispatch::InternalProvider::KernelTlsSetValue
            | crate::dispatch::InternalProvider::KernelDisableThreadLibraryCalls
            | crate::dispatch::InternalProvider::KernelGetModuleFileNameA
            | crate::dispatch::InternalProvider::KernelVirtualAlloc
            | crate::dispatch::InternalProvider::KernelVirtualFree
            | crate::dispatch::InternalProvider::KernelGetStdHandle
            | crate::dispatch::InternalProvider::KernelSetStdHandle
            | crate::dispatch::InternalProvider::KernelGetFileType
            | crate::dispatch::InternalProvider::KernelSetHandleCount
            | crate::dispatch::InternalProvider::KernelGetEnvironmentStringsW
            | crate::dispatch::InternalProvider::KernelFreeEnvironmentStringsA
            | crate::dispatch::InternalProvider::KernelFreeEnvironmentStringsW
            | crate::dispatch::InternalProvider::KernelGetModuleHandleA
            | crate::dispatch::InternalProvider::KernelGetModuleHandleW
            | crate::dispatch::InternalProvider::KernelGetProcessHeap
            | crate::dispatch::InternalProvider::KernelGetCommandLineA
            | crate::dispatch::InternalProvider::KernelGetCommandLineW
            | crate::dispatch::InternalProvider::KernelGetStringTypeA
            | crate::dispatch::InternalProvider::KernelGetStringTypeW
            | crate::dispatch::InternalProvider::KernelGetEnvironmentStrings
            | crate::dispatch::InternalProvider::KernelLCMapStringA
            | crate::dispatch::InternalProvider::KernelLCMapStringW
            | crate::dispatch::InternalProvider::KernelSetUnhandledExceptionFilter
            | crate::dispatch::InternalProvider::KernelLoadLibraryA
            | crate::dispatch::InternalProvider::KernelGetProcAddress
            | crate::dispatch::InternalProvider::KernelFreeLibrary
            | crate::dispatch::InternalProvider::KernelSetErrorMode
            | crate::dispatch::InternalProvider::UserRegisterWindowMessageA
            | crate::dispatch::InternalProvider::UserRegisterClipboardFormatA
            | crate::dispatch::InternalProvider::UserGetSystemMetrics
            | crate::dispatch::InternalProvider::UserLoadCursorA
            | crate::dispatch::InternalProvider::UserLoadIconA
            | crate::dispatch::InternalProvider::UserGetDC
            | crate::dispatch::InternalProvider::UserReleaseDC
            | crate::dispatch::InternalProvider::UserGetSysColor
            | crate::dispatch::InternalProvider::UserGetSysColorBrush
            | crate::dispatch::InternalProvider::GdiGetDeviceCaps
            | crate::dispatch::InternalProvider::GdiGetSystemPaletteEntries
            | crate::dispatch::InternalProvider::KernelLocalAlloc
            | crate::dispatch::InternalProvider::KernelLocalFree
            | crate::dispatch::InternalProvider::KernelLocalLock
            | crate::dispatch::InternalProvider::KernelLocalUnlock
            | crate::dispatch::InternalProvider::KernelLocalSize
            | crate::dispatch::InternalProvider::KernelLocalReAlloc
            | crate::dispatch::InternalProvider::KernelGlobalAlloc
            | crate::dispatch::InternalProvider::KernelGlobalFree
            | crate::dispatch::InternalProvider::KernelGlobalLock
            | crate::dispatch::InternalProvider::KernelGlobalUnlock
            | crate::dispatch::InternalProvider::KernelGlobalSize
            | crate::dispatch::InternalProvider::KernelGlobalHandle
            | crate::dispatch::InternalProvider::KernelRaiseException
            | crate::dispatch::InternalProvider::KernelRtlUnwind
            | crate::dispatch::InternalProvider::KernelGlobalReAlloc
            | crate::dispatch::InternalProvider::UserGetCursorPos
            | crate::dispatch::InternalProvider::UserSetCursorPos
            | crate::dispatch::InternalProvider::UserScreenToClient
            | crate::dispatch::InternalProvider::UserClientToScreen
            | crate::dispatch::InternalProvider::UserGetDesktopWindow
            | crate::dispatch::InternalProvider::UserGetWindowRect
            | crate::dispatch::InternalProvider::UserGetFocus
            | crate::dispatch::InternalProvider::UserGetActiveWindow
            | crate::dispatch::InternalProvider::UserGetForegroundWindow
            | crate::dispatch::InternalProvider::UserIsWindowVisible
            | crate::dispatch::InternalProvider::UserGetWindowThreadProcessId
            | crate::dispatch::InternalProvider::KernelQueryPerformanceFrequency
            | crate::dispatch::InternalProvider::KernelQueryPerformanceCounter
            | crate::dispatch::InternalProvider::GdiGetStockObject
            | crate::dispatch::InternalProvider::GdiCreateSolidBrush
            | crate::dispatch::InternalProvider::GdiCreateCompatibleDC
            | crate::dispatch::InternalProvider::GdiCreateCompatibleBitmap
            | crate::dispatch::InternalProvider::GdiCreateFont
            | crate::dispatch::InternalProvider::GdiSelectObjectSemantic
            | crate::dispatch::InternalProvider::GdiGetObject
            | crate::dispatch::InternalProvider::GdiDeleteObject
            | crate::dispatch::InternalProvider::GdiDeleteDC
            | crate::dispatch::InternalProvider::UserSetRectEmpty
            | crate::dispatch::InternalProvider::UserSetRect
            | crate::dispatch::InternalProvider::UserCopyRect
            | crate::dispatch::InternalProvider::UserOffsetRect
            | crate::dispatch::InternalProvider::UserInflateRect
            | crate::dispatch::InternalProvider::UserEqualRect
            | crate::dispatch::InternalProvider::UserIntersectRect
            | crate::dispatch::InternalProvider::UserRegisterClassA
            | crate::dispatch::InternalProvider::UserGetClassInfoA
            | crate::dispatch::InternalProvider::UserUnregisterClassA
            | crate::dispatch::InternalProvider::UserSetCursor
            | crate::dispatch::InternalProvider::UserShowCursor
            | crate::dispatch::InternalProvider::UserGetClientRect
            | crate::dispatch::InternalProvider::UserBeginDeferWindowPos
            | crate::dispatch::InternalProvider::UserDeferWindowPos
            | crate::dispatch::InternalProvider::UserEndDeferWindowPos
            | crate::dispatch::InternalProvider::UserSetWindowPos
            | crate::dispatch::InternalProvider::UserGetTopWindow
            | crate::dispatch::InternalProvider::UserGetDlgItem
            | crate::dispatch::InternalProvider::UserCreateDialogParamA
            | crate::dispatch::InternalProvider::UserDialogBoxParamA
            | crate::dispatch::InternalProvider::UserEndDialog
            | crate::dispatch::InternalProvider::UserWsprintfA
            | crate::dispatch::InternalProvider::UserGetDlgCtrlID
            | crate::dispatch::InternalProvider::UserGetWindow
            | crate::dispatch::InternalProvider::OleCoInitialize
            | crate::dispatch::InternalProvider::OleCoUninitialize
            | crate::dispatch::InternalProvider::OleCoCreateInstanceUnregistered
            | crate::dispatch::InternalProvider::WinmmTimeGetTime
            | crate::dispatch::InternalProvider::WinmmAuxGetDevCapsA
            | crate::dispatch::InternalProvider::WinmmAuxGetNumDevs
            | crate::dispatch::InternalProvider::WinmmAuxGetVolume
            | crate::dispatch::InternalProvider::WinmmAuxSetVolume
            | crate::dispatch::InternalProvider::WinmmMciSendCommandA
            | crate::dispatch::InternalProvider::WinmmMciGetErrorStringA
            | crate::dispatch::InternalProvider::DsoundCreate
            | crate::dispatch::InternalProvider::DsoundMethod(_)
            | crate::dispatch::InternalProvider::DsoundBufferMethod(_)
            | crate::dispatch::InternalProvider::UserCreateWindowExA
            | crate::dispatch::InternalProvider::UserDefWindowProcA
            | crate::dispatch::InternalProvider::UserCallWindowProcA
            | crate::dispatch::InternalProvider::UserSetWindowLongA
            | crate::dispatch::InternalProvider::UserGetWindowLongA
            | crate::dispatch::InternalProvider::UserGetParent
            | crate::dispatch::InternalProvider::UserSendMessageA
            | crate::dispatch::InternalProvider::UserDispatchMessageA
            | crate::dispatch::InternalProvider::UserSetWindowsHookExA
            | crate::dispatch::InternalProvider::UserUnhookWindowsHookEx
            | crate::dispatch::InternalProvider::UserShowWindow
            | crate::dispatch::InternalProvider::UserUpdateWindow
            | crate::dispatch::InternalProvider::UserDestroyWindow
            | crate::dispatch::InternalProvider::UserPostMessageA
            | crate::dispatch::InternalProvider::UserPostQuitMessage
            | crate::dispatch::InternalProvider::UserPeekMessageA
            | crate::dispatch::InternalProvider::UserGetMessageA
            | crate::dispatch::InternalProvider::UserTranslateMessage
            | crate::dispatch::InternalProvider::UserGetMessagePos
            | crate::dispatch::InternalProvider::UserGetMessageTime
            | crate::dispatch::InternalProvider::UserSetFocus
            | crate::dispatch::InternalProvider::UserSetForegroundWindow
            | crate::dispatch::InternalProvider::UserCallNextHookEx
            | crate::dispatch::InternalProvider::UserWaitMessage
            | crate::dispatch::InternalProvider::UserSetTimer
            | crate::dispatch::InternalProvider::UserKillTimer
            | crate::dispatch::InternalProvider::UserLoadMenuA
            | crate::dispatch::InternalProvider::UserSetMenu
            | crate::dispatch::InternalProvider::UserDrawMenuBar
            | crate::dispatch::InternalProvider::UserRemoveMenu
            | crate::dispatch::InternalProvider::UserGetSubMenu
            | crate::dispatch::InternalProvider::UserCheckMenuItem
            | crate::dispatch::InternalProvider::UserLoadStringA
            | crate::dispatch::InternalProvider::UserSetWindowTextA
            | crate::dispatch::InternalProvider::UserBeginPaint
            | crate::dispatch::InternalProvider::UserEndPaint
            | crate::dispatch::InternalProvider::UserInvalidateRect
            | crate::dispatch::InternalProvider::UserSystemParametersInfoA
            | crate::dispatch::InternalProvider::UserFindWindowA
            | crate::dispatch::InternalProvider::UserGetLastActivePopup
            | crate::dispatch::InternalProvider::UserIsIconic
            | crate::dispatch::InternalProvider::UserMessageBoxA
            | crate::dispatch::InternalProvider::UserMessageBoxExA
            | crate::dispatch::InternalProvider::UserDrawTextA
            | crate::dispatch::InternalProvider::UserSetDlgItemTextA
            | crate::dispatch::InternalProvider::UserEnableWindow
            | crate::dispatch::InternalProvider::UserMessageBeep
            | crate::dispatch::InternalProvider::GdiLoadBitmapA
            | crate::dispatch::InternalProvider::GdiBitBlt
            | crate::dispatch::InternalProvider::GdiStretchBlt
            | crate::dispatch::InternalProvider::GdiSetTextColor
            | crate::dispatch::InternalProvider::GdiSetBkMode
            | crate::dispatch::InternalProvider::GdiSetBkColor
            | crate::dispatch::InternalProvider::GdiGetTextMetricsA
            | crate::dispatch::InternalProvider::GdiGetTextExtentPoint32A
            | crate::dispatch::InternalProvider::KernelOutputDebugStringA
            | crate::dispatch::InternalProvider::KernelLstrlenA
            | crate::dispatch::InternalProvider::KernelLstrcpynA
            | crate::dispatch::InternalProvider::CrtStrcpy
            | crate::dispatch::InternalProvider::CrtStrcmp
            | crate::dispatch::InternalProvider::KernelLstrcatA
            | crate::dispatch::InternalProvider::KernelLstrcmpiA
            | crate::dispatch::InternalProvider::KernelFindResourceA
            | crate::dispatch::InternalProvider::KernelLoadResource
            | crate::dispatch::InternalProvider::KernelLockResource
            | crate::dispatch::InternalProvider::KernelSizeofResource
            | crate::dispatch::InternalProvider::KernelFormatMessageA
            | crate::dispatch::InternalProvider::KernelGetLogicalDriveStringsA
            | crate::dispatch::InternalProvider::KernelGetThreadPriority
            | crate::dispatch::InternalProvider::KernelSetThreadPriority
            | crate::dispatch::InternalProvider::KernelGlobalMemoryStatus
            | crate::dispatch::InternalProvider::KernelCreateDirectoryA
            | crate::dispatch::InternalProvider::AdvapiRegOpenKeyExA
            | crate::dispatch::InternalProvider::AdvapiRegCloseKey
            | crate::dispatch::InternalProvider::AdvapiGetUserNameA
            | crate::dispatch::InternalProvider::CppLockitCtor
            | crate::dispatch::InternalProvider::CppLockitDtor
            | crate::dispatch::InternalProvider::AvifilAviFileInit
            | crate::dispatch::InternalProvider::AvifilAviFileExit
            | crate::dispatch::InternalProvider::AvifilAviStreamOpenFromFileA
            | crate::dispatch::InternalProvider::AvifilAviStreamRelease
            | crate::dispatch::InternalProvider::AvifilAviStreamInfoA
            | crate::dispatch::InternalProvider::AvifilAviStreamLength
            | crate::dispatch::InternalProvider::AvifilAviStreamReadFormat
            | crate::dispatch::InternalProvider::AvifilAviStreamRead
            | crate::dispatch::InternalProvider::MsvfwICDecompress
            | crate::dispatch::InternalProvider::MsvfwICLocate
            | crate::dispatch::InternalProvider::MsvfwICSendMessage
            | crate::dispatch::InternalProvider::MsvfwICClose
            | crate::dispatch::InternalProvider::DdrawCreate
            | crate::dispatch::InternalProvider::DdrawEnumerateA
            | crate::dispatch::InternalProvider::DdrawMethod(_)
            | crate::dispatch::InternalProvider::DdrawSurfaceMethod(_)
            | crate::dispatch::InternalProvider::DdrawPaletteMethod(_)
            | crate::dispatch::InternalProvider::DdrawClipperMethod(_)
            | crate::dispatch::InternalProvider::DinputCreateA
            | crate::dispatch::InternalProvider::DinputInterfaceMethod(_)
            | crate::dispatch::InternalProvider::DinputDeviceMethod(_)
        ))
    }
    // Publish one RX arena for COM methods. IDs are separate from IAT bindings;
    // registry identities remain synthetic only inside the Rust dispatcher.
    pub(crate) fn prepare_com_thunks(&mut self)->Result<(),String>{
        use crate::dispatch::*;
        let families:[(usize,fn(usize)->u32);7]=[
            (DDRAW_METHOD_COUNT,ddraw_method_provider_address),
            (DDRAW_METHOD_COUNT,ddraw2_method_provider_address),
            (DDRAW_SURFACE_METHOD_COUNT,ddraw_surface_method_provider_address),
            (DDRAW_PALETTE_METHOD_COUNT,ddraw_palette_method_provider_address),
            (DDRAW_CLIPPER_METHOD_COUNT,ddraw_clipper_method_provider_address),
            (DINPUT_INTERFACE_METHOD_COUNT,dinput_interface_method_provider_address),
            (DINPUT_DEVICE_METHOD_COUNT,dinput_device_method_provider_address),
        ];
        let mut providers=Vec::new();
        for (count,address) in families{
            providers.extend((0..count).map(address));
        }
        // Older synthetic fixtures may omit the audio registry entirely.
        if self.registry.resolve_by_target(GuestFunctionAddress(dsound_method_provider_address(0))).is_ok(){
            providers.extend((0..DSOUND_METHOD_COUNT).map(dsound_method_provider_address));
            providers.extend((0..DSBUFFER_METHOD_COUNT).map(dsbuffer_method_provider_address));
        }
        #[cfg(feature="d3d2-prototype")]
        for kind in [crate::d3d2::ObjectKind::Direct3D,crate::d3d2::ObjectKind::Device,
            crate::d3d2::ObjectKind::Texture,crate::d3d2::ObjectKind::Viewport,crate::d3d2::ObjectKind::Material]{
            for slot in 0..kind.argument_counts().len(){
                let identity=ImportIdentity::new("DDRAW.dll",crate::compat::ImportSymbol::Name(format!("__com_D3D2_{kind:?}_{slot}")));
                providers.push(self.registry.target_address(&identity).ok_or("D3D2 provider registration missing")?);
            }
        }
        let mut code=Vec::new();
        let mut offsets=Vec::new();
        for provider in providers{

                let (_,identity)=self.registry.resolve_by_target(GuestFunctionAddress(provider))
                    .map_err(|e|format!("COM provider lookup: {e:?}"))?;
                let id=0x8000_0000u32+offsets.len() as u32;
                let thunk=self.bind(id,identity,bridge_address())?;
                while code.len()%16!=0{code.push(0xcc);}
                offsets.push((provider,code.len() as u32));
                code.extend_from_slice(&thunk);
        }
        let base=self.memory.map_thunks(&code)?;
        for (provider,offset) in offsets{
            self.memory.register_provider_pointer(provider,base.checked_add(offset).ok_or("COM thunk address overflow")?)?;
        }
        Ok(())
    }
    pub(crate) fn install(&mut self,id:u32,identity:crate::dispatch::ImportIdentity,dispatcher:u32,slot:u32)->Result<u32,String>{
        let code=self.bind(id,identity.clone(),dispatcher)?;
        let result=self.memory.map_thunks(&code).and_then(|address|{
            self.memory.patch_iat(slot,address)?;
            Ok(address)
        });
        if let Ok(address)=&result{self.provider_exports.entry(identity).or_insert(*address);}
        else{self.bindings.remove(&id);}
        result
    }
    // Read the guest registration chain without invoking unvalidated handlers.
    fn seh_chain(&self,teb:u32)->Result<Vec<(u32,u32)>,String>{
        let top=self.memory.read_u32(teb+4)?;
        let low=self.memory.read_u32(teb+8)?;
        let mut p=self.memory.read_u32(teb)?;
        let mut frames=Vec::new();
        while p!=u32::MAX{
            if p%4!=0 || p<low || p.checked_add(8).map_or(true,|end|end>top) || frames.len()>=1024{
                return Err("invalid SEH registration chain".into());
            }
            let next=self.memory.read_u32(p)?;
            let handler=self.memory.read_u32(p+4)?;
            if handler==0 || (next!=u32::MAX && next<=p){return Err("invalid SEH registration link".into());}
            frames.push((p,handler));
            p=next;
        }
        Ok(frames)
    }
    // The supplied x86 CRT calls with TargetIp equal to the stdcall
    // continuation. Other context transfers and exit unwind are not supported.
    fn seh_unwind_prefix(&self,teb:u32,target:u32)->Result<Vec<(u32,u32)>,String>{
        if target==0||target==u32::MAX{return Err("native exit unwind unsupported".into());}
        let mut chain=self.seh_chain(teb)?;
        let index=chain.iter().position(|&(frame,_)|frame==target).ok_or("unwind target absent from SEH chain")?;
        chain.truncate(index);
        if chain.iter().any(|&(_,handler)|!self.memory.is_executable(handler)){
            return Err("native unwind handler not executable".into());
        }
        Ok(chain)
    }
    fn cpp_exception_types(&self,info:u32)->Result<Vec<String>,String>{
        let read=|p:u32,o:u32|self.memory.read_u32(p.checked_add(o).ok_or("metadata overflow")?);
        let array=read(info,12)?;
        let count=read(array,0)?;
        if count==0 || count>64{return Err("invalid catchable type count".into());}
        let mut names=Vec::new();
        for i in 0..count{
            let entry=read(array,4+i*4)?;
            let descriptor=read(entry,4)?;
            let mut name=Vec::new();
            for j in 0..256u32{
                let p=descriptor.checked_add(8+j).ok_or("type name overflow")?;
                let b=self.memory.read_bytes(p,1)?[0];
                if b==0{break;}
                name.push(b);
            }
            if name.len()==256{return Err("unterminated type name".into());}
            names.push(String::from_utf8_lossy(&name).into_owned());
        }
        Ok(names)
    }
    fn exception_record(&self,code:u32,flags:u32,address:u32,count:u32,args:u32)->Result<[u32;20],String>{
        let mut record=[0u32;20];
        record[0]=code;record[1]=flags&1;record[3]=address;record[4]=count.min(15);
        for i in 0..record[4]{
            record[5+i as usize]=self.memory.read_u32(args.checked_add(i*4).ok_or("exception argument overflow")?)?;
        }
        Ok(record)
    }
    fn next_object_handle(&mut self)->Result<u32,String>{
        let handle=self.crt.next_object_handle;
        self.crt.next_object_handle=handle.checked_add(4).ok_or("native object handle exhaustion")?;
        Ok(handle)
    }
    fn registry_key(&self,handle:u32)->Option<(u32,String)>{
        if matches!(handle,0x80000000..=0x80000003){Some((handle,String::new()))}
        else{self.registry_handles.get(&handle).filter(|key|key.1.is_empty()||self.registry_keys.contains_key(*key)).cloned()}
    }
    fn registry_child(&self,handle:u32,child:u32)->Result<Option<(u32,String)>,String>{
        let Some((root,parent))=self.registry_key(handle)else{return Ok(None);};
        let child=if child==0{String::new()}else{self.bounded_native_string(child)?.to_ascii_lowercase()};
        let path=child.split('\\').filter(|p|!p.is_empty()).fold(parent,|mut path,part|{
            if !path.is_empty(){path.push('\\');}path.push_str(part);path
        });
        Ok(Some((root,path)))
    }
    fn registry_create_path(&mut self,key:&(u32,String)){
        let mut path=String::new();
        self.registry_keys.entry((key.0,path.clone())).or_default();
        for component in key.1.split('\\').filter(|p|!p.is_empty()){
            if !path.is_empty(){path.push('\\');}
            path.push_str(component);self.registry_keys.entry((key.0,path.clone())).or_default();
        }
    }
    fn native_registry(&mut self,name:&str,args:&[u32])->Result<u32,String>{
        match name{
            "RegCloseKey"=>{
                if self.registry_handles.remove(&args[0]).is_some() || matches!(args[0],0x80000000..=0x80000003){Ok(0)}else{Ok(6)}
            }
            "RegOpenKeyA"=>self.native_registry("RegOpenKeyExA",&[args[0],args[1],0,0,args[2]]),
            "RegCreateKeyA"=>self.native_registry("RegCreateKeyExA",&[args[0],args[1],0,0,0,0,0,args[2],0]),
            "RegSetValueA"=>{
                if args[2]!=1||args[3]==0{return Ok(87);}
                let Some(key)=self.registry_child(args[0],args[1])?else{return Ok(6);};
                // REG_SZ: the legacy API uses the NUL terminator rather than cbData.
                let mut bytes=Vec::new();
                for i in 0..4096u32{
                    let byte=self.memory.read_bytes(args[3].checked_add(i).ok_or("registry string overflow")?,1)?[0];
                    bytes.push(byte);if byte==0{break;}
                }
                if bytes.last()!=Some(&0){return Ok(87);}
                self.registry_create_path(&key);
                self.registry_keys.get_mut(&key).unwrap().insert(String::new(),(1,bytes));
                Ok(0)
            }
            "RegQueryValueA"=>{
                if args[3]==0{return Ok(87);}
                let Some(key)=self.registry_child(args[0],args[1])?else{return Ok(6);};
                if !key.1.is_empty()&&!self.registry_keys.contains_key(&key){return Ok(2);}
                let mut bytes=match self.registry_keys.get(&key).and_then(|values|values.get("")){
                    Some((1,bytes))=>bytes.clone(),
                    Some(_)=>return Ok(13),
                    None=>vec![0],
                };
                if bytes.last()!=Some(&0){bytes.push(0);}
                let cap=if args[2]!=0{self.memory.read_u32(args[3])?}else{0};
                self.memory.write_u32(args[3],bytes.len() as u32)?;
                if args[2]==0{return Ok(0);}
                if cap<bytes.len() as u32{return Ok(234);}
                self.memory.write_bytes(args[2],&bytes)?;Ok(0)
            }
            "RegDeleteValueA"=>{
                let Some(key)=self.registry_key(args[0])else{return Ok(6);};
                let value=if args[1]==0{String::new()}else{self.bounded_native_string(args[1])?.to_ascii_lowercase()};
                Ok(if self.registry_keys.get_mut(&key).and_then(|values|values.remove(&value)).is_some(){0}else{2})
            }
            "RegDeleteKeyA"=>{
                if args[1]==0{return Ok(87);}
                let Some(key)=self.registry_child(args[0],args[1])?else{return Ok(6);};
                if self.registry_key(args[0]).as_ref()==Some(&key){return Ok(87);}
                let prefix=format!("{}\\",key.1);
                if self.registry_keys.keys().any(|(root,path)|*root==key.0&&path.starts_with(&prefix)){return Ok(5);}
                if self.registry_keys.remove(&key).is_none(){return Ok(2);}
                // Deleted handles must not bind a later recreation of this path.
                self.registry_handles.retain(|_,open|open!=&key);
                Ok(0)
            }
            "RegEnumKeyExA"=>{
                if args[2]==0||args[3]==0||args[4]!=0||args[5]!=0&&args[6]==0{return Ok(87);}
                let Some((root,path))=self.registry_key(args[0])else{return Ok(6);};
                let prefix=if path.is_empty(){String::new()}else{format!("{path}\\")};
                let child=self.registry_keys.keys().filter_map(|(r,key)|{
                    if *r!=root{return None;}
                    key.strip_prefix(&prefix).filter(|s|!s.is_empty()&&!s.contains('\\'))
                }).nth(args[1] as usize).map(str::to_owned);
                let Some(child)=child else{return Ok(259);};
                let capacity=self.memory.read_u32(args[3])?;
                if capacity<=child.len() as u32{return Ok(234);}
                if args[5]!=0&&self.memory.read_u32(args[6])?==0{return Ok(234);}
                let mut bytes=child.into_bytes();bytes.push(0);
                self.memory.write_bytes(args[2],&bytes)?;
                self.memory.write_u32(args[3],bytes.len() as u32-1)?;
                if args[5]!=0{self.memory.write_bytes(args[5],&[0])?;}
                if args[6]!=0{self.memory.write_u32(args[6],0)?;}
                if args[7]!=0{self.memory.write_bytes(args[7],&[0;8])?;}
                Ok(0)
            }
            "RegOpenKeyExA" | "RegCreateKeyExA"=>{
                let create=name=="RegCreateKeyExA";
                let output=if create{args[7]}else{args[4]};
                if output==0{return Ok(87);}
                self.memory.write_u32(output,0)?;
                let Some((root,parent))=self.registry_key(args[0])else{return Ok(6);};
                let child=if args[1]==0{String::new()}else{self.bounded_native_string(args[1])?.to_ascii_lowercase()};
                let mut path=parent;
                let full=child.split('\\').filter(|p|!p.is_empty()).fold(path.clone(),|mut p,part|{
                    if !p.is_empty(){p.push('\\');}p.push_str(part);p
                });
                let existed=full.is_empty() || self.registry_keys.contains_key(&(root,full));
                for component in child.split('\\').filter(|p|!p.is_empty()){
                    if !path.is_empty(){path.push('\\');}
                    path.push_str(component);
                    if create{self.registry_keys.entry((root,path.clone())).or_default();}
                }
                let key=(root,path);
                // Empty root keys always exist.
                if key.1.is_empty(){self.registry_keys.entry(key.clone()).or_default();}
                if !self.registry_keys.contains_key(&key){return Ok(2);}
                let handle=self.next_object_handle()?;
                self.registry_handles.insert(handle,key);
                self.memory.write_u32(output,handle)?;
                if create && args[8]!=0{
                    self.memory.write_u32(args[8],if existed{2}else{1})?;
                }
                Ok(0)
            }
            "RegSetValueExA"=>{
                if args[2]!=0 || args[5]>16*1024*1024{return Ok(87);}
                let Some(key)=self.registry_key(args[0])else{return Ok(6);};
                let value=if args[1]==0{String::new()}else{self.bounded_native_string(args[1])?.to_ascii_lowercase()};
                let bytes=if args[5]==0{vec![]}else if args[4]==0{return Ok(87);}else{self.memory.read_bytes(args[4],args[5] as usize)?};
                self.registry_keys.entry(key).or_default().insert(value,(args[3],bytes));
                Ok(0)
            }
            "RegQueryValueExA"=>{
                if args[2]!=0 || args[5]==0{return Ok(87);}
                let Some(key)=self.registry_key(args[0])else{return Ok(6);};
                let value=if args[1]==0{String::new()}else{self.bounded_native_string(args[1])?.to_ascii_lowercase()};
                let Some((kind,bytes))=self.registry_keys.get(&key).and_then(|v|v.get(&value)).cloned()else{return Ok(2);};
                let capacity=if args[4]==0{0}else{self.memory.read_u32(args[5])?};
                self.memory.write_u32(args[5],bytes.len() as u32)?;
                if args[3]!=0{self.memory.write_u32(args[3],kind)?;}
                if args[4]==0{return Ok(0);}
                if capacity<bytes.len() as u32{return Ok(234);}
                self.memory.write_bytes(args[4],&bytes)?;
                Ok(0)
            }
            _=>Err("unknown native registry API".into()),
        }
    }
    fn native_path(&self,ptr:u32)->Result<Option<Vec<u8>>,String>{
        if ptr==0{return Ok(None);}
        let raw=self.bounded_native_string(ptr)?;
        let normalized=crate::dispatch::full_guest_path(raw.as_bytes(),&self.guest_cwd);
        let allowed=normalized.as_ref().is_some_and(|path|path.starts_with(b"C:\\") || path.starts_with(b"D:\\"));
        if std::env::var_os("RECOIL_FILE_TRACE").is_some(){
            eprintln!("NATIVE_FILE_PATH input={raw:?} normalized={:?} allowed={allowed}",
                normalized.as_ref().map(|path|String::from_utf8_lossy(path)));
        }
        // C and D are the existing guest installation/media namespaces.
        // Shared providers resolve actual files under configured storage roots.
        Ok(normalized.filter(|_|allowed))
    }
    fn native_directory(&mut self,name:&str,args:&[u32])->Result<u32,String>{
        match name{
            "SetCurrentDirectoryA"=>{
                let Some(path)=self.native_path(args[0])? else{self.crt.last_error=123;return Ok(0);};
                let path_text=String::from_utf8_lossy(&path);
                let attrs=crate::dispatch::guest_file_attributes(&path_text,self.crt.asset_root.as_deref());
                if attrs==u32::MAX || attrs&0x10==0{
                    self.crt.last_error=3;return Ok(0);
                }
                self.guest_cwd=path;
                Ok(1)
            }
            "GetCurrentDirectoryA"=>{
                let capacity=args[0] as usize;
                let mut bytes=self.guest_cwd.clone();
                let len=bytes.len();
                if capacity<=len{return Ok(len as u32+1);}
                if args[1]==0{self.crt.last_error=87;return Ok(0);}
                bytes.push(0);
                self.memory.write_bytes(args[1],&bytes)?;
                Ok(len as u32)
            }
            "GetFullPathNameA"=>{
                match crate::dispatch::guest_full_path_name_a(
                    &mut self.memory,&mut self.crt.last_error,args,&self.guest_cwd
                ).map_err(|error|format!("native full path: {error:?}"))?{
                    crate::dispatch::ProviderReturn::U32(value)=>Ok(value),
                    _=>Err("unexpected full path provider return".into()),
                }
            }
            _=>Err("unknown native directory API".into()),
        }
    }
    fn codec_object_name(&self,p:u32)->Result<Option<String>,String>{
        if p==0{Ok(None)}else{self.bounded_native_string(p).map(|s|if s.is_empty(){None}else{Some(s)})}
    }
    fn release_mapping_if_unused(&mut self,base:u32)->Result<(),String>{
        if self.mapping_objects.get(&base).is_some_and(|m|m.2==0)&&!self.mapping_handles.values().any(|&p|p==base){
            self.memory.free(base)?;
            self.mapping_objects.remove(&base);
        }
        Ok(())
    }
    fn close_codec_object(&mut self,h:u32)->Result<bool,String>{
        if let Some(base)=self.mapping_handles.remove(&h){
            self.release_mapping_if_unused(base)?;return Ok(true);
        }
        if let Some(id)=self.semaphore_handles.remove(&h){
            if !self.semaphore_handles.values().any(|&other|other==id){self.semaphore_objects.remove(&id);}
            return Ok(true);
        }
        Ok(false)
    }
    fn codec_mapping(&mut self,name:&str,args:&[u32])->Result<u32,String>{
        match name{
            "CreateFileMappingA"=>{
                // Verified codec path: pagefile-backed PAGE_READWRITE, 32-bit size.
                if args[0]!=u32::MAX||args[1]!=0||args[2]!=4||args[3]!=0||args[4]==0||args[4]>64*1024*1024{
                    self.crt.last_error=87;return Ok(0);
                }
                let name=self.codec_object_name(args[5])?;
                if name.is_some()&&self.semaphore_objects.values().any(|s|s.0==name){self.crt.last_error=6;return Ok(0);}
                let existing=self.mapping_objects.iter().find_map(|(&p,m)|(name.is_some()&&m.0==name).then_some(p));
                let handle=self.next_object_handle()?;
                let base=if let Some(p)=existing{self.crt.last_error=183;p}else{
                    if self.mapping_objects.values().map(|m|u64::from(m.1)).sum::<u64>()+u64::from(args[4])>128*1024*1024{
                        self.crt.last_error=8;return Ok(0);
                    }
                    let p=match self.memory.allocate_aligned(args[4],65536){Ok(p)=>p,Err(_)=>{self.crt.last_error=8;return Ok(0);}};
                    // Anonymous native allocations are freshly zeroed by mmap.
                    self.mapping_objects.insert(p,(name,args[4],0));self.crt.last_error=0;p
                };
                self.mapping_handles.insert(handle,base);Ok(handle)
            }
            "OpenFileMappingA"=>{
                if args[0]!=2||args[2]==0{self.crt.last_error=87;return Ok(0);}
                let name=self.codec_object_name(args[2])?;
                let Some(base)=self.mapping_objects.iter().find_map(|(&p,m)|(name.is_some()&&m.0==name).then_some(p))else{
                    self.crt.last_error=2;return Ok(0);
                };
                let h=self.next_object_handle()?;self.mapping_handles.insert(h,base);Ok(h)
            }
            "MapViewOfFile"=>{
                let Some(&base)=self.mapping_handles.get(&args[0])else{self.crt.last_error=6;return Ok(0);};
                let m=self.mapping_objects.get_mut(&base).unwrap();
                // Whole writable views share the exact same backing address.
                // Partial, offset, read-only and copy-on-write views are not advertised.
                if args[1]!=2||args[2]!=0||args[3]!=0||args[4]!=0&&args[4]!=m.1{
                    self.crt.last_error=87;return Ok(0);
                }
                let Some(views)=m.2.checked_add(1)else{self.crt.last_error=8;return Ok(0);};
                m.2=views;Ok(base)
            }
            "UnmapViewOfFile"=>{
                let p=args[0];
                let Some(m)=self.mapping_objects.get_mut(&p).filter(|m|m.2!=0)else{self.crt.last_error=487;return Ok(0);};
                m.2-=1;self.release_mapping_if_unused(p)?;Ok(1)
            }
            _=>Err("unknown native codec mapping operation".into())
        }
    }

    #[cfg(feature="interactive")]
    pub(crate) fn install_sound_source_gain(&mut self)->Result<(),String>{
        let mut thunks=[0;2];
        for (i,name) in ["RetailCaptureSourceGain","RetailResumeSourceGain"].into_iter().enumerate(){
            let identity=crate::dispatch::ImportIdentity::new("recoil.internal",
                crate::compat::ImportSymbol::Name(name.into()));
            let id=self.next_dynamic_id;
            if id>=0x8000_0000{return Err("retail source gain provider ID exhausted".into());}
            self.next_dynamic_id+=1;
            let code=self.bind(id,identity,bridge_address())?;
            thunks[i]=self.memory.map_thunks(&code)?;
        }
        self.memory.install_sound_resume_gain(thunks[0],thunks[1])
    }
    fn retail_voice_buffer(&self,voice:u32)->Option<u32>{
        if voice==0||self.memory.read_u32(0x0056b2ac).ok()?!=0{return None;}
        self.memory.read_u32(voice.checked_add(8)?).ok().filter(|&p|p!=0)
    }
    fn retail_resume_source_gain(&self,voice:u32)->Option<u32>{
        let buffer=self.retail_voice_buffer(voice)?;
        let slider_ptr=self.memory.read_u32(0x0056b3c4).ok()?;
        let slider=f32::from_bits(self.memory.read_u32(slider_ptr).ok()?);
        self.crt.audio.retail_effective_gain(buffer,voice,slider).map(f32::to_bits)
    }
    #[cfg(feature="interactive")]
    pub(crate) fn install_retail_warnings(&mut self)->Result<(),String>{
        let identity=crate::dispatch::ImportIdentity::new("recoil.internal",crate::compat::ImportSymbol::Name("RetailWarning".into()));
        let id=self.next_dynamic_id;
        if id>=0x8000_0000{return Err("retail warning provider ID exhausted".into());}
        self.next_dynamic_id+=1;
        let code=self.bind(id,identity,bridge_address())?;
        let provider=self.memory.map_thunks(&code)?;
        self.memory.install_retail_warning_thunk(provider)
    }
    #[cfg(feature="interactive")]
    pub(crate) fn install_movie_audio_clock(&mut self)->Result<(),String>{
        let identity=crate::dispatch::ImportIdentity::new("recoil.internal",
            crate::compat::ImportSymbol::Name("MovieAudioClock".into()));
        let id=self.next_dynamic_id;
        if id>=0x8000_0000{return Err("movie clock provider ID exhausted".into());}
        self.next_dynamic_id+=1;
        let code=self.bind(id,identity,bridge_address())?;
        let provider=self.memory.map_thunks(&code)?;
        self.memory.install_movie_audio_clock_thunk(provider)
    }
    // Consumed host frames determine video time while the actual PCM
    // stream has audio left; after PCM ends retain elapsed-time fallback.
    fn movie_audio_frame(played:u64,audio_len:u32,audio_rate:u32,audio_scale:u32,
        video_rate:u32,video_scale:u32,previous:u32)->Option<u32>{
        if audio_len==0||audio_rate==0||audio_scale==0||video_rate==0||video_scale==0{return None;}
        let time=u128::from(played);
        if time*u128::from(audio_rate)>=48000*u128::from(audio_len)*u128::from(audio_scale){return None;}
        let frame=time*u128::from(video_rate)/(48000*u128::from(video_scale));
        let frame=u32::try_from(frame).ok().filter(|&f|f<=i32::MAX as u32)?;
        Some(if previous<=i32::MAX as u32{frame.max(previous)}else{frame})
    }
    #[cfg(feature="interactive")]
    fn native_movie_audio_frame(&mut self,controller:u32,wall:u32,previous:u32)->u32{
        let read=|offset:u32|controller.checked_add(offset).and_then(|p|self.memory.read_u32(p).ok());
        let audio=(||{
            if self.memory.read_u32(0x0056b2ac).ok()?!=0||read(0x130)?!=1{return None;}
            let sound=read(0x1d0)?;
            if sound==0{return None;}
            let buffer=self.memory.read_u32(sound.checked_add(0x4c)?).ok()?;
            let played=self.crt.audio.movie_played_frames(buffer)?;
            Self::movie_audio_frame(played,read(0x158)?,read(0x150)?,read(0x14c)?,
                read(0x68)?,read(0x64)?,u32::MAX)
        })();
        MovieSync::select(&mut self.movie_sync,controller,wall,previous,audio)
    }
    fn native_sync(&mut self,name:&str,args:&[u32])->Result<u32,String>{
        match name{
            "CreateFileMappingA"|"OpenFileMappingA"|"MapViewOfFile"|"UnmapViewOfFile"=>self.codec_mapping(name,args),
            "CreateSemaphoreA"=>{
                if args[0]!=0||(args[1] as i32)<0||(args[2] as i32)<=0||args[1]>args[2]{self.crt.last_error=87;return Ok(0);}
                let name=self.codec_object_name(args[3])?;
                if name.is_some()&&self.mapping_objects.values().any(|m|m.0==name){self.crt.last_error=6;return Ok(0);}
                let existing=self.semaphore_objects.iter().find_map(|(&id,s)|(name.is_some()&&s.0==name).then_some(id));
                let h=self.next_object_handle()?;
                let id=if let Some(id)=existing{self.crt.last_error=183;id}else{
                    self.semaphore_objects.insert(h,(name,args[1],args[2]));self.crt.last_error=0;h
                };
                self.semaphore_handles.insert(h,id);Ok(h)
            }
            "ReleaseSemaphore"=>{
                let Some(&id)=self.semaphore_handles.get(&args[0])else{self.crt.last_error=6;return Ok(0);};
                let s=self.semaphore_objects.get_mut(&id).unwrap();
                if args[1]==0||args[1]>s.2-s.1{self.crt.last_error=298;return Ok(0);}
                if args[2]!=0{self.memory.write_u32(args[2],s.1)?;}
                s.1+=args[1];Ok(1)
            }
            "CreateEventA"=>{
                // Named cross-process events and security descriptors are not modeled.
                if args[0]!=0 || args[3]!=0{self.crt.last_error=87;return Ok(0);}
                let handle=self.next_object_handle()?;
                self.events.insert(handle,(args[1]!=0,args[2]!=0));
                Ok(handle)
            }
            "SetEvent" | "ResetEvent"=>{
                if let Some(event)=self.events.get_mut(&args[0]){event.1=name=="SetEvent";Ok(1)}
                else{self.crt.last_error=6;Ok(0)}
            }
            "WaitForSingleObject" | "WaitForMultipleObjects"=>{
                let Some((handles,all,ms))=self.event_wait_args(name,args)? else{return Ok(u32::MAX);};
                let value=self.poll_events(&handles,all)?;
                if value!=258{return Ok(value);}
                if ms==u32::MAX{return Err("native infinite event wait requires worker thread scheduling".into());}
                if ms!=0{std::thread::sleep(std::time::Duration::from_millis(ms.into()));}
                Ok(258)
            }
            "GetExitCodeThread"=>{
                let Some(thread)=self.crt.thread_handles.get(&args[0]).and_then(|id|self.threads.get(id))else{
                    self.crt.last_error=6;return Ok(0);
                };
                if args[1]==0{self.crt.last_error=87;return Ok(0);}
                let code=match thread.state{NativeThreadState::Finished(code)=>code,_=>259};
                self.memory.write_u32(args[1],code)?;
                Ok(1)
            }
            "CompareFileTime"=>{
                let a=u64::from_le_bytes(self.memory.read_bytes(args[0],8)?.try_into().unwrap());
                let b=u64::from_le_bytes(self.memory.read_bytes(args[1],8)?.try_into().unwrap());
                Ok(if a<b{u32::MAX}else if a>b{1}else{0})
            }
            "GetSystemDefaultLangID"=>Ok(0x0409),
            _=>Err("unknown native synchronization API".into()),
        }
    }
    fn event_wait_args(&mut self,name:&str,args:&[u32])->Result<Option<(Vec<u32>,bool,u32)>,String>{
        let (handles,all,ms)=if name=="WaitForSingleObject"{(vec![args[0]],false,args[1])}
            else{
                if args[0]==0 || args[0]>64 || args[1]==0{self.crt.last_error=87;return Ok(None);}
                let bytes=self.memory.read_bytes(args[1],args[0] as usize*4)?;
                (bytes.chunks_exact(4).map(|b|u32::from_le_bytes(b.try_into().unwrap())).collect(),args[2]!=0,args[3])
            };
        if handles.iter().any(|h|!self.events.contains_key(h)&&!self.semaphore_handles.contains_key(h)){
            self.crt.last_error=6;return Ok(None);
        }
        if all && handles.iter().map(|h|self.semaphore_handles.get(h).copied().unwrap_or(*h)).collect::<std::collections::BTreeSet<_>>().len()!=handles.len(){
            self.crt.last_error=87;return Ok(None);
        }
        Ok(Some((handles,all,ms)))
    }
    fn wait_object_ready(&self,h:u32)->bool{
        if let Some(event)=self.events.get(&h){event.1}
        else{self.semaphore_handles.get(&h).and_then(|id|self.semaphore_objects.get(id)).is_some_and(|s|s.1!=0)}
    }
    fn consume_wait_object(&mut self,h:u32){
        if let Some(event)=self.events.get_mut(&h){if !event.0{event.1=false;}}
        else if let Some(id)=self.semaphore_handles.get(&h){self.semaphore_objects.get_mut(id).unwrap().1-=1;}
    }
    // Shared by the synchronous probe and cooperative bridge. Consume auto
    // reset events and semaphore counts only on a successful wait.
    fn poll_events(&mut self,handles:&[u32],all:bool)->Result<u32,String>{
        if handles.iter().any(|h|!self.events.contains_key(h)&&!self.semaphore_handles.contains_key(h)){
            self.crt.last_error=6;
            if let Some(teb)=self.active_teb{self.memory.write_u32(teb+0x34,6)?;}
            return Ok(u32::MAX);
        }
        if all && handles.iter().all(|&h|self.wait_object_ready(h)){
            for &handle in handles{self.consume_wait_object(handle);}
            return Ok(0);
        }
        if !all{
            if let Some(i)=handles.iter().position(|&h|self.wait_object_ready(h)){
                self.consume_wait_object(handles[i]);
                return Ok(i as u32);
            }
        }
        Ok(258)
    }
    fn acquire_critical(&mut self,p:u32)->Result<(),String>{
        let (owner,depth)=*self.critical_sections.get(&p).ok_or("uninitialized critical section")?;
        if depth!=0 && owner!=self.crt.thread_id{return Err("critical section owned by another thread".into());}
        let next=depth.checked_add(1).ok_or("critical section overflow")?;
        self.memory.write_u32(p+4,next-1)?;
        self.memory.write_u32(p+8,next)?;
        self.memory.write_u32(p+12,self.crt.thread_id)?;
        self.critical_sections.insert(p,(self.crt.thread_id,next));
        Ok(())
    }
    fn mirror_tls_from_teb(&mut self,teb:u32)->Result<(),String>{
        let count=self.crt.tls_slots.len().min(64);
        if count==0{return Ok(());}
        let bytes=self.memory.read_bytes_view(teb+0xe10,count*4)?;
        for (i,slot) in self.crt.tls_slots.iter_mut().take(count).enumerate(){
            if slot.is_some(){
                let value=u32::from_le_bytes(bytes[i*4..i*4+4].try_into().unwrap());
                if self.crt.thread_id==1{*slot=Some(value);}
                else{self.crt.thread_tls.insert((self.crt.thread_id,i),value);}
            }
        }
        Ok(())
    }
    fn mirror_tls_to_teb(&mut self,teb:u32)->Result<(),String>{
        let count=self.crt.tls_slots.len().min(64);
        if count==0{return Ok(());}
        let mut bytes=[0u8;256];
        for (i,slot) in self.crt.tls_slots.iter().take(count).enumerate(){
            let value=if self.crt.thread_id==1{slot.unwrap_or(0)}
                else if slot.is_some(){self.crt.thread_tls.get(&(self.crt.thread_id,i)).copied().unwrap_or(0)}
                else{0};
            bytes[i*4..i*4+4].copy_from_slice(&value.to_le_bytes());
        }
        self.memory.write_bytes(teb+0xe10,&bytes[..count*4])
    }
    fn is_retail_movie_video_open(&self,caller:u32)->bool{
        caller==0x00463f15 && self.crt.main_module_base==0x00400000
            && self.memory.read_bytes(0x00463f09,12).is_ok_and(|b|b==[0x68,0x76,0x69,0x64,0x73,0x50,0x56,0xe8,0xb1,0x24,0x06,0x00])
    }
    fn is_retail_movie_pcm_read(&self,caller:u32)->bool{
        if self.crt.main_module_base!=0x00400000{return false;}
        let expected=match caller{
            0x0046429f=>[0xe8,0x2d,0x21,0x06,0,0x85,0xc0],
            0x0046433f=>[0xe8,0x8d,0x20,0x06,0,0x85,0xc0],
            0x004645a6=>[0xe8,0x26,0x1e,0x06,0,0x85,0xc0],
            0x00464608=>[0xe8,0xc4,0x1d,0x06,0,0x85,0xc0],
            _=>return false,
        };
        self.memory.read_bytes(caller-5,7).is_ok_and(|b|b==expected)
    }
    pub(crate) fn invoke(&mut self,id:u32,stack:u32,ecx:u32)->Result<u32,String>{
        match self.invoke_boundary(id,stack,ecx)?{
            NativeBoundaryResult::Value(value)=>Ok(value),
            NativeBoundaryResult::Vfw(_)|NativeBoundaryResult::VfwClose(_)|NativeBoundaryResult::VfwFrame(_)=>Ok(crate::vfw::ICERR_UNSUPPORTED),
            NativeBoundaryResult::VfwOpen(handle)=>{self.crt.msvfw.release_hic(handle);Ok(0)},
            _=>Err("native guest callback requires active bridge".into()),
        }
    }
    fn invoke_boundary(&mut self,id:u32,stack:u32,ecx:u32)->Result<NativeBoundaryResult,String>{
        self.invoke_boundary_captured(id,stack,ecx,None)
    }
    fn invoke_boundary_captured(&mut self,id:u32,stack:u32,ecx:u32,saved:Option<[u32;9]>)->Result<NativeBoundaryResult,String>{
        use crate::dispatch::{GuestCallFrame,ProviderReturn};
        #[cfg(feature="interactive")]
        if !Self::service_window(&mut self.window,&mut self.crt,&self.memory,&mut self.next_window_pump)?{
            return Ok(NativeBoundaryResult::Exit(0));
        }

        let identity=self.bindings.get(&id).cloned().ok_or("unknown native binding")?;
        let r=self.registry.registration(&identity).cloned().ok_or("missing registration")?;
        let target=r.address.0;
        let count=r.convention.argument_count();
        let size=count.checked_add(1).and_then(|n|n.checked_mul(4)).ok_or("native frame overflow")?;
        let bytes=self.memory.read_bytes_view(stack,size)?;
        let mut words=bytes.chunks_exact(4).map(|b|u32::from_le_bytes(b.try_into().unwrap()));
        let frame=GuestCallFrame{return_address:words.next().ok_or("empty frame")?,ecx,
            argument_base:stack.checked_add(4).ok_or("argument base overflow")?,arguments:words.collect()};
        drop(bytes);
        if let Some(teb)=self.active_teb{
            self.crt.last_error=self.memory.read_u32(teb+0x34)?;
        }
        // Mirror the 64 inline Win32 TLS slots before and after each call.
        if let Some(teb)=self.active_teb{
            self.mirror_tls_from_teb(teb)?;
        }
        if r.implementation==crate::dispatch::InternalProvider::KernelTlsAlloc && self.crt.tls_slots.iter().take(64).all(Option::is_some) && self.crt.tls_slots.len()>=64{
            return Ok(NativeBoundaryResult::Value(u32::MAX));
        }
        // Bootstrap only: existing virtual-region bookkeeping uses RW backing.
        // Reject unsupported page protections rather than pretending to enforce them.
        #[cfg(feature="interactive")]
        let primary_copies_before=self.crt.ddraw.primary_copies;
        #[cfg(feature="interactive")]
        if r.implementation==crate::dispatch::InternalProvider::UserDialogBoxParamA&&self.window.is_some(){
            let result=if self.memory.is_executable(frame.arguments[3]){
                crate::dispatch::begin_modal_dialog(&mut self.crt,&self.memory,&frame.arguments)
            }else{Err(87)};
            match result{
                Ok(call)=>return Ok(NativeBoundaryResult::Modal(call)),
                Err(code)=>{
                    self.crt.last_error=code;
                    if let Some(teb)=self.active_teb{self.memory.write_u32(teb+0x34,code)?;}
                    return Ok(NativeBoundaryResult::Value(u32::MAX));
                }
            }
        }
        if r.implementation==crate::dispatch::InternalProvider::KernelIsBadPtr {
            let crate::compat::ImportSymbol::Name(name)=&identity.symbol else{return Err("pointer probe requires named import".into());};
            let address=frame.arguments[0];
            let valid=match name.as_str(){
                "IsBadReadPtr"=>self.memory.probe_data(address,frame.arguments[1],false),
                "IsBadWritePtr"=>self.memory.probe_data(address,frame.arguments[1],true),
                "IsBadCodePtr"=>self.memory.is_executable(address),
                _=>return Err("unknown native pointer probe".into()),
            };
            return Ok(NativeBoundaryResult::Value(u32::from(!valid)));
        }
        let mut outcome=if r.implementation==crate::dispatch::InternalProvider::NativeGuest || matches!(r.implementation,
            crate::dispatch::InternalProvider::AdvapiRegOpenKeyExA | crate::dispatch::InternalProvider::AdvapiRegCloseKey){
            let crate::compat::ImportSymbol::Name(name)=&identity.symbol else{return Err("native game API requires named import".into());};
            if name=="WaitForSingleObject"{
                if let Some(&id)=self.crt.thread_handles.get(&frame.arguments[0]){
                    let thread=self.threads.get(&id).ok_or("native thread handle has no state")?;
                    return match thread.state{
                        NativeThreadState::Finished(_)=>Ok(NativeBoundaryResult::Value(0)),
                        _ if frame.arguments[1]==0=>Ok(NativeBoundaryResult::Value(258)),
                        _ if self.cooperative_threads && self.active_teb.is_some()=>Ok(NativeBoundaryResult::Join(id,frame.arguments[1])),
                        _=>Err("native thread wait requires an active cooperative bridge".into()),
                    };
                }
            }
            if self.cooperative_threads && self.active_selector.is_some() &&
                matches!(name.as_str(),"WaitForSingleObject"|"WaitForMultipleObjects"){
                let Some((handles,all,ms))=self.event_wait_args(name,&frame.arguments)? else{
                    if let Some(teb)=self.active_teb{self.memory.write_u32(teb+0x34,self.crt.last_error)?;}
                    return Ok(NativeBoundaryResult::Value(u32::MAX));
                };
                return Ok(NativeBoundaryResult::WaitEvents(handles,all,ms));
            }
            let value=if name=="MovieAudioClock"&&identity.module=="recoil.internal"{
                    #[cfg(feature="interactive")]
                    {self.native_movie_audio_frame(frame.arguments[0],frame.arguments[1],frame.arguments[2])}
                    #[cfg(not(feature="interactive"))]
                    {frame.arguments[1]}
                }else if name=="RetailCaptureSourceGain"&&identity.module=="recoil.internal"{
                    let voice=frame.arguments[0];
                    if let Some(buffer)=self.retail_voice_buffer(voice){
                        self.crt.audio.capture_retail_source_gain(buffer,voice,
                            f32::from_bits(frame.arguments[1]),f32::from_bits(frame.arguments[2]));
                    }
                    0
                }else if name=="RetailResumeSourceGain"&&identity.module=="recoil.internal"{
                    self.retail_resume_source_gain(frame.arguments[0]).unwrap_or(u32::MAX)
                }else if name=="RetailWarning"&&identity.module=="recoil.internal"{
                    if let Ok(message)=crate::dispatch::retail_warning_message(&self.memory,frame.arguments[0]){
                        eprintln!("RETAIL_WARNING {message}");
                    }
                    0
                }else if identity.module=="advapi32.dll"{self.native_registry(name,&frame.arguments)?}
                else if name=="SetCurrentDirectoryA"{self.native_directory(name,&frame.arguments)?}
                else{self.native_sync(name,&frame.arguments)?};
            Ok(ProviderReturn::U32(value))
        }else if matches!(r.implementation,crate::dispatch::InternalProvider::KernelGetCurrentDirectoryA | crate::dispatch::InternalProvider::KernelGetFullPathNameA){
            let crate::compat::ImportSymbol::Name(name)=&identity.symbol else{return Err("directory API requires named import".into());};
            Ok(ProviderReturn::U32(self.native_directory(name,&frame.arguments)?))
        }else if matches!(r.implementation,crate::dispatch::InternalProvider::KernelCreateFileA | crate::dispatch::InternalProvider::KernelFindFirstFileA | crate::dispatch::InternalProvider::KernelGetFileAttributesA | crate::dispatch::InternalProvider::KernelCreateDirectoryA){
            // The shared provider accepts absolute guest paths; resolve relative
            // paths against native process CWD without changing interpreter behavior.
            if let Some(mut path)=self.native_path(frame.arguments[0])?{
                path.push(0);
                let ptr=self.memory.allocate(path.len() as u32)?;
                self.memory.write_bytes(ptr,&path)?;
                let mut resolved=GuestCallFrame{return_address:frame.return_address,ecx:frame.ecx,argument_base:frame.argument_base,arguments:frame.arguments.clone()};
                resolved.arguments[0]=ptr;
                let result=self.registry.invoke_with_io(&identity,target,&resolved,&mut self.crt,&mut self.memory);
                self.memory.free(ptr)?;
                result
            }else{
                self.crt.last_error=123;
                Ok(ProviderReturn::U32(if r.implementation==crate::dispatch::InternalProvider::KernelCreateDirectoryA{0}else{u32::MAX}))
            }
        }else if r.implementation==crate::dispatch::InternalProvider::KernelCloseHandle && self.close_codec_object(frame.arguments[0])?{
            Ok(ProviderReturn::U32(1))
        }else if r.implementation==crate::dispatch::InternalProvider::KernelCloseHandle && self.events.remove(&frame.arguments[0]).is_some(){
            Ok(ProviderReturn::U32(1))
        }else if matches!(r.implementation,crate::dispatch::InternalProvider::UserMessageBoxA | crate::dispatch::InternalProvider::UserMessageBoxExA){
            let text=if frame.arguments[1]==0{String::new()}else{self.bounded_native_string(frame.arguments[1])?};
            let title=if frame.arguments[2]==0{String::new()}else{self.bounded_native_string(frame.arguments[2])?};
            let count=self.dialog_counts.entry((title,text,frame.arguments[3])).or_default();
            *count=count.saturating_add(1);
            if *count>3{return Err("native repeated dialog: stopping automatic retries".into());}
            self.registry.invoke_with_io(&identity,target,&frame,&mut self.crt,&mut self.memory)
        }else if r.implementation==crate::dispatch::InternalProvider::KernelFormatMessageA{
            let result=self.registry.invoke_with_io(&identity,target,&frame,&mut self.crt,&mut self.memory);
            if let Ok(ProviderReturn::U32(count))=&result{
                if *count!=0 && frame.arguments[0]&0x100!=0{
                    let ptr=self.memory.read_u32(frame.arguments[4])?;
                    let size=self.memory.allocation_size(ptr)?;
                    self.local_blocks.insert(ptr,(ptr,size,0,false));
                }
            }
            result
        }else if r.implementation==crate::dispatch::InternalProvider::KernelRtlUnwind {
            eprintln!("NATIVE_SEH_UNWIND_REQUEST target={:08x} target_ip={:08x} record={:08x} value={:08x} caller={:08x} esp={:08x} search_active={} teb={:08x?}", frame.arguments[0], frame.arguments[1], frame.arguments[2], frame.arguments[3], frame.return_address, stack, self.seh_search_active, self.active_teb);
            let request=NativeUnwindRequest{target:frame.arguments[0],target_ip:frame.arguments[1],record_ptr:frame.arguments[2],value:frame.arguments[3],caller:frame.return_address,stack,teb:self.active_teb,search_active:self.seh_search_active};
            let teb=request.same_stack_teb()?;
            let target=request.target;
            let chain=self.seh_unwind_prefix(teb,target)?;
            let saved=saved.ok_or("native unwind requires captured registers")?;
            let (cs,ss):(u16,u16);
            unsafe{std::arch::asm!("mov {cs:x}, cs","mov {ss:x}, ss",cs=out(reg) cs,ss=out(reg) ss,options(nomem,nostack,preserves_flags));}
            let mut context=native_exception_context(saved,request.caller,request.stack,cs,ss)?;
            let value=request.value;
            context[176..180].copy_from_slice(&value.to_le_bytes());
            return Ok(NativeBoundaryResult::Unwind(PendingNativeUnwind{request,context,chain}));
        }else if r.implementation==crate::dispatch::InternalProvider::KernelRaiseException {
            let record=self.exception_record(frame.arguments[0],frame.arguments[1],frame.return_address,frame.arguments[2],frame.arguments[3])?;
            eprintln!("NATIVE_EXCEPTION record={:08x?} esp={:08x} ecx={:08x}",record,stack,ecx);
            if record[0]==0xe06d7363 && record[4]==3 && record[5]==0x19930520{
                eprintln!("NATIVE_CPP_TYPES {:?}",self.cpp_exception_types(record[7]));
            }
            let chain=self.active_teb.map(|teb|self.seh_chain(teb)).transpose()?.unwrap_or_default();
            eprintln!("NATIVE_SEH_CHAIN {chain:08x?}");
            if let Some(saved)=saved{
                let (cs,ss):(u16,u16);
                unsafe{std::arch::asm!("mov {cs:x}, cs","mov {ss:x}, ss",cs=out(reg) cs,ss=out(reg) ss,options(nomem,nostack,preserves_flags));}
                let context=native_exception_context(saved,frame.return_address,stack,cs,ss)?;
                eprintln!("NATIVE_SEH_CONTEXT saved={saved:08x?} resume={:08x}",frame.return_address);
                // Opt-in only until tested against actual MFC. No unwind or
                // arbitrary stack transfer; search supports checked same-stack continuation.
                if std::env::var_os("RECOIL_NATIVE_SEH_SEARCH").is_some() && !self.seh_search_active{
                    return Ok(NativeBoundaryResult::Exception{record,context,chain});
                }
            }
            return Err("native exception unwind not implemented (search is opt-in)".into());
        }else if matches!(r.implementation,crate::dispatch::InternalProvider::KernelLoadLibraryA | crate::dispatch::InternalProvider::KernelGetModuleHandleA){
            let ptr=frame.arguments[0];
            let lookup=r.implementation==crate::dispatch::InternalProvider::KernelGetModuleHandleA;
            let result=if ptr==0 && lookup{self.crt.main_module_base}
            else if ptr==0{0}
            else{
                let raw=self.bounded_native_string(ptr)?.to_ascii_lowercase();
                if !lookup && std::env::var_os("RECOIL_NATIVE_TRACE").is_some(){eprintln!("NATIVE_LOAD_LIBRARY name={raw:?}");}
                let name=raw.rsplit(['/', '\\']).next().unwrap_or("");
                self.crt.modules.get(name).or_else(||self.crt.modules.get(&format!("{name}.dll"))).or_else(||self.crt.modules.get(&format!("{name}.exe"))).copied().unwrap_or(0)
            };
            if result==0{self.crt.last_error=126;}
            Ok(ProviderReturn::U32(result))
        }else if r.implementation==crate::dispatch::InternalProvider::KernelGetProcAddress{
            let module=frame.arguments[0];
            let ptr=frame.arguments[1];
            let key=if ptr<65536{format!("\0#{ptr}")}else{self.bounded_native_string(ptr)?};
            let direct=self.crt.module_exports.get(&module).and_then(|e|e.get(&key)).copied().unwrap_or(0);
            let result=if direct!=0{direct}else{self.provider_export(module,&key)?};
            if result==0{self.crt.last_error=127;}
            println!("NATIVE_GET_PROC module={module:08x} name={key:?} result={result:08x}");
            Ok(ProviderReturn::U32(result))
        }else if r.implementation==crate::dispatch::InternalProvider::KernelFreeLibrary{
            let known=self.crt.modules.values().any(|&base|base==frame.arguments[0]);
            if !known{self.crt.last_error=6;}
            // Images and opaque provider tokens remain process-lifetime mappings.
            Ok(ProviderReturn::U32(u32::from(known)))
        }else if r.implementation==crate::dispatch::InternalProvider::KernelLocalHandle{
            let p=frame.arguments[0];
            let h=self.local_blocks.iter().find_map(|(&h,&(base,_,_,_))|(p==base).then_some(h)).unwrap_or(0);
            if h==0{self.crt.last_error=6;}
            Ok(ProviderReturn::U32(h))
        }else if r.implementation==crate::dispatch::InternalProvider::KernelGlobalHandle{
            let p=frame.arguments[0];
            let h=self.global_blocks.iter().find_map(|(&h,&(base,_,_,_))|if p==base{Some(h)}else{None}).unwrap_or(0);
            if h==0{self.crt.last_error=6;}
            Ok(ProviderReturn::U32(h))
        }else if matches!(r.implementation,crate::dispatch::InternalProvider::KernelGlobalAlloc | crate::dispatch::InternalProvider::KernelGlobalFree | crate::dispatch::InternalProvider::KernelGlobalLock | crate::dispatch::InternalProvider::KernelGlobalUnlock | crate::dispatch::InternalProvider::KernelGlobalSize | crate::dispatch::InternalProvider::KernelGlobalReAlloc){
            use crate::dispatch::InternalProvider::*;
            let op=r.implementation.clone();
            let h=frame.arguments[0];
            let value=if op==KernelGlobalAlloc{
                let flags=h;
                let size=frame.arguments[1];
                if flags & !0x2042 != 0 {self.crt.last_error=87;0}
                else if let Ok(p)=self.memory.allocate(size.max(1)){
                    let movable=flags&2!=0;
                    let handle=if movable{self.memory.allocate(4).unwrap_or(0)}else{p};
                    if handle==0{self.memory.free(p)?;self.crt.last_error=8;0}
                    else{self.global_blocks.insert(handle,(p,size,0,movable));handle}
                }else{self.crt.last_error=8;0}
            }else if h==0 && op==KernelGlobalFree{0}
            else if let Some(&(p,size,locks,movable))=self.global_blocks.get(&h){
                match op{
                    KernelGlobalFree=>{
                        self.memory.free(p)?;
                        if movable{self.memory.free(h)?;}
                        self.global_blocks.remove(&h);0
                    }
                    KernelGlobalLock=>{
                        if movable{self.global_blocks.get_mut(&h).unwrap().2=locks.saturating_add(1).min(255);}
                        p
                    }
                    KernelGlobalUnlock=>{
                        if !movable || locks==0{self.crt.last_error=158;0}
                        else{self.global_blocks.get_mut(&h).unwrap().2=locks-1;self.crt.last_error=0;u32::from(locks>1)}
                    }
                    KernelGlobalSize=>size,
                    KernelGlobalReAlloc=>{
                        let n=frame.arguments[1];
                        let flags=frame.arguments[2];
                        if flags & !0x2042 != 0 || n==0 {self.crt.last_error=87;0}
                        else if n==size{h}
                        else if locks!=0 || (!movable && flags&2==0){self.crt.last_error=8;0}
                        else if let Ok(q)=self.memory.allocate(n){
                            let bytes=self.memory.read_bytes(p,size.min(n) as usize)?;
                            self.memory.write_bytes(q,&bytes)?;
                            self.memory.free(p)?;
                            self.global_blocks.remove(&h);
                            let new_handle=if movable{h}else{q};
                            self.global_blocks.insert(new_handle,(q,n,0,movable));new_handle
                        }else{self.crt.last_error=8;0}
                    }
                    _=>unreachable!()
                }
            }else{self.crt.last_error=6;if op==KernelGlobalFree{h}else{0}};
            Ok(ProviderReturn::U32(value))
        }else if matches!(r.implementation,crate::dispatch::InternalProvider::KernelLocalAlloc | crate::dispatch::InternalProvider::KernelLocalFree | crate::dispatch::InternalProvider::KernelLocalLock | crate::dispatch::InternalProvider::KernelLocalUnlock | crate::dispatch::InternalProvider::KernelLocalSize | crate::dispatch::InternalProvider::KernelLocalReAlloc){
            use crate::dispatch::InternalProvider::*;
            let op=r.implementation.clone();
            let h=frame.arguments[0];
            let value=if op==KernelLocalAlloc{
                let flags=h;
                let size=frame.arguments[1].max(1);
                if flags & !0x42 != 0 {self.crt.last_error=87;0}
                else if let Ok(p)=self.memory.allocate(size){
                    let movable=flags&2!=0;
                    let handle=if movable{self.memory.allocate(4).unwrap_or(0)}else{p};
                    if handle==0{self.memory.free(p)?;self.crt.last_error=8;0}
                    else{self.local_blocks.insert(handle,(p,size,0,movable));handle}
                }else{self.crt.last_error=8;0}
            }else if h==0 && op==KernelLocalFree{0}
            else if let Some(&(p,size,locks,movable))=self.local_blocks.get(&h){
                match op{
                    KernelLocalFree=>{
                        self.memory.free(p)?;
                        if movable{self.memory.free(h)?;}
                        self.local_blocks.remove(&h);0
                    }
                    KernelLocalLock=>{
                        if movable{self.local_blocks.get_mut(&h).unwrap().2=locks.saturating_add(1).min(255);}
                        p
                    }
                    KernelLocalUnlock=>{
                        if !movable || locks==0{self.crt.last_error=158;0}
                        else{self.local_blocks.get_mut(&h).unwrap().2=locks-1;self.crt.last_error=0;u32::from(locks>1)}
                    }
                    KernelLocalSize=>size,
                    KernelLocalReAlloc=>{
                        let n=frame.arguments[1].max(1);
                        let flags=frame.arguments[2];
                        if flags & !0x42 != 0 {self.crt.last_error=87;0}
                        else if n==size{h}
                        else if locks!=0{self.crt.last_error=8;0}
                        else if !movable && flags&2==0{
                            if self.memory.resize_in_place(p,n){
                                self.local_blocks.get_mut(&h).unwrap().1=n;h
                            }else{self.crt.last_error=8;0}
                        }
                        else if let Ok(q)=self.memory.allocate(n){
                            let bytes=self.memory.read_bytes(p,size.min(n) as usize)?;
                            self.memory.write_bytes(q,&bytes)?;
                            self.memory.free(p)?;
                            self.local_blocks.remove(&h);
                            let new_handle=if movable{h}else{q};
                            self.local_blocks.insert(new_handle,(q,n,0,movable));new_handle
                        }else{self.crt.last_error=8;0}
                    }
                    _=>unreachable!()
                }
            }else{self.crt.last_error=6;if op==KernelLocalFree{h}else{0}};
            Ok(ProviderReturn::U32(value))
        }else if matches!(r.implementation,crate::dispatch::InternalProvider::KernelGetCommandLineA | crate::dispatch::InternalProvider::KernelGetCommandLineW){
            let wide=r.implementation==crate::dispatch::InternalProvider::KernelGetCommandLineW;
            let index=usize::from(wide);
            if self.command_lines[index]==0{
                let path=self.crt.module_file_names.get(&self.crt.main_module_base).ok_or("missing main module filename")?;
                let command=format!("\"{}\"",path);
                let bytes:Vec<u8>=if wide{command.encode_utf16().chain(std::iter::once(0)).flat_map(u16::to_le_bytes).collect()}else{command.bytes().chain(std::iter::once(0)).collect()};
                let p=self.memory.allocate(bytes.len() as u32)?;
                self.memory.write_bytes(p,&bytes)?;
                self.command_lines[index]=p;
            }
            Ok(ProviderReturn::U32(self.command_lines[index]))
        }else if matches!(r.implementation,crate::dispatch::InternalProvider::UserPeekMessageA | crate::dispatch::InternalProvider::UserGetMessageA){
            // Unlike the interpreter probe, native execution must not seed
            // synthetic startup/input events. Consume only explicitly posted messages.
            let peek=r.implementation==crate::dispatch::InternalProvider::UserPeekMessageA;
            let output=frame.arguments[0];
            let hwnd=frame.arguments[1];
            let minimum=frame.arguments[2];
            let maximum=frame.arguments[3];
            if output==0 || (hwnd!=0 && hwnd!=u32::MAX && !self.crt.window_proc.contains_key(&hwnd)){
                self.crt.last_error=87;
                Ok(ProviderReturn::U32(if peek{0}else{u32::MAX}))
            }else{
                let index=loop{
                    let index=self.crt.message_queue.iter().position(|msg|{
                        msg.message==0x12 ||
                        ((hwnd==0 || msg.hwnd==hwnd || (hwnd==u32::MAX && msg.hwnd==0))
                        && ((minimum==0 && maximum==0) || (minimum<=msg.message && msg.message<=maximum)))
                    });
                    if peek || index.is_some(){break index;}
                    #[cfg(feature="interactive")]
                    if self.window.is_some(){
                        std::thread::sleep(std::time::Duration::from_millis(2));
                        if !Self::service_window(&mut self.window,&mut self.crt,&self.memory,&mut self.next_window_pump)?{
                            return Ok(NativeBoundaryResult::Exit(0));
                        }
                        continue;
                    }
                    break None;
                };
                if let Some(index)=index{
                    let msg=self.crt.message_queue[index].clone();
                    let raw:[u32;7]=[msg.hwnd,msg.message,msg.wparam,msg.lparam,msg.time,msg.pt_x as u32,msg.pt_y as u32];
                    let bytes:Vec<u8>=raw.into_iter().flat_map(u32::to_le_bytes).collect();
                    // Do not lose the record if the caller supplied an invalid buffer.
                    self.memory.write_bytes(output,&bytes)?;
                    if !peek || frame.arguments[4]&1!=0{self.crt.message_queue.remove(index);}
                    self.crt.last_message_pos=(msg.pt_x,msg.pt_y);
                    self.crt.last_message_time=msg.time;
                    Ok(ProviderReturn::U32(u32::from(peek || msg.message!=0x12)))
                }else if peek{Ok(ProviderReturn::U32(0))}
                else{return Err("native GetMessageA would block: no asynchronous host event source".into());}
            }
        }else if r.implementation==crate::dispatch::InternalProvider::UserWaitMessage{
            if self.cooperative_threads && self.active_selector.is_some() && self.crt.message_queue.is_empty(){
                return Ok(NativeBoundaryResult::WaitMessage);
            }
            loop{
                if !self.crt.message_queue.is_empty(){break Ok(ProviderReturn::U32(1));}
                #[cfg(feature="interactive")]
                if self.window.is_some(){
                    std::thread::sleep(std::time::Duration::from_millis(2));
                    if !Self::service_window(&mut self.window,&mut self.crt,&self.memory,&mut self.next_window_pump)?{
                        return Ok(NativeBoundaryResult::Exit(0));
                    }
                    continue;
                }
                return Err("native WaitMessage requires a host event source".into());
            }
        }else if matches!(r.implementation,crate::dispatch::InternalProvider::KernelQueryPerformanceFrequency | crate::dispatch::InternalProvider::KernelQueryPerformanceCounter){
            let output=frame.arguments[0];
            if output==0{Ok(ProviderReturn::U32(0))}
            else{
                let ticks=if r.implementation==crate::dispatch::InternalProvider::KernelQueryPerformanceFrequency{
                    10_000_000u64
                }else{
                    (self.crt.time_origin.elapsed().as_nanos()/100).min(u64::MAX as u128) as u64
                };
                self.memory.write_bytes(output,&ticks.to_le_bytes())?;
                Ok(ProviderReturn::U32(1))
            }
         }else if r.implementation==crate::dispatch::InternalProvider::AvifilAviStreamRead&&self.is_retail_movie_pcm_read(frame.return_address){
            if let Some(value)=crate::dispatch::retail_movie_pcm_read(&mut self.crt,&mut self.memory,&frame.arguments){
                Ok(ProviderReturn::U32(value))
            }else{
                self.registry.invoke_with_io(&identity,target,&frame,&mut self.crt,&mut self.memory)
            }
        }else if r.implementation==crate::dispatch::InternalProvider::UserCreateDialogParamA&&!self.memory.is_executable(frame.arguments[3]){
            self.crt.last_error=87;
            Ok(ProviderReturn::U32(0))
        }else if r.implementation==crate::dispatch::InternalProvider::KernelVirtualAlloc && frame.arguments[3]!=4{
            self.crt.last_error=87;
            Ok(ProviderReturn::U32(0))
        }else{
            self.registry.invoke_with_io(&identity,target,&frame,&mut self.crt,&mut self.memory)
        };
        // Retail video initialization ignores a failed ICLocate/BEGIN and
        // nevertheless sets playback-active. At the exact original AVI open
        // call, preserve its earlier null-controller fallback when no attached
        // codec is available; generic AVI stream consumers remain unaffected.
        if r.implementation==crate::dispatch::InternalProvider::AvifilAviStreamOpenFromFileA
            && matches!(&outcome,Ok(ProviderReturn::U32(0)))
            && self.is_retail_movie_video_open(frame.return_address){
            let output=frame.arguments[0];
            let handle=self.memory.read_u32(output)?;
            let available=self.crt.avi.stream(handle).and_then(|s|s.header())
                .is_some_and(|header|self.crt.msvfw.codec_available(crate::vfw::FOURCC_VIDC,u32::from_le_bytes(header.codec)));
            if !available{
                self.memory.write_u32(output,0)?;
                self.crt.avi.release_stream(handle);
                outcome=Ok(ProviderReturn::U32(crate::dispatch::AVIERR_UNSUPPORTED));
            }
        }
        if let Some(teb)=self.active_teb{
            self.memory.write_u32(teb+0x34,self.crt.last_error)?;
            // TLS indices are process-wide. Clear reused/freed index storage in
            // every TEB (not just the one which called TlsAlloc/TlsFree).
            let reset=match (&r.implementation,&outcome){
                (crate::dispatch::InternalProvider::KernelTlsAlloc,Ok(ProviderReturn::U32(index))) if *index<64=>Some(*index),
                (crate::dispatch::InternalProvider::KernelTlsFree,Ok(ProviderReturn::U32(1))) if frame.arguments[0]<64=>Some(frame.arguments[0]),
                _=>None,
            };
            if let Some(index)=reset{
                self.crt.thread_tls.retain(|&(_,slot),_|slot!=index as usize);
                for base in self.main_teb.into_iter().chain(self.fibers.values().map(|f|f.teb)){
                    self.memory.write_u32(base+0xe10+index*4,0)?;
                }
            }
            self.mirror_tls_to_teb(teb)?;
        }
        if std::env::var_os("RECOIL_NATIVE_TRACE").is_some(){
            eprintln!("NATIVE_API {:?} caller={:08x} args={:08x?} result={:?} last_error={}",r.implementation,frame.return_address,frame.arguments,outcome,self.crt.last_error);
        }
        #[cfg(feature="interactive")]
        if self.crt.ddraw.primary_copies!=primary_copies_before && !self.seh_search_active&&self.crt.modal_dialog.is_none(){
            if let Ok(ProviderReturn::U32(value))=&outcome{
                if let Some(deadline)=self.window.as_mut().and_then(|window|window.primary_copy_deadline()){
                    return Ok(NativeBoundaryResult::FramePace(*value,deadline));
                }
            }
        }
        let callback_provider=matches!(r.implementation,
            crate::dispatch::InternalProvider::UserSendMessageA | crate::dispatch::InternalProvider::UserDispatchMessageA | crate::dispatch::InternalProvider::DdrawEnumerateA | crate::dispatch::InternalProvider::UserCallWindowProcA | crate::dispatch::InternalProvider::UserCreateDialogParamA | crate::dispatch::InternalProvider::UserUpdateWindow);
        #[cfg(feature="d3d2-prototype")]
        let callback_provider=callback_provider || matches!(r.implementation,crate::dispatch::InternalProvider::D3d2Method);
        match outcome{
            Ok(ProviderReturn::U32(handle)) if r.implementation==crate::dispatch::InternalProvider::MsvfwICLocate && handle!=0=>Ok(NativeBoundaryResult::VfwOpen(handle)),
            Ok(ProviderReturn::VfwClose(handle))=>Ok(NativeBoundaryResult::VfwClose(handle)),
            Ok(ProviderReturn::VfwFrame(frame))=>Ok(NativeBoundaryResult::VfwFrame(frame)),
            Ok(ProviderReturn::U32(v)|ProviderReturn::GuestPointer(v))=>Ok(NativeBoundaryResult::Value(v)),
            Ok(ProviderReturn::Void)=>{
                if r.implementation==crate::dispatch::InternalProvider::KernelInitializeCriticalSection{
                    self.critical_sections.insert(frame.arguments[0],(0,0));
                }
                Ok(NativeBoundaryResult::Value(0))
            },
            Ok(ProviderReturn::Thread(action))=>{
                use crate::dispatch::ThreadAction;
                match action{
                    ThreadAction::Create{stack_size,entry,parameter,suspended,id_out}=>{
                        if !self.cooperative_threads{return Err("native worker execution is opt-in (RECOIL_NATIVE_COOPERATIVE_THREADS)".into());}
                        if !self.memory.is_executable(entry){return Err("native worker entry not executable".into());}
                        let size=stack_size.max(1024*1024).checked_add(4095).ok_or("worker stack overflow")? & !4095;
                        if size>16*1024*1024{return Err("native worker stack exceeds 16 MiB".into());}
                        let id=self.next_thread_id;
                        self.next_thread_id=id.checked_add(1).ok_or("native thread ID overflow")?;
                        let handle=self.next_object_handle()?;
                        if id_out!=0{self.memory.write_u32(id_out,id)?;}
                        self.threads.insert(id,NativeThread{entry,parameter,stack_size:size,
                            state:if suspended{NativeThreadState::Suspended}else{NativeThreadState::Ready}});
                        self.crt.thread_handles.insert(handle,id);
                        return Ok(NativeBoundaryResult::Value(handle));
                    }
                    ThreadAction::Resume(handle)=>{
                        let Some(thread)=self.crt.thread_handles.get(&handle).and_then(|id|self.threads.get_mut(id))else{
                            return Err("invalid native thread handle".into());
                        };
                        let was_suspended=matches!(thread.state,NativeThreadState::Suspended);
                        if was_suspended{thread.state=NativeThreadState::Ready;}
                        return Ok(NativeBoundaryResult::Value(u32::from(was_suspended)));
                    }
                    ThreadAction::Exit(code)=>{
                        if self.crt.thread_id==1{return Err("native main ExitThread unsupported".into());}
                        return Ok(NativeBoundaryResult::ThreadExit(code));
                    }
                    ThreadAction::Sleep(ms)=>{
                        if ms==u32::MAX{return Err("native infinite Sleep requires a host event source".into());}
                        if self.cooperative_threads && self.active_selector.is_some(){
                            return Ok(NativeBoundaryResult::Sleep(ms));
                        }
                        if ms==0{std::thread::yield_now();}
                        else{std::thread::sleep(std::time::Duration::from_millis(ms.into()));}
                    }
                    ThreadAction::EnterCriticalSection(p)=>{
                        let (owner,depth)=*self.critical_sections.get(&p).ok_or("uninitialized critical section")?;
                        if depth!=0 && owner!=self.crt.thread_id{
                            return Ok(NativeBoundaryResult::Acquire(p));
                        }
                        self.acquire_critical(p)?;
                    }
                    ThreadAction::LeaveCriticalSection(p)=>{
                        let (owner,depth)=*self.critical_sections.get(&p).ok_or("uninitialized critical section")?;
                        if owner!=self.crt.thread_id{return Err("critical section leave by non-owner".into());}
                        let next=depth.checked_sub(1).ok_or("unowned critical section")?;
                        self.memory.write_u32(p+4,next.wrapping_sub(1))?;
                        self.memory.write_u32(p+8,next)?;
                        self.memory.write_u32(p+12,if next==0{0}else{owner})?;
                        self.critical_sections.insert(p,(if next==0{0}else{owner},next));
                    }
                    ThreadAction::DeleteCriticalSection(p)=>{
                        if self.critical_sections.get(&p)!=Some(&(0,0)){return Err("invalid critical section deletion".into());}
                        self.memory.write_bytes(p,&[0;24])?;
                        self.critical_sections.remove(&p);
                    }
                    _=>return Err("native thread action unsupported".into()),
                }
                Ok(NativeBoundaryResult::Value(0))
            },
            Ok(ProviderReturn::GuestCallSequence{mut calls,final_eax:Some(hwnd)}) if r.implementation==crate::dispatch::InternalProvider::UserCreateDialogParamA&&calls.len()==1=>Ok(NativeBoundaryResult::DialogInit(calls.remove(0),hwnd)),
            Ok(ProviderReturn::GuestCallSequence{calls,final_eax}) if callback_provider=>Ok(NativeBoundaryResult::Calls(calls,final_eax)),
            Ok(ProviderReturn::VfwDriverCall(call))=>Ok(NativeBoundaryResult::Vfw(call)),
            Ok(ProviderReturn::WindowCreation(window))=>Ok(NativeBoundaryResult::Window(window)),
            Ok(_)=>Err("native callback or thread action unsupported".into()),
            Err(crate::dispatch::DispatchError::GuestProcessExit{exit_code})=>Ok(NativeBoundaryResult::Exit(exit_code)),
            Err(e)=>Err(format!("native provider error: {e:?}")),
        }
    }
}
#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn retail_movie_pcm_guard_matches_only_verified_call(){
    let mut d=NativeDispatch::new(crate::dispatch::GuestCallRegistry::new());
    let mut page=[0u8;4096];
    page[0x29a..0x2a1].copy_from_slice(&[0xe8,0x2d,0x21,0x06,0,0x85,0xc0]);
    d.memory.map_image(0x00464000,&page,&[5]).unwrap();
    assert!(!d.is_retail_movie_pcm_read(0x0046429f));
    d.crt.main_module_base=0x00400000;
    assert!(d.is_retail_movie_pcm_read(0x0046429f));
    assert!(!d.is_retail_movie_pcm_read(0x004642a0));
    assert!(!d.is_retail_movie_pcm_read(0x0046433f));
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn retail_movie_open_guard_matches_only_verified_call(){
    let mut d=NativeDispatch::new(crate::dispatch::GuestCallRegistry::new());
    let mut page=[0u8;4096];
    page[0xf09..0xf15].copy_from_slice(&[0x68,0x76,0x69,0x64,0x73,0x50,0x56,0xe8,0xb1,0x24,0x06,0x00]);
    d.memory.map_image(0x00463000,&page,&[5]).unwrap();
    assert!(!d.is_retail_movie_video_open(0x00463f15));
    d.crt.main_module_base=0x00400000;
    assert!(d.is_retail_movie_video_open(0x00463f15));
    assert!(!d.is_retail_movie_video_open(0x00463f16));
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_generic_dispatch(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let identity=ImportIdentity::new("kernel32.dll",ImportSymbol::Name("InterlockedIncrement".into()));
    d.bind(1,identity.clone(),1).unwrap();
    assert!(d.bind(1,identity,1).is_err());
    let a=d.memory.allocate(4).unwrap();
    let stack=d.memory.allocate(8).unwrap();
    d.memory.write_u32(a,41).unwrap();
    d.memory.write_u32(stack,1).unwrap();
    d.memory.write_u32(stack+4,a).unwrap();
    assert!(d.invoke(2,stack,0).is_err());
    assert!(d.invoke(1,stack+4,0).is_err());
    assert_eq!(d.invoke(1,stack,0).unwrap(),42);
    assert_eq!(d.memory.read_u32(a).unwrap(),42);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_fixed_image(){
    let mut m=live::LiveMemory::default();
    let base=0x00400000;
    let mut bytes=vec![0;8192];
    bytes[..6].copy_from_slice(&[0xb8,42,0,0,0,0xc3]);
    m.map_image(base,&bytes,&[5,3]).unwrap();
    assert!(m.map_image(base,&bytes,&[5,3]).is_err());
    assert!(m.write_u32(base,0).is_err());
    assert!(m.write_u32(base+4094,0).is_err());
    m.write_u32(base+4096,99).unwrap();
    assert_eq!(m.read_u32(base+4096).unwrap(),99);
    assert!(m.free(base).is_err());
    let f:extern "C" fn()->u32=unsafe{std::mem::transmute(base)};
    assert_eq!(f(),42);
}

#[cfg(all(target_os="linux",target_arch="x86"))]
pub(crate) fn load_rn32(memory:&mut live::LiveMemory,path:&str)->Result<(u32,u32),String>{
    use std::io::Read;
    let mut file=std::fs::File::open(path).map_err(|e|e.to_string())?;
    let mut header=[0u8;20];
    file.read_exact(&mut header).map_err(|e|e.to_string())?;
    if &header[..4]!=b"RN32"{return Err("invalid RN32 magic".into());}
    let word=|i:usize|u32::from_le_bytes(header[i..i+4].try_into().unwrap());
    let (base,entry,size,count)=(word(4),word(8),word(12),word(16));
    if size==0 || size>512*1024*1024 || size%4096!=0 || count!=size/4096 ||
        base.checked_add(size).is_none() || entry<base || entry-base>=size {
        return Err("invalid RN32 layout".into());
    }
    if file.metadata().map_err(|e|e.to_string())?.len()!=20+count as u64+size as u64{
        return Err("invalid RN32 file length".into());
    }
    let mut pages=vec![0;count as usize];
    file.read_exact(&mut pages).map_err(|e|e.to_string())?;
    if pages[((entry-base)/4096) as usize]&4==0{return Err("RN32 entry not executable".into());}
    let mut bytes=vec![0;size as usize];
    file.read_exact(&mut bytes).map_err(|e|e.to_string())?;
    memory.map_image(base,&bytes,&pages)?;
    Ok((base,entry))
}
#[cfg(all(target_os="linux",target_arch="x86"))]
pub(crate) fn inspect_rn32(paths:&[String])->Result<(),String>{
    if paths.is_empty(){return Err("native-map requires RN32 images".into());}
    let mut memory=live::LiveMemory::default();
    for path in paths {
        let (base,entry)=load_rn32(&mut memory,path)?;
        println!("NATIVE_RUST_MAP base={base:08x} entry={entry:08x}");
    }
    println!("NATIVE_RUST_MAP_OK images={} execution=disabled",paths.len());
    Ok(())
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_iat_fixup(){
    let mut m=live::LiveMemory::default();
    let base=0x00500000;
    m.map_image(base,&vec![0;8192],&[1,5]).unwrap();
    assert!(m.write_u32(base,42).is_err());
    m.patch_iat(base,0x12345678).unwrap();
    assert_eq!(m.read_u32(base).unwrap(),0x12345678);
    assert!(m.write_u32(base,42).is_err());
    assert!(m.patch_iat(base+4096,42).is_err());
    assert!(m.patch_iat(base+1,42).is_err());
    assert!(m.patch_iat(base,0).is_err());
    assert!(m.patch_iat(base+8192,42).is_err());
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_iat_thunk_execution(){
    use crate::dispatch::CallingConvention;
    extern "C" fn dispatch(id:u32,frame:*const u32,_ecx:u32)->u32{
        if id!=7 || frame.is_null(){return 0;}
        // Trusted synthetic call frame in this test only.
        unsafe{frame.add(1).read().wrapping_add(frame.add(2).read())}
    }
    let mut m=live::LiveMemory::default();
    let base=0x00600000;
    let code=emit_provider_thunk(7,dispatch as *const () as u32,CallingConvention::Stdcall{argument_count:2}).unwrap();
    let thunk=m.map_thunks(&code).unwrap();
    assert!(m.write_u32(thunk,0).is_err());
    assert!(m.free(thunk).is_err());
    let mut image=vec![0;8192];
    // push 23; push 19; call dword ptr [base+4096]; ret
    image[..6].copy_from_slice(&[0x6a,23,0x6a,19,0xff,0x15]);
    image[6..10].copy_from_slice(&(base+4096u32).to_le_bytes());
    image[10]=0xc3;
    m.map_image(base,&image,&[5,1]).unwrap();
    m.patch_iat(base+4096,thunk).unwrap();
    let call:extern "C" fn()->u32=unsafe{std::mem::transmute(base)};
    for _ in 0..100{assert_eq!(call(),42);}
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_install_provider(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let identity=ImportIdentity::new("kernel32.dll",ImportSymbol::Name("InterlockedIncrement".into()));
    let base=0x00700000;
    d.memory.map_image(base,&vec![0;4096],&[1]).unwrap();
    assert!(d.install(1,identity.clone(),1,base+1).is_err());
    let thunk=d.install(1,identity.clone(),1,base).unwrap();
    assert_eq!(d.memory.read_u32(base).unwrap(),thunk);
    assert_eq!(d.memory.read_bytes(thunk,3).unwrap(),vec![0x55,0x89,0xe5]);
    assert!(d.install(1,identity,1,base+4).is_err());
    assert_eq!(d.memory.read_u32(base+4).unwrap(),0);
    let a=d.memory.allocate(4).unwrap();
    let frame=d.memory.allocate(8).unwrap();
    d.memory.write_u32(a,41).unwrap();
    d.memory.write_u32(frame,1).unwrap();
    d.memory.write_u32(frame+4,a).unwrap();
    assert_eq!(d.invoke(1,frame,0).unwrap(),42);
}

#[cfg(all(target_os="linux",target_arch="x86"))]
mod bridge {
    use super::*;
    use std::cell::Cell;
    thread_local! {static ACTIVE:Cell<*mut NativeDispatch>=const{Cell::new(std::ptr::null_mut())};}
    // Track synchronous guest calls by TEB, not host thread alone: guest
    // fibers can suspend and resume in a different global nesting order.
    thread_local! {
        static CALLBACK_FRAMES: std::cell::RefCell<Vec<(usize,Option<u32>,u32)>> =
            const { std::cell::RefCell::new(Vec::new()) };
    }
    struct CallbackFrame(usize,Option<u32>,u32);
    impl CallbackFrame {
        fn enter(dispatch:usize,teb:Option<u32>,target:u32)->Self {
            CALLBACK_FRAMES.with(|frames|frames.borrow_mut().push((dispatch,teb,target)));
            Self(dispatch,teb,target)
        }
    }
    impl Drop for CallbackFrame {
        fn drop(&mut self){
            CALLBACK_FRAMES.with(|frames|{
                let mut frames=frames.borrow_mut();
                if let Some(index)=frames.iter().rposition(|f|f.0==self.0&&f.1==self.1){
                    debug_assert_eq!(frames[index].2,self.2);
                    frames.remove(index);
                }
            });
        }
    }
    // Callers validate the handler address and registration before entry.
    unsafe fn call_seh_handler(p:*mut NativeDispatch,handler:u32,args:[u32;4])->u32{
        let _frame=CallbackFrame::enter(p as usize,unsafe{(&*p).active_teb},handler);
        let f:extern "C" fn(u32,u32,u32,u32)->u32=unsafe{std::mem::transmute(handler)};
        f(args[0],args[1],args[2],args[3])
    }
    #[test]
    fn callback_frames_isolate_dispatchers_and_recursive_targets(){
        let a=CallbackFrame::enter(1,Some(10),100);
        let b=CallbackFrame::enter(2,Some(10),100);
        let nested=CallbackFrame::enter(1,Some(10),100);
        drop(nested);
        drop(a);
        CALLBACK_FRAMES.with(|f|assert_eq!(&*f.borrow(),&[(2,Some(10),100)]));
        drop(b);
        CALLBACK_FRAMES.with(|f|assert!(f.borrow().is_empty()));
    }
    #[test]
    fn callback_frames_allow_interleaved_guest_threads(){
        let a=CallbackFrame::enter(1,Some(10),100);
        let b=CallbackFrame::enter(1,Some(20),200);
        let nested=CallbackFrame::enter(1,Some(10),300);
        drop(nested);
        drop(a);
        CALLBACK_FRAMES.with(|f|assert_eq!(&*f.borrow(),&[(1,Some(20),200)]));
        drop(b);
        CALLBACK_FRAMES.with(|f|assert!(f.borrow().is_empty()));
    }
    #[derive(Clone,Copy)]
    enum GuestCallAbi { Stdcall, Cdecl0, Cdecl1, Thiscall(u32) }
    // Call only validated synchronous guest procedures/hooks.
    // No Rust reference to the dispatcher may live across a guest call,
    // because the guest can reenter this bridge via an imported provider.
    unsafe fn call_guest(p:*mut NativeDispatch,call:&crate::dispatch::GuestCall)->Result<u32,String>{
        unsafe{call_guest_abi(p,call,GuestCallAbi::Stdcall)}
    }
    unsafe fn call_guest_abi(p:*mut NativeDispatch,call:&crate::dispatch::GuestCall,abi:GuestCallAbi)->Result<u32,String>{
        if !(unsafe{(&*p).memory.is_executable(call.target)}){
            return Err(format!("native callback target not executable: {:08x}",call.target));
        }
        let _callback_frame=CallbackFrame::enter(p as usize,unsafe{(&*p).active_teb},call.target);
        let result=match (abi,call.arguments.as_slice()){
            (GuestCallAbi::Cdecl0,[])=>{
                let f:extern "C" fn()->u32=unsafe{std::mem::transmute(call.target)};
                f()
            }
            (GuestCallAbi::Cdecl1,[a])=>{
                let f:extern "C" fn(u32)->u32=unsafe{std::mem::transmute(call.target)};
                f(*a)
            }
            (GuestCallAbi::Thiscall(ecx),[])=>{
                let f:extern "thiscall" fn(u32)->u32=unsafe{std::mem::transmute(call.target)};
                f(ecx)
            }
            (GuestCallAbi::Thiscall(ecx),[a])=>{
                let f:extern "thiscall" fn(u32,u32)->u32=unsafe{std::mem::transmute(call.target)};
                f(ecx,*a)
            }
            (GuestCallAbi::Thiscall(ecx),[a,b])=>{
                let f:extern "thiscall" fn(u32,u32,u32)->u32=unsafe{std::mem::transmute(call.target)};
                f(ecx,*a,*b)
            }
            (GuestCallAbi::Stdcall,[a,b])=>{
                let f:extern "stdcall" fn(u32,u32)->u32=unsafe{std::mem::transmute(call.target)};
                f(*a,*b)
            }
            (GuestCallAbi::Stdcall,[a,b,c])=>{
                let f:extern "stdcall" fn(u32,u32,u32)->u32=unsafe{std::mem::transmute(call.target)};
                f(*a,*b,*c)
            }
            (GuestCallAbi::Stdcall,[a,b,c,d])=>{
                let f:extern "stdcall" fn(u32,u32,u32,u32)->u32=unsafe{std::mem::transmute(call.target)};
                f(*a,*b,*c,*d)
            }
            (GuestCallAbi::Stdcall,[a,b,c,d,e])=>{
                let target:extern "stdcall" fn(u32,u32,u32,u32,u32)->u32=unsafe{std::mem::transmute(call.target)};
                target(*a,*b,*c,*d,*e)
            }
            (GuestCallAbi::Stdcall,[a,b,c,d,e,f])=>{
                let target:extern "stdcall" fn(u32,u32,u32,u32,u32,u32)->u32=unsafe{std::mem::transmute(call.target)};
                target(*a,*b,*c,*d,*e,*f)
            }
            _=>return Err("unsupported native synchronous callback ABI".into()),
        };
        Ok(result)
    }
    unsafe fn vfw_message(p:*mut NativeDispatch,target:u32,id:u32,msg:u32,first:u32,second:u32)->Result<u32,String>{
        unsafe{call_guest(p,&crate::dispatch::GuestCall{target,arguments:vec![id,crate::vfw::DRIVER_PROC_HDRVR,msg,first,second]})}
    }

    unsafe fn open_vfw(p:*mut NativeDispatch,handle:u32)->Result<u32,String>{
        use crate::vfw::*;
        let entry=match unsafe{(&mut *p).crt.msvfw.reserve_open(handle)}{
            Ok(entry)=>entry,
            Err(_)=>{unsafe{(&mut *p).crt.msvfw.release_hic(handle)};return Ok(0);}
        };
        let target=entry.codec.driver_proc;
        let scratch=match unsafe{(&mut *p).memory.allocate(ICOPEN_SIZE)}{
            Ok(a)=>a,Err(_)=>{unsafe{(&mut *p).crt.msvfw.finish_open(handle,0)}.map_err(|e|format!("{e:?}"))?;return Ok(0);}
        };
        let(mut loaded,mut enabled,mut id)=(false,false,0);
        let opened=(||->Result<bool,String>{
            unsafe{(&mut *p).memory.write_bytes(scratch,&icopen_bytes(entry.codec))}?;
            loaded=unsafe{vfw_message(p,target,0,DRV_LOAD,0,0)}?==1;
            if !loaded{return Ok(false);}
            unsafe{vfw_message(p,target,0,DRV_ENABLE,0,0)}?;
            enabled=true;
            id=unsafe{vfw_message(p,target,0,DRV_OPEN,0,scratch)}?;
            if id==0{return Ok(false);}
            Ok(unsafe{vfw_message(p,target,id,ICM_DECOMPRESS_QUERY,entry.input_format,entry.output_format)}?==ICERR_OK)
        })();
        let free=unsafe{(&mut *p).memory.free(scratch)};
        let success=matches!(&opened,Ok(true))&&free.is_ok();
        // If rollback close fails, retain the undisclosed instance as a
        // quarantine: never FREE a live driver or admit another HIC.
        let mut module_fault=opened.is_err();
        let mut quarantined=module_fault&&id!=0;
        if !success&&!module_fault{
            if id!=0{quarantined=!matches!(unsafe{vfw_message(p,target,id,DRV_CLOSE,0,0)},Ok(1));}
            if !quarantined{
                if enabled{module_fault=unsafe{vfw_message(p,target,0,DRV_DISABLE,0,0)}.is_err();}
                if loaded&&!module_fault{module_fault=unsafe{vfw_message(p,target,0,DRV_FREE,0,0)}.is_err();}
            }
        }
        unsafe{
            let state=&mut (&mut *p).crt.msvfw;
            if module_fault{state.quarantine_module(entry.codec.module_base);}
            if quarantined{state.quarantine_open(handle,id)}else{state.finish_open(handle,if success{id}else{0})}
        }.map_err(|e|format!("VFW open completion: {e:?}"))?;
        free?;opened?;Ok(if success{handle}else{0})
    }

    #[cfg(feature="interactive")]
    unsafe fn run_modal(p:*mut NativeDispatch,init:crate::dispatch::GuestCall)->Result<u32,String>{
        let hwnd=init.arguments[0];
        let result=(||{
            unsafe{call_guest(p,&init)}?;
            loop{
                let event={
                    let d=unsafe{&mut *p};
                    if let Some(value)=d.crt.modal_dialog.as_ref().and_then(|m|m.result){return Ok(value);}
                    if !d.crt.window_proc.contains_key(&hwnd){return Ok(u32::MAX);}
                    // Explicitly posted messages to the modal root remain
                    // ordered; unrelated window messages stay queued.
                    if let Some(i)=d.crt.message_queue.iter().position(|m|m.hwnd==hwnd||
                        (m.message==0xf&&d.crt.window_parent.get(&m.hwnd)==Some(&hwnd))){
                        let m=d.crt.message_queue.remove(i).unwrap();
                        Some((m.hwnd,m.message,m.wparam,m.lparam))
                    }else{
                        d.window.as_mut().ok_or("modal window unavailable")?.modal_step(&mut d.crt)?
                            .map(|(msg,w,l)|(hwnd,msg,w,l))
                    }
                };
                if let Some((recipient,msg,wparam,lparam))=event{
                    let target=if msg==0xf {
                        let d=unsafe{&mut *p};
                        let Some(target)=crate::dispatch::modal_paint_callback(&mut d.crt,recipient) else{continue;};
                        target
                    }else{
                        unsafe{(&*p).crt.window_proc.get(&recipient).copied()}.ok_or("modal procedure disappeared")?
                    };
                    unsafe{call_guest(p,&crate::dispatch::GuestCall{target,arguments:vec![recipient,msg,wparam,lparam]})}?;
                    // A close event may be unhandled; cancel rather than
                    // wait forever after the host window was closed.
                    if msg==0x10&&unsafe{(&*p).crt.modal_dialog.as_ref().is_some_and(|m|m.result.is_none())}{return Ok(u32::MAX);}
                }else{std::thread::sleep(std::time::Duration::from_millis(8));}
            }
        })();
        // Destruction notifications must run before the recorded owner is
        // re-enabled; never call an already destroyed root.
        let result=if result.is_ok(){
            let target=unsafe{(&*p).crt.window_proc.get(&hwnd).copied()};
            if let Some(target)=target{
                let mut cleanup=Ok(0);
                for msg in [2,0x82]{
                    if unsafe{(&*p).crt.window_proc.contains_key(&hwnd)}{
                        cleanup=unsafe{call_guest(p,&crate::dispatch::GuestCall{target,arguments:vec![hwnd,msg,0,0]})};
                        if cleanup.is_err(){break;}
                    }
                }
                cleanup.and(result)
            }else{result}
        }else{result};
        let d=unsafe{&mut *p};
        crate::dispatch::finish_modal_dialog(&mut d.crt);
        if let Some(window)=d.window.as_mut(){window.modal_finished();}
        result
    }
    unsafe fn close_vfw(p:*mut NativeDispatch,handle:u32)->Result<u32,String>{
        use crate::vfw::*;
        let entry=match unsafe{(&mut *p).crt.msvfw.reserve_close(handle)}{
            Ok(entry)=>entry,Err(_)=>return Ok(ICERR_NOTREADY)
        };
        let(target,id)=(entry.codec.driver_proc,entry.driver_id);
        let ended=if entry.state==VfwHandleState::DecompressInitialized{
            match unsafe{vfw_message(p,target,id,ICM_DECOMPRESS_END,0,0)}{
                Ok(result)=>result==ICERR_OK,
                Err(error)=>{
                    let state=unsafe{&mut (&mut *p).crt.msvfw};
                    state.quarantine_module(entry.codec.module_base);
                    state.finish_close(handle,false,false).map_err(|e|format!("VFW close completion: {e:?}"))?;
                    return Err(error);
                }
            }
        }else{false};
        let closed=unsafe{vfw_message(p,target,id,DRV_CLOSE,0,0)};
        let success=matches!(&closed,Ok(1));
        let mut shutdown=Ok(0);
        if success{
            shutdown=unsafe{vfw_message(p,target,0,DRV_DISABLE,0,0)};
            if shutdown.is_ok(){shutdown=unsafe{vfw_message(p,target,0,DRV_FREE,0,0)};}
        }
        unsafe{
            let state=&mut (&mut *p).crt.msvfw;
            if closed.is_err()||shutdown.is_err(){state.quarantine_module(entry.codec.module_base);}
            state.finish_close(handle,ended,success)
        }.map_err(|e|format!("VFW close completion: {e:?}"))?;
        closed?;shutdown?;Ok(if success{ICERR_OK}else{ICERR_UNSUPPORTED})
    }

    #[cfg(test)]
    #[test]
    fn vfw_open_query_close_requires_attached_module_and_rolls_back(){
        use crate::vfw::*;
        let mut d=NativeDispatch::new(crate::dispatch::GuestCallRegistry::new());
        // Synthetic DriverProc: return one for DRV_* and zero for ICM_*.
        let target=d.memory.map_thunks(&[0x8b,0x44,0x24,0x0c,0x83,0xf8,6,
            0x0f,0x96,0xc0,0x0f,0xb6,0xc0,0xc2,20,0]).unwrap();
        d.crt.msvfw.register_codec(FOURCC_VIDC,FOURCC_IV50,target,0x10000000,|a|a==target).unwrap();
        let p=&mut d as *mut NativeDispatch;
        let locate=|d:&mut NativeDispatch|d.crt.msvfw.locate(FOURCC_VIDC,FOURCC_IV50,ICMODE_DECOMPRESS,0x100,0x200).unwrap();
        let h=locate(&mut d);
        assert_eq!(unsafe{open_vfw(p,h)}.unwrap(),0);
        assert_eq!(d.crt.msvfw.active_hic(),0);
        d.crt.msvfw.mark_module_attached(0x10000000);
        let h=locate(&mut d);
        assert_eq!(unsafe{open_vfw(p,h)}.unwrap(),h);
        assert_eq!(d.crt.msvfw.hic(h).unwrap().driver_id,1);
        let second=locate(&mut d);
        assert_eq!(unsafe{open_vfw(p,second)}.unwrap(),0);
        assert_eq!(d.crt.msvfw.active_hic(),1);
        let begin=d.crt.msvfw.begin_decompress_call(h,0x100,0x200).unwrap();
        assert_eq!(unsafe{finish_vfw(p,begin)}.unwrap(),ICERR_OK);
        assert_eq!(unsafe{close_vfw(p,h)}.unwrap(),ICERR_OK);
        assert_eq!(d.crt.msvfw.active_hic(),0);
        // A driver that rejects query must be closed and removed.
        let reject=d.memory.map_thunks(&[0xb8,1,0,0,0,0xc2,20,0]).unwrap();
        let handler=fourcc(b"TEST");
        d.crt.msvfw.register_codec(FOURCC_VIDC,handler,reject,0x20000000,|a|a==reject).unwrap();
        d.crt.msvfw.mark_module_attached(0x20000000);
        let h=d.crt.msvfw.locate(FOURCC_VIDC,handler,ICMODE_DECOMPRESS,0x100,0x200).unwrap();
        assert_eq!(unsafe{open_vfw(p,h)}.unwrap(),0);
        assert_eq!(d.crt.msvfw.active_hic(),0);
        // Query returns one (failure) and CLOSE returns zero (failure).
        // This must retain a quarantined ID, not a decodable Located HIC.
        let stuck=d.memory.map_thunks(&[0x31,0xc0,0x83,0x7c,0x24,0x0c,4,
            0x0f,0x95,0xc0,0xc2,20,0]).unwrap();
        let handler=fourcc(b"STUK");
        d.crt.msvfw.register_codec(FOURCC_VIDC,handler,stuck,0x30000000,|a|a==stuck).unwrap();
        d.crt.msvfw.mark_module_attached(0x30000000);
        let h=d.crt.msvfw.locate(FOURCC_VIDC,handler,ICMODE_DECOMPRESS,0x100,0x200).unwrap();
        assert_eq!(unsafe{open_vfw(p,h)}.unwrap(),0);
        assert_eq!(d.crt.msvfw.hic(h).unwrap().state,VfwHandleState::Quarantined);
        assert!(d.crt.msvfw.begin_decompress_call(h,0x100,0x200).is_err());
        assert!(!d.crt.msvfw.codec_available(FOURCC_VIDC,handler));
    }

    // Retail seeks by absolute sample number, even for delta-compressed IV50.
    // Replay bounded missing samples through the same initialized HIC and
    // persistent output surface; never publish intermediate frames.
    unsafe fn frame_vfw(p:*mut NativeDispatch,frame:crate::vfw::VfwFrameCall)->Result<u32,String>{
        use crate::vfw::*;
        let Some(origin)=frame.movie_origin else{return unsafe{frame_vfw_one(p,frame)};};
        if !unsafe{validate_vfw_frame_memory(p,&frame)}{return Ok(ICERR_BADPARAM);}
        if unsafe{(&*p).crt.msvfw.ready_to_decompress(frame.handle,frame.input_format,frame.output_format)}.is_err(){return Ok(ICERR_NOTREADY);}
        let (previous,decoder_dirty)=unsafe{(&*p).crt.msvfw.movie_cursor(&frame)};
        let previous=previous.filter(|old|old.stream==origin.stream);
        if previous==Some(origin){
            let repeat=VfwFrameCall{input_size:0,input_size_override:true,..frame};
            return Ok(if unsafe{(&mut *p).crt.msvfw.note_repeat(&repeat)}.is_ok(){ICERR_OK}else{ICERR_NOTREADY});
        }
        let plan={
            let d=unsafe{&*p};
            let Some(stream)=d.crt.avi.stream(origin.stream)else{return Ok(ICERR_BADPARAM);};
            if stream.variable_sample_bytes(origin.index).map(|b|b.len())!=Some(frame.input_size as usize){return Ok(ICERR_BADPARAM);}
            let Some((start,restart))=stream.movie_replay_start(origin.index,previous.map(|old|old.index))else{return Ok(ICERR_NOTREADY);};
            // Preflight sizes and bound total local scratch before any callbacks.
            let mut total=0usize;
            let mut largest=0usize;
            for i in start..origin.index{
                let Some(bytes)=stream.variable_sample_bytes(i)else{return Ok(ICERR_BADPARAM);};
                let Some(next)=total.checked_add(bytes.len())else{return Ok(ICERR_BADPARAM);};
                total=next;largest=largest.max(bytes.len());
                if total>64*1024*1024{return Ok(ICERR_NOTREADY);}
            }
            (start,restart,largest)
        };
        let (start,restart,largest)=plan;
        if restart&&decoder_dirty{
            let end=match unsafe{(&*p).crt.msvfw.end_decompress_call(frame.handle)}{Ok(call)=>call,Err(_)=>return Ok(ICERR_NOTREADY)};
            let value=unsafe{finish_vfw(p,end)}?;
            if value!=ICERR_OK{return Ok(value);}
            let begin=match unsafe{(&*p).crt.msvfw.begin_decompress_call(frame.handle,frame.input_format,frame.output_format)}{Ok(call)=>call,Err(_)=>return Ok(ICERR_NOTREADY)};
            let value=unsafe{finish_vfw(p,begin)}?;
            if value!=ICERR_OK{return Ok(value);}
        }
        let scratch=if largest==0{None}else{Some(unsafe{(&mut *p).memory.allocate(largest as u32)}?)};
        let replay=(||->Result<u32,String>{
            for index in start..origin.index{
                let bytes=unsafe{(&*p).crt.avi.stream(origin.stream)}
                    .and_then(|s|s.variable_sample_bytes(index)).ok_or("movie stream sample disappeared")?.to_vec();
                let address=scratch.unwrap_or(frame.input_data);
                if !bytes.is_empty(){unsafe{(&mut *p).memory.write_bytes(address,&bytes)}?;}
                let step=VfwFrameCall{input_data:address,input_size:bytes.len() as u32,input_size_override:true,
                    movie_origin:Some(VideoReadOrigin{stream:origin.stream,index}),..frame};
                let value=unsafe{frame_vfw_one(p,step)}?;
                if value!=ICERR_OK{return Ok(value);}
            }
            unsafe{frame_vfw_one(p,frame)}
        })();
        if let Some(address)=scratch{unsafe{(&mut *p).memory.free(address)}?;}
        replay
    }

    unsafe fn validate_vfw_frame_memory(p:*mut NativeDispatch,frame:&crate::vfw::VfwFrameCall)->bool{
        let overlap=|a:u32,n:u32,b:u32,m:u32|{
            u64::from(a)<u64::from(b)+u64::from(m)&&u64::from(b)<u64::from(a)+u64::from(n)
        };
        if frame.input_data==0||frame.output_data==0||frame.output_size==0||
            (frame.input_size==0&&!frame.input_size_override)||
            frame.input_size>64*1024*1024||frame.output_size>64*1024*1024||
            (frame.input_size!=0&&overlap(frame.input_data,frame.input_size,frame.output_data,frame.output_size))||
            overlap(frame.input_format,40,frame.output_data,frame.output_size)||
            overlap(frame.output_format,40,frame.output_data,frame.output_size){
            return false;
        }
        {
            let d=unsafe{&mut *p};
            if (frame.input_size!=0&&d.memory.read_bytes_view(frame.input_data,frame.input_size as usize).is_err())||
               d.memory.update_bytes(frame.output_data,frame.output_size as usize,&mut |_|Ok(())).is_err(){
                return false;
            }
        }
        true
    }

    unsafe fn frame_vfw_one(p:*mut NativeDispatch,frame:crate::vfw::VfwFrameCall)->Result<u32,String>{
        use crate::vfw::*;
        if !unsafe{validate_vfw_frame_memory(p,&frame)}{return Ok(ICERR_BADPARAM);}
        if frame.input_size==0{
            return Ok(if unsafe{(&mut *p).crt.msvfw.note_repeat(&frame)}.is_ok(){ICERR_OK}else{ICERR_NOTREADY});
        }
        let entry=match unsafe{(&mut *p).crt.msvfw.reserve_frame(&frame)}{
            Ok(e)=>e,Err(_)=>return Ok(ICERR_NOTREADY)
        };
        // The observed retail AVI player never writes the current sample
        // length into biSizeImage. Temporarily publish the exact one-shot read
        // length for the codec, then restore the caller's header.
        let original_size=if frame.input_size_override{
            let d=unsafe{&mut *p};
            let field=frame.input_format.checked_add(20);
            match field.and_then(|a|d.memory.read_u32(a).ok().map(|old|(a,old))){
                Some((a,old)) if d.memory.write_u32(a,frame.input_size).is_ok()=>Some((a,old)),
                _=>{d.crt.msvfw.end_frame(frame.handle).map_err(|e|format!("{e:?}"))?;return Ok(ICERR_BADPARAM);}
            }
        }else{None};
        let scratch=unsafe{(&mut *p).memory.allocate(ICDECOMPRESS_SIZE)};
        let mut callback_fault=false;
        let result=match scratch{
            Ok(a)=>{
                let written=unsafe{(&mut *p).memory.write_bytes(a,&frame.bytes())};
                let called=match written{
                    Ok(())=>{
                        let result=unsafe{vfw_message(p,entry.codec.driver_proc,entry.driver_id,ICM_DECOMPRESS,a,ICDECOMPRESS_SIZE)};
                        callback_fault=result.is_err();
                        result
                    },
                    Err(e)=>Err(e),
                };
                let freed=unsafe{(&mut *p).memory.free(a)};
                match freed{Ok(())=>called,Err(e)=>Err(e)}
            },
            Err(e)=>Err(e),
        };
        let restored=if let Some((a,old))=original_size{unsafe{(&mut *p).memory.write_u32(a,old)}}else{Ok(())};
        {
            let state=unsafe{&mut (&mut *p).crt.msvfw};
            state.complete_frame(&frame,matches!(&result,Ok(ICERR_OK))&&restored.is_ok())
                .map_err(|e|format!("VFW frame completion: {e:?}"))?;
            if callback_fault{state.quarantine_module(entry.codec.module_base);}
        }
        restored?;result
    }

    #[cfg(test)]
    #[test]
    fn vfw_frame_marshalling_checks_output_and_restores_state(){
        use crate::vfw::*;
        let mut d=NativeDispatch::new(crate::dispatch::GuestCallRegistry::new());
        // Load ICDECOMPRESS*, read input biSizeImage and write its low byte.
        let target=d.memory.map_thunks(&[0x8b,0x44,0x24,0x10,0x8b,0x50,0x04,0x8b,0x52,0x14,0x8b,0x40,0x10,0x88,0x10,0x31,0xc0,0xc2,20,0]).unwrap();
        d.crt.msvfw.register_codec(FOURCC_VIDC,FOURCC_IV50,target,0x10000000,|a|a==target).unwrap();
        let input_header=d.memory.allocate(40).unwrap();
        d.memory.write_u32(input_header+20,0x7f).unwrap();
        let h=d.crt.msvfw.locate(FOURCC_VIDC,FOURCC_IV50,ICMODE_DECOMPRESS,input_header,0x200).unwrap();
        d.crt.msvfw.test_set_open_driver_id(h,1);
        d.crt.msvfw.begin_decompress(h,input_header,0x200).unwrap();
        let src=d.memory.allocate(16).unwrap();
        let dst=d.memory.allocate(16).unwrap();
        let p=&mut d as *mut NativeDispatch;
        let request=VfwFrameCall{handle:h,flags:0,input_format:input_header,input_data:src,input_size:16,input_size_override:false,movie_origin:None,
            output_format:0x200,output_data:dst,output_size:16};
        assert_eq!(unsafe{frame_vfw(p,VfwFrameCall{output_data:src,..request})}.unwrap(),ICERR_BADPARAM);
        assert_eq!(unsafe{frame_vfw(p,VfwFrameCall{output_size:64*1024*1024,..request})}.unwrap(),ICERR_BADPARAM);
        assert_eq!(d.crt.msvfw.hic(h).unwrap().state,VfwHandleState::DecompressInitialized);
        let repeat=VfwFrameCall{input_size:0,input_size_override:true,..request};
        assert_eq!(unsafe{frame_vfw(p,repeat)}.unwrap(),ICERR_NOTREADY);
        assert_eq!(unsafe{frame_vfw(p,request)}.unwrap(),ICERR_OK);
        assert_eq!(d.memory.read_bytes(dst,1).unwrap(),[0x7f]);
        assert_eq!(unsafe{frame_vfw(p,repeat)}.unwrap(),ICERR_OK);
        assert_eq!(d.memory.read_bytes(dst,1).unwrap(),[0x7f]);
        let other=d.memory.allocate(16).unwrap();
        assert_eq!(unsafe{frame_vfw(p,VfwFrameCall{output_data:other,..repeat})}.unwrap(),ICERR_NOTREADY);
        assert_eq!(unsafe{frame_vfw(p,VfwFrameCall{input_size_override:false,..repeat})}.unwrap(),ICERR_BADPARAM);
        assert_eq!(unsafe{frame_vfw(p,VfwFrameCall{input_size_override:true,..request})}.unwrap(),ICERR_OK);
        assert_eq!(d.memory.read_bytes(dst,1).unwrap(),[16]);
        assert_eq!(d.memory.read_u32(input_header+20).unwrap(),0x7f);
        assert_eq!(d.crt.msvfw.hic(h).unwrap().state,VfwHandleState::DecompressInitialized);
        d.crt.msvfw.reserve_frame(&request).unwrap();
        assert!(d.crt.msvfw.reserve_close(h).is_err());
        assert_eq!(unsafe{frame_vfw(p,request)}.unwrap(),ICERR_NOTREADY);
        d.crt.msvfw.end_frame(h).unwrap();
    }

    #[cfg(test)]
    #[test]
    fn vfw_movie_seek_replays_missing_frames_and_restarts_backward(){
        use crate::vfw::*;
        let mut d=NativeDispatch::new(crate::dispatch::GuestCallRegistry::new());
        // Synthetic driver increments one output byte for each frame only;
        // END and BEGIN succeed without reading ICDECOMPRESS arguments.
        let target=d.memory.map_thunks(&[0x8b,0x44,0x24,0x0c,0x3d,0x0d,0x40,0,0,0x75,9,
            0x8b,0x44,0x24,0x10,0x8b,0x40,0x10,0xfe,0,0x31,0xc0,0xc2,20,0]).unwrap();
        d.crt.msvfw.register_codec(FOURCC_VIDC,FOURCC_IV50,target,0x10000000,|a|a==target).unwrap();
        let header=d.memory.allocate(40).unwrap();let src=d.memory.allocate(16).unwrap();let dst=d.memory.allocate(16).unwrap();
        d.memory.write_u32(header+20,16).unwrap();d.memory.write_bytes(dst,&[0]).unwrap();
        let h=d.crt.msvfw.locate(FOURCC_VIDC,FOURCC_IV50,ICMODE_DECOMPRESS,header,0x200).unwrap();
        d.crt.msvfw.test_set_open_driver_id(h,1);d.crt.msvfw.begin_decompress(h,header,0x200).unwrap();
        let stream=d.crt.avi.open_stream(crate::avi::synthetic_iv50_movie(),0).unwrap();
        let p=&mut d as *mut NativeDispatch;
        let request=VfwFrameCall{handle:h,flags:0,input_format:header,input_data:src,input_size:3,input_size_override:true,
            movie_origin:Some(VideoReadOrigin{stream,index:2}),output_format:0x200,output_data:dst,output_size:16};
        d.memory.write_bytes(src,b"CCC").unwrap();
        assert_eq!(unsafe{frame_vfw(p,request)}.unwrap(),ICERR_OK);
        assert_eq!(d.memory.read_bytes(dst,1).unwrap(),[3]);
        assert_eq!(d.memory.read_bytes(src,3).unwrap(),b"CCC");
        assert_eq!(d.memory.read_u32(header+20).unwrap(),16);
        assert_eq!(unsafe{frame_vfw(p,request)}.unwrap(),ICERR_OK);
        assert_eq!(d.memory.read_bytes(dst,1).unwrap(),[3]);
        d.memory.write_bytes(src,b"A").unwrap();
        let backward=VfwFrameCall{input_size:1,movie_origin:Some(VideoReadOrigin{stream,index:0}),..request};
        assert_eq!(unsafe{frame_vfw(p,backward)}.unwrap(),ICERR_OK);
        assert_eq!(d.memory.read_bytes(dst,1).unwrap(),[4]);
        assert_eq!(d.crt.msvfw.movie_cursor(&backward).0,backward.movie_origin);
    }

    // No dispatcher borrow survives the guest call. Nested providers may
    // reenter, but cannot close or transition this reserved HIC.
    unsafe fn finish_vfw(p:*mut NativeDispatch,call:crate::vfw::VfwDriverCall)->Result<u32,String>{
        if !unsafe{(&*p).memory.is_executable(call.driver_proc)}{
            return Ok(crate::vfw::ICERR_UNSUPPORTED);
        }
        if unsafe{(&mut *p).crt.msvfw.start_driver_call(&call)}.is_err(){
            return Ok(crate::vfw::ICERR_NOTREADY);
        }
        let guest=crate::dispatch::GuestCall{target:call.driver_proc,arguments:call.arguments().to_vec()};
        let result=unsafe{call_guest(p,&guest)};
        let value=result.as_ref().copied().unwrap_or(crate::vfw::ICERR_UNSUPPORTED);
        {
            let state=unsafe{&mut (&mut *p).crt.msvfw};
            state.finish_driver_call(&call,value).map_err(|e|format!("VFW completion: {e:?}"))?;
            if result.is_err(){
                let module=state.hic(call.handle).ok_or("VFW handle disappeared")?.codec.module_base;
                state.quarantine_module(module);
            }
        }
        result
    }

    #[cfg(test)]
    #[test]
    fn vfw_five_arg_bridge_reserves_initialized_handle_and_preserves_signed_result(){
        use crate::vfw::*;
        let mut d=NativeDispatch::new(crate::dispatch::GuestCallRegistry::new());
        // Return lParam1 - lParam2; RET 20 validates callee cleanup.
        let target=d.memory.map_thunks(&[0x8b,0x44,0x24,0x10,0x2b,0x44,0x24,0x14,0xc2,20,0]).unwrap();
        d.crt.msvfw.register_codec(FOURCC_VIDC,FOURCC_IV50,target,0x10000000,|a|a==target).unwrap();
        let hic=d.crt.msvfw.locate(FOURCC_VIDC,FOURCC_IV50,ICMODE_DECOMPRESS,0x100,0x200).unwrap();
        let p=&mut d as *mut NativeDispatch;
        let begin=d.crt.msvfw.begin_decompress_call(hic,0x100,0x200).unwrap();
        assert_eq!(unsafe{finish_vfw(p,begin)}.unwrap(),ICERR_NOTREADY);
        assert_eq!(d.crt.msvfw.hic(hic).unwrap().state,VfwHandleState::Located);
        d.crt.msvfw.test_set_open_driver_id(hic,17);
        let begin=d.crt.msvfw.begin_decompress_call(hic,0x100,0x200).unwrap();
        for _ in 0..16 {
            assert_eq!(unsafe{finish_vfw(p,begin)}.unwrap(),(-256i32) as u32);
            assert_eq!(d.crt.msvfw.hic(hic).unwrap().state,VfwHandleState::Located);
        }
        d.crt.msvfw.start_driver_call(&begin).unwrap();
        assert!(!d.crt.msvfw.release_hic(hic));
        assert!(d.crt.msvfw.start_driver_call(&begin).is_err());
        d.crt.msvfw.finish_driver_call(&begin,ICERR_OK).unwrap();
        let end=d.crt.msvfw.end_decompress_call(hic).unwrap();
        assert_eq!(unsafe{finish_vfw(p,end)}.unwrap(),ICERR_OK);
        assert_eq!(d.crt.msvfw.hic(hic).unwrap().state,VfwHandleState::Located);
    }

    #[cfg(feature="interactive")]
    const FRONTEND_MANAGER:u32=0x004f3ca8;
    #[cfg(feature="interactive")]
    fn frontend_stack(memory:&live::LiveMemory)->Result<Vec<u32>,String>{
        let top=memory.read_u32(FRONTEND_MANAGER+0xc8)?;
        if top>=16{return Err("invalid manager stack index".into());}
        (0..=top).map(|i|memory.read_u32(FRONTEND_MANAGER+0xd8+4*i)).collect()
    }

    // Direct load follows the state-zero retail handler, excluding its dialog
    // selection/list ownership. The original loader and its second mission
    // restore remain retail-owned.
    #[cfg(feature="interactive")]
    unsafe fn maybe_frontend_load(p:*mut NativeDispatch,id:u32,frame:u32)->Result<(),String>{
        use crate::dispatch::{GuestCall,InternalProvider};
        let prepared=(||->Result<Option<_>,String>{
            let d=unsafe{&mut *p};
            let Some(request)=d.window.as_ref().and_then(|w|w.pending_load_game()) else{return Ok(None);};
            if d.crt.thread_id!=1 || d.active_teb.is_none(){return Ok(None);}
            if !d.frontend_image_verified || d.crt.main_module_base!=0x00400000{return Err("unrecognized retail image".into());}
            let is_peek=d.bindings.get(&id).and_then(|i|d.registry.registration(i))
                .is_some_and(|r|r.implementation==InternalProvider::UserPeekMessageA);
            if !is_peek || d.memory.read_u32(frame)?!=0x00442d4b ||
                d.memory.read_u32(frame+4)?!=FRONTEND_MANAGER+0x34{return Ok(None);}
            let m=&d.memory;
            // The manager pumps messages before its first queued screen is accepted.
            // -1 is the retail constructor's empty-stack sentinel, not corruption.
            if m.read_u32(FRONTEND_MANAGER+0xc8)?==u32::MAX{return Ok(None);}
            let stack=frontend_stack(m)?;
            if crate::frontend::new_game_pop_count(m.read_u32(FRONTEND_MANAGER+0xd0)?,
                m.read_u32(FRONTEND_MANAGER+0x144)?,&stack)!=Some(1){return Ok(None);}
            if !crate::frontend::save_still_available(request){return Err("save no longer available".into());}
            // No running mission, active retail load dialog, pending save path,
            // or uninitialized serialization manager may be reused.
            for addr in [0x004f3fc4,0x004f3fc8,0x004f3ea8,0x004f3ec4]{
                if m.read_u32(addr)?!=0{return Err(format!("non-idle load field {addr:08x}"));}
            }
            let serializer=m.read_u32(0x0056bf70)?;
            if serializer==0{return Ok(None);}
            m.check(serializer,0x34,false)?;
            for addr in [0x004f3ea8,0x004f3ec4,0x004edc6c] {m.check(addr,4,true)?;}
            for slot in [0x004e5d60,0x004e5d3c] {m.check(m.read_u32(slot)?,4,true)?;}
            let strdup=m.read_u32(0x004cc5e4)?;
            for target in [0x004a5c20,0x004c0050,0x00415630,0x004083c0,0x0042e170,0x00408390,
                0x00407eb0,0x00407e90,0x00407ef0,0x00407ec0,0x00407e50,0x00407e30,
                0x00407e80,0x00407e60,0x004434b0,0x00443160,strdup] {
                if !m.is_executable(target){return Err(format!("load target not executable {target:08x}"));}
            }
            for screen in stack.iter().copied().chain([0x004f3e80,0x004f3eb0]){
                let vt=m.read_u32(screen)?;
                for offset in [8u32,0xc,0x14,0x18,0x20]{
                    let target=m.read_u32(vt.checked_add(offset).ok_or("load screen vtable overflow")?)?;
                    if !m.is_executable(target){return Err("load screen vtable not executable".into());}
                }
            }
            Ok(Some((request,stack,strdup)))
        })();
        let (request,stack,strdup)=match prepared {
            Ok(Some(plan))=>plan,
            Ok(None)=>return Ok(()),
            Err(reason)=>{
                if let Some(w)=unsafe{(&mut *p).window.as_mut()}{w.finish_new_game(&format!("load preflight refused: {reason}; original menu restored"));}
                return Ok(());
            }
        };
        let bytes=request.guest_path();
        let scratch=match unsafe{(&mut *p).memory.allocate(bytes.len() as u32)}{
            Ok(addr)=>addr,
            Err(reason)=>{unsafe{(&mut *p).window.as_mut().unwrap().finish_new_game(&format!("load allocation refused: {reason}"));}return Ok(());}
        };
        if let Err(reason)=unsafe{(&mut *p).memory.write_bytes(scratch,&bytes)}{
            unsafe{(&mut *p).memory.free(scratch)}?;
            unsafe{(&mut *p).window.as_mut().unwrap().finish_new_game(&format!("load staging refused: {reason}"));}
            return Ok(());
        }
        // Consume before invoking guest code so imported providers cannot
        // reenter this transition. The loading overlay cannot cancel a mutation.
        unsafe{(&mut *p).window.as_mut().unwrap().begin_load_game();}
        let invoke=|target,abi,args:Vec<u32>|unsafe{call_guest_abi(p,&GuestCall{target,arguments:args},abi)};
        let result=(||->Result<bool,String>{
            if invoke(0x004a5c20,GuestCallAbi::Thiscall(scratch),vec![])?==0{return Ok(false);}
            if invoke(0x004c0050,GuestCallAbi::Thiscall(scratch),vec![])?==0 {
                return Err("retail save loader returned failure after entry".into());
            }
            invoke(0x00415630,GuestCallAbi::Cdecl0,vec![])?;
            // Reapply the values restored by the initial retail read, exactly
            // as the state-zero load handler does before queuing the mission.
            for (getter,transform,setter) in [
                (0x004083c0,Some(0x0042e170),0x00408390),
                (0x00407eb0,None,0x00407e90),(0x00407ef0,None,0x00407ec0),
                (0x00407e50,None,0x00407e30),(0x00407e80,None,0x00407e60)
            ]{
                let mut value=invoke(getter,GuestCallAbi::Cdecl0,vec![])?;
                if let Some(target)=transform {value=invoke(target,GuestCallAbi::Thiscall(value),vec![])?;}
                invoke(setter,GuestCallAbi::Thiscall(value),vec![])?;
            }
            let check_queue=|count:u32,event:Option<[u32;3]>|->Result<(),String>{
                let m=unsafe{&(*p).memory};
                if frontend_stack(m)?!=stack || m.read_u32(FRONTEND_MANAGER+0x144)?!=count{
                    return Err("load manager changed unexpectedly".into());
                }
                if let Some(expected)=event{
                    let tail=m.read_u32(FRONTEND_MANAGER+0x134)?;
                    let node=m.read_u32(tail.checked_sub(4).ok_or("invalid load queue tail")?)?;
                    let words=m.read_bytes(node,16)?;
                    for (word,value) in words[4..].chunks_exact(4).zip(expected){
                        if u32::from_le_bytes(word.try_into().unwrap())!=value{return Err("load event readback mismatch".into());}
                    }
                }
                Ok(())
            };
            check_queue(0,None)?;
            {
                let m=unsafe{&(*p).memory};
                if m.read_u32(0x004f3ec4)?!=0 || m.read_u32(0x004f3fc4)?!=0 || m.read_u32(0x004f3fc8)?!=0 {
                    return Err("load state changed during initial restore".into());
                }
            }
            // The retail game frees this path after its second load. Use the
            // same CRT allocator, never an address from the host scratch heap.
            let path=invoke(strdup,GuestCallAbi::Cdecl1,vec![scratch])?;
            if path==0{return Err("retail strdup failed".into());}
            {
                let m=unsafe{&mut (*p).memory};
                if m.read_bytes(path,bytes.len())?!=bytes{return Err("load path readback mismatch".into());}
                m.write_u32(0x004f3ec4,path)?;
                m.write_u32(0x004f3ea8,1)?;
            }
            invoke(0x004434b0,GuestCallAbi::Thiscall(FRONTEND_MANAGER),vec![1])?;
            check_queue(1,Some([1,0,1]))?;
            invoke(0x00443160,GuestCallAbi::Thiscall(FRONTEND_MANAGER),vec![0x004f3e80,0])?;
            check_queue(2,Some([3,0x004f3e80,0]))?;
            Ok(true)
        })();
        unsafe{(&mut *p).memory.free(scratch)}?;
        match result?{
            true=>{
                let d=unsafe{&mut *p};
                let copies=d.crt.ddraw.primary_copies;
                d.window.as_mut().unwrap().arm_load_presentation(copies);
                eprintln!("FRONTEND save loaded and campaign queued; waiting for retail game frame (primary copies={copies})");
            },
            false=>unsafe{(&mut *p).window.as_mut().unwrap().finish_new_game("retail save access refused; original menu restored")},
        }
        Ok(())
    }

    // Called only after the real manager's empty PeekMessageA return. Never
    // call retail code from a Window::pump borrow or a worker callback.
    #[cfg(feature="interactive")]
    unsafe fn maybe_frontend_launch(p:*mut NativeDispatch,id:u32,frame:u32)->Result<(),String>{
        use crate::frontend::{new_game_pop_count,NAME_MAX};
        use crate::dispatch::{GuestCall,InternalProvider};
        let prepared=(||->Result<Option<_>,String>{
            let d=unsafe{&mut *p};
            let Some(request)=d.window.as_ref().and_then(|w|w.pending_new_game()) else{return Ok(None);};
            if d.crt.thread_id!=1 || d.active_teb.is_none(){return Ok(None);}
            if !d.frontend_image_verified || d.crt.main_module_base!=0x00400000 {
                return Err("unrecognized retail image; original menus restored".into());
            }
            let is_peek=d.bindings.get(&id).and_then(|i|d.registry.registration(i))
                .is_some_and(|r|r.implementation==InternalProvider::UserPeekMessageA);
            if !is_peek || d.memory.read_u32(frame)?!=0x00442d4b ||
                d.memory.read_u32(frame+4)?!=FRONTEND_MANAGER+0x34 {return Ok(None);}
            let m=&d.memory;
            if m.read_u32(FRONTEND_MANAGER+0xd0)?!=1 || m.read_u32(FRONTEND_MANAGER+0x144)?!=0{return Ok(None);}
            let stack=frontend_stack(m)?;
            if d.frontend_seen_stack.as_ref()!=Some(&stack){
                eprintln!("FRONTEND manager idle stack={stack:08x?}");
                d.frontend_seen_stack=Some(stack.clone());
            }
            let Some(pops)=new_game_pop_count(1,0,&stack) else{return Ok(None);};
            let name=request.name_bytes();
            if name.is_empty() || name.len()>NAME_MAX || !name.iter().all(|b|b.is_ascii_graphic() || *b==b' '){
                return Err("invalid player name; original menus restored".into());
            }
            let descriptor=m.read_u32(0x004e5d4c)?;
            let buffer=m.read_u32(descriptor)?;
            let capacity=m.read_u32(descriptor.checked_add(12).ok_or("name descriptor overflow")?)?;
            if capacity<=name.len() as u32{return Err("retail name capacity too small; original menus restored".into());}
            m.check(buffer,name.len()+1,true)?;
            let difficulty=m.read_u32(0x004e5d48)?;
            m.check(difficulty,4,true)?;
            let reset=m.read_u32(0x004f3a88)?;
            if reset!=0 {
                let inner=m.read_u32(reset.checked_add(4).ok_or("reset pointer overflow")?)?;
                let marker=inner.checked_add(0xf38).ok_or("reset marker overflow")?;
                m.check(marker,4,true)?;
            }
            m.check(0x004f3e84,4,true)?;
            for target in [0x00406cf0,0x00408120,0x00407f10,0x0042ee40,0x004434b0,0x00443160]{
                if !m.is_executable(target){return Err("retail frontend target not executable".into());}
            }
            // Manager queue/acceptance invokes virtual methods on these live
            // objects. Check the slots used by the known transition first.
            for screen in stack.iter().copied().chain([0x004f3e80]){
                let vt=m.read_u32(screen)?;
                for offset in [8u32,0xc,0x14,0x18,0x20]{
                    let target=m.read_u32(vt.checked_add(offset).ok_or("screen vtable overflow")?)?;
                    if !m.is_executable(target){return Err("retail screen vtable not executable".into());}
                }
            }
            Ok(Some((request,stack,pops,buffer,difficulty)))
        })();
        let (request,stack,pops,buffer,difficulty)=match prepared{
            Ok(Some(plan))=>plan,
            Ok(None)=>return Ok(()),
            Err(reason)=>{
                if let Some(w)=unsafe{(&mut *p).window.as_mut()}{w.finish_new_game(&format!("preflight refused: {reason}"));}
                return Ok(());
            }
        };
        // Allocate only temporary input; no direct writes to retail state.
        let scratch=match unsafe{(&mut *p).memory.allocate(request.name.len() as u32)}{
            Ok(addr)=>addr,
            Err(reason)=>{
                unsafe{(&mut *p).window.as_mut().unwrap().finish_new_game(&format!("name allocation refused: {reason}")); }
                return Ok(());
            }
        };
        if let Err(reason)=unsafe{(&mut *p).memory.write_bytes(scratch,&request.name)}{
            unsafe{(&mut *p).memory.free(scratch)}?;
            unsafe{(&mut *p).window.as_mut().unwrap().finish_new_game(&format!("name staging refused: {reason}")); }
            return Ok(());
        }
        // Consume before any reentrant callback. After the first mutating call,
        // an error is fatal rather than replaying against partially changed state.
        unsafe{(&mut *p).window.as_mut().unwrap().take_new_game();}
        eprintln!("FRONTEND manager plan stack={stack:08x?} pops={pops} difficulty={}",request.difficulty.value());
        let invoke=|target,abi,args:Vec<u32>| unsafe{call_guest_abi(p,&GuestCall{target,arguments:args},abi)};
        let result=(||->Result<(),String>{
            invoke(0x00406cf0,GuestCallAbi::Cdecl0,vec![])?;
            invoke(0x00408120,GuestCallAbi::Thiscall(scratch),vec![])?;
            invoke(0x00407f10,GuestCallAbi::Thiscall(request.difficulty.value()),vec![])?;
            {
                let m=unsafe{&(*p).memory};
                let name=request.name_bytes();
                if m.read_bytes(buffer,name.len()+1)?.as_slice()!=&request.name[..name.len()+1] ||
                    m.read_u32(difficulty)?!=request.difficulty.value(){return Err("retail selection readback mismatch".into());}
                let actual = m.read_u32(difficulty)?;
                eprintln!("RETAIL_DIFFICULTY verified={} value={} stage=selection-readback", match actual { 0 => "Easy", 1 => "Normal", 2 => "Hard", _ => "Unknown" }, actual);
            }
            invoke(0x0042ee40,GuestCallAbi::Thiscall(0x004f3e80),vec![1])?;
            let check_queue=|expected:u32,event:Option<(u32,u32,u32)>|->Result<(),String>{
                let m=unsafe{&(*p).memory};
                if frontend_stack(m)?!=stack || m.read_u32(FRONTEND_MANAGER+0x144)?!=expected {
                    return Err("retail manager changed unexpectedly during event submission".into());
                }
                if let Some((kind,screen,param))=event {
                    let tail=m.read_u32(FRONTEND_MANAGER+0x134)?;
                    let node=m.read_u32(tail.checked_sub(4).ok_or("invalid manager queue tail")?)?;
                    let words=m.read_bytes(node,16)?;
                    let expected=[kind,screen,param];
                    for (word,value) in words[4..].chunks_exact(4).zip(expected){
                        if u32::from_le_bytes(word.try_into().unwrap())!=value {return Err("retail manager event readback mismatch".into());}
                    }
                }
                Ok(())
            };
            check_queue(0,None)?;
            for i in 0..pops{
                invoke(0x004434b0,GuestCallAbi::Thiscall(FRONTEND_MANAGER),vec![1])?;
                check_queue((i+1) as u32,Some((1,0,1)))?;
            }
            invoke(0x00443160,GuestCallAbi::Thiscall(FRONTEND_MANAGER),vec![0x004f3e80,0])?;
            check_queue((pops+1) as u32,Some((3,0x004f3e80,0)))?;
            Ok(())
        })();
        unsafe{(&mut *p).memory.free(scratch)}?;
        result?;
        unsafe{(&mut *p).window.as_mut().unwrap().finish_new_game("new game queued; retail briefing/loading owns transition");}
        Ok(())
    }

    #[cfg(test)]
    #[test]
    fn frontend_guest_call_abi_ecx_and_callee_cleanup(){
        let mut d=NativeDispatch::new(crate::dispatch::GuestCallRegistry::new());
        // Synthetic leaf routines: return ECX + stack args, then callee cleans.
        let zero=d.memory.map_thunks(&[0x89,0xc8,0xc3]).unwrap();
        let one=d.memory.map_thunks(&[0x89,0xc8,0x03,0x44,0x24,0x04,0xc2,0x04,0x00]).unwrap();
        let two=d.memory.map_thunks(&[0x89,0xc8,0x03,0x44,0x24,0x04,0x03,0x44,0x24,0x08,0xc2,0x08,0x00]).unwrap();
        let reset=d.memory.map_thunks(&[0xb8,7,0,0,0,0xc3]).unwrap();
        let cdecl_one=d.memory.map_thunks(&[0x8b,0x44,0x24,0x04,0xc3]).unwrap();
        let p=&mut d as *mut NativeDispatch;
        for (target,arguments,expected) in [(zero,vec![],10),(one,vec![20],30),(two,vec![20,30],60)]{
            let call=crate::dispatch::GuestCall{target,arguments};
            assert_eq!(unsafe{call_guest_abi(p,&call,GuestCallAbi::Thiscall(10))}.unwrap(),expected);
        }
        let call=crate::dispatch::GuestCall{target:reset,arguments:vec![]};
        assert_eq!(unsafe{call_guest_abi(p,&call,GuestCallAbi::Cdecl0)}.unwrap(),7);
        for value in [123,456] {
            let call=crate::dispatch::GuestCall{target:cdecl_one,arguments:vec![value]};
            assert_eq!(unsafe{call_guest_abi(p,&call,GuestCallAbi::Cdecl1)}.unwrap(),value);
        }
    }

    unsafe fn finish_window(p:*mut NativeDispatch,window:crate::dispatch::WindowCreation)->Result<u32,String>{
        let mut accepted=true;
        if let Some(hook)=&window.hook_call{
            accepted=unsafe{call_guest(p,hook)}?==0;
            if let Some(&cbt)=hook.arguments.get(2){
                unsafe{(&mut *p).memory.free(cbt)}?;
            }
        }
        let hwnd=window.hwnd;
        for message in [0x81u32,1]{
            if !accepted{break;}
            let target=unsafe{(&*p).crt.window_proc.get(&hwnd).copied().unwrap_or(0)};
            if target==0{accepted=false;break;}
            let call=crate::dispatch::GuestCall{target,arguments:vec![hwnd,message,0,window.create_struct]};
            let result=unsafe{call_guest(p,&call)}?;
            if (message==0x81 && result==0) || (message==1 && result==u32::MAX){
                accepted=false;break;
            }
        }
        // The structure remains live for the complete creation sequence.
        let d=unsafe{&mut *p};
        d.memory.free(window.create_struct)?;
        if !accepted{
            d.crt.window_proc.remove(&hwnd);
            d.crt.window_class.remove(&hwnd);
            d.crt.window_long.retain(|(candidate,_),_|*candidate!=hwnd);
            d.crt.window_menu.remove(&hwnd);
            d.crt.window_text.remove(&hwnd);
            d.crt.window_rect.remove(&hwnd);
            d.crt.window_parent.remove(&hwnd);
            d.crt.window_id.remove(&hwnd);
            d.crt.window_style.remove(&hwnd);
            d.crt.window_enabled.remove(&hwnd);
            d.crt.window_minimized.remove(&hwnd);
            d.crt.window_visible.remove(&hwnd);
            if d.crt.focused_window==hwnd{d.crt.focused_window=0;}
            if d.crt.foreground_window==hwnd{d.crt.foreground_window=0;}
        }
        Ok(if accepted{hwnd}else{0})
    }
    // x86 registration handlers are cdecl, not the stdcall window callback ABI.
    // Only a continuable exception with an unmodified context can return here.
    // ContinueExecution can modify integer/control state without a nonlocal
    // host transfer, provided the original guest ESP and segments remain
    // unchanged. All Rust frames return normally to the captured thunk.
    const SEH_RESUME_WORDS:[(usize,usize);8]=[(156,0),(160,1),(180,2),
        (164,4),(168,5),(172,6),(176,7),(192,8)];
    fn seh_word(context:&[u8],offset:usize)->u32{
        u32::from_le_bytes(context[offset..offset+4].try_into().unwrap())
    }
    fn validate_seh_resume(memory:&LiveMemory,original:&[u8],next:&[u8])->Result<(),String>{
        if original.len()!=716||next.len()!=716{return Err("invalid native resume context".into());}
        for (index,(&before,&after)) in original.iter().zip(next).enumerate(){
            if before!=after&&!(184..188).contains(&index)&&
                !SEH_RESUME_WORDS.iter().any(|&(offset,_)|(offset..offset+4).contains(&index)){
                return Err("native resume changes unsupported context state".into());
            }
        }
        // Only ordinary arithmetic status flags may be edited. In particular
        // no trap, direction, IOPL or interrupt changes across the boundary.
        if (seh_word(original,192)^seh_word(next,192))&!0x8d5!=0{
            return Err("native resume changes unsupported EFLAGS".into());
        }
        let ip=seh_word(next,184);
        if ip!=seh_word(original,184)&&!memory.is_executable(ip){
            return Err("native resume target not executable".into());
        }
        Ok(())
    }
    fn publish_seh_resume(memory:&mut LiveMemory,capture:u32,frame:u32,
        original:&[u8],next:&[u8])->Result<(),String>{
        validate_seh_resume(memory,original,next)?;
        if capture.checked_add(36)!=Some(frame)||frame.checked_add(20)!=Some(seh_word(original,196)){
            return Err("native resume thunk frame mismatch".into());
        }
        let mut bytes=memory.read_bytes(capture,40)?;
        if SEH_RESUME_WORDS.iter().any(|&(offset,index)|seh_word(&bytes,index*4)!=seh_word(original,offset))||
            seh_word(&bytes,36)!=seh_word(original,184){
            return Err("native resume saved frame changed".into());
        }
        for (offset,index) in SEH_RESUME_WORDS{
            bytes[index*4..index*4+4].copy_from_slice(&next[offset..offset+4]);
        }
        bytes[36..40].copy_from_slice(&next[184..188]);
        // POPAD ignores its saved ESP slot; preserve it exactly. The thunk's
        // RET 16 consumes the original call frame with the new return EIP.
        memory.write_bytes(capture,&bytes)
    }
    unsafe fn search_exception(p:*mut NativeDispatch,record:[u32;20],context:Vec<u8>,chain:Vec<(u32,u32)>)->Result<Vec<u8>,String>{
        if context.len()!=716||record[4]>15{return Err("invalid native exception record/context".into());}
        let (scratch,teb)={
            let d=unsafe{&mut *p};
            if d.seh_search_active{return Err("nested native SEH search unsupported".into());}
            // Use one owned allocation; failure cannot strand partial
            // scratch mappings or leave the search flag permanently set.
            let scratch=d.memory.allocate(80+716+4)?;
            (scratch,d.active_teb)
        };
        let result=(||{
            let record_ptr=scratch;
            let context_ptr=scratch+80;
            let dispatcher_ptr=context_ptr+716;
            {
                let d=unsafe{&mut *p};
                let raw:Vec<u8>=record.into_iter().flat_map(u32::to_le_bytes).collect();
                d.memory.write_bytes(record_ptr,&raw)?;
                d.memory.write_bytes(context_ptr,&context)?;
                d.seh_search_active=true;
            }
            for &(frame,handler) in &chain{
                {
                    let d=unsafe{&mut *p};
                    if !d.memory.is_executable(handler){return Err("native SEH handler is not executable".into());}
                    d.memory.write_u32(dispatcher_ptr,0)?;
                }
                let disposition=unsafe{call_seh_handler(p,handler,[record_ptr,frame,context_ptr,dispatcher_ptr])};
                // The restricted search can return only through the same
                // registration chain and TEB. Never resume a stale context.
                {
                    let d=unsafe{&*p};
                    if d.active_teb!=teb||teb.map(|t|d.seh_chain(t)).transpose()?.unwrap_or_default()!=chain{
                        return Err("native SEH handler changed registration chain".into());
                    }
                }
                eprintln!("NATIVE_SEH_DISPOSITION handler={handler:08x} frame={frame:08x} disposition={disposition}");
                match disposition{
                    0=>{
                        if record[1]&1!=0{return Err("noncontinuable exception cannot resume".into());}
                        let d=unsafe{&*p};
                        let next=d.memory.read_bytes(context_ptr,context.len())?;
                        validate_seh_resume(&d.memory,&context,&next)?;
                        return Ok(next);
                    }
                    1=>{},
                    _=>return Err("native nested/collided unwind not implemented".into()),
                }
            }
            Err("native exception unhandled".into())
        })();
        let d=unsafe{&mut *p};
        d.seh_search_active=false;
        d.memory.free(scratch)?;
        result
    }
    // Targeted x86 unwind with the caller's original stack/context preserved.
    // The registration at target remains installed; only completed frames are
    // unlinked, and nested/collided unwind or unexpected context is fail-closed.
    unsafe fn unwind_exception(p:*mut NativeDispatch,teb:u32,target:u32,record_ptr:u32,context:Vec<u8>,chain:Vec<(u32,u32)>,value:u32)->Result<u32,String>{
        if context.len()!=716{return Err("invalid native unwind context".into());}
        eprintln!("NATIVE_SEH_UNWIND target={target:08x} teb={teb:08x} eip={:08x} esp={:08x} frames={}", u32::from_le_bytes(context[184..188].try_into().unwrap()), u32::from_le_bytes(context[196..200].try_into().unwrap()), chain.len());
        let scratch={
            let d=unsafe{&mut *p};
            if d.seh_search_active||d.active_teb!=Some(teb){return Err("native unwind no longer active".into());}
            if d.seh_unwind_prefix(teb,target)?!=chain{return Err("native unwind registration snapshot changed".into());}
            d.memory.allocate(80+716+4)?
        };
        let result=(||{
            let r=if record_ptr==0{scratch}else{record_ptr};
            let c=scratch+80;
            let dc=c+716;
            {
                let d=unsafe{&mut *p};
                if record_ptr==0{
                    let mut record=[0u8;80];
                    record[..4].copy_from_slice(&0xc0000027u32.to_le_bytes()); // STATUS_UNWIND
                    record[12..16].copy_from_slice(&context[184..188]);
                    d.memory.write_bytes(r,&record)?;
                }else{
                    d.memory.read_bytes(r,80)?;
                }
                let flags=d.memory.read_u32(r+4)?;
                if flags&!1!=0||d.memory.read_u32(r+16)? > 15{return Err("unsupported unwind exception record".into());}
                d.memory.write_u32(r+4,flags|2)?; // EXCEPTION_UNWINDING
                d.memory.write_bytes(c,&context)?;
                d.seh_search_active=true;
            }
            for (i,&(frame,handler)) in chain.iter().enumerate(){
                let next=chain.get(i+1).map_or(target,|&(f,_)|f);
                {
                    let d=unsafe{&mut *p};
                    if d.memory.read_u32(teb)?!=frame||d.memory.read_u32(frame)?!=next||
                        d.memory.read_u32(frame+4)?!=handler||!d.memory.is_executable(handler){
                        return Err("SEH chain changed during unwind".into());
                    }
                    d.memory.write_u32(dc,0)?;
                }
                eprintln!("NATIVE_SEH_UNWIND_HANDLER frame={frame:08x} handler={handler:08x} next={next:08x}");
                let disposition=unsafe{call_seh_handler(p,handler,[r,frame,c,dc])};
                eprintln!("NATIVE_SEH_UNWIND_DISPOSITION frame={frame:08x} handler={handler:08x} disposition={disposition}");
                let d=unsafe{&mut *p};
                if disposition!=1||d.active_teb!=Some(teb)||d.memory.read_u32(teb)?!=frame||
                    d.memory.read_u32(frame)?!=next||d.memory.read_u32(frame+4)?!=handler||d.memory.read_bytes(c,context.len())?!=context{
                    return Err("native collided/nested or modified-context unwind unsupported".into());
                }
                d.memory.write_u32(teb,next)?;
            }
            if unsafe{(&*p).memory.read_u32(teb)?}!=target{return Err("native unwind target not reached".into());}
            Ok(value)
        })();
        let d=unsafe{&mut *p};
        d.seh_search_active=false;
        d.memory.free(scratch)?;
        result
    }
    #[cfg(test)]
    #[test]
    fn native_seh_search_releases_scratch_and_resets_state_on_all_return_paths(){
        let mut d=NativeDispatch::new(crate::dispatch::GuestCallRegistry::new());
        let teb=d.memory.allocate(4096).unwrap();
        let stack=d.memory.allocate(4096).unwrap();
        d.active_teb=Some(teb);
        d.memory.write_u32(teb,stack).unwrap();
        d.memory.write_u32(teb+4,stack+4096).unwrap();
        d.memory.write_u32(teb+8,stack).unwrap();
        // cdecl handlers record the exception scratch pointer, then return
        // ContinueExecution / ContinueSearch.
        let capture=stack+16;
        let mut handler_code=vec![0x8b,0x44,0x24,4,0xa3];
        handler_code.extend(capture.to_le_bytes());
        let mut resume_code=handler_code.clone();
        resume_code.extend([0x31,0xc0,0xc3]);
        handler_code.extend([0xb8,1,0,0,0,0xc3]);
        let resume=d.memory.map_thunks(&resume_code).unwrap();
        let search=d.memory.map_thunks(&handler_code).unwrap();
        d.memory.write_u32(stack,u32::MAX).unwrap();
        let p=&mut d as *mut NativeDispatch;
        for (handler,success) in [(resume,true),(search,false)]{
            d.memory.write_u32(stack+4,handler).unwrap();
            let chain=d.seh_chain(teb).unwrap();
            assert_eq!(unsafe{search_exception(p,[0;20],vec![0;716],chain)}.is_ok(),success);
            assert!(!d.seh_search_active);
            assert_eq!(d.memory.read_u32(teb).unwrap(),stack);
            let scratch=d.memory.read_u32(capture).unwrap();
            assert_ne!(scratch,0);
            assert!(d.memory.allocation_size(scratch).is_err());
        }
        assert!(unsafe{search_exception(p,[0;20],vec![0;4],vec![])}.is_err());
        assert!(!d.seh_search_active);
    }
    #[cfg(test)]
    #[test]
    fn native_seh_resume_publishes_only_checked_same_stack_registers(){
        let mut d=NativeDispatch::new(crate::dispatch::GuestCallRegistry::new());
        let teb=d.memory.allocate(4096).unwrap();
        let stack=d.memory.allocate(4096).unwrap();
        d.active_teb=Some(teb);
        d.memory.write_u32(teb,stack).unwrap();
        d.memory.write_u32(teb+4,stack+4096).unwrap();
        d.memory.write_u32(teb+8,stack).unwrap();
        let old_ip=d.memory.map_thunks(&[0xc3]).unwrap();
        let new_ip=d.memory.map_thunks(&[0xc3]).unwrap();
        let capture=stack+128;
        let frame=capture+36;
        let saved=[1,2,3,0x12345678,5,6,7,8,0x202];
        let original=native_exception_context(saved,old_ip,frame,0x23,0x2b).unwrap();
        let raw:Vec<u8>=saved.into_iter().chain([old_ip]).flat_map(u32::to_le_bytes).collect();
        d.memory.write_bytes(capture,&raw).unwrap();
        // A synthetic cdecl handler edits EAX, EIP and the carry flag.
        let mut code=vec![0x8b,0x44,0x24,0x0c,0xc7,0x80,0xb0,0,0,0,0x2a,0,0,0,
            0xc7,0x80,0xb8,0,0,0];
        code.extend(new_ip.to_le_bytes());
        code.extend([0x83,0x88,0xc0,0,0,0,1,0x31,0xc0,0xc3]);
        let handler=d.memory.map_thunks(&code).unwrap();
        d.memory.write_u32(stack,u32::MAX).unwrap();
        d.memory.write_u32(stack+4,handler).unwrap();
        let chain=d.seh_chain(teb).unwrap();
        let next=unsafe{search_exception(&mut d,[0;20],original.clone(),chain.clone())}.unwrap();
        assert!(!d.seh_search_active);
        for (offset,value) in [(196,stack),(188,0x99),(192,0x302),(184,stack),(0,0x10007)]{
            let mut invalid=next.clone();invalid[offset..offset+4].copy_from_slice(&value.to_le_bytes());
            assert!(publish_seh_resume(&mut d.memory,capture,frame,&original,&invalid).is_err());
            assert_eq!(d.memory.read_bytes(capture,40).unwrap(),raw);
        }
        let mut noncontinuable=[0;20];noncontinuable[1]=1;
        assert!(unsafe{search_exception(&mut d,noncontinuable,original.clone(),chain)}.is_err());
        publish_seh_resume(&mut d.memory,capture,frame,&original,&next).unwrap();
        assert_eq!(d.memory.read_u32(capture+28).unwrap(),42);
        assert_eq!(d.memory.read_u32(capture+32).unwrap(),0x203);
        assert_eq!(d.memory.read_u32(capture+36).unwrap(),new_ip);
        assert_eq!(d.memory.read_u32(capture+12).unwrap(),0x12345678);
        assert_eq!(d.memory.read_u32(teb).unwrap(),stack);
    }
    #[cfg(test)]
    #[test]
    fn native_targeted_unwind_calls_handlers_and_preserves_target(){
        let mut d=NativeDispatch::new(crate::dispatch::GuestCallRegistry::new());
        // cdecl handler returns ContinueSearch only if EXCEPTION_UNWINDING
        // is present in the live exception record.
        let handler=d.memory.map_thunks(&[0x8b,0x44,0x24,0x04,0xf7,0x40,0x04,2,0,0,0,
            0x0f,0x95,0xc0,0x0f,0xb6,0xc0,0xc3]).unwrap();
        let teb=d.memory.allocate(4096).unwrap();
        let stack=d.memory.allocate(4096).unwrap();
        d.active_teb=Some(teb);
        d.memory.write_u32(teb,stack).unwrap();
        d.memory.write_u32(teb+4,stack+4096).unwrap();
        d.memory.write_u32(teb+8,stack).unwrap();
        for (i,next) in [(0,stack+8),(8,stack+16),(16,u32::MAX)]{
            d.memory.write_u32(stack+i,next).unwrap();
            d.memory.write_u32(stack+i+4,handler).unwrap();
        }
        assert!(d.seh_unwind_prefix(teb,stack+24).is_err());
        assert!(d.seh_unwind_prefix(teb,0).is_err());
        let chain=d.seh_unwind_prefix(teb,stack+16).unwrap();
        assert_eq!(chain.len(),2);
        let record=d.memory.allocate(80).unwrap();
        d.memory.write_bytes(record,&[0;80]).unwrap();
        let p=&mut d as *mut NativeDispatch;
        assert_eq!(unsafe{unwind_exception(p,teb,stack+16,record,vec![0;716],chain,77)}.unwrap(),77);
        assert_eq!(d.memory.read_u32(teb).unwrap(),stack+16);
        assert_eq!(d.memory.read_u32(record+4).unwrap(),2);
        assert!(!d.seh_search_active);
        assert!(d.seh_unwind_prefix(teb,stack+16).unwrap().is_empty());
        // A stale snapshot must fail before modifying a caller-owned record.
        d.memory.write_u32(record+4,0).unwrap();
        assert!(unsafe{unwind_exception(p,teb,stack+16,record,vec![0;716],vec![(stack,handler)],0)}.is_err());
        assert_eq!(d.memory.read_u32(record+4).unwrap(),0);
        assert_eq!(d.memory.read_u32(teb).unwrap(),stack+16);
        assert!(!d.seh_search_active);
        // An already-reached target must not unlink its registration.
        assert_eq!(unsafe{unwind_exception(p,teb,stack+16,0,vec![0;716],Vec::new(),99)}.unwrap(),99);
        assert_eq!(d.memory.read_u32(teb).unwrap(),stack+16);
        assert!(!d.seh_search_active);
        // Invalid context must fail without changing the registration chain.
        assert!(unsafe{unwind_exception(p,teb,stack+16,0,vec![0;715],Vec::new(),0)}.is_err());
        assert_eq!(d.memory.read_u32(teb).unwrap(),stack+16);
        assert!(!d.seh_search_active);
    }
    // Stackful, single-host-thread cooperative fibers. An ordinary i386 C ABI
    // call saves the nonvolatile integer registers; the suspended guest and host
    // frames remain on that fiber's own stack. Preserve x87/SSE state as well.
    // No Rust borrow of NativeDispatch may span this transfer.
    std::arch::global_asm!(
        ".text",
        ".globl recoil_native_fiber_switch",
        ".type recoil_native_fiber_switch,@function",
        "recoil_native_fiber_switch:",
        "mov eax, [esp+4]",
        "mov edx, [esp+8]",
        "push ebp",
        "push ebx",
        "push esi",
        "push edi",
        "mov [eax+512], esp",
        "fxsave [eax]",
        "fxrstor [edx]",
        "mov esp, [edx+512]",
        "pop edi",
        "pop esi",
        "pop ebx",
        "pop ebp",
        "ret",
        ".size recoil_native_fiber_switch, .-recoil_native_fiber_switch",
    );
    unsafe extern "C" {
        fn recoil_native_fiber_switch(from:*mut NativeFiberContext,to:*const NativeFiberContext);
    }
    fn init_fiber(d:&mut NativeDispatch,id:u32)->Result<(),String>{
        if d.fibers.contains_key(&id){return Ok(());}
        let thread=d.threads[&id];
        let main=d.main_teb.ok_or("native worker requires active main TEB")?;
        let peb=d.memory.read_u32(main+0x30)?;
        let stack=d.memory.allocate(thread.stack_size)?;
        // i386 Linux has very few TLS descriptors. All fibers share the main
        // guest FS selector, rebased to their own TEB at each context switch.
        let teb=super::teb::allocate(&mut d.memory,stack,thread.stack_size)?;
        d.memory.write_u32(teb+0x30,peb)?;
        d.memory.write_u32(teb+0x20,1)?;
        d.memory.write_u32(teb+0x24,id)?;
        let top=stack+thread.stack_size;
        let mut fiber=Box::new(NativeFiber{context:NativeFiberContext::new(),stack,teb});
        // Four saved registers, return address to trampoline, and a dummy
        // return address. On entry ESP is 12 mod 16, as required by i386 SysV.
        fiber.context.esp=top-24;
        d.memory.write_bytes(top-24,&[0;24])?;
        d.memory.write_u32(top-8,worker_entry as *const () as u32)?;
        d.fibers.insert(id,fiber);
        Ok(())
    }
    fn select_thread(d:&mut NativeDispatch,id:u32)->Result<(),String>{
        let old=d.active_teb.ok_or("native scheduler requires active TEB")?;
        d.mirror_tls_from_teb(old)?;
        let base=if id==1{d.main_teb.ok_or("missing main TEB")?}
            else{d.fibers.get(&id).ok_or("missing fiber TEB")?.teb};
        let selector=d.active_selector.ok_or("native scheduler requires FS selector")?;
        super::teb::rebase(selector,base)?;
        d.active_teb=Some(base);
        d.crt.thread_id=id;
        d.crt.last_error=d.memory.read_u32(base+0x34)?;
        Ok(())
    }
    unsafe fn suspend_worker(p:*mut NativeDispatch,state:NativeThreadState)->Result<(),String>{
        let (from,to)={
            let d=unsafe{&mut *p};
            let id=d.crt.thread_id;
            if id==1 || d.main_context.is_null(){return Err("native worker has no scheduler".into());}
            if d.seh_search_active{return Err("yield during native SEH search unsupported".into());}
            d.threads.get_mut(&id).ok_or("missing native thread")?.state=state;
            if std::env::var_os("RECOIL_NATIVE_TRACE").is_some(){
                eprintln!("NATIVE_THREAD_YIELD id={id} state={state:?}");
            }
            let to=d.main_context;
            select_thread(d,1)?;
            let from=std::ptr::addr_of_mut!(d.fibers.get_mut(&id).ok_or("missing native fiber")?.context);
            (from,to)
        };
        unsafe{recoil_native_fiber_switch(from,to);}
        Ok(())
    }
    unsafe fn finish_worker(p:*mut NativeDispatch,code:u32)->!{
        let id=unsafe{(*p).crt.thread_id};
        if std::env::var_os("RECOIL_NATIVE_TRACE").is_some(){
            eprintln!("NATIVE_THREAD_EXIT id={id} code={code:#010x}");
        }
        let result=unsafe{suspend_worker(p,NativeThreadState::Finished(code))};
        eprintln!("NATIVE_THREAD_EXIT_TRANSFER_FAILED id={id} result={result:?}");
        std::process::abort()
    }
    extern "C" fn worker_entry()->!{
        ACTIVE.with(|active|{
            let p=active.get();
            if p.is_null(){std::process::abort();}
            let (entry,parameter)=unsafe{
                let d=&*p;
                let thread=d.threads[&d.crt.thread_id];
                (thread.entry,thread.parameter)
            };
            let f:extern "stdcall" fn(u32)->u32=unsafe{std::mem::transmute(entry)};
            let code=f(parameter);
            unsafe{finish_worker(p,code)}
        })
    }
    unsafe fn run_one(p:*mut NativeDispatch)->Result<bool,String>{
        let mut main=NativeFiberContext::new();
        let (id,to)={
            let d=unsafe{&mut *p};
            if d.crt.thread_id!=1 || !d.main_context.is_null(){return Err("nested native scheduler".into());}
            let now=std::time::Instant::now();
            let ready=|t:&NativeThread|match t.state{
                NativeThreadState::Ready=>true,
                NativeThreadState::Waiting(wait)=>wait.ready(d,now),
                _=>false,
            };
            // Round-robin by guest ID; sleeping/suspended workers are skipped.
            let id=d.threads.range((std::ops::Bound::Excluded(d.last_worker),std::ops::Bound::Unbounded))
                .chain(d.threads.range(..=d.last_worker)).find(|(_,t)|ready(t)).map(|(&id,_)|id);
            let Some(id)=id else{return Ok(false);};
            let first=!d.fibers.contains_key(&id);
            init_fiber(d,id)?;
            select_thread(d,id)?;
            d.last_worker=id;
            d.threads.get_mut(&id).unwrap().state=NativeThreadState::Running;
            d.main_context=std::ptr::addr_of_mut!(main);
            let to=std::ptr::addr_of!(d.fibers[&id].context);
            if std::env::var_os("RECOIL_NATIVE_TRACE").is_some(){
                if first{eprintln!("NATIVE_THREAD_START id={id} teb={:08x}",d.active_teb.unwrap());}
                else{eprintln!("NATIVE_THREAD_RESUME id={id}");}
            }
            (id,to)
        };
        unsafe{recoil_native_fiber_switch(std::ptr::addr_of_mut!(main),to);}
        let d=unsafe{&mut *p};
        d.main_context=std::ptr::null_mut();
        if d.crt.thread_id!=1{return Err("native worker returned without restoring main thread".into());}
        if matches!(d.threads[&id].state,NativeThreadState::Finished(_)){
            // Completed fiber will never be resumed. Do not unmap the active stack.
            let fiber=d.fibers.remove(&id).ok_or("missing completed native fiber")?;
            d.crt.thread_tls.retain(|&(owner,_),_|owner!=id);
            d.memory.free(fiber.teb)?;
            d.memory.free(fiber.stack)?;
        }
        Ok(true)
    }
    unsafe fn wait(p:*mut NativeDispatch,condition:NativeWait,force_slice:bool)->Result<(),String>{
        {
            let d=unsafe{&*p};
            if d.seh_search_active{return Err("wait during native SEH search unsupported".into());}
            if let NativeWait::Join(id,_)=condition{
                if id==d.crt.thread_id{return Err("native thread cannot join itself".into());}
            }
            if d.crt.thread_id!=1{
                if !force_slice && condition.ready(d,std::time::Instant::now()){return Ok(());}
                return unsafe{suspend_worker(p,NativeThreadState::Waiting(condition))};
            }
        }
        let mut force=force_slice;
        loop{
            if !force && condition.ready(unsafe{&*p},std::time::Instant::now()){return Ok(());}
            force=false;
            if unsafe{run_one(p)}?{continue;}
            let d=unsafe{&mut *p};
            if condition.ready(d,std::time::Instant::now()){return Ok(());}
            #[cfg(feature="interactive")]
            if !NativeDispatch::service_window(&mut d.window,&mut d.crt,&d.memory,&mut d.next_window_pump)?{
                std::process::exit(0);
            }
            #[cfg(feature="interactive")]
            let host_events=d.window.is_some();
            #[cfg(not(feature="interactive"))]
            let host_events=false;
            let pending=d.threads.values().any(|t|matches!(t.state,NativeThreadState::Waiting(w) if w.timer() || (host_events && matches!(w,NativeWait::Message))));
            if !(condition.timer() || pending || (host_events && matches!(condition,NativeWait::Message))){
                return Err("native scheduler deadlock: no runnable worker or pending timer/event source".into());
            }
            #[cfg(feature="d3d2-gpu-test")]
            let _idle=crate::hw_profile::NativeTimer::new(crate::hw_profile::Phase::NativeIdle);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }
    extern "C" fn callback(id:u32,frame:u32,ecx:u32)->u32{callback_impl(id,frame,ecx,None)}
    extern "C" fn exception_callback(id:u32,frame:u32,ecx:u32,saved:u32)->u32{callback_impl(id,frame,ecx,Some(saved))}
    fn callback_impl(id:u32,frame:u32,ecx:u32,capture:Option<u32>)->u32{
        let result=std::panic::catch_unwind(||ACTIVE.with(|active|{
            let p=active.replace(std::ptr::null_mut());
            if p.is_null(){return Err("inactive or reentrant native dispatcher".to_string());}
            let result=unsafe{
                let d=&mut *p;
                let saved=if let Some(ptr)=capture{
                    let bytes=d.memory.read_bytes(ptr,36)?;
                    let mut words=[0u32;9];
                    for (i,chunk) in bytes.chunks_exact(4).enumerate(){words[i]=u32::from_le_bytes(chunk.try_into().unwrap());}
                    Some(words)
                }else{None};
                #[cfg(feature="d3d2-gpu-test")]
                let _provider=crate::hw_profile::NativeTimer::new(crate::hw_profile::Phase::NativeProvider);
                #[cfg(feature="d3d2-gpu-test")]
                let started=crate::hw_profile::start();
                let result=d.invoke_boundary_captured(id,frame,ecx,saved);
                #[cfg(feature="d3d2-gpu-test")]
                crate::hw_profile::provider_done(id,started,||d.bindings.get(&id).map(|i|format!("{}!{:?}",i.module,i.symbol)).unwrap_or_else(||"unknown".into()));
                result
            };
            active.set(p);
            #[cfg(feature="interactive")]
            if matches!(&result,Ok(NativeBoundaryResult::Value(0))){
                unsafe{maybe_frontend_load(p,id,frame)}?;
                unsafe{maybe_frontend_launch(p,id,frame)}?;
            }
            match result?{
                NativeBoundaryResult::Value(value)=>Ok(value),
                #[cfg(feature="interactive")]
                NativeBoundaryResult::FramePace(value,deadline)=>{
                    unsafe{wait(p,NativeWait::Sleep(deadline),false)}?;
                    Ok(value)
                }
                NativeBoundaryResult::Calls(calls,final_eax)=>{
                    let mut value=0;
                    for call in &calls{value=unsafe{call_guest(p,call)}?;}
                    Ok(final_eax.unwrap_or(value))
                }
                NativeBoundaryResult::DialogInit(call,hwnd)=>{
                    unsafe{call_guest(p,&call)}?;
                    Ok(if unsafe{(&*p).crt.window_proc.contains_key(&hwnd)}{hwnd}else{0})
                }
                #[cfg(feature="interactive")]
                NativeBoundaryResult::Modal(call)=>unsafe{run_modal(p,call)},
                NativeBoundaryResult::Vfw(call)=>unsafe{finish_vfw(p,call)},
                NativeBoundaryResult::VfwOpen(handle)=>unsafe{open_vfw(p,handle)},
                NativeBoundaryResult::VfwClose(handle)=>unsafe{close_vfw(p,handle)},
                NativeBoundaryResult::VfwFrame(frame)=>unsafe{frame_vfw(p,frame)},
                NativeBoundaryResult::Window(window)=>unsafe{finish_window(p,window)},
                NativeBoundaryResult::Exception{record,context,chain}=>{
                    let capture=capture.ok_or("native exception lacks register capture")?;
                    let next=unsafe{search_exception(p,record,context.clone(),chain)}?;
                    publish_seh_resume(unsafe{&mut (*p).memory},capture,frame,&context,&next)?;
                    Ok(0)
                },
                NativeBoundaryResult::Unwind(pending)=>{
                    let teb=pending.validate_owner(unsafe{(&*p).active_teb})?;
                    {
                        let d=unsafe{&*p};
                        let top=d.memory.read_u32(teb.checked_add(4).ok_or("TEB overflow")?)?;
                        let low=d.memory.read_u32(teb.checked_add(8).ok_or("TEB overflow")?)?;
                        pending.validate_stack(low,top)?;
                    }
                    let PendingNativeUnwind{request,context,chain}=pending;
                    unsafe{unwind_exception(p,teb,request.target,request.record_ptr,context,chain,request.value)}
                },
                NativeBoundaryResult::Sleep(ms)=>{
                    unsafe{wait(p,NativeWait::Sleep(std::time::Instant::now()+std::time::Duration::from_millis(ms.into())),true)}?;
                    Ok(0)
                }
                NativeBoundaryResult::Join(id,ms)=>{
                    let deadline=(ms!=u32::MAX).then(||std::time::Instant::now()+std::time::Duration::from_millis(ms.into()));
                    unsafe{wait(p,NativeWait::Join(id,deadline),false)}?;
                    Ok(if matches!(unsafe{(&*p).threads[&id].state},NativeThreadState::Finished(_)){0}else{258})
                }
                NativeBoundaryResult::Acquire(ptr)=>{
                    unsafe{wait(p,NativeWait::Critical(ptr),false)}?;
                    unsafe{(&mut *p).acquire_critical(ptr)}?;
                    Ok(0)
                }
                NativeBoundaryResult::ThreadExit(code)=>unsafe{finish_worker(p,code)},
                NativeBoundaryResult::WaitMessage=>{
                    unsafe{wait(p,NativeWait::Message,false)}?;
                    Ok(1)
                },
                NativeBoundaryResult::WaitEvents(handles,all,ms)=>{
                    let deadline=(ms!=u32::MAX).then(||std::time::Instant::now()+std::time::Duration::from_millis(ms.into()));
                    loop{
                        let value=unsafe{(&mut *p).poll_events(&handles,all)}?;
                        if value!=258 || deadline.is_some_and(|end|std::time::Instant::now()>=end){break Ok(value);}
                        // The handle list is snapshotted on entry. A blocked
                        // event waiter yields rather than putting all fibers to sleep.
                        let next=std::time::Instant::now()+std::time::Duration::from_millis(2);
                        unsafe{wait(p,NativeWait::Sleep(deadline.map_or(next,|end|end.min(next))),true)}?;
                    }
                },
                NativeBoundaryResult::Exit(code)=>{
                    eprintln!("NATIVE_GAME_PROCESS_EXIT code={code}");
                    std::process::exit(code as i32);
                }
            }
        }));
        match result {
            Ok(Ok(v))=>v,
            Ok(Err(e))=>{eprintln!("NATIVE_BRIDGE_ERROR id={id} frame={frame:08x} ecx={ecx:08x} error={e}");std::process::abort()},
            Err(_)=>{eprintln!("NATIVE_BRIDGE_PANIC id={id} frame={frame:08x} ecx={ecx:08x}");std::process::abort()},
        }
    }
    pub(crate) fn address()->u32{callback as *const () as u32}
    pub(crate) fn exception_address()->u32{exception_callback as *const () as u32}
    pub(crate) unsafe fn run_with_teb(d:&mut NativeDispatch,entry:u32,stack_top:u32,teb:&super::teb::Teb)->Result<u32,String>{
        if entry==0 || stack_top%16!=0 || stack_top<4096{return Err("invalid native entry or stack".into());}
        ACTIVE.with(|active|{
            if !active.get().is_null(){return Err("native dispatcher already active".into());}
            d.active_teb=Some(teb.base);
            d.main_teb=Some(teb.base);
            d.active_selector=Some(teb.selector());
            d.memory.write_u32(teb.base+0x20,1)?;
            d.memory.write_u32(teb.base+0x24,1)?;
            active.set(d as *mut _);
            let result:u32;
            unsafe{std::arch::asm!(
                "push fs",
                "push ebx",
                "mov ebx, esp",
                "mov fs, cx",
                "mov esp, edx",
                "call eax",
                "mov esp, ebx",
                "pop ebx",
                "pop fs",
                inlateout("eax") entry=>result,
                inlateout("edx") stack_top=>_,
                inlateout("ecx") teb.selector() as u32=>_,
                clobber_abi("C"),
            );}
            active.set(std::ptr::null_mut());
            d.active_teb=None;
            d.active_selector=None;
            d.main_teb=None;
            Ok(result)
        })
    }
    // Only trusted, synchronous guest code; no other threads or reentry.
    pub(crate) unsafe fn run(d:&mut NativeDispatch,entry:u32,stack_top:u32)->Result<u32,String>{
        if entry==0 || stack_top%16!=0 || stack_top<4096{return Err("invalid native entry or stack".into());}
        ACTIVE.with(|active|{
            if !active.get().is_null(){return Err("native dispatcher already active".into());}
            active.set(d as *mut _);
            let result:u32;
            unsafe{std::arch::asm!(
                "push ebx",
                "mov ebx, esp",
                "mov esp, edx",
                "call eax",
                "mov esp, ebx",
                "pop ebx",
                inlateout("eax") entry=>result,
                inlateout("edx") stack_top=>_,
                lateout("ecx") _,
                clobber_abi("C"),
            );}
            active.set(std::ptr::null_mut());
            Ok(result)
        })
    }
}
#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_checked_iat_bridge(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let a=d.memory.allocate(4).unwrap();
    let stack=d.memory.allocate(1024*1024).unwrap();
    d.memory.write_u32(a,41).unwrap();
    let base=0x00800000u32;
    let mut image=vec![0;8192];
    image[0]=0x68;
    image[1..5].copy_from_slice(&a.to_le_bytes());
    image[5..7].copy_from_slice(&[0xff,0x15]);
    image[7..11].copy_from_slice(&(base+4096).to_le_bytes());
    image[11]=0xc3;
    d.memory.map_image(base,&image,&[5,1]).unwrap();
    let identity=ImportIdentity::new("kernel32.dll",ImportSymbol::Name("InterlockedIncrement".into()));
    d.install(1,identity,bridge::address(),base+4096).unwrap();
    assert_eq!(unsafe{bridge::run(&mut d,base,stack+1024*1024)}.unwrap(),42);
    assert_eq!(d.memory.read_u32(a).unwrap(),42);
}

#[cfg(all(target_os="linux",target_arch="x86"))]
mod teb {
    use super::*;
    #[repr(C)]
    struct UserDesc { entry:u32, base:u32, limit:u32, flags:u32 }
    unsafe extern "C" {fn syscall(number:i32,...)->i32;}
    pub(crate) struct Teb {pub base:u32, entry:u32}
    pub(super) fn allocate(memory:&mut live::LiveMemory,stack:u32,size:u32)->Result<u32,String>{
        let top=stack.checked_add(size).ok_or("stack overflow")?;
        if size==0 || memory.allocation_size(stack)?!=size{return Err("invalid TEB stack".into());}
        let base=memory.allocate_aligned(4096,4096)?;
        memory.write_u32(base,u32::MAX)?;
        memory.write_u32(base+4,top)?;
        memory.write_u32(base+8,stack)?;
        memory.write_u32(base+0x18,base)?;
        Ok(base)
    }
    pub(super) fn rebase(selector:u16,base:u32)->Result<(),String>{
        let mut desc=UserDesc{entry:u32::from(selector>>3),base,limit:4095,flags:0x41};
        if unsafe{syscall(243,&mut desc as *mut UserDesc)}!=0{return Err("native FS rebase failed".into());}
        unsafe{std::arch::asm!("mov fs, {sel:x}",sel=in(reg) u32::from(selector),options(nostack,preserves_flags));}
        Ok(())
    }
    impl Teb {
        pub(crate) fn new(memory:&mut live::LiveMemory,stack:u32,size:u32)->Result<Self,String>{
            let base=allocate(memory,stack,size)?;
            let mut desc=UserDesc{entry:u32::MAX,base,limit:4095,flags:0x41};
            if unsafe{syscall(243,&mut desc as *mut UserDesc)}!=0{
                memory.free(base)?;
                return Err("set_thread_area failed".into());
            }
            Ok(Self{base,entry:desc.entry})
        }
        pub(crate) fn attach_peb(&self,memory:&mut live::LiveMemory,image_base:u32)->Result<u32,String>{
            if image_base==0{return Err("invalid process image base".into());}
            let peb=memory.allocate_aligned(4096,4096)?;
            memory.write_u32(peb+8,image_base)?;
            memory.write_u32(self.base+0x30,peb)?;
            Ok(peb)
        }
        pub(crate) fn process_parameters(&self,memory:&mut live::LiveMemory,peb:u32,path:&str)->Result<u32,String>{
            let command=format!("\"{}\"",path);
            let params=memory.allocate_aligned(4096,4096)?;
            memory.write_u32(params,4096)?;
            memory.write_u32(params+4,0x90)?;
            memory.write_u32(params+8,1)?;
            for (offset,value) in [(0x38u32,path),(0x40u32,command.as_str())]{
                let wide:Vec<u8>=value.encode_utf16().flat_map(u16::to_le_bytes).collect();
                let length=u16::try_from(wide.len()).map_err(|_|"process string too long")?;
                let max=length.checked_add(2).ok_or("process string overflow")?;
                let buffer=memory.allocate(max as u32)?;
                memory.write_bytes(buffer,&wide)?;
                memory.write_bytes(buffer+length as u32,&[0,0])?;
                memory.write_bytes(params+offset,&length.to_le_bytes())?;
                memory.write_bytes(params+offset+2,&max.to_le_bytes())?;
                memory.write_u32(params+offset+4,buffer)?;
            }
            memory.write_u32(peb+0x10,params)?;
            Ok(params)
        }
        pub(crate) fn selector(&self)->u16{((self.entry<<3)|3) as u16}
    }
    impl Drop for Teb {
        fn drop(&mut self){
            let mut desc=UserDesc{entry:self.entry,base:0,limit:0,flags:0x28};
            if unsafe{syscall(243,&mut desc as *mut UserDesc)}!=0{std::process::abort();}
        }
    }
    #[test]
    fn native_memory_teb_environment(){
        let mut memory=live::LiveMemory::default();
        let stack=memory.allocate(65536).unwrap();
        let teb=Teb::new(&mut memory,stack,65536).unwrap();
        let selector=teb.selector();
        let self_ptr:u32;
        let exception:u32;
        unsafe{std::arch::asm!(
            "push fs",
            "mov fs, {sel:x}",
            "mov eax, fs:[0x18]",
            "mov edx, fs:[0]",
            "pop fs",
            sel=in(reg) selector as u32,
            lateout("eax") self_ptr,
            lateout("edx") exception,
        );}
        assert_eq!(self_ptr,teb.base);
        assert_eq!(exception,u32::MAX);
        assert_eq!(memory.read_u32(teb.base+4).unwrap(),stack+65536);
        assert_eq!(memory.read_u32(teb.base+8).unwrap(),stack);
        let base=teb.base;
        drop(teb);
        memory.free(base).unwrap();
    }
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_teb_peb_bridge(){
    let mut d=NativeDispatch::new(crate::dispatch::GuestCallRegistry::new());
    let stack=d.memory.allocate(1024*1024).unwrap();
    let teb=teb::Teb::new(&mut d.memory,stack,1024*1024).unwrap();
    let base=0x00900000u32;
    let peb=teb.attach_peb(&mut d.memory,base).unwrap();
    d.publish_process_heap(peb).unwrap();
    let heap=d.memory.read_u32(peb+0x18).unwrap();
    assert_eq!(d.crt.process_heap,Some(heap));
    assert!(d.crt.heaps.contains_key(&heap));
    // mov eax,fs:[30h]; mov eax,[eax+8]; ret
    let mut image=vec![0;4096];
    image[..10].copy_from_slice(&[0x64,0xa1,0x30,0,0,0,0x8b,0x40,8,0xc3]);
    d.memory.map_image(base,&image,&[5]).unwrap();
    let selector=teb.selector() as u32;
    let result:u32;
    // Trusted leaf code only: no host calls while FS is changed.
    unsafe{std::arch::asm!(
        "push fs",
        "push ebx",
        "mov ebx, esp",
        "mov fs, {sel:x}",
        "mov esp, edx",
        "call eax",
        "mov esp, ebx",
        "pop ebx",
        "pop fs",
        sel=in(reg) selector,
        inlateout("eax") base=>result,
        inlateout("edx") (stack+1024*1024)=>_,
        lateout("ecx") _,
        clobber_abi("C"),
    );}
    assert_eq!(result,base);
    assert_eq!(d.memory.read_u32(teb.base+0x30).unwrap(),peb);
    drop(teb);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_teb_provider_bridge(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let stack=d.memory.allocate(1024*1024).unwrap();
    let teb=teb::Teb::new(&mut d.memory,stack,1024*1024).unwrap();
    let base=0x00a00000u32;
    let peb=teb.attach_peb(&mut d.memory,base).unwrap();
    d.memory.write_u32(peb+0x100,41).unwrap();
    // Read PEB through FS, pass a pointer into it to InterlockedIncrement.
    let mut image=vec![0;8192];
    image[..15].copy_from_slice(&[0x64,0xa1,0x30,0,0,0,0x05,0,1,0,0,0x50,0xff,0x15,0]);
    image[14..18].copy_from_slice(&(base+4096).to_le_bytes());
    image[18]=0xc3;
    d.memory.map_image(base,&image,&[5,1]).unwrap();
    let identity=ImportIdentity::new("kernel32.dll",ImportSymbol::Name("InterlockedIncrement".into()));
    d.install(1,identity,bridge::address(),base+4096).unwrap();
    assert_eq!(unsafe{bridge::run_with_teb(&mut d,base,stack+1024*1024,&teb)}.unwrap(),42);
    assert_eq!(d.memory.read_u32(peb+0x100).unwrap(),42);
    drop(teb);
}

#[cfg(all(target_os="linux",target_arch="x86"))]
pub(crate) fn bridge_address()->u32{bridge::address()}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_provider_batch(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let a=d.memory.allocate(4).unwrap();
    let frame=d.memory.allocate(16).unwrap();
    d.memory.write_u32(frame,1).unwrap();
    d.memory.write_u32(a,41).unwrap();
    let cases=[("InterlockedDecrement",vec![a],40),("InterlockedExchange",vec![a,42],40),
        ("InterlockedCompareExchange",vec![a,43,42],42),("InterlockedExchangeAdd",vec![a,2],43),
        ("GetCurrentProcessId",vec![],1),("GetCurrentThreadId",vec![],1),
        ("GetCurrentProcess",vec![],u32::MAX),("GetCurrentThread",vec![],u32::MAX-1)];
    for (i,(name,args,expected)) in cases.into_iter().enumerate(){
        let identity=ImportIdentity::new("kernel32.dll",ImportSymbol::Name(name.into()));
        assert!(d.approved(&identity),"{name}");
        d.bind(i as u32+1,identity,1).unwrap();
        for (j,arg) in args.into_iter().enumerate(){d.memory.write_u32(frame+4+j as u32*4,arg).unwrap();}
        assert_eq!(d.invoke(i as u32+1,frame,0).unwrap(),expected,"{name}");
    }
    assert_eq!(d.memory.read_u32(a).unwrap(),45);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_last_error_teb(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let stack=d.memory.allocate(65536).unwrap();
    let teb=teb::Teb::new(&mut d.memory,stack,65536).unwrap();
    let frame=d.memory.allocate(8).unwrap();
    d.memory.write_u32(frame,1).unwrap();
    d.memory.write_u32(frame+4,123).unwrap();
    for (id,name) in [(1,"SetLastError"),(2,"GetLastError")]{
        d.bind(id,ImportIdentity::new("kernel32.dll",ImportSymbol::Name(name.into())),1).unwrap();
    }
    d.active_teb=Some(teb.base);
    d.invoke(1,frame,0).unwrap();
    assert_eq!(d.memory.read_u32(teb.base+0x34).unwrap(),123);
    d.memory.write_u32(teb.base+0x34,456).unwrap();
    assert_eq!(d.invoke(2,frame,0).unwrap(),456);
    d.active_teb=None;
    drop(teb);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_heap_provider_batch(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let frame=d.memory.allocate(20).unwrap();
    d.memory.write_u32(frame,1).unwrap();
    for (i,name) in ["HeapCreate","HeapAlloc","HeapReAlloc","HeapFree","HeapDestroy","GetVersion","GetOEMCP"].into_iter().enumerate(){
        d.bind(i as u32+1,ImportIdentity::new("kernel32.dll",ImportSymbol::Name(name.into())),1).unwrap();
    }
    fn call(d:&mut NativeDispatch,frame:u32,id:u32,args:&[u32])->u32{
        for (i,&v) in args.iter().enumerate(){d.memory.write_u32(frame+4+i as u32*4,v).unwrap();}
        d.invoke(id,frame,0).unwrap()
    }
    let heap=call(&mut d,frame,1,&[0,0,0]);
    assert_ne!(heap,0);
    let p=call(&mut d,frame,2,&[heap,8,16]);
    assert_ne!(p,0);
    assert_eq!(d.memory.read_bytes(p,16).unwrap(),vec![0;16]);
    d.memory.write_u32(p,42).unwrap();
    let q=call(&mut d,frame,3,&[heap,8,p,32]);
    assert_ne!(q,0);
    assert_eq!(d.memory.read_u32(q).unwrap(),42);
    assert_eq!(d.memory.read_bytes(q+16,16).unwrap(),vec![0;16]);
    assert_eq!(call(&mut d,frame,4,&[heap,0,q]),1);
    assert!(d.memory.read_u32(q).is_err());
    assert_eq!(call(&mut d,frame,5,&[heap]),1);
    assert_eq!(call(&mut d,frame,6,&[]),0x08930005);
    assert_eq!(call(&mut d,frame,7,&[]),437);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_startup_batch(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let stack=d.memory.allocate(65536).unwrap();
    let teb=teb::Teb::new(&mut d.memory,stack,65536).unwrap();
    d.active_teb=Some(teb.base);
    let frame=d.memory.allocate(32).unwrap();
    let cs=d.memory.allocate(24).unwrap();
    d.memory.write_u32(frame,1).unwrap();
    for (i,name) in ["TlsAlloc","TlsSetValue","TlsGetValue","TlsFree","InitializeCriticalSection","EnterCriticalSection","LeaveCriticalSection","DeleteCriticalSection","GetACP","GetStartupInfoA","GetModuleFileNameA"].into_iter().enumerate(){
        d.bind(i as u32+1,ImportIdentity::new("kernel32.dll",ImportSymbol::Name(name.into())),1).unwrap();
    }
    fn call(d:&mut NativeDispatch,f:u32,id:u32,args:&[u32])->u32{
        for (i,&v) in args.iter().enumerate(){d.memory.write_u32(f+4+i as u32*4,v).unwrap();}
        d.invoke(id,f,0).unwrap()
    }
    let index=call(&mut d,frame,1,&[]);
    assert!(index<64);
    assert_eq!(call(&mut d,frame,2,&[index,42]),1);
    assert_eq!(d.memory.read_u32(teb.base+0xe10+index*4).unwrap(),42);
    d.memory.write_u32(teb.base+0xe10+index*4,43).unwrap();
    assert_eq!(call(&mut d,frame,3,&[index]),43);
    assert_eq!(call(&mut d,frame,4,&[index]),1);
    assert_eq!(d.memory.read_u32(teb.base+0xe10+index*4).unwrap(),0);
    call(&mut d,frame,5,&[cs]);
    call(&mut d,frame,6,&[cs]);call(&mut d,frame,6,&[cs]);
    assert_eq!(d.memory.read_u32(cs+8).unwrap(),2);
    call(&mut d,frame,7,&[cs]);call(&mut d,frame,7,&[cs]);
    assert_eq!(d.memory.read_u32(cs+4).unwrap(),u32::MAX);
    call(&mut d,frame,8,&[cs]);
    assert_eq!(call(&mut d,frame,9,&[]),1252);
    let buf=d.memory.allocate(128).unwrap();
    call(&mut d,frame,10,&[buf]);
    assert_eq!(d.memory.read_u32(buf).unwrap(),68);
    d.register_image("recoil.exe","Recoil.exe",0x400000,true);
    assert_eq!(call(&mut d,frame,11,&[0,buf,128]),10);
    assert_eq!(d.memory.read_bytes(buf,11).unwrap(),b"Recoil.exe\0");
    d.active_teb=None;
    drop(teb);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_missing_import_trap(){
    let mut d=NativeDispatch::new(crate::dispatch::GuestCallRegistry::new());
    let base=0x00b00000;
    d.memory.map_image(base,&vec![0;4096],&[1]).unwrap();
    let trap=d.install_missing(base).unwrap();
    assert_eq!(d.memory.read_u32(base).unwrap(),trap);
    assert_eq!(d.memory.read_bytes(trap,2).unwrap(),vec![0x0f,0x0b]);
    assert!(d.memory.write_u32(trap,0).is_err());
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_dll_attach_abi(){
    let mut d=NativeDispatch::new(crate::dispatch::GuestCallRegistry::new());
    let base=0x00c00000u32;
    let mut image=vec![0;4096];
    // Return hModule XOR reason XOR reserved; stdcall cleanup.
    image[..15].copy_from_slice(&[0x8b,0x44,0x24,4,0x33,0x44,0x24,8,0x33,0x44,0x24,12,0xc2,12,0]);
    d.memory.map_image(base,&image,&[5]).unwrap();
    d.probe_dll_attach(0x400000,"Recoil.exe",base,base).unwrap();
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_virtual_alloc_bootstrap(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let f=d.memory.allocate(20).unwrap();
    d.memory.write_u32(f,1).unwrap();
    for (id,name) in [(1,"VirtualAlloc"),(2,"VirtualFree")]{
        d.bind(id,ImportIdentity::new("kernel32.dll",ImportSymbol::Name(name.into())),1).unwrap();
    }
    for (i,v) in [0,8192,0x3000,4].into_iter().enumerate(){d.memory.write_u32(f+4+i as u32*4,v).unwrap();}
    let p=d.invoke(1,f,0).unwrap();
    assert_ne!(p,0);
    assert_eq!(p&65535,0);
    assert_eq!(d.memory.read_u32(p).unwrap(),0);
    d.memory.write_u32(p+4096,42).unwrap();
    assert_eq!(unsafe{((p+4096) as *const u32).read()},42);
    for (i,v) in [p,0,0x8000].into_iter().enumerate(){d.memory.write_u32(f+4+i as u32*4,v).unwrap();}
    assert_eq!(d.invoke(2,f,0).unwrap(),1);
    assert!(d.memory.read_u32(p).is_err());
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_crt_stdio_batch(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    d.register_image("recoil.exe","Recoil.exe",0x400000,true);
    let f=d.memory.allocate(12).unwrap();
    d.memory.write_u32(f,1).unwrap();
    for (i,name) in ["GetStdHandle","GetFileType","GetCommandLineA","GetCommandLineW","GetEnvironmentStringsW","FreeEnvironmentStringsW","GetModuleHandleA"].into_iter().enumerate(){
        d.bind(i as u32+1,ImportIdentity::new("kernel32.dll",ImportSymbol::Name(name.into())),1).unwrap();
    }
    d.memory.write_u32(f+4,(-10i32) as u32).unwrap();
    let h=d.invoke(1,f,0).unwrap();
    assert_ne!(h,u32::MAX);
    d.memory.write_u32(f+4,h).unwrap();
    assert_eq!(d.invoke(2,f,0).unwrap(),2);
    let p=d.invoke(3,f,0).unwrap();
    assert_eq!(d.memory.read_bytes(p,13).unwrap(),b"\"Recoil.exe\"\0");
    assert_eq!(d.invoke(3,f,0).unwrap(),p);
    let w=d.invoke(4,f,0).unwrap();
    assert_eq!(d.memory.read_bytes(w,2).unwrap(),vec![34,0]);
    let e=d.invoke(5,f,0).unwrap();
    assert_eq!(d.memory.read_bytes(e,4).unwrap(),vec![0;4]);
    d.memory.write_u32(f+4,e).unwrap();
    assert_eq!(d.invoke(6,f,0).unwrap(),1);
    d.memory.write_u32(f+4,0).unwrap();
    assert_eq!(d.invoke(7,f,0).unwrap(),0x400000);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_locale_batch(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let f=d.memory.allocate(36).unwrap();
    let src=d.memory.allocate(8).unwrap();
    let dst=d.memory.allocate(20).unwrap();
    d.memory.write_u32(f,1).unwrap();
    for (i,name) in ["GetStringTypeW","GetCPInfo","GetACP","MultiByteToWideChar"].into_iter().enumerate(){
        d.bind(i as u32+1,ImportIdentity::new("kernel32.dll",ImportSymbol::Name(name.into())),1).unwrap();
    }
    d.memory.write_bytes(src,&[65,0,49,0]).unwrap();
    for (i,v) in [1,src,2,dst].into_iter().enumerate(){d.memory.write_u32(f+4+i as u32*4,v).unwrap();}
    assert_eq!(d.invoke(1,f,0).unwrap(),1);
    let flags=d.memory.read_u32(dst).unwrap();
    assert_ne!(flags&1,0);
    assert_ne!(flags&(4<<16),0);
    d.memory.write_u32(f+4,1252).unwrap();
    d.memory.write_u32(f+8,dst).unwrap();
    assert_eq!(d.invoke(2,f,0).unwrap(),1);
    assert_eq!(d.memory.read_u32(dst).unwrap(),1);
    assert_eq!(d.invoke(3,f,0).unwrap(),1252);
    d.memory.write_bytes(src,b"A\0").unwrap();
    for (i,v) in [1252,0,src,2,dst,10].into_iter().enumerate(){d.memory.write_u32(f+4+i as u32*4,v).unwrap();}
    assert_eq!(d.invoke(4,f,0).unwrap(),2);
    assert_eq!(d.memory.read_bytes(dst,4).unwrap(),vec![65,0,0,0]);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_exception_filter_registration(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let f=d.memory.allocate(8).unwrap();
    d.memory.write_u32(f,1).unwrap();
    d.bind(1,ImportIdentity::new("kernel32.dll",ImportSymbol::Name("SetUnhandledExceptionFilter".into())),1).unwrap();
    for (next,previous) in [(0x78001e8a,0),(0x78002000,0x78001e8a),(0,0x78002000)]{
        d.memory.write_u32(f+4,next).unwrap();
        assert_eq!(d.invoke(1,f,0).unwrap(),previous);
    }
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_error_mode_roundtrip(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let f=d.memory.allocate(8).unwrap();
    d.memory.write_u32(f,1).unwrap();
    d.bind(1,ImportIdentity::new("kernel32.dll",ImportSymbol::Name("SetErrorMode".into())),1).unwrap();
    for (next,previous) in [(1,0),(3,1),(0,3)]{
        d.memory.write_u32(f+4,next).unwrap();
        assert_eq!(d.invoke(1,f,0).unwrap(),previous);
        assert_eq!(d.crt.error_mode,next);
    }
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_local_fixed_batch(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let f=d.memory.allocate(16).unwrap();
    d.memory.write_u32(f,1).unwrap();
    for (i,name) in ["LocalAlloc","LocalFree","LocalLock","LocalUnlock","LocalSize","LocalReAlloc"].into_iter().enumerate(){
        d.bind(i as u32+1,ImportIdentity::new("kernel32.dll",ImportSymbol::Name(name.into())),1).unwrap();
    }
    fn call(d:&mut NativeDispatch,f:u32,id:u32,args:&[u32])->u32{
        for (i,&v) in args.iter().enumerate(){d.memory.write_u32(f+4+i as u32*4,v).unwrap();}
        d.invoke(id,f,0).unwrap()
    }
    assert_eq!(call(&mut d,f,1,&[0x80,16]),0);
    let p=call(&mut d,f,1,&[0x40,16]);
    assert_ne!(p,0);
    assert_eq!(d.memory.read_bytes(p,16).unwrap(),vec![0;16]);
    assert_eq!(call(&mut d,f,3,&[p]),p);
    assert_eq!(call(&mut d,f,4,&[p]),0);
    assert_eq!(d.crt.last_error,158);
    assert_eq!(call(&mut d,f,5,&[p]),16);
    d.memory.write_u32(p,42).unwrap();
    assert_eq!(call(&mut d,f,6,&[p,32,0x80]),0);
    assert_eq!(d.memory.read_u32(p).unwrap(),42);
    let q=call(&mut d,f,6,&[p,32,0x42]);
    assert_ne!(q,0);
    assert_eq!(d.memory.read_u32(q).unwrap(),42);
    assert_eq!(d.memory.read_bytes(q+16,16).unwrap(),vec![0;16]);
    assert_eq!(call(&mut d,f,5,&[q]),32);
    assert!(d.memory.read_u32(p).is_err());
    assert_eq!(call(&mut d,f,2,&[q]),0);
    assert!(d.memory.read_u32(q).is_err());
    assert_eq!(call(&mut d,f,2,&[0]),0);
    assert_eq!(call(&mut d,f,5,&[q]),0);
    // Unknown pointers (including the caller's own stack) are not local blocks.
    assert_eq!(call(&mut d,f,2,&[f]),f);
    assert_eq!(call(&mut d,f,5,&[f]),0);
    // Fixed resize without relocation preserves address within committed pages.
    let fixed=call(&mut d,f,1,&[0,16]);
    d.memory.write_u32(fixed+8,0xdeadbeef).unwrap();
    assert_eq!(call(&mut d,f,6,&[fixed,8,0]),fixed);
    assert_eq!(call(&mut d,f,6,&[fixed,16,0x40]),fixed);
    assert_eq!(d.memory.read_u32(fixed+8).unwrap(),0);
    assert_eq!(call(&mut d,f,6,&[fixed,8192,0]),0);
    assert_eq!(call(&mut d,f,5,&[fixed]),16);
    assert_eq!(call(&mut d,f,2,&[fixed]),0);
    // Movable local handles retain identity across unlocked reallocations.
    let h=call(&mut d,f,1,&[0x42,16]);
    let p=call(&mut d,f,3,&[h]);
    assert_ne!(h,p);
    assert_ne!(p,0);
    d.memory.write_u32(p,42).unwrap();
    assert_eq!(call(&mut d,f,3,&[h]),p);
    assert_eq!(call(&mut d,f,4,&[h]),1);
    assert_eq!(call(&mut d,f,6,&[h,32,2]),0);
    assert_eq!(call(&mut d,f,4,&[h]),0);
    assert_eq!(call(&mut d,f,6,&[h,32,0x42]),h);
    let q=call(&mut d,f,3,&[h]);
    assert_eq!(d.memory.read_u32(q).unwrap(),42);
    assert_eq!(call(&mut d,f,5,&[h]),32);
    assert_eq!(call(&mut d,f,4,&[h]),0);
    assert_eq!(call(&mut d,f,2,&[h]),0);
    assert_eq!(call(&mut d,f,3,&[h]),0);
    // MFC slot table: fixed eight-byte allocation, then relocation permitted.
    let p=call(&mut d,f,1,&[0,8]);
    assert_ne!(p,0);
    d.memory.write_u32(p,0x12345678).unwrap();
    let q=call(&mut d,f,6,&[p,64,2]);
    assert_ne!(q,0);
    assert_eq!(d.memory.read_u32(q).unwrap(),0x12345678);
    assert_eq!(call(&mut d,f,5,&[q]),64);
    assert_eq!(call(&mut d,f,2,&[q]),0);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_global_batch(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let f=d.memory.allocate(16).unwrap();
    d.memory.write_u32(f,1).unwrap();
    for (i,name) in ["GlobalAlloc","GlobalFree","GlobalLock","GlobalUnlock","GlobalSize","GlobalReAlloc","GlobalHandle"].into_iter().enumerate(){
        d.bind(i as u32+1,ImportIdentity::new("kernel32.dll",ImportSymbol::Name(name.into())),1).unwrap();
    }
    fn call(d:&mut NativeDispatch,f:u32,id:u32,args:&[u32])->u32{
        for (i,&v) in args.iter().enumerate(){d.memory.write_u32(f+4+i as u32*4,v).unwrap();}
        d.invoke(id,f,0).unwrap()
    }
    // MFC42 requests GMEM_MOVEABLE | GMEM_SHARE during process attach.
    let shared=call(&mut d,f,1,&[0x2002,0x100]);
    assert_ne!(shared,0);
    let shared_ptr=call(&mut d,f,3,&[shared]);
    assert_ne!(shared_ptr,shared);
    assert_ne!(shared_ptr,0);
    assert_eq!(call(&mut d,f,4,&[shared]),0);
    assert_eq!(call(&mut d,f,6,&[shared,0x200,0x2002]),shared);
    assert_eq!(call(&mut d,f,5,&[shared]),0x200);
    assert_eq!(call(&mut d,f,2,&[shared]),0);
    let h=call(&mut d,f,1,&[0x42,16]);
    assert_ne!(h,0);
    let p=call(&mut d,f,3,&[h]);
    assert_ne!(p,h);
    assert_eq!(call(&mut d,f,7,&[p]),h);
    assert_eq!(call(&mut d,f,7,&[0]),0);
    assert_eq!(d.crt.last_error,6);
    assert_eq!(d.memory.read_bytes(p,16).unwrap(),vec![0;16]);
    d.memory.write_u32(p,42).unwrap();
    assert_eq!(call(&mut d,f,3,&[h]),p);
    assert_eq!(call(&mut d,f,4,&[h]),1);
    assert_eq!(call(&mut d,f,6,&[h,32,0x42]),0);
    assert_eq!(call(&mut d,f,4,&[h]),0);
    assert_eq!(call(&mut d,f,6,&[h,32,0x42]),h);
    let q=call(&mut d,f,3,&[h]);
    assert_eq!(d.memory.read_u32(q).unwrap(),42);
    assert_eq!(call(&mut d,f,5,&[h]),32);
    assert_eq!(call(&mut d,f,4,&[h]),0);
    assert_eq!(call(&mut d,f,2,&[h]),0);
    assert_eq!(call(&mut d,f,3,&[h]),0);
    let fixed=call(&mut d,f,1,&[0x40,8]);
    assert_ne!(fixed,0);
    assert_eq!(call(&mut d,f,3,&[fixed]),fixed);
    assert_eq!(call(&mut d,f,7,&[fixed]),fixed);
    assert_eq!(call(&mut d,f,2,&[fixed]),0);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_seh_record_and_chain(){
    use crate::dispatch::*;
    let mut d=NativeDispatch::new(GuestCallRegistry::new());
    let stack=d.memory.allocate(4096).unwrap();
    let teb=d.memory.allocate(4096).unwrap();
    d.memory.write_u32(teb,stack).unwrap();
    d.memory.write_u32(teb+4,stack+4096).unwrap();
    d.memory.write_u32(teb+8,stack).unwrap();
    d.memory.write_u32(stack,stack+8).unwrap();
    d.memory.write_u32(stack+4,0x401000).unwrap();
    d.memory.write_u32(stack+8,u32::MAX).unwrap();
    d.memory.write_u32(stack+12,0x402000).unwrap();
    assert_eq!(d.seh_chain(teb).unwrap(),vec![(stack,0x401000),(stack+8,0x402000)]);
    d.memory.write_u32(stack+8,stack).unwrap();
    assert!(d.seh_chain(teb).is_err());
    d.memory.write_u32(stack+16,0x19930520).unwrap();
    let r=d.exception_record(0xe06d7363,1,0x403000,1,stack+16).unwrap();
    assert_eq!(&r[..6],&[0xe06d7363,1,0,0x403000,1,0x19930520]);
    assert!(d.exception_record(1,0,0,1,0).is_err());
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_cpp_metadata(){
    use crate::dispatch::*;
    let mut d=NativeDispatch::new(GuestCallRegistry::new());
    let p=d.memory.allocate(256).unwrap();
    d.memory.write_u32(p+12,p+32).unwrap();
    d.memory.write_u32(p+32,1).unwrap();
    d.memory.write_u32(p+36,p+64).unwrap();
    d.memory.write_u32(p+68,p+96).unwrap();
    d.memory.write_bytes(p+104,b".?AVCMemoryException@@\0").unwrap();
    assert_eq!(d.cpp_exception_types(p).unwrap(),vec![".?AVCMemoryException@@".to_string()]);
    d.memory.write_u32(p+32,65).unwrap();
    assert!(d.cpp_exception_types(p).is_err());
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_fs_chain_survives_dispatch(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let stack=d.memory.allocate(1024*1024).unwrap();
    let teb=teb::Teb::new(&mut d.memory,stack,1024*1024).unwrap();
    let base=0x00e90000u32;
    let mut image=vec![0;8192];
    // Push sentinel and handler, publish registration, call provider, read FS head, restore.
    let code=[0x68,0,0,0x40,0,0x6a,0xff,0x64,0x89,0x25,0,0,0,0,0xff,0x15,0,0,0,0,0x64,0xa1,0,0,0,0,0x64,0xc7,0x05,0,0,0,0,0xff,0xff,0xff,0xff,0x83,0xc4,8,0xc3];
    image[..code.len()].copy_from_slice(&code);
    image[16..20].copy_from_slice(&(base+4096).to_le_bytes());
    d.memory.map_image(base,&image,&[5,1]).unwrap();
    d.install(1,ImportIdentity::new("kernel32.dll",ImportSymbol::Name("GetCurrentProcessId".into())),bridge::address(),base+4096).unwrap();
    let head=unsafe{bridge::run_with_teb(&mut d,base,stack+1024*1024,&teb)}.unwrap();
    assert!(head>=stack && head<stack+1024*1024);
    assert_eq!(d.memory.read_u32(teb.base).unwrap(),u32::MAX);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_user32_bootstrap(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_user32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let f=d.memory.allocate(16).unwrap();
    let p=d.memory.allocate(32).unwrap();
    d.memory.write_bytes(p,b"AfxWndProc\0").unwrap();
    d.memory.write_u32(f,1).unwrap();
    for (i,name) in ["RegisterWindowMessageA","RegisterClipboardFormatA","GetSystemMetrics","LoadCursorA","LoadIconA"].into_iter().enumerate(){
        d.bind(i as u32+1,ImportIdentity::new("user32.dll",ImportSymbol::Name(name.into())),1).unwrap();
    }
    d.memory.write_u32(f+4,p).unwrap();
    let msg=d.invoke(1,f,0).unwrap();
    assert!((0xc000..=0xffff).contains(&msg));
    assert_eq!(d.invoke(1,f,0).unwrap(),msg);
    let fmt=d.invoke(2,f,0).unwrap();
    assert!((0xc000..=0xffff).contains(&fmt));
    assert_eq!(d.invoke(2,f,0).unwrap(),fmt);
    d.memory.write_u32(f+4,0).unwrap();
    assert_eq!(d.invoke(1,f,0).unwrap(),0);
    assert!(d.invoke(3,f,0).unwrap()>0);
    d.memory.write_u32(f+8,32512).unwrap();
    assert_ne!(d.invoke(4,f,0).unwrap(),0);
    assert_ne!(d.invoke(5,f,0).unwrap(),0);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_screen_dc_bootstrap(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_user32(&mut registry).unwrap();
    register_bootstrap_gdi32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let f=d.memory.allocate(24).unwrap();
    d.memory.write_u32(f,1).unwrap();
    for (i,(dll,name)) in [("user32.dll","GetDC"),("user32.dll","ReleaseDC"),("gdi32.dll","GetDeviceCaps"),("user32.dll","GetSysColor"),("user32.dll","GetSysColorBrush"),("gdi32.dll","GetSystemPaletteEntries")].into_iter().enumerate(){
        d.bind(i as u32+1,ImportIdentity::new(dll,ImportSymbol::Name(name.into())),1).unwrap();
    }
    d.memory.write_u32(f+4,0).unwrap();
    let dc=d.invoke(1,f,0).unwrap();
    assert_ne!(dc,0);
    d.memory.write_u32(f+4,dc).unwrap();
    d.memory.write_u32(f+8,12).unwrap();
    assert_eq!(d.invoke(3,f,0).unwrap(),32);
    d.memory.write_u32(f+8,14).unwrap();
    assert_eq!(d.invoke(3,f,0).unwrap(),1);
    d.memory.write_u32(f+4,0).unwrap();
    d.memory.write_u32(f+8,dc).unwrap();
    assert_eq!(d.invoke(2,f,0).unwrap(),1);
    d.memory.write_u32(f+4,dc).unwrap();
    d.memory.write_u32(f+8,12).unwrap();
    assert_eq!(d.invoke(3,f,0).unwrap(),0);
    d.memory.write_u32(f+4,5).unwrap();
    assert_eq!(d.invoke(4,f,0).unwrap(),0xffffff);
    let brush=d.invoke(5,f,0).unwrap();
    assert_ne!(brush,0);
    assert_eq!(d.invoke(5,f,0).unwrap(),brush);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_cursor_queries(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_user32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let f=d.memory.allocate(16).unwrap();
    let p=d.memory.allocate(8).unwrap();
    d.memory.write_u32(f,1).unwrap();
    for (i,name) in ["GetCursorPos","SetCursorPos","GetDesktopWindow","GetFocus","GetActiveWindow"].into_iter().enumerate(){
        d.bind(i as u32+1,ImportIdentity::new("user32.dll",ImportSymbol::Name(name.into())),1).unwrap();
    }
    d.memory.write_u32(f+4,(-12i32) as u32).unwrap();
    d.memory.write_u32(f+8,34).unwrap();
    assert_eq!(d.invoke(2,f,0).unwrap(),1);
    d.memory.write_u32(f+4,p).unwrap();
    assert_eq!(d.invoke(1,f,0).unwrap(),1);
    assert_eq!(d.memory.read_u32(p).unwrap(),(-12i32) as u32);
    assert_eq!(d.memory.read_u32(p+4).unwrap(),34);
    d.memory.write_u32(f+4,0).unwrap();
    assert_eq!(d.invoke(1,f,0).unwrap(),0);
    assert_ne!(d.invoke(3,f,0).unwrap(),0);
    assert_eq!(d.invoke(4,f,0).unwrap(),d.invoke(5,f,0).unwrap());
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_multimedia_and_gdi_bootstrap(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    register_bootstrap_gdi32(&mut registry).unwrap();
    register_bootstrap_winmm(&mut registry).unwrap();
    register_bootstrap_dsound(&mut registry).unwrap();
    register_bootstrap_ole32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    for (i,(dll,name)) in [
        ("kernel32.dll","QueryPerformanceFrequency"),
        ("kernel32.dll","QueryPerformanceCounter"),
        ("winmm.dll","timeGetTime"),
        ("winmm.dll","auxGetNumDevs"),
        ("ole32.dll","CoInitialize"),
        ("ole32.dll","CoUninitialize"),
        ("gdi32.dll","CreateCompatibleDC"),
        ("gdi32.dll","CreateCompatibleBitmap"),
        ("gdi32.dll","GetObjectA"),
        ("gdi32.dll","DeleteObject"),
        ("gdi32.dll","DeleteDC"),
    ].into_iter().enumerate(){
        d.bind(i as u32+1,ImportIdentity::new(dll,ImportSymbol::Name(name.into())),1).unwrap();
    }
    d.bind(12,ImportIdentity::new("dsound.dll",ImportSymbol::Ordinal(1)),1).unwrap();
    let f=d.memory.allocate(32).unwrap();
    let out=d.memory.allocate(24).unwrap();
    d.memory.write_u32(f,1).unwrap();
    fn call(d:&mut NativeDispatch,f:u32,id:u32,args:&[u32])->u32{
        for (i,&v) in args.iter().enumerate(){d.memory.write_u32(f+4+i as u32*4,v).unwrap();}
        d.invoke(id,f,0).unwrap()
    }
    assert_eq!(call(&mut d,f,1,&[out]),1);
    assert_eq!(d.memory.read_u32(out).unwrap(),10_000_000);
    assert_eq!(call(&mut d,f,2,&[out]),1);
    let before=u64::from_le_bytes(d.memory.read_bytes(out,8).unwrap().try_into().unwrap());
    assert_eq!(call(&mut d,f,2,&[out]),1);
    assert!(u64::from_le_bytes(d.memory.read_bytes(out,8).unwrap().try_into().unwrap())>=before);
    let ms=call(&mut d,f,3,&[]);
    assert!(call(&mut d,f,3,&[]).wrapping_sub(ms)<1000);
    assert_eq!(call(&mut d,f,4,&[]),0);
    assert_eq!(call(&mut d,f,5,&[0]),0);
    assert_eq!(call(&mut d,f,5,&[0]),1);
    assert_eq!(call(&mut d,f,6,&[]),0);
    assert_eq!(call(&mut d,f,6,&[]),0);
    let dc=call(&mut d,f,7,&[0]);
    assert_ne!(dc,0);
    let bitmap=call(&mut d,f,8,&[dc,4,2]);
    assert_ne!(bitmap,0);
    assert_eq!(call(&mut d,f,9,&[bitmap,24,out]),24);
    assert_eq!(d.memory.read_u32(out+4).unwrap(),4);
    assert_eq!(d.memory.read_u32(out+8).unwrap(),2);
    let pixels=d.memory.read_u32(out+20).unwrap();
    assert_eq!(d.memory.read_bytes(pixels,32).unwrap(),vec![0;32]);
    assert_eq!(call(&mut d,f,10,&[bitmap]),1);
    assert!(d.memory.read_u32(pixels).is_err());
    assert_eq!(call(&mut d,f,11,&[dc]),1);
    d.memory.write_u32(out,0xdeadbeef).unwrap();
    assert_eq!(call(&mut d,f,12,&[0,out,0]),0x80004005);
    assert_eq!(d.memory.read_u32(out).unwrap(),0);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_window_creation_reenters_provider(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_user32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let class=d.memory.allocate(40).unwrap();
    let name=d.memory.allocate(8).unwrap();
    d.memory.write_bytes(name,b"Native\0").unwrap();
    let def=d.bind(1,ImportIdentity::new("user32.dll",ImportSymbol::Name("DefWindowProcA".into())),bridge_address()).unwrap();
    let def=d.memory.map_thunks(&def).unwrap();
    // Forward all four WndProc arguments into a nested imported stdcall.
    let mut wndproc=vec![];
    for _ in 0..4{wndproc.extend_from_slice(&[0xff,0x74,0x24,0x10]);}
    wndproc.push(0xb8);
    wndproc.extend_from_slice(&def.to_le_bytes());
    wndproc.extend_from_slice(&[0xff,0xd0,0xc2,0x10,0]);
    let wndproc=d.memory.map_thunks(&wndproc).unwrap();
    d.memory.write_u32(class+4,wndproc).unwrap();
    d.memory.write_u32(class+36,name).unwrap();
    d.bind(2,ImportIdentity::new("user32.dll",ImportSymbol::Name("RegisterClassA".into())),bridge_address()).unwrap();
    let f=d.memory.allocate(8).unwrap();
    d.memory.write_u32(f,1).unwrap();
    d.memory.write_u32(f+4,class).unwrap();
    let atom=d.invoke(2,f,0).unwrap();
    assert_ne!(atom,0);
    let create=d.bind(3,ImportIdentity::new("user32.dll",ImportSymbol::Name("CreateWindowExA".into())),bridge_address()).unwrap();
    let create=d.memory.map_thunks(&create).unwrap();
    let mut wrapper=vec![];
    for arg in [0u32,atom,name,0,0,0,64,64,0,0,0,0].into_iter().rev(){
        wrapper.push(0x68);
        wrapper.extend_from_slice(&arg.to_le_bytes());
    }
    wrapper.push(0xb8);
    wrapper.extend_from_slice(&create.to_le_bytes());
    wrapper.extend_from_slice(&[0xff,0xd0,0xc3]);
    let entry=d.memory.map_thunks(&wrapper).unwrap();
    let stack=d.memory.allocate(1024*1024).unwrap();
    let hwnd=unsafe{bridge::run(&mut d,entry,stack+1024*1024)}.unwrap();
    assert_ne!(hwnd,0);
    assert_eq!(d.crt.window_proc.get(&hwnd),Some(&wndproc));
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_message_queue_without_synthetic_input(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_user32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    for (i,name) in ["PeekMessageA","GetMessageA","PostMessageA","TranslateMessage","PostQuitMessage"].into_iter().enumerate(){
        d.bind(i as u32+1,ImportIdentity::new("user32.dll",ImportSymbol::Name(name.into())),1).unwrap();
    }
    let hwnd=0x1234;
    d.crt.window_proc.insert(hwnd,0x401000);
    let f=d.memory.allocate(32).unwrap();
    let msg=d.memory.allocate(28).unwrap();
    d.memory.write_u32(f,1).unwrap();
    fn call(d:&mut NativeDispatch,f:u32,id:u32,args:&[u32])->u32{
        for (i,&v) in args.iter().enumerate(){d.memory.write_u32(f+4+i as u32*4,v).unwrap();}
        d.invoke(id,f,0).unwrap()
    }
    assert_eq!(call(&mut d,f,1,&[msg,0,0,0,1]),0);
    assert_eq!(call(&mut d,f,3,&[hwnd,0x100,0x41,1]),1);
    assert_eq!(call(&mut d,f,1,&[msg,hwnd,0x101,0x102,0]),0);
    assert_eq!(call(&mut d,f,1,&[msg,hwnd,0,0,0]),1);
    assert_eq!(d.crt.message_queue.len(),1);
    assert_eq!(call(&mut d,f,1,&[msg,hwnd,0,0,1]),1);
    assert_eq!(d.memory.read_u32(msg+4).unwrap(),0x100);
    assert_eq!(call(&mut d,f,4,&[msg]),1);
    assert_eq!(call(&mut d,f,2,&[msg,0,0,0]),1);
    assert_eq!(d.memory.read_u32(msg+4).unwrap(),0x102);
    assert_eq!(d.memory.read_u32(msg+8).unwrap(),0x41);
    assert_eq!(call(&mut d,f,5,&[7]),0);
    assert_eq!(call(&mut d,f,2,&[msg,hwnd,0x100,0x101]),0);
    assert_eq!(d.memory.read_u32(msg+4).unwrap(),0x12);
    assert_eq!(d.memory.read_u32(msg+8).unwrap(),7);
    assert!(d.crt.message_queue.is_empty());
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_codec_pointer_probes_check_guest_permissions_without_mutation(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    for (id,name) in [(1,"IsBadReadPtr"),(2,"IsBadWritePtr"),(3,"IsBadCodePtr")]{
        let identity=ImportIdentity::new("kernel32.dll",ImportSymbol::Name(name.into()));
        assert!(d.approved(&identity));
        d.bind(id,identity,bridge_address()).unwrap();
    }
    let stack=d.memory.allocate(32).unwrap();
    let data=d.memory.allocate(8).unwrap();
    d.memory.write_u32(data,0x12345678).unwrap();
    let code=d.memory.map_thunks(&[0xc3]).unwrap();
    let call=|d:&mut NativeDispatch,id:u32,address:u32,size:u32|{
        d.memory.write_u32(stack,1).unwrap();
        d.memory.write_u32(stack+4,address).unwrap();
        d.memory.write_u32(stack+8,size).unwrap();
        d.invoke(id,stack,0).unwrap()
    };
    assert_eq!(call(&mut d,1,data,8),0);
    assert_eq!(call(&mut d,2,data,8),0);
    assert_eq!(call(&mut d,1,data+7,2),1);
    assert_eq!(call(&mut d,1,0,0),0);
    assert_eq!(call(&mut d,2,0,1),1);
    assert_eq!(call(&mut d,1,u32::MAX,2),1);
    assert_eq!(call(&mut d,1,code,1),0);
    assert_eq!(call(&mut d,2,code,1),1);
    assert_eq!(call(&mut d,3,code,0),0);
    assert_eq!(call(&mut d,3,data,0),1);
    assert_eq!(d.memory.read_u32(data).unwrap(),0x12345678);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_com_vtables_are_executable_and_dispatch(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_ddraw(&mut registry).unwrap();
    register_bootstrap_user32(&mut registry).unwrap();
    register_bootstrap_dsound(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    d.prepare_com_thunks().unwrap();
    let audio_table=d.memory.allocate((DSOUND_METHOD_COUNT+DSBUFFER_METHOD_COUNT) as u32*4).unwrap();
    for (slot,provider) in (0..DSOUND_METHOD_COUNT).map(dsound_method_provider_address)
        .chain((0..DSBUFFER_METHOD_COUNT).map(dsbuffer_method_provider_address)).enumerate(){
        let address=audio_table+slot as u32*4;
        d.memory.write_provider_pointer(address,provider).unwrap();
        let thunk=d.memory.read_u32(address).unwrap();
        assert_ne!(thunk,provider);
        assert!(d.memory.is_executable(thunk));
    }

    d.bind(1,ImportIdentity::new("ddraw.dll",ImportSymbol::Name("DirectDrawCreate".into())),bridge_address()).unwrap();
    d.bind(2,ImportIdentity::new("dinput.dll",ImportSymbol::Name("DirectInputCreateA".into())),bridge_address()).unwrap();
    let out=d.memory.allocate(4).unwrap();
    let f=d.memory.allocate(32).unwrap();
    let stack=d.memory.allocate(1024*1024).unwrap()+1024*1024;
    d.memory.write_u32(f,1).unwrap();
    fn call(d:&mut NativeDispatch,f:u32,id:u32,args:&[u32])->u32{
        for (i,&v) in args.iter().enumerate(){d.memory.write_u32(f+4+i as u32*4,v).unwrap();}
        d.invoke(id,f,0).unwrap()
    }
    fn method(d:&mut NativeDispatch,stack:u32,object:u32,index:u32,args:&[u32])->u32{
        let table=d.memory.read_u32(object).unwrap();
        let target=d.memory.read_u32(table+4*index).unwrap();
        assert!(d.memory.is_executable(target));
        let mut code=Vec::new();
        for arg in args.iter().rev().copied().chain(std::iter::once(object)){
            code.push(0x68);
            code.extend_from_slice(&arg.to_le_bytes());
        }
        code.push(0xb8);
        code.extend_from_slice(&target.to_le_bytes());
        code.extend_from_slice(&[0xff,0xd0,0xc3]);
        let wrapper=d.memory.map_thunks(&code).unwrap();
        unsafe{bridge::run(d,wrapper,stack)}.unwrap()
    }
    assert_eq!(call(&mut d,f,1,&[0,out,0]),0);
    let draw=d.memory.read_u32(out).unwrap();
    let table=d.memory.read_u32(draw).unwrap();
    for i in 0..DDRAW_METHOD_COUNT{
        let target=d.memory.read_u32(table+i as u32*4).unwrap();
        assert_ne!(target,ddraw_method_provider_address(i));
        assert!(d.memory.is_executable(target));
    }
    assert_eq!(method(&mut d,stack,draw,1,&[]),2);
    let iid=d.memory.allocate(16).unwrap();
    d.memory.write_bytes(iid,&[0xe0,0xf3,0xa6,0xb3,0x43,0x2b,0xcf,0x11,0xa2,0xde,0,0xaa,0,0xb9,0x33,0x56]).unwrap();
    assert_eq!(method(&mut d,stack,draw,0,&[iid,out]),0);
    let draw2=d.memory.read_u32(out).unwrap();
    assert_ne!(draw2,draw);
    assert_eq!(method(&mut d,stack,draw2,2,&[]),0);
    assert_eq!(method(&mut d,stack,draw,2,&[]),1);
    assert_eq!(method(&mut d,stack,draw,2,&[]),0);
    assert!(d.memory.read_u32(draw).is_err());
    assert_eq!(call(&mut d,f,2,&[0,0x500,out,0]),0);
    let input=d.memory.read_u32(out).unwrap();
    assert_eq!(method(&mut d,stack,input,1,&[]),2);
    assert_eq!(method(&mut d,stack,input,2,&[]),1);
    assert_eq!(method(&mut d,stack,input,2,&[]),0);
    assert!(d.memory.read_u32(input).is_err());
}

#[cfg(all(test,target_os="linux",target_arch="x86",feature="d3d2-prototype"))]
#[test]
fn native_memory_d3d2_root_vtable_calls_and_retirement(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_ddraw(&mut registry).unwrap();
    register_bootstrap_user32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    d.prepare_com_thunks().unwrap();
    let kinds=[crate::d3d2::ObjectKind::Direct3D,crate::d3d2::ObjectKind::Device,
        crate::d3d2::ObjectKind::Texture,crate::d3d2::ObjectKind::Viewport,crate::d3d2::ObjectKind::Material];
    let bases=kinds.map(|kind|d.registry.target_address(&ImportIdentity::new("DDRAW.dll",ImportSymbol::Name(format!("__com_D3D2_{kind:?}_0")))).unwrap());
    let mut adapter=crate::d3d2::GuestAdapter::new(bases).unwrap();
    let out=d.memory.allocate(4).unwrap();
    assert_eq!(adapter.create_root_output(&mut d.memory,out).unwrap(),0);
    d.crt.d3d2=Some(adapter);
    let root=d.memory.read_u32(out).unwrap();
    let table=d.memory.read_u32(root).unwrap();
    for slot in 0..kinds[0].argument_counts().len(){
        let ptr=d.memory.read_u32(table+slot as u32*4).unwrap();
        assert_ne!(ptr,bases[0]+slot as u32*4);
        assert!(d.memory.is_executable(ptr));
    }
    let stack=d.memory.allocate(1024*1024).unwrap()+1024*1024;
    let mut method=|slot:u32|{
        let target=d.memory.read_u32(table+slot*4).unwrap();
        let mut code=vec![0x68];
        code.extend_from_slice(&root.to_le_bytes());
        code.push(0xb8);
        code.extend_from_slice(&target.to_le_bytes());
        code.extend_from_slice(&[0xff,0xd0,0xc3]);
        let wrapper=d.memory.map_thunks(&code).unwrap();
        unsafe{bridge::run(&mut d,wrapper,stack)}.unwrap()
    };
    assert_eq!(method(1),2);
    assert_eq!(method(2),1);
    assert_eq!(method(2),0);
    assert!(d.memory.read_u32(root).is_err());
    assert!(d.memory.read_u32(table).is_err());
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_game_entry_reuses_attach_teb(){
    use crate::dispatch::GuestCallRegistry;
    let mut d=NativeDispatch::new(GuestCallRegistry::new());
    // Synthetic DLL routine sets FS:[34h] and returns TRUE, stdcall with 3 args.
    let attach=d.memory.map_thunks(&[0x64,0xc7,0x05,0x34,0,0,0,0x78,0x56,0x34,0x12,0xb8,1,0,0,0,0xc2,12,0]).unwrap();
    let entry=d.memory.map_thunks(&[0x64,0xa1,0x34,0,0,0,0xc3]).unwrap();
    assert_eq!(d.probe_game_entry(0x400000,"C:\\Recoil.exe",&[(0x500000,attach)],entry).unwrap(),0x12345678);
    assert!(d.probe_game_entry(0x400000,"C:\\Recoil.exe",&[],0x1234).is_err());
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_reads_user_asset_through_file_provider(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let root=std::env::temp_dir().join(format!("recoil-native-assets-{}",std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("native-asset-fixture.bin"),b"native").unwrap();
    d.set_asset_root(root.clone());
    for (i,name) in ["CreateFileA","ReadFile","GetFileSize","SetFilePointer","CloseHandle"].into_iter().enumerate(){
        d.bind(i as u32+1,ImportIdentity::new("kernel32.dll",ImportSymbol::Name(name.into())),1).unwrap();
    }
    let frame=d.memory.allocate(32).unwrap();
    let path=d.memory.allocate(64).unwrap();
    let out=d.memory.allocate(16).unwrap();
    d.memory.write_u32(frame,1).unwrap();
    d.memory.write_bytes(path,b"C:\\NATIVE-ASSET-FIXTURE.BIN\0").unwrap();
    fn call(d:&mut NativeDispatch,f:u32,id:u32,args:&[u32])->u32{
        for (i,&v) in args.iter().enumerate(){d.memory.write_u32(f+4+i as u32*4,v).unwrap();}
        d.invoke(id,f,0).unwrap()
    }
    let file=call(&mut d,frame,1,&[path,0x80000000,1,0,3,0,0]);
    assert_ne!(file,u32::MAX);
    assert_eq!(call(&mut d,frame,3,&[file,0]),6);
    assert_eq!(call(&mut d,frame,4,&[file,2,0,0]),2);
    assert_eq!(call(&mut d,frame,2,&[file,out,4,out+8,0]),1);
    assert_eq!(d.memory.read_bytes(out,4).unwrap(),b"tive".to_vec());
    assert_eq!(d.memory.read_u32(out+8).unwrap(),4);
    assert_eq!(call(&mut d,frame,5,&[file]),1);
    std::fs::remove_dir_all(root).unwrap();
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_primary_frame_uses_existing_rgb565_conversion(){
    use crate::dispatch::*;
    let mut d=NativeDispatch::new(GuestCallRegistry::new());
    let pixels=d.memory.allocate(4).unwrap();
    d.memory.write_bytes(pixels,&[0,0xf8,0x1f,0]).unwrap();
    let handle=0x1234;
    d.crt.ddraw.primary=handle;
    d.crt.ddraw.surfaces.insert(handle,DdrawSurface{
        width:2,height:1,pitch:4,bpp:16,
        pixel_format:DdrawPixelFormat{flags:0x40,bit_count:16,red_mask:0xf800,green_mask:0x07e0,blue_mask:0x001f,alpha_mask:0},
        caps:0,caps2:0,pixels,locked:false,lost:false,attached:vec![],palette:0,
        src_color_key:None,dest_color_key:None,is_primary:true,dc_count:0,
    });
    let (width,height,frame)=NativeDispatch::primary_frame(&d.crt,&d.memory).unwrap().unwrap();
    assert_eq!((width,height),(2,1));
    assert_eq!(frame,vec![0,0,255,255,255,0,0,255]);
    d.crt.ddraw.surfaces.get_mut(&handle).unwrap().locked=true;
    assert!(NativeDispatch::primary_frame(&d.crt,&d.memory).unwrap().is_none());
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_provider_module_dynamic_exports_are_callable(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    d.register_provider_modules().unwrap();
    for (i,name) in ["LoadLibraryA","GetModuleHandleA","GetProcAddress","FreeLibrary"].into_iter().enumerate(){
        d.bind(i as u32+1,ImportIdentity::new("kernel32.dll",ImportSymbol::Name(name.into())),1).unwrap();
    }
    let f=d.memory.allocate(16).unwrap();
    let name=d.memory.allocate(64).unwrap();
    let symbol=d.memory.allocate(64).unwrap();
    d.memory.write_u32(f,1).unwrap();
    d.memory.write_bytes(name,b"KERNEL32\0").unwrap();
    d.memory.write_bytes(symbol,b"InterlockedIncrement\0").unwrap();
    let call=|d:&mut NativeDispatch,id:u32,args:&[u32]|{
        for (i,&v) in args.iter().enumerate(){d.memory.write_u32(f+4+i as u32*4,v).unwrap();}
        d.invoke(id,f,0).unwrap()
    };
    let module=call(&mut d,1,&[name]);
    assert_ne!(module,0);
    assert_eq!(module,call(&mut d,2,&[name]));
    let target=call(&mut d,3,&[module,symbol]);
    assert!(d.memory.is_executable(target));
    assert_eq!(target,call(&mut d,3,&[module,symbol]));
    let counter=d.memory.allocate(4).unwrap();
    d.memory.write_u32(counter,41).unwrap();
    let mut code=vec![0x68];
    code.extend_from_slice(&counter.to_le_bytes());
    code.push(0xb8);
    code.extend_from_slice(&target.to_le_bytes());
    code.extend_from_slice(&[0xff,0xd0,0xc3]);
    let entry=d.memory.map_thunks(&code).unwrap();
    let stack=d.memory.allocate(1024*1024).unwrap()+1024*1024;
    assert_eq!(unsafe{bridge::run(&mut d,entry,stack)}.unwrap(),42);
    d.memory.write_bytes(symbol,b"NotAnExport\0").unwrap();
    assert_eq!(call(&mut d,3,&[module,symbol]),0);
    assert_eq!(d.crt.last_error,127);
    assert_eq!(call(&mut d,4,&[module]),1);
    assert_eq!(call(&mut d,4,&[0]),0);
}


#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn movie_sync_clock_recovers_without_jumps_or_replaying_frames(){
    let mut state=None;
    let mut select=|controller,wall,previous,audio|MovieSync::select(&mut state,controller,wall,previous,audio);
    assert_eq!(select(1,0,u32::MAX,None),0);
    assert_eq!(select(1,5,0,None),5);
    assert_eq!(select(1,7,5,Some(6)),6);
    assert_eq!(select(1,20,6,Some(6)),6); // queued but not consumed
    assert_eq!(select(1,22,6,None),8); // no jump to wall frame 22
    assert_eq!(select(1,24,8,None),10);
    assert_eq!(select(1,25,10,Some(0)),10); // restarted playback
    assert_eq!(select(1,28,10,Some(3)),13);
    assert_eq!(select(1,29,13,Some(1)),13); // reset while still active
    assert_eq!(select(1,30,13,Some(2)),14);
    assert_eq!(select(1,31,u32::MAX,None),31); // new playback, same object
    assert_eq!(select(2,0,u32::MAX,Some(0)),0);
    assert_eq!(select(2,0,0,None),0);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn movie_audio_frame_uses_consumed_rational_clock_and_falls_back_at_pcm_end(){
    assert_eq!(NativeDispatch::movie_audio_frame(24000,44100,44100,1,30000,1001,u32::MAX),Some(14));
    assert_eq!(NativeDispatch::movie_audio_frame(24000,44100,44100,1,30000,1001,16),Some(16));
    assert_eq!(NativeDispatch::movie_audio_frame(48000,44100,44100,1,30000,1001,16),None);
    assert_eq!(NativeDispatch::movie_audio_frame(0,44100,44100,1,30,0,0),None);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_game_registry_and_event_state(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    register_bootstrap_advapi32(&mut registry).unwrap();
    register_native_game_providers(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    for (i,(dll,name)) in [
        ("advapi32.dll","RegCreateKeyExA"),("advapi32.dll","RegSetValueExA"),("advapi32.dll","RegQueryValueExA"),
        ("advapi32.dll","RegCloseKey"),("advapi32.dll","RegOpenKeyExA"),
        ("kernel32.dll","CreateEventA"),("kernel32.dll","SetEvent"),("kernel32.dll","WaitForSingleObject"),
        ("kernel32.dll","ResetEvent"),("kernel32.dll","CloseHandle"),("kernel32.dll","WaitForMultipleObjects"),
    ].into_iter().enumerate(){
        d.bind(i as u32+1,ImportIdentity::new(dll,ImportSymbol::Name(name.into())),1).unwrap();
    }
    let f=d.memory.allocate(48).unwrap();
    let key=d.memory.allocate(32).unwrap();
    let value=d.memory.allocate(32).unwrap();
    let out=d.memory.allocate(32).unwrap();
    d.memory.write_u32(f,1).unwrap();
    d.memory.write_bytes(key,b"Software\\Fixture\0").unwrap();
    d.memory.write_bytes(value,b"Mode\0").unwrap();
    let call=|d:&mut NativeDispatch,id:u32,args:&[u32]|{
        for (i,&v) in args.iter().enumerate(){d.memory.write_u32(f+4+i as u32*4,v).unwrap();}
        d.invoke(id,f,0).unwrap()
    };
    assert_eq!(call(&mut d,1,&[0x80000001,key,0,0,0,0,0,out,out+4]),0);
    assert_eq!(d.memory.read_u32(out+4).unwrap(),1);
    let h=d.memory.read_u32(out).unwrap();
    d.memory.write_u32(out+8,42).unwrap();
    assert_eq!(call(&mut d,2,&[h,value,0,4,out+8,4]),0);
    d.memory.write_u32(out+12,2).unwrap();
    assert_eq!(call(&mut d,3,&[h,value,0,out+4,out+16,out+12]),234);
    assert_eq!(d.memory.read_u32(out+12).unwrap(),4);
    assert_eq!(call(&mut d,3,&[h,value,0,out+4,out+16,out+12]),0);
    assert_eq!(d.memory.read_u32(out+16).unwrap(),42);
    assert_eq!(call(&mut d,4,&[h]),0);
    assert_eq!(call(&mut d,5,&[0x80000001,key,0,0,out]),0);
    assert_ne!(d.memory.read_u32(out).unwrap(),h);
    let auto=call(&mut d,6,&[0,0,0,0]);
    let manual=call(&mut d,6,&[0,1,1,0]);
    assert_ne!(auto,0);
    assert_eq!(call(&mut d,8,&[auto,0]),258);
    assert_eq!(call(&mut d,7,&[auto]),1);
    d.memory.write_u32(out,auto).unwrap();
    d.memory.write_u32(out+4,manual).unwrap();
    assert_eq!(call(&mut d,11,&[2,out,1,0]),0);
    assert_eq!(call(&mut d,8,&[auto,0]),258);
    assert_eq!(call(&mut d,8,&[manual,0]),0);
    assert_eq!(call(&mut d,9,&[manual]),1);
    assert_eq!(call(&mut d,8,&[manual,0]),258);
    assert_eq!(call(&mut d,10,&[auto]),1);
    assert_eq!(call(&mut d,8,&[auto,0]),u32::MAX);
}


#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_codec_registry_legacy_default_values_and_delete(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_advapi32(&mut registry).unwrap();
    register_native_game_providers(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    for (i,name) in ["RegCreateKeyA","RegOpenKeyA","RegSetValueA","RegQueryValueA","RegEnumKeyExA","RegDeleteValueA","RegDeleteKeyA","RegCloseKey"].into_iter().enumerate(){
        d.bind(i as u32+1,ImportIdentity::new("advapi32.dll",ImportSymbol::Name(name.into())),1).unwrap();
    }
    let f=d.memory.allocate(48).unwrap();let key=d.memory.allocate(32).unwrap();
    let child=d.memory.allocate(32).unwrap();let value=d.memory.allocate(32).unwrap();let out=d.memory.allocate(64).unwrap();
    d.memory.write_u32(f,1).unwrap();d.memory.write_bytes(key,b"CodecFixture\0").unwrap();
    d.memory.write_bytes(child,b"Settings\0").unwrap();d.memory.write_bytes(value,b"profile\0").unwrap();
    let call=|d:&mut NativeDispatch,id:u32,args:&[u32]|{
        for (i,&v) in args.iter().enumerate(){d.memory.write_u32(f+4+i as u32*4,v).unwrap();}
        d.invoke(id,f,0).unwrap()
    };
    assert_eq!(call(&mut d,1,&[0x80000001,key,out]),0);
    let parent=d.memory.read_u32(out).unwrap();
    assert_eq!(call(&mut d,3,&[parent,child,1,value,0]),0);
    assert_eq!(call(&mut d,2,&[parent,child,out]),0);
    let handle=d.memory.read_u32(out).unwrap();
    d.memory.write_u32(out+4,2).unwrap();
    assert_eq!(call(&mut d,4,&[handle,0,out+16,out+4]),234);
    assert_eq!(d.memory.read_u32(out+4).unwrap(),8);
    assert_eq!(call(&mut d,4,&[handle,0,out+16,out+4]),0);
    assert_eq!(d.memory.read_bytes(out+16,8).unwrap(),b"profile\0");
    d.memory.write_u32(out+4,32).unwrap();
    assert_eq!(call(&mut d,5,&[parent,0,out+16,out+4,0,0,0,0]),0);
    assert_eq!(d.memory.read_bytes(out+16,9).unwrap(),b"settings\0");
    assert_eq!(call(&mut d,5,&[parent,1,out+16,out+4,0,0,0,0]),259);
    assert_eq!(call(&mut d,7,&[0x80000001,key]),5);
    assert_eq!(call(&mut d,6,&[handle,0]),0);
    assert_eq!(call(&mut d,7,&[parent,child]),0);
    assert_eq!(call(&mut d,2,&[parent,child,out]),2);
    assert_eq!(call(&mut d,4,&[handle,0,out+16,out+4]),6);
    assert_eq!(call(&mut d,7,&[0x80000001,key]),0);
}


#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_codec_mapping_and_semaphore_lifetime(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();register_bootstrap_kernel32(&mut registry).unwrap();
    register_native_game_providers(&mut registry).unwrap();let mut d=NativeDispatch::new(registry);
    for (i,name) in ["CreateFileMappingA","OpenFileMappingA","MapViewOfFile","UnmapViewOfFile","CloseHandle","CreateSemaphoreA","ReleaseSemaphore","WaitForSingleObject","WaitForMultipleObjects"].into_iter().enumerate(){
        d.bind(i as u32+1,ImportIdentity::new("kernel32.dll",ImportSymbol::Name(name.into())),1).unwrap();
    }
    let f=d.memory.allocate(48).unwrap();let name=d.memory.allocate(64).unwrap();
    let sem=d.memory.allocate(64).unwrap();let out=d.memory.allocate(16).unwrap();
    d.memory.write_u32(f,1).unwrap();d.memory.write_bytes(name,b"CodecShared\0").unwrap();d.memory.write_bytes(sem,b"CodecGuard\0").unwrap();
    let call=|d:&mut NativeDispatch,id:u32,args:&[u32]|{
        for (i,&v) in args.iter().enumerate(){d.memory.write_u32(f+4+i as u32*4,v).unwrap();}
        d.invoke(id,f,0).unwrap()
    };
    assert_eq!(call(&mut d,2,&[2,0,name]),0);
    let h=call(&mut d,1,&[u32::MAX,0,4,0,4096,name]);assert_ne!(h,0);
    let other=call(&mut d,2,&[2,0,name]);assert_ne!(other,h);
    let p=call(&mut d,3,&[h,2,0,0,4096]);assert_ne!(p,0);assert_eq!(p&65535,0);
    assert_eq!(d.memory.read_u32(p).unwrap(),0);d.memory.write_u32(p,0x12345678).unwrap();
    assert_eq!(call(&mut d,3,&[other,2,0,0,0]),p);
    assert_eq!(call(&mut d,3,&[other,2,0,1,0]),0);
    assert_eq!(call(&mut d,5,&[h]),1);assert_eq!(call(&mut d,5,&[other]),1);
    assert_eq!(call(&mut d,4,&[p]),1);assert_eq!(d.memory.read_u32(p).unwrap(),0x12345678);
    assert_eq!(call(&mut d,4,&[p]),1);assert!(d.memory.allocation_size(p).is_err());
    assert_eq!(call(&mut d,2,&[2,0,name]),0);
    let a=call(&mut d,6,&[0,1,1,sem]);let b=call(&mut d,6,&[0,0,1,sem]);assert_ne!(a,b);assert_ne!(a,0);
    assert_eq!(call(&mut d,8,&[a,0]),0);assert_eq!(call(&mut d,8,&[b,0]),258);
    assert_eq!(call(&mut d,7,&[b,1,out]),1);assert_eq!(d.memory.read_u32(out).unwrap(),0);
    assert_eq!(call(&mut d,7,&[a,1,0]),0);
    d.memory.write_u32(out,a).unwrap();d.memory.write_u32(out+4,b).unwrap();
    assert_eq!(call(&mut d,9,&[2,out,1,0]),u32::MAX);
    assert_eq!(call(&mut d,5,&[a]),1);assert_eq!(call(&mut d,8,&[b,0]),0);
    assert_eq!(call(&mut d,5,&[b]),1);assert_eq!(call(&mut d,8,&[b,0]),u32::MAX);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_current_directory_controls_game_file_reads(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    register_native_game_providers(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    let root=std::env::temp_dir().join(format!("recoil-native-cwd-{}",std::process::id()));
    std::fs::create_dir_all(root.join("Data")).unwrap();
    std::fs::write(root.join("Data").join("cwd-fixture.bin"),b"ok").unwrap();
    d.set_asset_root(root.clone());
    for (i,name) in ["SetCurrentDirectoryA","GetCurrentDirectoryA","GetFullPathNameA","CreateFileA","ReadFile","CloseHandle"].into_iter().enumerate(){
        d.bind(i as u32+1,ImportIdentity::new("kernel32.dll",ImportSymbol::Name(name.into())),1).unwrap();
    }
    let f=d.memory.allocate(32).unwrap();
    let path=d.memory.allocate(64).unwrap();
    let out=d.memory.allocate(64).unwrap();
    d.memory.write_u32(f,1).unwrap();
    let call=|d:&mut NativeDispatch,id:u32,args:&[u32]|{
        for (i,&v) in args.iter().enumerate(){d.memory.write_u32(f+4+i as u32*4,v).unwrap();}
        d.invoke(id,f,0).unwrap()
    };
    d.memory.write_bytes(path,b"data\0").unwrap();
    assert_eq!(call(&mut d,1,&[path]),1);
    assert_eq!(call(&mut d,2,&[0,0]),8);
    assert_eq!(call(&mut d,2,&[64,out]),7);
    assert_eq!(d.memory.read_bytes(out,8).unwrap(),b"C:\\data\0".to_vec());
    d.memory.write_bytes(path,b"cwd-fixture.bin\0").unwrap();
    assert_eq!(call(&mut d,3,&[path,64,out,out+48]),23);
    assert_eq!(d.memory.read_u32(out+48).unwrap(),out+8);
    let file=call(&mut d,4,&[path,0x80000000,1,0,3,0,0]);
    assert_ne!(file,u32::MAX);
    assert_eq!(call(&mut d,5,&[file,out,2,out+8,0]),1);
    assert_eq!(d.memory.read_bytes(out,2).unwrap(),b"ok".to_vec());
    assert_eq!(call(&mut d,6,&[file]),1);
    d.memory.write_bytes(path,b"..\0").unwrap();
    assert_eq!(call(&mut d,1,&[path]),1);
    assert_eq!(call(&mut d,2,&[64,out]),3);
    std::fs::remove_dir_all(root).unwrap();
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_exception_integer_context_layout(){
    let saved=[1,2,3,4,5,6,7,8,0x202];
    let context=native_exception_context(saved,0x401234,0x1000,0x23,0x2b).unwrap();
    let word=|off:usize|u32::from_le_bytes(context[off..off+4].try_into().unwrap());
    assert_eq!(context.len(),716);
    assert_eq!(word(0),0x10003);
    assert_eq!((word(156),word(160),word(164),word(168),word(172),word(176),word(180)),(1,2,5,6,7,8,3));
    assert_eq!((word(184),word(188),word(192),word(196),word(200)),(0x401234,0x23,0x202,0x1014,0x2b));
    let code=emit_exception_thunk(1,2).unwrap();
    assert_eq!(&code[..2],&[0x9c,0x60]);
    assert_eq!(&code[code.len()-5..],&[0x61,0x9d,0xc2,0x10,0]);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_cooperative_worker_has_separate_teb_and_exit_code(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    register_native_game_providers(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    d.cooperative_threads=true;
    let worker=d.memory.map_thunks(&[0x64,0xa1,0x24,0,0,0,0xc2,4,0]).unwrap();
    let f=d.memory.allocate(32).unwrap();
    let out=d.memory.allocate(8).unwrap();
    d.memory.write_u32(f,1).unwrap();
    for (i,name) in ["CreateThread","ResumeThread","GetExitCodeThread"].into_iter().enumerate(){
        d.bind(i as u32+1,ImportIdentity::new("kernel32.dll",ImportSymbol::Name(name.into())),1).unwrap();
    }
    let call=|d:&mut NativeDispatch,id:u32,args:&[u32]|{
        for (i,&v) in args.iter().enumerate(){d.memory.write_u32(f+4+i as u32*4,v).unwrap();}
        d.invoke(id,f,0).unwrap()
    };
    let handle=call(&mut d,1,&[0,0,worker,0,4,out]);
    let id=d.memory.read_u32(out).unwrap();
    assert_eq!(call(&mut d,2,&[handle]),1);
    assert_eq!(call(&mut d,3,&[handle,out+4]),1);
    assert_eq!(d.memory.read_u32(out+4).unwrap(),259);
    let wait=d.bind(4,ImportIdentity::new("kernel32.dll",ImportSymbol::Name("WaitForSingleObject".into())),bridge_address()).unwrap();
    let wait=d.memory.map_thunks(&wait).unwrap();
    let mut code=vec![0x6a,0xff,0x68];code.extend_from_slice(&handle.to_le_bytes());
    code.push(0xb8);code.extend_from_slice(&wait.to_le_bytes());code.extend_from_slice(&[0xff,0xd0,0xc3]);
    let entry=d.memory.map_thunks(&code).unwrap();
    let stack=d.memory.allocate(1024*1024).unwrap();
    let teb=teb::Teb::new(&mut d.memory,stack,1024*1024).unwrap();
    teb.attach_peb(&mut d.memory,0x400000).unwrap();
    assert_eq!(unsafe{bridge::run_with_teb(&mut d,entry,stack+1024*1024,&teb)}.unwrap(),0);
    assert_eq!(call(&mut d,3,&[handle,out+4]),1);
    assert_eq!(d.memory.read_u32(out+4).unwrap(),id);
    assert_eq!(d.crt.thread_id,1);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_cooperative_sleep_resumes_workers_with_private_teb_tls_and_stack(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    fn call(code:&mut Vec<u8>,target:u32,args:&[u32]){
        for &arg in args.iter().rev(){code.push(0x68);code.extend_from_slice(&arg.to_le_bytes());}
        code.push(0xb8);code.extend_from_slice(&target.to_le_bytes());
        code.extend_from_slice(&[0xff,0xd0]);
    }
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_kernel32(&mut registry).unwrap();
    register_native_game_providers(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    d.cooperative_threads=true;
    let mut thunks=BTreeMap::new();
    for (i,name) in ["CreateThread","ResumeThread","GetExitCodeThread","Sleep","TlsAlloc",
        "TlsSetValue","TlsGetValue","SetLastError","GetLastError","ExitThread","WaitForSingleObject"].into_iter().enumerate(){
        let thunk=d.bind(i as u32+1,ImportIdentity::new("kernel32.dll",ImportSymbol::Name(name.into())),bridge_address()).unwrap();
        thunks.insert(name,d.memory.map_thunks(&thunk).unwrap());
    }
    let f=d.memory.allocate(32).unwrap();
    d.memory.write_u32(f,1).unwrap();
    let invoke=|d:&mut NativeDispatch,id:u32,args:&[u32]|{
        for (i,&v) in args.iter().enumerate(){d.memory.write_u32(f+4+i as u32*4,v).unwrap();}
        d.invoke(id,f,0).unwrap()
    };
    assert_eq!(invoke(&mut d,5,&[]),0);
    let a=d.memory.allocate(64).unwrap();
    let b=d.memory.allocate(64).unwrap();
    let stack=d.memory.allocate(1024*1024).unwrap();
    let teb=teb::Teb::new(&mut d.memory,stack,1024*1024).unwrap();
    let peb=teb.attach_peb(&mut d.memory,0x400000).unwrap();
    d.memory.write_u32(teb.base+0xe10,0xfeed).unwrap();
    d.memory.write_u32(teb.base+0x34,123).unwrap();

    // EBX is a nonvolatile parameter pointer, with a stack canary and custom
    // FPU control word. Two live workers share the one guest FS selector.
    let make_worker=|d:&mut NativeDispatch,token:u32,exit:bool,sleep_ms:u32|{
        let mut code=vec![0x53,0x8b,0x5c,0x24,0x08,0x68,0x78,0x56,0x34,0x12,
            0xc7,0x03,1,0,0,0,0x64,0xa1,0x18,0,0,0,0x89,0x43,4,
            0x64,0xa1,0x30,0,0,0,0x89,0x43,8];
        call(&mut code,thunks["TlsSetValue"],&[0,token]);
        call(&mut code,thunks["SetLastError"],&[token+1]);
        code.extend_from_slice(&[0xd9,0x6b,0x20]); // fldcw [ebx+32]
        call(&mut code,thunks["Sleep"],&[sleep_ms]);
        code.extend_from_slice(&[0x64,0xa1,0x18,0,0,0,0x89,0x43,12,
            0xd9,0x7b,0x24]); // fnstcw [ebx+36]
        call(&mut code,thunks["GetLastError"],&[]);
        code.extend_from_slice(&[0x89,0x43,16]);
        call(&mut code,thunks["TlsGetValue"],&[0]);
        code.extend_from_slice(&[0x89,0x43,20,0x58,0x89,0x43,24,0xc7,0x03,2,0,0,0]);
        if exit{
            call(&mut code,thunks["ExitThread"],&[token]);
            code.extend_from_slice(&[0x0f,0x0b]); // ExitThread must not return.
        }else{
            code.extend_from_slice(&[0x5b,0xb8]);code.extend_from_slice(&token.to_le_bytes());
            code.extend_from_slice(&[0xc2,4,0]);
        }
        d.memory.map_thunks(&code).unwrap()
    };
    d.memory.write_u32(a+32,0x077f).unwrap();
    d.memory.write_u32(b+32,0x0b7f).unwrap();
    let wa=make_worker(&mut d,41,false,0);
    let wb=make_worker(&mut d,82,true,0);
    let ha=invoke(&mut d,1,&[0,0,wa,a,4,a+28]);
    let hb=invoke(&mut d,1,&[0,0,wb,b,4,b+28]);
    let mut code=Vec::new();
    call(&mut code,thunks["Sleep"],&[0]);
    code.extend_from_slice(&[0x64,0xa1,0x18,0,0,0,0xc3]);
    let entry=d.memory.map_thunks(&code).unwrap();
    let pulse=|d:&mut NativeDispatch|{
        assert_eq!(unsafe{bridge::run_with_teb(d,entry,stack+1024*1024,&teb)}.unwrap(),teb.base);
        assert_eq!(d.crt.thread_id,1);
        assert_eq!(d.memory.read_u32(teb.base+0xe10).unwrap(),0xfeed);
        assert_eq!(d.memory.read_u32(teb.base+0x34).unwrap(),123);
    };
    pulse(&mut d); // suspended workers do not start
    assert_eq!(d.memory.read_u32(a).unwrap(),0);
    assert_eq!(invoke(&mut d,2,&[ha]),1);
    assert_eq!(invoke(&mut d,2,&[hb]),1);
    pulse(&mut d); // A starts and yields
    assert_eq!((d.memory.read_u32(a).unwrap(),d.memory.read_u32(b).unwrap()),(1,0));
    pulse(&mut d); // B starts and yields
    assert_eq!((d.memory.read_u32(a).unwrap(),d.memory.read_u32(b).unwrap()),(1,1));
    assert_ne!(d.memory.read_u32(a+4).unwrap(),d.memory.read_u32(b+4).unwrap());
    assert_eq!(invoke(&mut d,3,&[ha,a+40]),1);
    assert_eq!(d.memory.read_u32(a+40).unwrap(),259);
    pulse(&mut d); // A resumes and returns normally
    pulse(&mut d); // B resumes and explicitly exits
    for (ptr,handle,token,cw) in [(a,ha,41,0x077f),(b,hb,82,0x0b7f)]{
        assert_eq!(d.memory.read_u32(ptr).unwrap(),2);
        assert_eq!(d.memory.read_u32(ptr+4).unwrap(),d.memory.read_u32(ptr+12).unwrap());
        assert_eq!(d.memory.read_u32(ptr+8).unwrap(),peb);
        assert_eq!(d.memory.read_u32(ptr+16).unwrap(),token+1);
        assert_eq!(d.memory.read_u32(ptr+20).unwrap(),token);
        assert_eq!(d.memory.read_u32(ptr+24).unwrap(),0x12345678);
        assert_eq!(d.memory.read_u32(ptr+36).unwrap()&0xffff,cw);
        assert_eq!(invoke(&mut d,3,&[handle,ptr+40]),1);
        assert_eq!(d.memory.read_u32(ptr+40).unwrap(),token);
    }
    assert!(d.fibers.is_empty());
    assert!(d.crt.thread_tls.is_empty());

    // Reproduce the loading loop's main Sleep(100), not just Sleep(0).
    let c=d.memory.allocate(64).unwrap();
    d.memory.write_u32(c+32,0x037f).unwrap();
    let wc=make_worker(&mut d,99,false,20);
    let hc=invoke(&mut d,1,&[0,0,wc,c,0,c+28]);
    pulse(&mut d);
    assert_eq!(d.memory.read_u32(c).unwrap(),1);
    assert!(matches!(d.threads[&d.crt.thread_handles[&hc]].state,NativeThreadState::Waiting(NativeWait::Sleep(_))));
    let mut loading=Vec::new();
    call(&mut loading,thunks["Sleep"],&[100]);
    loading.push(0xc3);
    let loading=d.memory.map_thunks(&loading).unwrap();
    let before=std::time::Instant::now();
    assert_eq!(unsafe{bridge::run_with_teb(&mut d,loading,stack+1024*1024,&teb)}.unwrap(),0);
    assert!(before.elapsed()>=std::time::Duration::from_millis(100));
    assert_eq!(d.memory.read_u32(c).unwrap(),2);
    assert_eq!(invoke(&mut d,3,&[hc,c+40]),1);
    assert_eq!(d.memory.read_u32(c+40).unwrap(),99);
    assert!(d.fibers.is_empty());
}

#[cfg(all(test,target_os="linux",target_arch="x86",feature="d3d2-prototype"))]
#[test]
fn native_memory_d3d2_device_and_texture_keep_surface_alive_until_final_release(){
    use crate::dispatch::*;
    use crate::compat::ImportSymbol;
    let mut registry=GuestCallRegistry::new();
    register_bootstrap_ddraw(&mut registry).unwrap();
    register_bootstrap_user32(&mut registry).unwrap();
    let mut d=NativeDispatch::new(registry);
    d.prepare_com_thunks().unwrap();
    d.bind(1,ImportIdentity::new("ddraw.dll",ImportSymbol::Name("DirectDrawCreate".into())),bridge_address()).unwrap();
    let f=d.memory.allocate(32).unwrap();
    let out=d.memory.allocate(4).unwrap();
    d.memory.write_u32(f,1).unwrap();
    for (i,arg) in [0,out,0].into_iter().enumerate(){d.memory.write_u32(f+4+i as u32*4,arg).unwrap();}
    assert_eq!(d.invoke(1,f,0).unwrap(),0);
    let draw=d.memory.read_u32(out).unwrap();
    let stack=d.memory.allocate(1024*1024).unwrap()+1024*1024;
    fn method(d:&mut NativeDispatch,stack:u32,object:u32,slot:u32,args:&[u32])->u32{
        let table=d.memory.read_u32(object).unwrap();
        let target=d.memory.read_u32(table+slot*4).unwrap();
        assert!(d.memory.is_executable(target));
        let mut code=Vec::new();
        for arg in args.iter().rev().copied().chain(std::iter::once(object)){
            code.push(0x68);code.extend_from_slice(&arg.to_le_bytes());
        }
        code.push(0xb8);code.extend_from_slice(&target.to_le_bytes());code.extend_from_slice(&[0xff,0xd0,0xc3]);
        let wrapper=d.memory.map_thunks(&code).unwrap();
        unsafe{bridge::run(d,wrapper,stack)}.unwrap()
    }
    let desc=d.memory.allocate(108).unwrap();
    for (offset,value) in [(0,108),(4,7),(8,16),(12,16),(104,0x2040)]{
        d.memory.write_u32(desc+offset,value).unwrap();
    }
    assert_eq!(method(&mut d,stack,draw,6,&[desc,out,0]),0);
    let surface=d.memory.read_u32(out).unwrap();
    let pixels=d.crt.ddraw.surfaces[&surface].pixels;
    let surface_table=d.memory.read_u32(surface).unwrap();
    let kinds=[crate::d3d2::ObjectKind::Direct3D,crate::d3d2::ObjectKind::Device,crate::d3d2::ObjectKind::Texture,
        crate::d3d2::ObjectKind::Viewport,crate::d3d2::ObjectKind::Material];
    let bases=kinds.map(|kind|d.registry.target_address(&ImportIdentity::new("DDRAW.dll",ImportSymbol::Name(format!("__com_D3D2_{kind:?}_0")))).unwrap());
    let mut adapter=crate::d3d2::GuestAdapter::new(bases).unwrap();
    assert_eq!(adapter.root_view(&mut d.memory,draw,out).unwrap(),0);
    let root=d.memory.read_u32(out).unwrap();
    d.crt.d3d2=Some(adapter);
    let iid=d.memory.allocate(16).unwrap();
    d.memory.write_bytes(iid,&crate::d3d2::IID_HAL_DEVICE).unwrap();
    assert_eq!(method(&mut d,stack,root,8,&[iid,surface,out]),0);
    let device=d.memory.read_u32(out).unwrap();
    let mut adapter=d.crt.d3d2.take().unwrap();
    assert_eq!(adapter.texture_view(&mut d.memory,&mut d.crt,surface,out).unwrap(),0);
    let texture=d.memory.read_u32(out).unwrap();
    d.crt.d3d2=Some(adapter);
    assert_eq!(method(&mut d,stack,surface,2,&[]),0);
    assert!(d.crt.ddraw.surfaces.contains_key(&surface));
    assert!(d.memory.read_u32(pixels).is_ok());
    assert_eq!(method(&mut d,stack,device,2,&[]),0);
    assert!(d.crt.ddraw.surfaces.contains_key(&surface));
    assert_eq!(method(&mut d,stack,texture,2,&[]),0);
    assert!(!d.crt.ddraw.surfaces.contains_key(&surface));
    assert!(d.memory.read_u32(pixels).is_err());
    assert!(d.memory.read_u32(surface_table).is_err());
    assert_eq!(method(&mut d,stack,root,2,&[]),0);
    assert_eq!(method(&mut d,stack,draw,2,&[]),0);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_full_path_syntax_does_not_authorize_storage(){
    use crate::dispatch::*;
    let mut d=NativeDispatch::new(GuestCallRegistry::new());
    let path=d.memory.allocate(64).unwrap();
    let out=d.memory.allocate(64).unwrap();
    let part=d.memory.allocate(4).unwrap();
    d.memory.write_bytes(path,b"Q:\\folder\\fixture.bin\0").unwrap();
    let len=21;
    assert_eq!(d.native_directory("GetFullPathNameA",&[path,0,0,0]).unwrap(),len+1);
    assert_eq!(d.native_directory("GetFullPathNameA",&[path,64,out,part]).unwrap(),len);
    assert_eq!(d.memory.read_bytes(out,len as usize+1).unwrap(),b"Q:\\folder\\fixture.bin\0".to_vec());
    assert_eq!(d.memory.read_u32(part).unwrap(),out+10);
    assert!(d.native_path(path).unwrap().is_none());
    d.memory.write_bytes(path,b"D:\\video\\intro_01.avi\0").unwrap();
    assert_eq!(d.native_path(path).unwrap().unwrap(),b"D:\\video\\intro_01.avi".to_vec());
    d.memory.write_bytes(path,b"Q:\\folder\\fixture.bin\0").unwrap();
    assert_eq!(d.native_directory("SetCurrentDirectoryA",&[path]).unwrap(),0);
    assert_eq!(d.crt.last_error,123);
    assert_eq!(d.native_directory("GetFullPathNameA",&[0,64,out,part]).unwrap(),0);
    assert_eq!(d.crt.last_error,87);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_checked_views_and_updates_preserve_bounds(){
    use std::borrow::Cow;
    let mut memory=live::LiveMemory::default();
    let base=memory.allocate(8).unwrap();
    memory.write_bytes(base,&[1,2,3,4,5,6,7,8]).unwrap();
    assert_eq!(memory.read_u32(base+1).unwrap(),0x05040302);
    assert!(matches!(memory.read_bytes_view(base,8).unwrap(),Cow::Borrowed(_)));
    assert!(memory.read_bytes_view(base+7,2).is_err());
    memory.update_bytes(base+2,3,&mut |bytes|{bytes.copy_from_slice(&[9,10,11]);Ok(())}).unwrap();
    assert!(memory.update_bytes(base+7,2,&mut |_|panic!("invalid range reached update")).is_err());
    assert_eq!(memory.read_bytes(base,8).unwrap(),[1,2,9,10,11,6,7,8]);
    let code=memory.map_thunks(&[0xc3]).unwrap();
    assert!(memory.update_bytes(code,1,&mut |_|panic!("RX reached update")).is_err());
    assert_eq!(memory.read_bytes(code,1).unwrap(),[0xc3]);
}

#[cfg(all(test,target_os="linux",target_arch="x86"))]
#[test]
fn native_memory_copy_rows_preserves_padding_and_preflights_entire_span(){
    let mut memory=live::LiveMemory::default();
    let src=memory.allocate(12).unwrap();
    let dst=memory.allocate(16).unwrap();
    memory.write_bytes(src,&[1,2,3,99,4,5,6,99,7,8,9,99]).unwrap();
    memory.write_bytes(dst,&[0xaa;16]).unwrap();
    memory.copy_rows(src,dst,4,5,3,3).unwrap();
    let expected=[1,2,3,0xaa,0xaa,4,5,6,0xaa,0xaa,7,8,9,0xaa,0xaa,0xaa];
    assert_eq!(memory.read_bytes(dst,16).unwrap(),expected);
    assert!(memory.copy_rows(src,dst,4,5,3,4).is_err());
    assert_eq!(memory.read_bytes(dst,16).unwrap(),expected);
    assert!(memory.copy_rows(src,src+1,4,4,3,2).is_err());
    let code=memory.map_thunks(&[0xc3]).unwrap();
    assert!(memory.copy_rows(src,code,3,3,3,1).is_err());
    memory.copy_rows(src,dst,4,4,4,3).unwrap();
    assert_eq!(memory.read_bytes(dst,12).unwrap(),memory.read_bytes(src,12).unwrap());
}


 // Resize tightly packed HUD rows without changing their height or pixel format.
 // The caller retains ownership of both the source and the returned host buffer.
 #[allow(dead_code)]
 fn resize_hud_rows(src: &[u8], width: usize, height: usize, target: usize, bpp: usize) -> Result<Vec<u8>, String> {
     if width == 0 || height == 0 || target == 0 || !matches!(bpp, 1 | 2 | 4)
         || width > 4096 || target > 4096 || height > 4096 {
         return Err("invalid HUD image dimensions or format".into());
     }
     let input_len = width * height * bpp;
     if src.len() != input_len { return Err("invalid HUD source length".into()); }
     let mut out = vec![0; target * height * bpp];
     for y in 0..height {
         for x in 0..target {
             let edge=if target>=width {width/4}else{0};
             let sx=if x<edge{x}else if x>=target-edge{width-(target-x)}else{edge+(x-edge)*(width-2*edge)/(target-2*edge)};
             let from = (y * width + sx) * bpp;
             let to = (y * target + x) * bpp;
             out[to..to+bpp].copy_from_slice(&src[from..from+bpp]);
         }
     }
     Ok(out)
 }

 #[test]
 fn hud_resize_preserves_indexed_rows_and_direct_color_words() {
     assert_eq!(resize_hud_rows(&[0, 7, 9, 2], 2, 2, 4, 1).unwrap(),
         vec![0, 0, 7, 7, 9, 9, 2, 2]);
     assert_eq!(resize_hud_rows(&[0x34, 0x12, 0, 0], 2, 1, 4, 2).unwrap(),
         vec![0x34, 0x12, 0x34, 0x12, 0, 0, 0, 0]);
     assert_eq!(resize_hud_rows(&[1, 2, 3], 3, 1, 3, 1).unwrap(), vec![1, 2, 3]);
     assert_eq!(resize_hud_rows(&[0,1,2,3,4,5,6,7],8,1,12,1).unwrap(),vec![0,1,2,2,3,3,4,4,5,5,6,7]);
     assert!(resize_hud_rows(&[1], 2, 1, 4, 1).is_err());
     assert!(resize_hud_rows(&[], 0, 1, 4, 1).is_err());
 }


 // Retail image layout: dimension setter 0x46ec90, byte count 0x46ec40,
 // destructor 0x46ecf0. Only accept owned, tightly packed, unattached pixels.
 #[allow(dead_code)]
 fn hud_image_metadata(header: &[u8; 56], target: u16, new_pixels: u32) -> Result<([u8; 56], usize, usize, usize), String> {
     let word = |i: usize| u16::from_le_bytes([header[i], header[i+1]]);
     let dword = |i: usize| u32::from_le_bytes(header[i..i+4].try_into().unwrap());
     let width = usize::from(word(4));
     let height = usize::from(word(6));
     let flags = header[9];
     let bpp = if word(14) != 0 { 1 } else { 1 + usize::from(flags & 1) };
     if width == 0 || height == 0 || width > 4096 || height > 4096
         || target == 0 || target > 4096 || new_pixels == 0
         || dword(16) == 0 || flags & 0x20 == 0 || flags & 2 != 0
         || dword(20) != 0 || dword(48) != 0
         || dword(0) as usize != width * height || dword(52) as usize != width {
         return Err("unsupported HUD image layout".into());
     }
     let mut next = *header;
     next[0..4].copy_from_slice(&(u32::from(target) * height as u32).to_le_bytes());
     next[4..6].copy_from_slice(&target.to_le_bytes());
     next[16..20].copy_from_slice(&new_pixels.to_le_bytes());
     next[52..56].copy_from_slice(&u32::from(target).to_le_bytes());
     Ok((next, width, height, bpp))
 }

 #[test]
 fn hud_metadata_preserves_palette_and_rejects_auxiliary_buffers() {
     let mut h = [0u8; 56];
     h[0..4].copy_from_slice(&6u32.to_le_bytes());
     h[4..6].copy_from_slice(&3u16.to_le_bytes());
     h[6..8].copy_from_slice(&2u16.to_le_bytes());
     h[9] = 0xa1;
     h[14..16].copy_from_slice(&256u16.to_le_bytes());
     h[16..20].copy_from_slice(&0x1000u32.to_le_bytes());
     h[24..28].copy_from_slice(&0x2000u32.to_le_bytes());
     h[52..56].copy_from_slice(&3u32.to_le_bytes());
     let (next,w,height,bpp) = hud_image_metadata(&h, 9, 0x3000).unwrap();
     assert_eq!((w,height,bpp),(3,2,1));
     assert_eq!(&next[0..4], &18u32.to_le_bytes());
     assert_eq!(&next[4..6], &9u16.to_le_bytes());
     assert_eq!(&next[16..20], &0x3000u32.to_le_bytes());
     assert_eq!(&next[52..56], &9u32.to_le_bytes());
     assert_eq!(&next[20..52], &h[20..52]);
     assert_eq!(&next[6..16], &h[6..16]);
     h[14..16].fill(0);
     assert_eq!(hud_image_metadata(&h,9,0x3000).unwrap().3,2);
     h[20] = 1;
     assert!(hud_image_metadata(&h,9,0x3000).is_err());
 }


 // The adapter must use the same guest allocator as the retail image destructor.
 // Header publication must be atomic on failure; no guest pointer may refer to host Vec storage.
 #[allow(dead_code)]
 trait HudGuestImageIo {
     fn read_pixels(&mut self, address: u32, len: usize) -> Result<Vec<u8>, String>;
     fn allocate_pixels(&mut self, len: usize) -> Result<u32, String>;
     fn write_pixels(&mut self, address: u32, pixels: &[u8]) -> Result<(), String>;
     fn publish_header(&mut self, address: u32, header: &[u8; 56]) -> Result<(), String>;
     fn free_pixels(&mut self, address: u32);
 }

 #[allow(dead_code)]
 fn replace_hud_image(io: &mut impl HudGuestImageIo, image: u32, header: &[u8; 56], target: u16) -> Result<bool, String> {
     let old = u32::from_le_bytes(header[16..20].try_into().unwrap());
     let (_, width, height, bpp) = hud_image_metadata(header, target, old)?;
     if width == usize::from(target) { return Ok(false); }
     let pixels = io.read_pixels(old, width * height * bpp)?;
     let resized = resize_hud_rows(&pixels, width, height, usize::from(target), bpp)?;
     let new = io.allocate_pixels(resized.len())?;
     if new == 0 || new == old { return Err("invalid replacement allocation".into()); }
     let result = (|| {
         let (next, _, _, _) = hud_image_metadata(header, target, new)?;
         io.write_pixels(new, &resized)?;
         io.publish_header(image, &next)
     })();
     if let Err(error) = result {
         io.free_pixels(new);
         return Err(error);
     }
     io.free_pixels(old);
     Ok(true)
 }

 #[test]
 fn hud_replacement_publishes_before_free_and_rolls_back_failed_write() {
     #[derive(Default)]
     struct Mock { events: Vec<&'static str>, freed: Vec<u32>, fail: bool }
     impl HudGuestImageIo for Mock {
         fn read_pixels(&mut self, _: u32, len: usize) -> Result<Vec<u8>, String> { Ok(vec![7; len]) }
         fn allocate_pixels(&mut self, len: usize) -> Result<u32, String> { assert_eq!(len, 8); self.events.push("alloc"); Ok(0x3000) }
         fn write_pixels(&mut self, _: u32, p: &[u8]) -> Result<(), String> {
             assert_eq!(p, &[7;8]); self.events.push("write");
             if self.fail { Err("write failure".into()) } else { Ok(()) }
         }
         fn publish_header(&mut self, _: u32, h: &[u8;56]) -> Result<(), String> {
             assert_eq!(&h[16..20], &0x3000u32.to_le_bytes()); self.events.push("publish"); Ok(())
         }
         fn free_pixels(&mut self, a: u32) { self.events.push("free"); self.freed.push(a); }
     }
     let mut h = [0u8;56];
     h[0..4].copy_from_slice(&4u32.to_le_bytes());
     h[4..6].copy_from_slice(&2u16.to_le_bytes());
     h[6..8].copy_from_slice(&2u16.to_le_bytes());
     h[9]=0x20;
     h[16..20].copy_from_slice(&0x1000u32.to_le_bytes());
     h[52..56].copy_from_slice(&2u32.to_le_bytes());
     let mut ok=Mock::default();
     assert!(replace_hud_image(&mut ok,0x2000,&h,4).unwrap());
     assert_eq!(ok.events,vec!["alloc","write","publish","free"]);
     assert_eq!(ok.freed,vec![0x1000]);
     let mut bad=Mock{fail:true,..Mock::default()};
     assert!(replace_hud_image(&mut bad,0x2000,&h,4).is_err());
     assert_eq!(bad.events,vec!["alloc","write","free"]);
     assert_eq!(bad.freed,vec![0x3000]);
 }


 // Allocation callbacks are deliberately separate from GuestIo::allocate:
 // the retail CRT must own the replacement buffer and its heap bookkeeping.
 #[allow(dead_code)]
 struct HudImageAdapter<'a, M, A, F> {
     memory: &'a mut M,
     allocate: A,
     release: F,
 }
 impl<M, A, F> HudGuestImageIo for HudImageAdapter<'_, M, A, F>
 where
     M: GuestIo,
     A: FnMut(&mut M, u32) -> Result<u32, String>,
     F: FnMut(&mut M, u32) -> Result<(), String>,
 {
     fn read_pixels(&mut self, address: u32, len: usize) -> Result<Vec<u8>, String> {
         self.memory.read_bytes(address, len)
     }
     fn allocate_pixels(&mut self, len: usize) -> Result<u32, String> {
         let len = u32::try_from(len).map_err(|_| "HUD allocation size overflow")?;
         (self.allocate)(self.memory, len)
     }
     fn write_pixels(&mut self, address: u32, pixels: &[u8]) -> Result<(), String> {
         self.memory.write_bytes(address, pixels)
     }
     fn publish_header(&mut self, address: u32, header: &[u8; 56]) -> Result<(), String> {
         // LiveMemory::write_bytes validates the entire destination before copying.
         self.memory.write_bytes(address, header)
     }
     fn free_pixels(&mut self, address: u32) {
         if let Err(error) = (self.release)(self.memory, address) {
             eprintln!("HUD_IMAGE release failed address={address:#x}: {error}");
         }
     }
 }

 #[test]
 fn hud_adapter_uses_explicit_allocator_and_checked_header_publication() {
     let mut memory = NativeMemory::default();
     memory.insert(0x1000, vec![1,2,3,4], true).unwrap();
     memory.insert(0x2000, vec![0;56], true).unwrap();
     memory.insert(0x3000, vec![0;8], true).unwrap();
     let mut freed = Vec::new();
     let mut h = [0u8;56];
     h[0..4].copy_from_slice(&4u32.to_le_bytes());
     h[4..6].copy_from_slice(&2u16.to_le_bytes());
     h[6..8].copy_from_slice(&2u16.to_le_bytes());
     h[9]=0x20;
     h[16..20].copy_from_slice(&0x1000u32.to_le_bytes());
     h[52..56].copy_from_slice(&2u32.to_le_bytes());
     memory.write_bytes(0x2000,&h).unwrap();
     {
         let mut adapter = HudImageAdapter {
             memory: &mut memory,
             allocate: |_: &mut NativeMemory, len| { assert_eq!(len,8); Ok(0x3000) },
             release: |_: &mut NativeMemory, address| { freed.push(address); Ok(()) },
         };
         assert!(replace_hud_image(&mut adapter,0x2000,&h,4).unwrap());
     }
     assert_eq!(freed,vec![0x1000]);
     assert_eq!(memory.read_bytes(0x3000,8).unwrap(),vec![1,1,2,2,3,3,4,4]);
     assert_eq!(memory.read_u32(0x2010).unwrap(),0x3000);
 }


 #[allow(dead_code)]
 fn hud_background_target(name: &[u8], render_width: u32, render_height: u32) -> Option<u16> {
     if render_width <= 1024 || render_width > 4096 || render_height < 480 || render_height > 4096 {
         return None;
     }
     let name = name.strip_suffix(&[0]).unwrap_or(name);
     if name.eq_ignore_ascii_case(b"topstrip") || name.eq_ignore_ascii_case(b"iconback") {
         Some(render_width as u16)
     } else {
         None
     }
 }

 #[test]
 fn hud_background_selection_is_exact_and_preserves_original_mode() {
     assert_eq!(hud_background_target(b"topstrip",1920,1080),Some(1920));
     assert_eq!(hud_background_target(b"ICONBACK\0",2560,1440),Some(2560));
     assert_eq!(hud_background_target(b"topstrip",640,480),None);
     assert_eq!(hud_background_target(b"topstrip",800,600),None);
     assert_eq!(hud_background_target(b"iconback",1024,768),None);
     assert_eq!(hud_background_target(b"topstrip_extra",1920,1080),None);
     assert_eq!(hud_background_target(b"mission1",1920,1080),None);
     assert_eq!(hud_background_target(b"iconback",65536,1080),None);
 }
