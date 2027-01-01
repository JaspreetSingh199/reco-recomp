//! DirectSound 1 compatibility: checked guest PCM storage and a bounded host mixer.
//! No retail assets, guest pointers on SDL's thread, or fabricated CD devices.
use super::{GuestIo, DispatchError, ProviderReturn};
use std::collections::BTreeMap;
#[path="cd_audio.rs"] mod cd_audio;
include!("audio/core_01_dsound_method_provider_address.rs");
#[cfg(test)]
mod tests{
    include!("audio/tests_01_mem.rs");
}
