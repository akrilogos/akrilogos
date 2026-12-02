#include <stdint.h>
#include <zlib.h>

uint32_t ak_crc32_empty(void) {
    return (uint32_t)crc32(0, Z_NULL, 0);
}

uint32_t ak_crc32_byte(uint32_t seed, const uint8_t *byte) {
    return (uint32_t)crc32((uLong)seed, byte, 1);
}
