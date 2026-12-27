//! Checked guest address regions for the native provider boundary.
use crate::dispatch::GuestIo;
use std::collections::BTreeMap;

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
