#include <stdint.h>
#include <stdlib.h>
#include <zlib.h>

extern uint32_t ak_std_byte_len(const void *buffer);
extern uint32_t ak_std_byte_at(const void *buffer, uint32_t offset);
extern uint32_t ak_std_append_byte(void *buffer, const void *allocator, uint32_t byte);

static int window_bits(uint32_t format) {
    if (format == 1u) return -MAX_WBITS;
    if (format == 2u) return MAX_WBITS + 16;
    return MAX_WBITS;
}

static uint32_t transform(void *destination, const void *allocator, const void *source,
                          uint32_t offset, uint32_t count, uint32_t format,
                          uint32_t limit, int decode) {
    uint32_t length = ak_std_byte_len(source);
    if (offset > length || count > length - offset) return 1u;
    z_stream stream = {0};
    int status = decode ? inflateInit2(&stream, window_bits(format))
                        : deflateInit2(&stream, Z_DEFAULT_COMPRESSION, Z_DEFLATED,
                                       window_bits(format), 8, Z_DEFAULT_STRATEGY);
    if (status != Z_OK) return 4u;
    unsigned char output[16384];
    uint32_t produced = 0;
    uint32_t position = 0;
    int finished = 0;
    while (!finished) {
        unsigned char input[16384];
        uInt input_size = 0;
        if (stream.avail_in == 0 && position < count) {
            input_size = (uInt)((count - position) < sizeof(input) ? count - position : sizeof(input));
            for (uInt i = 0; i < input_size; ++i)
                input[i] = (unsigned char)ak_std_byte_at(source, offset + position + i);
            position += input_size;
            stream.next_in = input;
            stream.avail_in = input_size;
        }
        stream.next_out = output;
        stream.avail_out = sizeof(output);
        int flush = decode ? Z_NO_FLUSH : (position == count ? Z_FINISH : Z_NO_FLUSH);
        status = decode ? inflate(&stream, Z_NO_FLUSH) : deflate(&stream, flush);
        size_t amount = sizeof(output) - stream.avail_out;
        if (amount > UINT32_MAX - produced || produced + amount > limit) {
            if (decode) inflateEnd(&stream); else deflateEnd(&stream);
            return 3u;
        }
        for (size_t i = 0; i < amount; ++i) {
            if (ak_std_append_byte(destination, allocator, output[i]) != 0u) {
                if (decode) inflateEnd(&stream); else deflateEnd(&stream);
                return 4u;
            }
        }
        produced += (uint32_t)amount;
        if (status == Z_STREAM_END) finished = 1;
        else if (status != Z_OK || (!amount && !stream.avail_in && position == count)) {
            if (decode) inflateEnd(&stream); else deflateEnd(&stream);
            return decode ? 2u : 4u;
        }
    }
    if (decode) inflateEnd(&stream); else deflateEnd(&stream);
    return 0u;
}

uint32_t ak_std_compress(void *destination, const void *allocator, const void *source,
                         uint32_t offset, uint32_t count, uint32_t format) {
    return transform(destination, allocator, source, offset, count, format, UINT32_MAX, 0);
}

uint32_t ak_std_decompress(void *destination, const void *allocator, const void *source,
                           uint32_t offset, uint32_t count, uint32_t format, uint32_t limit) {
    return transform(destination, allocator, source, offset, count, format, limit, 1);
}
