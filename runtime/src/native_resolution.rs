//! Opt-in startup resolution for the fingerprinted local retail PE.
//! Only the mapped image is changed; no file or legacy mode is patched on disk.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum RenderResolution {
    #[default]
    Retail,
    Wide720,
    Wide1080,
}
impl RenderResolution {
    pub(crate) fn parse(value: &str) -> Result<Self, String> {
        match value {
            "retail" => Ok(Self::Retail),
            "1280x720" => Ok(Self::Wide720),
            "1920x1080" => Ok(Self::Wide1080),
            _ => Err("internal resolution must be retail, 1280x720 or 1920x1080".into()),
        }
    }
    pub(crate) fn from_env() -> Result<Self, String> {
        match std::env::var("RECOIL_INTERNAL_RESOLUTION") {
            Ok(value) => Self::parse(&value),
            Err(std::env::VarError::NotPresent) => Ok(Self::Retail),
            Err(e) => Err(e.to_string()),
        }
    }
    pub(crate) fn token(self) -> &'static str {
        match self { Self::Retail => "retail", Self::Wide720 => "1280x720", Self::Wide1080 => "1920x1080" }
    }
    pub(crate) fn next(self) -> Self {
        match self { Self::Retail => Self::Wide720, Self::Wide720 => Self::Wide1080, Self::Wide1080 => Self::Retail }
    }
    pub(crate) fn dimensions(self) -> Option<(u32,u32)> {
        match self { Self::Retail => None, Self::Wide720 => Some((1280,720)), Self::Wide1080 => Some((1920,1080)) }
    }
    pub(crate) fn validate_backend(self, hardware: bool) -> Result<(), String> {
        if self != Self::Retail && !hardware {
            return Err("experimental internal resolution requires the hardware renderer".into());
        }
        Ok(())
    }
}

// Mode 5 is the existing 16-bit, non-doubled path. Both selectors must
// agree before surfaces, viewport and camera association are initialized.
const BASE: u32 = 0x0040_0000;
// VA of immediate, preceding MOV opcode, original value.
const DIMENSIONS: [(u32,u8,u32);8] = [
    (0x004a7a19,0xb8,640), (0x004a7a37,0xb8,480),
    (0x00408881,0xb9,640), (0x0040887c,0xba,480),
    (0x00408899,0xb9,640), (0x00408894,0xba,480),
    (0x004088b1,0xb9,640), (0x004088ac,0xba,480),
];
// Explicit host choice owns resolution across valid retail mode selections.
// Invalid mode handling is unchanged. Retail mode 5 is the index-three case.
const TABLES: [(u32,[u32;6]);2] = [
    (0x004089a4,[0x00408733,0x0040879a,0x00408802,0x00408867,0x004088cb,0x00408930]),
    (0x004a7ad8,[0x004a79a8,0x004a79e0,0x004a7a3d,0x004a7a18,0x004a7a62,0x004a7a87]),
];

pub(crate) fn apply(image: &mut [u8], base: u32, verified: bool, resolution: RenderResolution) -> Result<(), String> {
    let Some((width,height))=resolution.dimensions() else { return Ok(()); };
    if !verified || base != BASE { return Err("internal resolution requires the verified retail image at its preferred base".into()); }
    // All validation precedes every write, including the two switch tables.
    let mut changes=Vec::new();
    for (va,opcode,original) in DIMENSIONS {
        let i=(va-BASE) as usize;
        if image.get(i-1)!=Some(&opcode) || image.get(i..i+4)!=Some(original.to_le_bytes().as_slice()) {
            return Err(format!("internal resolution: unexpected dimension site {va:08x}"));
        }
        changes.push((i,if original==640 {width} else {height}));
    }
    for (va,entries) in TABLES {
        for (j,original) in entries.into_iter().enumerate() {
            let i=(va-BASE) as usize+j*4;
            if image.get(i..i+4)!=Some(original.to_le_bytes().as_slice()) {
                return Err(format!("internal resolution: unexpected mode table {va:08x} index={j}"));
            }
            changes.push((i,entries[3]));
        }
    }
    for (i,value) in changes { image[i..i+4].copy_from_slice(&value.to_le_bytes()); }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Vec<u8> {
        let mut image=vec![0;0xb0000];
        for (va,opcode,original) in DIMENSIONS {
            let i=(va-BASE) as usize;
            image[i-1]=opcode;
            image[i..i+4].copy_from_slice(&original.to_le_bytes());
        }
        for (va,entries) in TABLES {
            for (j,original) in entries.into_iter().enumerate() {
                let i=(va-BASE) as usize+j*4;
                image[i..i+4].copy_from_slice(&original.to_le_bytes());
            }
        }
        image
    }
    #[test]
    fn widescreen_patches_both_mode_selectors_and_tables() {
        for resolution in [RenderResolution::Wide720,RenderResolution::Wide1080] {
            let mut image=fixture();
            apply(&mut image,BASE,true,resolution).unwrap();
            let (w,h)=resolution.dimensions().unwrap();
            for (va,opcode,original) in DIMENSIONS {
                let i=(va-BASE) as usize;
                assert_eq!(image[i-1],opcode);
                assert_eq!(u32::from_le_bytes(image[i..i+4].try_into().unwrap()),if original==640 {w}else{h});
            }
            for (va,entries) in TABLES {
                for j in 0..6 {
                    let i=(va-BASE) as usize+j*4;
                    assert_eq!(u32::from_le_bytes(image[i..i+4].try_into().unwrap()),entries[3]);
                }
            }
        }
    }
    #[test]
    fn widescreen_guard_is_atomic_and_retail_is_unchanged() {
        let mut image=fixture();
        let original=image.clone();
        apply(&mut image,0,false,RenderResolution::Retail).unwrap();
        assert_eq!(image,original);
        assert!(apply(&mut image,BASE,false,RenderResolution::Wide720).is_err());
        assert!(apply(&mut image,BASE+1,true,RenderResolution::Wide720).is_err());
        assert_eq!(image,original);
        image[(TABLES[1].0-BASE) as usize+20]^=1;
        let corrupted=image.clone();
        assert!(apply(&mut image,BASE,true,RenderResolution::Wide720).is_err());
        assert_eq!(image,corrupted);
        assert!(RenderResolution::Wide720.validate_backend(false).is_err());
        assert!(RenderResolution::Retail.validate_backend(false).is_ok());
        assert!(RenderResolution::parse("9999x9999").is_err());
    }
}
