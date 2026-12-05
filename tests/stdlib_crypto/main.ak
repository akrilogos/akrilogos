use std::bytes::append_byte;
use std::bytes::append_str;
use std::bytes::byte_at;
use std::bytes::byte_len;
use std::bytes::empty_byte_buffer;
use std::bytes::release_allocator;
use std::bytes::release_byte_buffer;
use std::bytes::system_allocator;
use std::crypto::AeadAlgorithm;
use std::crypto::aead_open;
use std::crypto::aead_seal;
use std::crypto::ed25519_public_key;
use std::crypto::ed25519_sign;
use std::crypto::ed25519_verify;
use std::crypto::timing_safe_equal;
use std::crypto::x25519_derive;
use std::crypto::x25519_public_key;
use std::hex::decode;
use std::num::eq_u32;
use std::num::wrapping_add_u32;

fn vectors['a](allocator: &'a Allocator, hex: Str) -> own ByteBuffer effects(allocate, foreign, release) {
    var encoded = empty_byte_buffer();
    var decoded = empty_byte_buffer();
    if append_str(borrow_mut(encoded), allocator, hex) is .Complete {
        if decode(borrow_mut(decoded), allocator, borrow(encoded), 0, byte_len(borrow(encoded))) is .Complete {}
    }
    release_byte_buffer(move(encoded));
    return move(decoded);
}

fn aead_case['a, 'v](allocator: &'a Allocator, data: &'v ByteBuffer, algorithm: AeadAlgorithm, nonce: u32, aad: u32, aad_count: u32, message: u32, count: u32, expected: u32) -> bool effects(allocate, foreign, release) {
    var sealed = empty_byte_buffer();
    var opened = empty_byte_buffer();
    let sealed_count = wrapping_add_u32(count, 16);
    var passed = append_byte(borrow_mut(sealed), allocator, 42);
    if !(aead_seal(borrow_mut(sealed), allocator, data, message, count, data, 0, data, nonce, data, aad, aad_count, algorithm) is .Complete) {
        passed = false;
    }
    if !(eq_u32(byte_len(borrow(sealed)), wrapping_add_u32(sealed_count, 1)) and eq_u32(byte_at(borrow(sealed), 0), 42) and timing_safe_equal(borrow(sealed), 1, data, expected, sealed_count) is .Equal) {
        passed = false;
    }
    if !append_byte(borrow_mut(opened), allocator, 43) {
        passed = false;
    }
    if !(aead_open(borrow_mut(opened), allocator, borrow(sealed), 1, sealed_count, data, 0, data, nonce, data, aad, aad_count, algorithm) is .Complete) {
        passed = false;
    }
    // Wrong nonce, wrong associated data, truncated tag, and out-of-range source.
    if !(aead_open(borrow_mut(opened), allocator, borrow(sealed), 1, sealed_count, data, 0, data, wrapping_add_u32(nonce, 1), data, aad, aad_count, algorithm) is .AuthenticationFailed) {
        passed = false;
    }
    if !(aead_open(borrow_mut(opened), allocator, borrow(sealed), 1, sealed_count, data, 0, data, nonce, data, aad, wrapping_add_u32(aad_count, 1), algorithm) is .AuthenticationFailed) {
        passed = false;
    }
    if !(aead_open(borrow_mut(opened), allocator, borrow(sealed), 1, 15, data, 0, data, nonce, data, aad, aad_count, algorithm) is .AuthenticationFailed) {
        passed = false;
    }
    if !(aead_open(borrow_mut(opened), allocator, borrow(sealed), 2, sealed_count, data, 0, data, nonce, data, aad, aad_count, algorithm) is .OutOfBounds) {
        passed = false;
    }
    if !(eq_u32(byte_len(borrow(opened)), wrapping_add_u32(count, 1)) and eq_u32(byte_at(borrow(opened), 0), 43) and timing_safe_equal(borrow(opened), 1, data, message, count) is .Equal) {
        passed = false;
    }
    release_byte_buffer(move(opened));
    release_byte_buffer(move(sealed));
    return passed;
}

fn aead_checks['a](allocator: &'a Allocator) -> u32 effects(allocate, foreign, release) {
    // Zero-key AES-GCM vectors for 128-, 192- and 256-bit keys, followed by the empty-message tag.
    let aes = vectors(allocator, "00000000000000000000000000000000000000000000000000000000000000000388dace60b6a392f328c2b971b2fe78ab6e47d42cec13bdf53a67b21257bddf98e7247c07f0fe411c267e4384b0f6002ff58d80033927ab8ef4d4587514f0fbcea7403d4d606b6e074ec5d3baf39d18d0d1c8a799996bf0265b98b5d48ab91958e2fccefa7e3061367f1d57a4e7455a");
    // RFC 8439 section 2.8.2, in key, nonce, AAD, plaintext, ciphertext, tag order.
    let chacha = vectors(allocator, "808182838485868788898a8b8c8d8e8f909192939495969798999a9b9c9d9e9f07000000404142434445464750515253c0c1c2c3c4c5c6c74c616469657320616e642047656e746c656d656e206f662074686520636c617373206f66202739393a204966204920636f756c64206f6666657220796f75206f6e6c79206f6e652074697020666f7220746865206675747572652c2073756e73637265656e20776f756c642062652069742ed31a8d34648e60db7b86afbc53ef7ec2a4aded51296e08fea9e2b5a736ee62d63dbea45e8ca9671282fafb69da92728b1a71de0a9e060b2905d6a5b67ecd3b3692ddbd7f2d778b8c9803aee328091b58fab324e4fad675945585808b4831d7bc3ff4def08e4b7a9de576d26586cec64b61161ae10b594f09e26a7e902ecbd0600691");
    var failure = 0u32;
    if !aead_case(allocator, borrow(aes), AeadAlgorithm::Aes128Gcm, 20, 32, 0, 0, 16, 32) { failure = 11; }
    if !aead_case(allocator, borrow(aes), AeadAlgorithm::Aes192Gcm, 20, 32, 0, 0, 16, 64) { failure = 12; }
    if !aead_case(allocator, borrow(aes), AeadAlgorithm::Aes256Gcm, 20, 32, 0, 0, 16, 96) { failure = 13; }
    if !aead_case(allocator, borrow(aes), AeadAlgorithm::Aes128Gcm, 20, 32, 0, 32, 0, 128) { failure = 14; }
    if !aead_case(allocator, borrow(chacha), AeadAlgorithm::ChaCha20Poly1305, 32, 44, 12, 56, 114, 170) { failure = 15; }
    release_byte_buffer(move(chacha));
    release_byte_buffer(move(aes));
    return failure;
}

fn signature_checks['a](allocator: &'a Allocator) -> u32 effects(allocate, foreign, release) {
    // RFC 8032 section 7.1, test 1.
    let data = vectors(allocator, "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511ae5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e065224901555fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b");
    var output = empty_byte_buffer();
    var failure = 0u32;
    if !(ed25519_public_key(borrow_mut(output), allocator, borrow(data), 0) is .Complete) { failure = 20; }
    if !(ed25519_sign(borrow_mut(output), allocator, borrow(data), 128, 0, borrow(data), 0) is .Complete) { failure = 21; }
    if !(eq_u32(byte_len(borrow(output)), 96) and timing_safe_equal(borrow(output), 0, borrow(data), 32, 96) is .Equal) { failure = 22; }
    if !(ed25519_verify(borrow(data), 128, 0, borrow(output), 0, borrow(output), 32) is .Valid) { failure = 23; }
    if !(ed25519_verify(borrow(data), 127, 1, borrow(output), 0, borrow(output), 32) is .InvalidSignature) { failure = 24; }
    if !(ed25519_verify(borrow(data), 128, 0, borrow(output), 0, borrow(output), 33) is .OutOfBounds) { failure = 25; }
    release_byte_buffer(move(output));
    release_byte_buffer(move(data));
    return failure;
}

fn agreement_checks['a](allocator: &'a Allocator) -> u32 effects(allocate, foreign, release) {
    // RFC 7748 section 6.1, in Alice private, Alice public, Bob public, secret order.
    let data = vectors(allocator, "77076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ab177fba51db92c2a8520f0098930a754748b7ddcb43ef75a0dbf3a0d26381af4eba4a98eaa9b4e6ade9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f4a5d9d5ba4ce2de1728e3bf480350f25e07e21c947d19e3376f09b3c1e1617420000000000000000000000000000000000000000000000000000000000000000");
    var output = empty_byte_buffer();
    var failure = 0u32;
    if !(x25519_public_key(borrow_mut(output), allocator, borrow(data), 0) is .Complete) { failure = 30; }
    if !(x25519_derive(borrow_mut(output), allocator, borrow(data), 0, borrow(data), 64) is .Complete) { failure = 31; }
    if !(x25519_derive(borrow_mut(output), allocator, borrow(data), 0, borrow(data), 128) is .BackendError) { failure = 32; }
    if !(eq_u32(byte_len(borrow(output)), 64) and timing_safe_equal(borrow(output), 0, borrow(data), 32, 32) is .Equal and timing_safe_equal(borrow(output), 32, borrow(data), 96, 32) is .Equal) { failure = 33; }
    release_byte_buffer(move(output));
    release_byte_buffer(move(data));
    return failure;
}

fn main() -> u32 effects(allocate, foreign, release) {
    let allocator = system_allocator();
    let aead = aead_checks(borrow(allocator));
    let signatures = signature_checks(borrow(allocator));
    let agreement = agreement_checks(borrow(allocator));
    release_allocator(move(allocator));
    if !eq_u32(aead, 0) { return aead; }
    if !eq_u32(signatures, 0) { return signatures; }
    return agreement;
}
