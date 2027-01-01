
#[derive(Debug, Clone)]
pub(crate) struct Section {
    pub(crate) name: String,
    pub(crate) virtual_size: u32,
    pub(crate) virtual_address: u32,
    pub(crate) raw_size: u32,
    pub(crate) raw_ptr: u32,
    pub(crate) characteristics: u32,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Symbol {
    Name(String),
    Ordinal(u16),
}
#[derive(Debug, Clone)]
pub(crate) struct ImportDll {
    pub(crate) name: String,
    pub(crate) first_thunk_rva: u32,
    pub(crate) symbols: Vec<Symbol>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Rva(pub(crate) u32);
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FileOffset(pub(crate) usize);
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Va(pub(crate) u32);

pub(crate) struct Pe<'a> {
    pub(crate) bytes: &'a [u8],
    pub(crate) image_base: u32,
    pub(crate) entry_rva: u32,
    pub(crate) size_image: u32,
    pub(crate) size_headers: u32,
    pub(crate) stack_reserve: u32,
    pub(crate) stack_commit: u32,
    pub(crate) sections: Vec<Section>,
    pub(crate) directories: Vec<(u32, u32)>,
}
const MAX_PE_IMAGE_SIZE: u32 = 512 * 1024 * 1024;
const MAX_IMPORT_THUNKS: u32 = 65_536;
const MAX_IMPORT_DESCRIPTORS: u32 = 4_096;
const MAX_IMPORT_SYMBOLS: usize = 1_000_000;

fn checked_end(start: usize, length: usize, what: &str) -> Result<usize, String> {
    start
        .checked_add(length)
        .ok_or_else(|| format!("{what} range overflow"))
}
fn slice_at<'a>(
    bytes: &'a [u8],
    offset: usize,
    length: usize,
    what: &str,
) -> Result<&'a [u8], String> {
    let end = checked_end(offset, length, what)?;
    bytes
        .get(offset..end)
        .ok_or_else(|| format!("truncated {what} at {offset:#x} (need {length:#x} bytes)"))
}
fn u16le(b: &[u8], o: usize) -> Result<u16, String> {
    let s = slice_at(b, o, 2, "u16")?;
    Ok(u16::from_le_bytes([s[0], s[1]]))
}
fn u32le(b: &[u8], o: usize) -> Result<u32, String> {
    let s = slice_at(b, o, 4, "u32")?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}
fn checked_u32_end(start: u32, length: u32, what: &str) -> Result<u32, String> {
    start
        .checked_add(length)
        .ok_or_else(|| format!("{what} range overflow"))
}
fn align_up(value: u32, alignment: u32, what: &str) -> Result<u32, String> {
    if alignment == 0 || !alignment.is_power_of_two() {
        return Err(format!("invalid {what} alignment {alignment:#x}"));
    }
    value
        .checked_add(alignment - 1)
        .map(|v| v & !(alignment - 1))
        .ok_or_else(|| format!("{what} alignment overflow"))
}
fn cstr_bounded(bytes: &[u8], offset: usize, limit: usize, what: &str) -> Result<String, String> {
    let end = checked_end(offset, limit, what)?.min(bytes.len());
    let region = bytes
        .get(offset..end)
        .ok_or_else(|| format!("{what} offset outside file"))?;
    let nul = region
        .iter()
        .position(|byte| *byte == 0)
        .ok_or_else(|| format!("unterminated {what}"))?;
    Ok(String::from_utf8_lossy(&region[..nul]).into_owned())
}
