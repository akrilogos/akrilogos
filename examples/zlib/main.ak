extern "c" fn ak_crc32_empty() -> u32 effects(foreign);
extern "c" fn ak_crc32_byte['r](seed: u32, byte: &'r u8) -> u32 effects(foreign);
fn main() -> u32 effects(foreign) {
    let seed = unsafe { ak_crc32_empty() };
    if less_u32(0u32, seed) {
        return 1u32;
    }
    let byte = 97u8;
    region 'read {
        let checksum = unsafe { ak_crc32_byte['read](seed, borrow['read](byte)) };
        if less_u32(checksum, 3904355907u32) {
            return 2u32;
        }
        if less_u32(3904355907u32, checksum) {
            return 2u32;
        } else {
            return 0u32;
        }
    }
}
