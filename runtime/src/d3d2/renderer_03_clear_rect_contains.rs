
// A previous pending or ordered depth reset can establish depth for a later
// color-only clear. Require full containment by a single known reset for
// each requested rectangle; do not assume that overlapping clears cover gaps.
fn clear_rect_contains(outer:TransferRect,inner:TransferRect)->bool {
    if inner.width==0 || inner.height==0 || inner.x<outer.x || inner.y<outer.y {return false;}
    match (outer.x.checked_add(outer.width),outer.y.checked_add(outer.height),
           inner.x.checked_add(inner.width),inner.y.checked_add(inner.height)) {
        (Some(or),Some(ob),Some(ir),Some(ib))=>ir<=or && ib<=ob,
        _=>false,
    }
}
fn clear_needs_preserved_depth(device:&DevicePrototype,rects:&[TransferRect],flags:u32)->bool {
    if flags!=1 {return false;}
    let scene=device.scene.as_ref().unwrap_or(&device.pending_rects);
    // Live geometry only establishes the existing render-depth path for
    // its own snapshotted viewport. A draw in the main view does not make
    // an untouched rear-view rectangle safe for an initial color clear.
    rects.iter().any(|&rect|{
        let live=scene.iter().any(|s|s.clear.is_none() &&
            s.clip.is_some_and(|r|clear_rect_contains(r,rect)));
        let pending=device.pending_clear_flags&2!=0 &&
            device.pending_clear_rect.is_some_and(|r|clear_rect_contains(r,rect));
        !live && !pending && !scene.iter().any(|draw|draw.clear.is_some_and(|(flags,_)|flags&2!=0)
            && draw.clip.is_some_and(|r|clear_rect_contains(r,rect)))
    })
}

// Draws retain the viewport active at submission, not EndScene. For a
// mixed scene transfer the bounding union once and seed untouched gaps.
// An initial clear also contributes to the union; mixed scenes replay
// it after importing the guest color, using a scissored command.
fn scene_draw_region(scene:&[SceneDraw],fallback:TransferRect,clear:Option<TransferRect>)->Result<(TransferRect,bool),String>{
    let first=clear.or_else(||scene.first().map(|s|s.clip.unwrap_or(fallback))).unwrap_or(fallback);
    let mut bounds=first;
    let mut mixed=false;
    for draw in scene {
        let r=draw.clip.unwrap_or(fallback);
        if r!=first {
            mixed=true;
            let right=bounds.x.checked_add(bounds.width).ok_or("viewport union overflow")?.max(r.x.checked_add(r.width).ok_or("viewport union overflow")?);
            let bottom=bounds.y.checked_add(bounds.height).ok_or("viewport union overflow")?.max(r.y.checked_add(r.height).ok_or("viewport union overflow")?);
            bounds.x=bounds.x.min(r.x);bounds.y=bounds.y.min(r.y);
            bounds.width=right-bounds.x;bounds.height=bottom-bounds.y;
        }
    }
    Ok((bounds,mixed))
}


fn scene_preserve_color(mode: &str, _modern_resolution: bool, flags: u32) -> bool {
    if mode == "preserve" { return true; }
    if flags & 1 != 0 { return false; }
    if flags & 2 != 0 { return true; }
    // Retain guest-composed HUD pixels when no explicit color clear was requested.
    mode == "compose" || mode.is_empty()
}

#[test]
fn composition_color_load_honors_explicit_clear_and_preserves_legacy_hud() {
    assert!(scene_preserve_color("", false, 0));
    assert!(!scene_preserve_color("", false, 1));
    assert!(!scene_preserve_color("clear", false, 0));
    assert!(scene_preserve_color("", true, 0));
    assert!(scene_preserve_color("compose", false, 0));
    assert!(!scene_preserve_color("compose", true, 3));
    assert!(!scene_preserve_color("", true, 3));
    assert!(scene_preserve_color("clear", false, 2));
    assert!(!scene_preserve_color("clear", true, 0));
    assert!(scene_preserve_color("preserve", false, 3));
    assert!(!modern_composition_resolution(true,640,480));
    assert!(!modern_composition_resolution(true,1024,768));
    assert!(modern_composition_resolution(true,1280,720));
    assert!(modern_composition_resolution(true,1920,1080));
    assert!(!modern_composition_resolution(false,1920,1080));
    assert!(scene_import_guest_depth(0));
    assert!(!scene_import_guest_depth(2));
    assert!(!scene_import_guest_depth(3));
}

#[test]
fn composition_clear_request_survives_begin_and_is_consumed_once() {
    let mut d = DevicePrototype::default();
    d.pending_clear_flags = 3;
    d.begin_scene().unwrap();
    assert_eq!(d.pending_clear_flags,3);
    d.end_scene().unwrap();
    assert_eq!(d.pending_clear_flags,0);
    d.pending_clear_flags = 2;
    d.begin_scene().unwrap();
    d.abort_scene();
    assert_eq!(d.pending_clear_flags,0);
}

#[test]
fn ordered_clear_dispatch_policy_preserves_initial_and_live_depth(){
    let mut d=DevicePrototype::default();
    let left=TransferRect{x:0,y:0,width:8,height:8};
    let right=TransferRect{x:8,y:0,width:8,height:8};
    assert_eq!(d.queue_viewport_clear(left,1,0xff00ff00,false),0x80004001);
    assert_eq!(d.queue_viewport_clear(left,2,0,false),0);
    assert_eq!(d.queue_viewport_clear(left,1,0xff00ff00,false),0);
    assert_eq!(d.pending_clear_flags,3);
    d.begin_scene().unwrap();
    assert_eq!(d.queue_viewport_clear(right,2,0,false),0);
    assert_eq!(d.scene.as_ref().unwrap()[0].clear,Some((2,0)));
    d.scene.as_mut().unwrap().push(SceneDraw{draw:TriangleDraw{topology:TriangleTopology::List,
        vertices:Vec::new(),indices:None},state:RenderState::opaque(true),texture:None,clip:Some(right),clear:None});
    assert_eq!(d.queue_viewport_clear(right,1,0xffff0000,false),0);
    let scene=d.end_scene().unwrap();
    assert_eq!(scene.len(),3);
    assert_eq!(scene[2].clear,Some((1,0xffff0000)));
    assert_eq!(d.submission_stats().draws,1);
    assert_eq!(d.pending_clear_flags,0);
}

fn clip_viewport_clear(v:TransferRect,[x,y,r,b]:[i32;4])->Result<Option<TransferRect>,()> {
    if r<=x || b<=y {return Err(());}
    let left=v.x.max(x.max(0) as u32);
    let top=v.y.max(y.max(0) as u32);
    let right=v.x.checked_add(v.width).ok_or(())?.min(r.max(0) as u32);
    let bottom=v.y.checked_add(v.height).ok_or(())?.min(b.max(0) as u32);
    if left>=right || top>=bottom {return Ok(None);}
    Ok(Some(TransferRect{x:left,y:top,width:right-left,height:bottom-top}))
}

#[test]
fn viewport_rectangle_clear_clips_signed_edges_without_overflow(){
    let vp=TransferRect{x:4,y:3,width:16,height:8};
    assert_eq!(clip_viewport_clear(vp,[i32::MIN,-1,i32::MAX,12]),Ok(Some(vp)));
    assert_eq!(clip_viewport_clear(vp,[10,6,24,14]),Ok(Some(TransferRect{x:10,y:6,width:10,height:5})));
    assert_eq!(clip_viewport_clear(vp,[-12,2,4,8]),Ok(None));
    assert_eq!(clip_viewport_clear(vp,[9,2,8,8]),Err(()));
}

#[test]
fn viewport_rectangle_clear_list_is_ordered_and_atomic(){
    let mut d=DevicePrototype::default();
    let vp=TransferRect{x:0,y:0,width:16,height:8};
    let l=TransferRect{x:1,y:1,width:3,height:3};
    let r=TransferRect{x:11,y:1,width:3,height:3};
    let outside=TransferRect{x:15,y:1,width:2,height:4};
    assert_eq!(d.queue_viewport_rect_clears(vp,&[l,r],2,0,false),0);
    assert_eq!(d.queue_viewport_clear(vp,3,0xff112233,false),0);
    d.begin_scene().unwrap();
    let queued=d.end_scene().unwrap();
    assert_eq!(queued.len(),3);
    assert_eq!(queued[0].clip,Some(l));
    assert_eq!(queued[1].clip,Some(r));
    assert_eq!(queued[2].clear,Some((3,0xff112233)));
    assert_eq!(d.queue_viewport_rect_clears(vp,&[l],3,0,false),0);
    d.abort_scene();
    assert!(d.pending_rects.is_empty());
    d.begin_scene().unwrap();
    assert_eq!(d.queue_viewport_clear(vp,3,0xff000000,false),0);
    assert_eq!(d.queue_viewport_rect_clears(vp,&[l,outside],1,0xff000000,false),0x80070057);
    assert!(d.scene.as_ref().unwrap().is_empty());
    assert_eq!(d.queue_viewport_rect_clears(vp,&[l,r],1,0xff00ff00,false),0);
    let scene=d.end_scene().unwrap();
    assert_eq!(scene.len(),2);
    assert_eq!(scene[0].clip,Some(l));
    assert_eq!(scene[1].clip,Some(r));
    assert!(scene.iter().all(|s|s.clear==Some((1,0xff00ff00))));
    assert_eq!(d.submission_stats().draws,0);
}

/// Internal object registry for the future guest COM adapter. IDs here are
/// logical tokens, never guest pointers or provider addresses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectKind { Direct3D, Device, Texture, Viewport, Material }

#[derive(Debug)]
enum ObjectPayload {
    Direct3D,
    Device { target: u32, device: DevicePrototype, viewports: Vec<u32>, current: Option<u32>, materials: Vec<u32> },
    Texture { surface: u32 },
    Viewport { parameters: Option<ViewportParameters>, background: u32 },
    Material { bytes: [u8;80] },
}
impl ObjectPayload {
    fn kind(&self) -> ObjectKind {
        match self {
            Self::Direct3D => ObjectKind::Direct3D,
            Self::Device { .. } => ObjectKind::Device,
            Self::Texture { .. } => ObjectKind::Texture,
            Self::Viewport { .. } => ObjectKind::Viewport,
            Self::Material { .. } => ObjectKind::Material,
        }
    }
}
#[derive(Debug)]
struct ObjectEntry {
    refs: u32,
    parent: Option<u32>,
    payload: ObjectPayload,
}
#[derive(Debug, Default)]
pub struct ObjectRegistry {
    next: u32,
    objects: std::collections::BTreeMap<u32, ObjectEntry>,
}
impl ObjectRegistry {
    fn insert(&mut self, parent: Option<u32>, payload: ObjectPayload) -> Result<u32, String> {
        if self.objects.len() >= 4096 { return Err("D3D object limit".into()); }
        let id = self.next.checked_add(1).ok_or("D3D object ID exhaustion")?;
        if let Some(p) = parent { self.add_ref(p)?; }
        self.next = id;
        self.objects.insert(id, ObjectEntry { refs: 1, parent, payload });
        Ok(id)
    }
    pub fn create_root(&mut self) -> Result<u32, String> {
        self.insert(None, ObjectPayload::Direct3D)
    }
    pub fn kind(&self, id: u32) -> Result<ObjectKind, String> {
        Ok(self.objects.get(&id).ok_or("unknown D3D object")?.payload.kind())
    }
    fn require_kind(&self, id: u32, kind: ObjectKind) -> Result<(), String> {
        if self.kind(id)? != kind { return Err("wrong D3D object type".into()); }
        Ok(())
    }
    pub fn create_device(&mut self, crt: &CrtState, root: u32, target: u32) -> Result<u32, String> {
        self.require_kind(root, ObjectKind::Direct3D)?;
        let surface = crt.ddraw.surfaces.get(&target).ok_or("unknown render target")?;
        if surface.lost || surface.locked || surface.dc_count != 0 || surface.bpp != 16 ||
            surface.pixel_format.bit_count != 16 || surface.pixel_format.flags & 0x40 == 0 ||
            (surface.pixel_format.red_mask,surface.pixel_format.green_mask,surface.pixel_format.blue_mask,surface.pixel_format.alpha_mask) != (0xf800,0x07e0,0x001f,0) ||
            surface.width == 0 || surface.height == 0 || surface.width > 4096 || surface.height > 4096 || surface.pitch < surface.width*2 {
            return Err("unsupported or unavailable render target".into());
        }
        self.insert(Some(root), ObjectPayload::Device { target, device: DevicePrototype::default(), viewports: Vec::new(), current: None, materials: Vec::new() })
    }
    pub fn create_texture(&mut self, crt: &CrtState, surface: u32) -> Result<u32, String> {
        if !crt.ddraw.surfaces.contains_key(&surface) { return Err("unknown texture surface".into()); }
        self.insert(None, ObjectPayload::Texture { surface })
    }
    pub fn create_viewport(&mut self, root: u32) -> Result<u32, String> {
        self.require_kind(root, ObjectKind::Direct3D)?;
        self.insert(Some(root), ObjectPayload::Viewport { parameters: None, background: 0 })
    }
    pub fn add_ref(&mut self, id: u32) -> Result<u32, String> {
        let entry = self.objects.get_mut(&id).ok_or("unknown D3D object")?;
        entry.refs = entry.refs.checked_add(1).ok_or("D3D reference overflow")?;
        Ok(entry.refs)
    }
    pub fn release(&mut self, id: u32) -> Result<u32, String> {
        let entry = self.objects.get_mut(&id).ok_or("unknown D3D object")?;
        entry.refs -= 1;
        let refs = entry.refs;
        if refs == 0 {
            let entry = self.objects.remove(&id).expect("registered object");
            match entry.payload {
                ObjectPayload::Device { viewports, materials, .. } => {
                    for viewport in viewports { self.release(viewport)?; }
                    for material in materials { self.release(material)?; }
                }
                ObjectPayload::Viewport { background, .. } if background != 0 => { self.release(background)?; }
                _ => {}
            }
            if let Some(parent) = entry.parent { self.release(parent)?; }
        }
        Ok(refs)
    }
    /// Same-interface identity only. Cross-interface QI belongs to the
    /// eventual guest adapter, including canonical IUnknown identity.
    pub fn query_same_kind(&mut self, id: u32, kind: ObjectKind) -> Result<u32, String> {
        self.require_kind(id,kind)?;
        self.add_ref(id)?;
        Ok(id)
    }
    pub fn device_mut(&mut self, id: u32) -> Result<&mut DevicePrototype, String> {
        match &mut self.objects.get_mut(&id).ok_or("unknown D3D object")?.payload {
            ObjectPayload::Device { device, .. } => Ok(device),
            _ => Err("not a D3D device".into()),
        }
    }
    pub fn target(&self, id: u32) -> Result<u32, String> {
        match &self.objects.get(&id).ok_or("unknown D3D object")?.payload {
            ObjectPayload::Device { target, .. } => Ok(*target),
            _ => Err("not a D3D device".into()),
        }
    }
    pub fn set_viewport_parameters(&mut self, id:u32, parameters:ViewportParameters) -> Result<(),String> {
        self.set_viewport_parameters_with_target(None,id,parameters)
    }
    fn set_viewport_parameters_with_target(&mut self,crt:Option<&CrtState>,id:u32,parameters:ViewportParameters)->Result<(),String>{
        parameters.validate()?;
        // Earlier TL submissions and clear commands own their rectangles.
        // A live update is safe if every affected active target can accept
        // the new parameters; never mutate on a failed preflight.
        for entry in self.objects.values() {
            if let ObjectPayload::Device{current:Some(v),device,target,..}=&entry.payload {
                if *v==id && device.scene.is_some() {
                    let surface=crt.and_then(|c|c.ddraw.surfaces.get(target)).ok_or("active viewport update requires a valid target")?;
                    parameters.validate_target(surface.width,surface.height)?;
                    if parameters.min_z!=0.0 || parameters.max_z!=1.0 {return Err("nondefault viewport depth range unsupported".into());}
                }
            }
        }
        match &mut self.objects.get_mut(&id).ok_or("unknown viewport")?.payload {
            ObjectPayload::Viewport { parameters: stored, .. } => { *stored = Some(parameters); Ok(()) }
            _ => Err("not a viewport".into()),
        }
    }
    pub fn viewport_parameters(&self,id:u32) -> Result<ViewportParameters,String> {
        match &self.objects.get(&id).ok_or("unknown viewport")?.payload {
            ObjectPayload::Viewport { parameters: Some(v), .. } => Ok(*v),
            _ => Err("viewport parameters unavailable".into()),
        }
    }
    /// Resolve the selected viewport to a transfer rectangle. An absent
    /// selection uses the full target; a selected but unset viewport fails.
    pub fn scene_transfer_rect(&self,crt:&CrtState,device:u32) -> Result<TransferRect,String> {
        let target = self.target(device)?;
        let surface = crt.ddraw.surfaces.get(&target).ok_or("released render target")?;
        let current = match &self.objects.get(&device).ok_or("unknown device")?.payload {
            ObjectPayload::Device { current,.. } => *current,
            _ => return Err("not a device".into()),
        };
        let rect = if let Some(id) = current {
            let v = self.viewport_parameters(id)?;
            v.validate_target(surface.width,surface.height)?;
            if v.min_z != 0.0 || v.max_z != 1.0 {
                return Err("nondefault viewport depth range unsupported".into());
            }
            TransferRect { x:v.x,y:v.y,width:v.width,height:v.height }
        } else {
            TransferRect { x:0,y:0,width:surface.width,height:surface.height }
        };
        rect.validate(surface.width,surface.height)?;
        Ok(rect)
    }
    // EndScene must not revalidate an unused selection in a clear-only
    // scene. When all submitted work has an explicit snapshot, it needs
    // only the actual render target and the recorded rectangles.
    fn scene_flush_region(&self,crt:&CrtState,id:u32)->Result<(TransferRect,bool),String>{
        let target=self.target(id)?;
        let surface=crt.ddraw.surfaces.get(&target).ok_or("released render target")?;
        let device=match &self.objects.get(&id).ok_or("unknown device")?.payload{
            ObjectPayload::Device{device,..}=>device,
            _=>return Err("not a device".into()),
        };
        let scene=device.scene.as_ref().ok_or("no active scene")?;
        let recorded=device.pending_clear_rect.or_else(||scene.first().and_then(|s|s.clip));
        let fallback=match recorded{
            Some(rect) if scene.iter().all(|s|s.clip.is_some())=>rect,
            _=>self.scene_transfer_rect(crt,id)?,
        };
        let (region,mixed)=scene_draw_region(scene,fallback,device.pending_clear_rect)?;
        region.validate(surface.width,surface.height)?;
        Ok((region,mixed))
    }
    pub fn validate_current_viewport(&self,crt:&CrtState,device:u32) -> Result<(),String> {
        let target = self.target(device)?;
        let surface = crt.ddraw.surfaces.get(&target).ok_or("released render target")?;
        let viewport = self.current_viewport(device)?;
        self.viewport_parameters(viewport)?.validate_target(surface.width,surface.height)
    }
    pub fn attach_viewport(&mut self, device: u32, viewport: u32) -> Result<(),String> {
        self.require_kind(device,ObjectKind::Device)?;
        self.require_kind(viewport,ObjectKind::Viewport)?;
        if self.objects[&device].parent != self.objects[&viewport].parent {
            return Err("viewport belongs to another root".into());
        }
        if let ObjectPayload::Device { viewports, .. } = &self.objects[&device].payload {
            if viewports.contains(&viewport) { return Err("viewport already attached".into()); }
        }
        self.add_ref(viewport)?;
        if let ObjectPayload::Device { viewports, .. } = &mut self.objects.get_mut(&device).unwrap().payload {
            viewports.push(viewport);
        }
        Ok(())
    }
    pub fn detach_viewport(&mut self, device: u32, viewport: u32) -> Result<(),String> {
        // Nonselected viewports can be released while queued draws retain
        // their independent clips. Do not implicitly select the full target.
        if matches!(&self.objects.get(&device).ok_or("unknown device")?.payload,
            ObjectPayload::Device{current:Some(v),device,..} if *v==viewport && device.scene.is_some()) {
            return Err("current viewport detach during scene unsupported".into());
        }
        match &mut self.objects.get_mut(&device).ok_or("unknown device")?.payload {
            ObjectPayload::Device { viewports, current, .. } => {
                let index = viewports.iter().position(|&v| v == viewport).ok_or("viewport not attached")?;
                viewports.remove(index);
                if *current == Some(viewport) { *current = None; }
            }
            _ => return Err("not a device".into()),
        }
        self.release(viewport)?;
        Ok(())
    }
    pub fn set_current_viewport(&mut self, crt:&CrtState,device: u32, viewport: u32) -> Result<(),String> {
        // Submitted TL draws already own their clip rectangle. A valid
        // selection change does not reinterpret earlier queued commands.
        // Before selecting during a scene, reject unset/out-of-bounds or
        // unrepresentable depth ranges without changing the old selection.
        if self.device_mut(device)?.scene.is_some() {
            let v=self.viewport_parameters(viewport)?;
            let target=self.target(device)?;
            let surface=crt.ddraw.surfaces.get(&target).ok_or("released render target")?;
            v.validate_target(surface.width,surface.height)?;
            if v.min_z!=0.0 || v.max_z!=1.0 {return Err("nondefault viewport depth range unsupported".into());}
        }
        match &mut self.objects.get_mut(&device).ok_or("unknown device")?.payload {
            ObjectPayload::Device { viewports, current, .. } if viewports.contains(&viewport) => {
                *current = Some(viewport); Ok(())
            }
            _ => Err("viewport not attached".into()),
        }
    }
    pub fn next_viewport(&self,device:u32,reference:Option<u32>,flags:u32) -> Result<u32,String> {
        let viewports=match &self.objects.get(&device).ok_or("unknown device")?.payload {
            ObjectPayload::Device { viewports,.. }=>viewports,
            _=>return Err("not a device".into()),
        };
        let result=match flags {
            2=>viewports.first(),
            4=>viewports.last(),
            1=>{
                let reference=reference.ok_or("missing reference viewport")?;
                let i=viewports.iter().position(|&v|v==reference).ok_or("reference viewport not attached")?;
                viewports.get(i+1)
            }
            _=>return Err("invalid viewport enumeration flag".into()),
        };
        result.copied().ok_or_else(||"no matching viewport".into())
    }
    pub fn current_viewport(&self, device: u32) -> Result<u32,String> {
        match &self.objects.get(&device).ok_or("unknown device")?.payload {
            ObjectPayload::Device { current: Some(v), .. } => Ok(*v),
            _ => Err("no current viewport".into()),
        }
    }
    pub fn texture_surface(&self,id:u32) -> Result<u32,String> {
        match &self.objects.get(&id).ok_or("unknown texture")?.payload {
            ObjectPayload::Texture { surface } => Ok(*surface),
            _ => Err("not a texture".into()),
        }
    }
    /// Report surfaces that must remain alive while logical objects exist.
    /// The DirectDraw owner must consume this information before destroying
    /// any surface; this helper itself does not alter DirectDraw refcounts.
    /// Unique backing surfaces requiring a lifetime pin. A device may
    /// reference the same surface through its target and texture handles.
    pub fn required_surfaces(&self)->std::collections::BTreeSet<u32> {
        let mut surfaces=std::collections::BTreeSet::new();
        for entry in self.objects.values() {
            match &entry.payload {
                ObjectPayload::Texture { surface }=>{ surfaces.insert(*surface); }
                ObjectPayload::Device { target,device,.. }=>{
                    surfaces.insert(*target);
                    surfaces.extend(device.textures.values().copied());
                }
                _=>{}
            }
        }
        surfaces
    }
    pub fn surface_users(&self,surface:u32) -> usize {
        self.objects.values().filter(|entry| match &entry.payload {
            ObjectPayload::Texture { surface:s } => *s == surface,
            ObjectPayload::Device { target,device,.. } => *target == surface || device.textures.values().any(|&s| s == surface),
            _ => false,
        }).count()
    }
    pub fn texture_handle(&mut self, crt: &CrtState, texture: u32, device: u32) -> Result<u32, String> {
        let surface = match &self.objects.get(&texture).ok_or("unknown D3D object")?.payload {
            ObjectPayload::Texture { surface } => *surface,
            _ => return Err("not a D3D texture".into()),
        };
        self.device_mut(device)?.register_texture(crt,surface)
    }
}

// ABI facts cross-checked against Wine include/d3d.h (2026-12-27).
// https://github.com/wine-mirror/wine/blob/master/include/d3d.h
// Counts include the implicit this pointer and use 32-bit stack slots.
pub const IID_HAL_DEVICE: [u8;16] = [0xe0,0x3d,0xe6,0x84,0xaa,0x46,0xcf,0x11,0x81,0x6f,0,0,0xc0,0x20,0x15,0x6e];
pub const IID_UNKNOWN: [u8;16] = [0,0,0,0,0,0,0,0,0xc0,0,0,0,0,0,0,0x46];
pub const IID_D3D2: [u8;16] = [0xc1,0x1e,0xae,0x6a,0x2a,0x66,0xd0,0x11,0x88,0x9d,0,0xaa,0,0xbb,0xb7,0x6a];
const fn related_iid(first: u8) -> [u8;16] {
    [first,0x15,0x28,0x93,0xf8,0x8c,0xd0,0x11,0x89,0xab,0,0xa0,0xc9,0x05,0x41,0x29]
}
pub const IID_DEVICE2: [u8;16] = related_iid(1);
pub const IID_TEXTURE2: [u8;16] = related_iid(2);
pub const IID_VIEWPORT2: [u8;16] = related_iid(0);
