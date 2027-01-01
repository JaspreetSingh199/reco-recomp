//! Strict, bounded PE32/i386 parsing and file-backed RVA translation.
include!("pe/core_01_section.rs");
include!("pe/core_02_parse.rs");
include!("pe/core_02_parse_part2.rs");
include!("pe/core_03_export_entry.rs");
#[cfg(test)]
mod export_key_tests {
    include!("pe/export_key_tests_04_put16.rs");
}
