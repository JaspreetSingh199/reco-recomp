
pub(crate) struct ExportEntry {
    pub(crate) rva: u32,
    pub(crate) resolution: ExportResolution,
}
#[derive(Debug)]
pub(crate) enum ExportResolution {
    Named(String),
    Forwarder(String),
    OrdinalOnly { ordinal: u16, rva: u32 },
}

