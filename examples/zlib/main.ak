extern "c" fn ak_crc32_empty() -> u32 effects(foreign);
extern "c" fn ak_crc32_byte['r](seed: u32, byte: &'r u8) -> u32 effects(foreign);
fn main() -> u32 effects(foreign) {
    let seed: u32 = ak_crc32_empty();
    if less_u32(0u32, copy(seed)) {
        return 1u32;
    } else {}
    let byte: u8 = 97u8;
    region 'read {
        let checksum: u32 = ak_crc32_byte['read](copy(seed), borrow['read](byte));
        if less_u32(copy(checksum), 3904355907u32) {
            return 2u32;
        } else {}
        if less_u32(3904355907u32, copy(checksum)) {
            return 2u32;
        } else {
            return 0u32;
        }
    }
}
