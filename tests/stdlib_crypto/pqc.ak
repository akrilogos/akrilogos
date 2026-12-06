use std::bytes::append_byte;
use std::bytes::append_str;
use std::bytes::byte_at;
use std::bytes::byte_len;
use std::bytes::clear_bytes;
use std::bytes::empty_byte_buffer;
use std::bytes::release_allocator;
use std::bytes::release_byte_buffer;
use std::bytes::replace_byte_range;
use std::bytes::system_allocator;
use std::crypto::MlKemAlgorithm;
use std::crypto::MlDsaAlgorithm;
use std::crypto::ml_kem_keygen;
use std::crypto::ml_kem_public_key;
use std::crypto::ml_kem_encapsulate;
use std::crypto::ml_kem_decapsulate;
use std::crypto::ml_dsa_keygen;
use std::crypto::ml_dsa_public_key;
use std::crypto::ml_dsa_sign;
use std::crypto::ml_dsa_verify;
use std::crypto::sha256;
use std::crypto::timing_safe_equal;
use std::hex::decode;
use std::num::eq_u32;
use std::num::wrapping_add_u32;

fn decode_hex['a](allocator: &'a Allocator, hex: Str) -> own ByteBuffer effects(allocate, foreign, release) {
    var text = empty_byte_buffer();
    var bytes = empty_byte_buffer();
    if append_str(borrow_mut(text), allocator, hex) is .Complete {
        if decode(borrow_mut(bytes), allocator, borrow(text), 0, byte_len(borrow(text))) is .Complete {}
    }
    release_byte_buffer(move(text));
    return move(bytes);
}

fn matches_hash['a, 'p](allocator: &'a Allocator, key: &'p ByteBuffer, length: u32, hex: Str) -> bool effects(allocate, foreign, release) {
    let expected = decode_hex(allocator, hex);
    var digest = empty_byte_buffer();
    let hashed = sha256(borrow_mut(digest), allocator, key, 0, length);
    let passed = hashed is .Complete and eq_u32(byte_len(key), length) and
        timing_safe_equal(borrow(digest), 0, borrow(expected), 0, 32) is .Equal;
    release_byte_buffer(move(digest));
    release_byte_buffer(move(expected));
    return passed;
}

fn kem['a](allocator: &'a Allocator, algorithm: MlKemAlgorithm, public_size: u32, ciphertext_size: u32, seed_hex: Str, hash: Str) -> bool effects(allocate, block, foreign, io, nondeterministic, release) {
    let vector = decode_hex(allocator, seed_hex);
    var public_key = empty_byte_buffer();
    var seed = empty_byte_buffer();
    var ciphertext = empty_byte_buffer();
    var secret = empty_byte_buffer();
    var opened = empty_byte_buffer();
    var ok = ml_kem_public_key(borrow_mut(public_key), allocator, borrow(vector), 0, algorithm) is .Complete and
        matches_hash(allocator, borrow(public_key), public_size, hash);
    clear_bytes(borrow_mut(public_key));
    ok = ok and append_byte(borrow_mut(seed), allocator, 42) and
        ml_kem_keygen(borrow_mut(public_key), borrow_mut(seed), allocator, algorithm) is .Complete and
        eq_u32(byte_len(borrow(seed)), 65) and eq_u32(byte_at(borrow(seed), 0), 42);
    ok = ok and append_byte(borrow_mut(ciphertext), allocator, 43) and
        ml_kem_encapsulate(borrow_mut(ciphertext), borrow_mut(secret), allocator, borrow(public_key), 0, algorithm) is .Complete and
        eq_u32(byte_len(borrow(ciphertext)), wrapping_add_u32(ciphertext_size, 1)) and
        eq_u32(byte_at(borrow(ciphertext), 0), 43) and eq_u32(byte_len(borrow(secret)), 32);
    ok = ok and ml_kem_decapsulate(borrow_mut(opened), allocator, borrow(ciphertext), 1, borrow(seed), 1, algorithm) is .Complete and
        timing_safe_equal(borrow(secret), 0, borrow(opened), 0, 32) is .Equal;
    ok = ok and ml_kem_decapsulate(borrow_mut(opened), allocator, borrow(ciphertext), 2, borrow(seed), 1, algorithm) is .OutOfBounds and
        eq_u32(byte_len(borrow(opened)), 32) and timing_safe_equal(borrow(secret), 0, borrow(opened), 0, 32) is .Equal;
    ok = ok and ml_kem_encapsulate(borrow_mut(ciphertext), borrow_mut(secret), allocator, borrow(public_key), 1, algorithm) is .OutOfBounds and
        eq_u32(byte_len(borrow(ciphertext)), wrapping_add_u32(ciphertext_size, 1)) and eq_u32(byte_len(borrow(secret)), 32);
    // A full-length modified ciphertext yields a different secret via implicit rejection.
    let replacement = if eq_u32(byte_at(borrow(ciphertext), 1), 42) { 0 } else { 42 };
    var changed = empty_byte_buffer();
    ok = ok and append_byte(borrow_mut(changed), allocator, replacement) and
        replace_byte_range(borrow_mut(ciphertext), allocator, 1, 1, borrow(changed), 0, 1) is .Complete and
        ml_kem_decapsulate(borrow_mut(opened), allocator, borrow(ciphertext), 1, borrow(seed), 1, algorithm) is .Complete and
        timing_safe_equal(borrow(secret), 0, borrow(opened), 32, 32) is .NotEqual;
    release_byte_buffer(move(changed));
    release_byte_buffer(move(opened));
    release_byte_buffer(move(secret));
    release_byte_buffer(move(ciphertext));
    release_byte_buffer(move(seed));
    release_byte_buffer(move(public_key));
    release_byte_buffer(move(vector));
    return ok;
}

fn dsa['a](allocator: &'a Allocator, algorithm: MlDsaAlgorithm, public_size: u32, signature_size: u32, seed_hex: Str, hash: Str) -> bool effects(allocate, block, foreign, io, nondeterministic, release) {
    let vector = decode_hex(allocator, seed_hex);
    var public_key = empty_byte_buffer();
    var seed = empty_byte_buffer();
    var signature = empty_byte_buffer();
    var data = empty_byte_buffer();
    var ok = ml_dsa_public_key(borrow_mut(public_key), allocator, borrow(vector), 0, algorithm) is .Complete and
        matches_hash(allocator, borrow(public_key), public_size, hash);
    clear_bytes(borrow_mut(public_key));
    ok = ok and ml_dsa_keygen(borrow_mut(public_key), borrow_mut(seed), allocator, algorithm) is .Complete and
        eq_u32(byte_len(borrow(seed)), 32) and eq_u32(byte_len(borrow(public_key)), public_size);
    ok = ok and append_str(borrow_mut(data), allocator, "messageA") is .Complete and
        append_byte(borrow_mut(data), allocator, 0) and append_byte(borrow_mut(signature), allocator, 42) and
        ml_dsa_sign(borrow_mut(signature), allocator, borrow(data), 0, 7, borrow(seed), 0, borrow(data), 7, 2, algorithm) is .Complete and
        eq_u32(byte_len(borrow(signature)), wrapping_add_u32(signature_size, 1)) and eq_u32(byte_at(borrow(signature), 0), 42);
    ok = ok and ml_dsa_verify(borrow(data), 0, 7, borrow(public_key), 0, borrow(signature), 1, borrow(data), 7, 2, algorithm) is .Valid and
        ml_dsa_verify(borrow(data), 0, 7, borrow(public_key), 0, borrow(signature), 1, borrow(data), 7, 1, algorithm) is .InvalidSignature and
        ml_dsa_verify(borrow(data), 1, 7, borrow(public_key), 0, borrow(signature), 1, borrow(data), 7, 2, algorithm) is .InvalidSignature and
        ml_dsa_verify(borrow(data), 0, 7, borrow(public_key), 0, borrow(signature), 2, borrow(data), 7, 2, algorithm) is .OutOfBounds;
    var context = empty_byte_buffer();
    var index: u32 = 0;
    while !eq_u32(index, 256) {
        if !append_byte(borrow_mut(context), allocator, 0) { ok = false; }
        index = wrapping_add_u32(index, 1);
    }
    ok = ok and ml_dsa_sign(borrow_mut(signature), allocator, borrow(data), 9, 0, borrow(seed), 0, borrow(context), 0, 256, algorithm) is .OutOfBounds and
        eq_u32(byte_len(borrow(signature)), wrapping_add_u32(signature_size, 1)) and
        ml_dsa_verify(borrow(data), 0, 7, borrow(public_key), 0, borrow(signature), 1, borrow(data), 7, 2, algorithm) is .Valid;
    clear_bytes(borrow_mut(signature));
    ok = ok and ml_dsa_sign(borrow_mut(signature), allocator, borrow(data), 9, 0, borrow(seed), 0, borrow(context), 1, 255, algorithm) is .Complete and
        ml_dsa_verify(borrow(data), 9, 0, borrow(public_key), 0, borrow(signature), 0, borrow(context), 1, 255, algorithm) is .Valid;
    release_byte_buffer(move(context));
    release_byte_buffer(move(data));
    release_byte_buffer(move(signature));
    release_byte_buffer(move(seed));
    release_byte_buffer(move(public_key));
    release_byte_buffer(move(vector));
    return ok;
}

fn run['a](allocator: &'a Allocator) -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    var output = empty_byte_buffer();
    var seed = empty_byte_buffer();
    let kem_support = ml_kem_keygen(borrow_mut(output), borrow_mut(seed), allocator, MlKemAlgorithm::MlKem768);
    let dsa_support = ml_dsa_keygen(borrow_mut(output), borrow_mut(seed), allocator, MlDsaAlgorithm::MlDsa65);
    let unchanged = eq_u32(byte_len(borrow(output)), 0) and eq_u32(byte_len(borrow(seed)), 0);
    release_byte_buffer(move(output));
    release_byte_buffer(move(seed));
    if kem_support is .Unsupported and dsa_support is .Unsupported and unchanged { return 77; }
    if !(kem_support is .Complete and dsa_support is .Complete) { return 1; }

    // NIST ACVP-Server gen-val fixtures ML-KEM-keyGen-FIPS203 and ML-DSA-keyGen-FIPS204,
    // internalProjection.json, tcId 1, 26 and 51. The expected values hash the raw public keys.
    if !kem(allocator, MlKemAlgorithm::MlKem512, 800, 768,
        "65c47c5081a788044013aebd3f969bb255f31333e028c5ea76aeb049ba086a67f79e9f443ea5c7a8e687ab79cf36ac521f40b777bb09730508baf649506e8cec",
        "0111e18260fb793ecf34f8475acc1d27bdb25a2efe48f1ef560f3b219b4de3f1") { return 2; }
    if !kem(allocator, MlKemAlgorithm::MlKem768, 1184, 1088,
        "662f991d44c84d2580dd89393968ec2ddd33b905195c3596ec5293cd714f78cbc843f5583d31b7593c28859da3a127764d124352b6a7cc5b87d74ffc22894e05",
        "1d36fae0368a910719b0a7f18524d0c4d4bad9f531a6b83d1b61ad2c37e1b165") { return 3; }
    if !kem(allocator, MlKemAlgorithm::MlKem1024, 1568, 1568,
        "7c8871d318c2c067887104c7e51c86d10f91ce1ebbfdc1c05584468e878d1114ef0634e59c78932b723a17fd4053a08b61ceaa9abef3b2b16e0d4babee33a2a0",
        "0dd1df69dfe2385da4c63d10126fac981f52e36658bdc95e1c718c6a34294fc7") { return 4; }
    if !dsa(allocator, MlDsaAlgorithm::MlDsa44, 1312, 2420,
        "0b12fa1c4d28bc2ee27d7973ae400991b26c7d97497b4f4eef66d2d945bdd22b",
        "a7c7d2055af14cf83f371b775bdc826a1f4c06ff753a141a9e99d15ddf27086b") { return 5; }
    if !dsa(allocator, MlDsaAlgorithm::MlDsa65, 1952, 3309,
        "89fa68c4fb91ef4b99881feec9c101b9b58387d20ac49067fcd0948ee63abdf7",
        "2e1ce7bf4fa9e8fe95222ee73e72656b3fda0c15b5f0fc0f5906f4a20254c9e7") { return 6; }
    if !dsa(allocator, MlDsaAlgorithm::MlDsa87, 2592, 4627,
        "8998d24ac3c5bc14f7a882db264ad148bda19ca0245b5ff3619c23886eaae8e8",
        "50fd0cb1bdcec5db75098c5acfd140cd0cf09ebae89b761fab699e549b81f8ef") { return 7; }
    return 0;
}

fn main() -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    let allocator = system_allocator();
    let result = run(borrow(allocator));
    release_allocator(move(allocator));
    return result;
}
