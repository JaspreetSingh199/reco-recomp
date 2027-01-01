
impl ObjectKind {
    pub fn iid(self) -> [u8;16] {
        match self { Self::Direct3D => IID_D3D2, Self::Device => IID_DEVICE2,
            Self::Texture => IID_TEXTURE2, Self::Viewport => IID_VIEWPORT2, Self::Material => related_iid(3) }
    }
    pub fn argument_counts(self) -> &'static [u8] {
        match self {
            Self::Direct3D => &[3,1,1,3,3,3,3,3,4],
            Self::Device => &[3,1,1,3,3,2,2,2,4,3,1,1,2,2,2,3,2,4,6,2,2,2,3,3,3,3,3,3,3,6,8,2,2],
            Self::Texture => &[3,1,1,3,3,2],
            Self::Viewport => &[3,1,1,2,2,2,5,3,2,3,2,3,4,2,2,4,2,2],
            Self::Material => &[3,1,1,2,2,3],
        }
    }
    pub fn stack_bytes(self, slot: usize) -> Option<u32> {
        self.argument_counts().get(slot).map(|&n| u32::from(n)*4)
    }
}
impl ObjectRegistry {
    /// Logical same-interface QI. The guest adapter must still unify
    /// IUnknown with the underlying DirectDraw identity where appropriate.
    pub fn query_iid(&mut self, id: u32, iid: &[u8;16]) -> Result<u32,String> {
        let kind = self.kind(id)?;
        if *iid != kind.iid() && *iid != IID_UNKNOWN { return Err("unsupported D3D interface".into()); }
        self.add_ref(id)?;
        Ok(id)
    }
    /// Decode only methods whose effects can be represented without a guest
    /// output pointer, callback, or backend flush. Never fake other success.
    pub fn invoke_device_input(&mut self, io: &dyn GuestIo, crt: &CrtState, slot: usize, args: &[u32]) -> Result<(),String> {
        if ObjectKind::Device.argument_counts().get(slot).copied().map(usize::from) != Some(args.len()) {
            return Err("invalid D3D device argument count".into());
        }
        let clip=if matches!(slot,29|30) {Some(self.scene_transfer_rect(crt,args[0])?)}else{None};
        let device = self.device_mut(args[0])?;
        match slot {
            10 => device.begin_scene(),
            23 => device.set_render_state(args[1],args[2]),
            29 | 30 => {
                let flags = args[args.len()-1];
                // WAIT, DONOTCLIP, DONOTUPDATEEXTENTS, DONOTLIGHT only.
                if flags & !0x1d != 0 { return Err("unsupported draw flags".into()); }
                let indices = if slot == 30 { Some((args[5],args[6])) } else { None };
                let draw = read_triangle_draw(io,args[1],args[2],args[3],args[4],indices)?;
                device.submit(io,crt,draw)?;
                device.scene.as_mut().and_then(|s|s.last_mut()).ok_or("missing submitted draw")?.clip=clip;
                Ok(())
            }
            _ => Err("D3D method requires unimplemented guest adapter".into()),
        }
    }
}

/// Detached guest adapter. Provider bases must be supplied by the CPU
/// dispatcher after checking its reserved address ranges. Not registered yet.
#[derive(Debug)]
pub struct GuestAdapter {
    pub registry: ObjectRegistry,
    pointers: std::collections::BTreeMap<u32,u32>,
    reverse: std::collections::BTreeMap<u32,u32>,
    bases: [u32;5],
    allocations: std::collections::BTreeMap<u32,(u32,u32)>,
    retirement_failures: u64,
    surface_pins: SurfacePins,
    roots: std::collections::BTreeMap<u32,u32>,
    texture_views: std::collections::BTreeMap<u32,u32>,
    #[cfg(feature = "d3d2-gpu-test")]
    gpu_target: Option<gpu_test::Target>,
}
impl ObjectKind {
    fn ordinal(self) -> usize {
        match self { Self::Direct3D => 0, Self::Device => 1, Self::Texture => 2, Self::Viewport => 3, Self::Material => 4 }
    }
}
