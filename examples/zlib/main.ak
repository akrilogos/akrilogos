use std::num::eq_u32;

extern "c" fn ak_crc32_empty() -> u32 effects(foreign);
extern "c" fn ak_crc32_byte['r](seed: u32, byte: &'r u8) -> u32 effects(foreign);
fn main() -> u32 effects(foreign) {
    let seed = unsafe { ak_crc32_empty() };
    if less_u32(0, seed) {
        return 1;
    }
    let byte = 97u8;
    region 'read {
        let checksum = unsafe { ak_crc32_byte(seed, borrow['read](byte)) };
        return if eq_u32(checksum, 3_904_355_907) { 0 } else { 2 };
    }
}
