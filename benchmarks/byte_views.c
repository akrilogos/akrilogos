#include <stdint.h>

uint32_t c_add_halves(uint8_t *data, uint32_t length, uint32_t at) {
    if (at > length || length - at != at) {
        return 0;
    }
    if (at != 0) {
        uint8_t *right = data + at;
        for (uint32_t i = 0; i < at; ++i) {
            data[i] = (uint8_t)(data[i] + right[i]);
        }
    }
    return 1;
}
