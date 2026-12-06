use std::bytes::ByteRangeComparison;

pub enum CryptoResult {
    Complete, OutOfBounds, LimitExceeded, AllocationFailed, BackendError
}

pub enum AeadAlgorithm { Aes128Gcm, Aes192Gcm, Aes256Gcm, ChaCha20Poly1305 }
pub enum AeadResult {
    Complete, OutOfBounds, LimitExceeded, AllocationFailed, BackendError, AuthenticationFailed
}
pub enum VerifyResult { Valid, InvalidSignature, OutOfBounds, BackendError }

extern "c" fn ak_std_crypto_sha256['d, 'a, 's](destination: &'d mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32) -> u32 effects(allocate, foreign);
extern "c" fn ak_std_crypto_sha512['d, 'a, 's](destination: &'d mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32) -> u32 effects(allocate, foreign);
extern "c" fn ak_std_crypto_hmac_sha256['d, 'a, 's, 'k](destination: &'d mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32, key: &'k ByteBuffer, key_offset: u32, key_count: u32) -> u32 effects(allocate, foreign);
extern "c" fn ak_std_crypto_append_random['d, 'a](destination: &'d mut ByteBuffer, allocator: &'a Allocator, count: u32) -> u32 effects(allocate, block, foreign, io, nondeterministic);
extern "c" fn ak_std_crypto_timing_safe_equal['l, 'r](left: &'l ByteBuffer, left_offset: u32, right: &'r ByteBuffer, right_offset: u32, count: u32) -> u32 effects(foreign);
extern "c" fn ak_std_crypto_aead['d, 'a, 's, 'k, 'n, 'b](
    destination: &'d mut ByteBuffer,
    allocator: &'a Allocator,
    source: &'s ByteBuffer,
    offset: u32,
    count: u32,
    key: &'k ByteBuffer,
    key_offset: u32,
    nonce: &'n ByteBuffer,
    nonce_offset: u32,
    aad: &'b ByteBuffer,
    aad_offset: u32,
    aad_count: u32,
    algorithm: u32,
    seal: u32,
) -> u32 effects(allocate, foreign);
extern "c" fn ak_std_crypto_ed25519_public_key['d, 'a, 'k](destination: &'d mut ByteBuffer, allocator: &'a Allocator, seed: &'k ByteBuffer, seed_offset: u32) -> u32 effects(allocate, foreign);
extern "c" fn ak_std_crypto_ed25519_sign['d, 'a, 's, 'k](destination: &'d mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32, seed: &'k ByteBuffer, seed_offset: u32) -> u32 effects(allocate, foreign);
extern "c" fn ak_std_crypto_ed25519_verify['s, 'k, 'g](source: &'s ByteBuffer, offset: u32, count: u32, public_key: &'k ByteBuffer, key_offset: u32, signature: &'g ByteBuffer, signature_offset: u32) -> u32 effects(allocate, foreign);
extern "c" fn ak_std_crypto_x25519_public_key['d, 'a, 'k](destination: &'d mut ByteBuffer, allocator: &'a Allocator, private_key: &'k ByteBuffer, key_offset: u32) -> u32 effects(allocate, foreign);
extern "c" fn ak_std_crypto_x25519_derive['d, 'a, 'k, 'p](destination: &'d mut ByteBuffer, allocator: &'a Allocator, private_key: &'k ByteBuffer, key_offset: u32, peer_public_key: &'p ByteBuffer, peer_offset: u32) -> u32 effects(allocate, foreign);

fn crypto_result(status: u32) -> CryptoResult {
    if primitive_eq_u32(status, 0) {
        return CryptoResult::Complete;
    }
    if primitive_eq_u32(status, 1) {
        return CryptoResult::OutOfBounds;
    }
    if primitive_eq_u32(status, 2) {
        return CryptoResult::LimitExceeded;
    }
    if primitive_eq_u32(status, 3) {
        return CryptoResult::AllocationFailed;
    } else {
        return CryptoResult::BackendError;
    }
}

fn aead_algorithm_code(algorithm: AeadAlgorithm) -> u32 {
    match algorithm {
        .Aes128Gcm { return 0; }
        .Aes192Gcm { return 1; }
        .Aes256Gcm { return 2; }
        .ChaCha20Poly1305 { return 3; }
    }
}

fn aead_result(status: u32) -> AeadResult {
    if primitive_eq_u32(status, 5) {
        return AeadResult::AuthenticationFailed;
    }
    match crypto_result(status) {
        .Complete { return AeadResult::Complete; }
        .OutOfBounds { return AeadResult::OutOfBounds; }
        .LimitExceeded { return AeadResult::LimitExceeded; }
        .AllocationFailed { return AeadResult::AllocationFailed; }
        .BackendError { return AeadResult::BackendError; }
    }
}

pub fn sha256['d, 'a, 's](destination: &'d mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32) -> CryptoResult effects(allocate, foreign) {
    return crypto_result(unsafe { ak_std_crypto_sha256(move(destination), allocator, source, offset, count) });
}

pub fn sha512['d, 'a, 's](destination: &'d mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32) -> CryptoResult effects(allocate, foreign) {
    return crypto_result(unsafe { ak_std_crypto_sha512(move(destination), allocator, source, offset, count) });
}

pub fn hmac_sha256['d, 'a, 's, 'k](destination: &'d mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32, key: &'k ByteBuffer, key_offset: u32, key_count: u32) -> CryptoResult effects(allocate, foreign) {
    return crypto_result(unsafe { ak_std_crypto_hmac_sha256(move(destination), allocator, source, offset, count, key, key_offset, key_count) });
}

pub fn append_random['d, 'a](destination: &'d mut ByteBuffer, allocator: &'a Allocator, count: u32) -> CryptoResult effects(allocate, block, foreign, io, nondeterministic) {
    return crypto_result(unsafe { ak_std_crypto_append_random(move(destination), allocator, count) });
}

pub fn timing_safe_equal['l, 'r](left: &'l ByteBuffer, left_offset: u32, right: &'r ByteBuffer, right_offset: u32, count: u32) -> ByteRangeComparison effects(foreign) {
    let status = unsafe { ak_std_crypto_timing_safe_equal(left, left_offset, right, right_offset, count) };
    if primitive_eq_u32(status, 0) {
        return ByteRangeComparison::Equal;
    }
    if primitive_eq_u32(status, 1) {
        return ByteRangeComparison::NotEqual;
    } else {
        return ByteRangeComparison::OutOfBounds;
    }
}

pub fn aead_seal['d, 'a, 's, 'k, 'n, 'b](
    destination: &'d mut ByteBuffer,
    allocator: &'a Allocator,
    source: &'s ByteBuffer,
    offset: u32,
    count: u32,
    key: &'k ByteBuffer,
    key_offset: u32,
    nonce: &'n ByteBuffer,
    nonce_offset: u32,
    aad: &'b ByteBuffer,
    aad_offset: u32,
    aad_count: u32,
    algorithm: AeadAlgorithm,
) -> AeadResult effects(allocate, foreign) {
    return aead_result(unsafe { ak_std_crypto_aead(move(destination), allocator, source, offset, count, key, key_offset, nonce, nonce_offset, aad, aad_offset, aad_count, aead_algorithm_code(algorithm), 1) });
}

pub fn aead_open['d, 'a, 's, 'k, 'n, 'b](
    destination: &'d mut ByteBuffer,
    allocator: &'a Allocator,
    source: &'s ByteBuffer,
    offset: u32,
    count: u32,
    key: &'k ByteBuffer,
    key_offset: u32,
    nonce: &'n ByteBuffer,
    nonce_offset: u32,
    aad: &'b ByteBuffer,
    aad_offset: u32,
    aad_count: u32,
    algorithm: AeadAlgorithm,
) -> AeadResult effects(allocate, foreign) {
    return aead_result(unsafe { ak_std_crypto_aead(move(destination), allocator, source, offset, count, key, key_offset, nonce, nonce_offset, aad, aad_offset, aad_count, aead_algorithm_code(algorithm), 0) });
}

pub fn ed25519_public_key['d, 'a, 'k](destination: &'d mut ByteBuffer, allocator: &'a Allocator, seed: &'k ByteBuffer, seed_offset: u32) -> CryptoResult effects(allocate, foreign) {
    return crypto_result(unsafe { ak_std_crypto_ed25519_public_key(move(destination), allocator, seed, seed_offset) });
}

pub fn ed25519_sign['d, 'a, 's, 'k](destination: &'d mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32, seed: &'k ByteBuffer, seed_offset: u32) -> CryptoResult effects(allocate, foreign) {
    return crypto_result(unsafe { ak_std_crypto_ed25519_sign(move(destination), allocator, source, offset, count, seed, seed_offset) });
}

pub fn ed25519_verify['s, 'k, 'g](source: &'s ByteBuffer, offset: u32, count: u32, public_key: &'k ByteBuffer, key_offset: u32, signature: &'g ByteBuffer, signature_offset: u32) -> VerifyResult effects(allocate, foreign) {
    let status = unsafe { ak_std_crypto_ed25519_verify(source, offset, count, public_key, key_offset, signature, signature_offset) };
    if primitive_eq_u32(status, 0) {
        return VerifyResult::Valid;
    }
    if primitive_eq_u32(status, 1) {
        return VerifyResult::OutOfBounds;
    }
    if primitive_eq_u32(status, 5) {
        return VerifyResult::InvalidSignature;
    } else {
        return VerifyResult::BackendError;
    }
}

pub fn x25519_public_key['d, 'a, 'k](destination: &'d mut ByteBuffer, allocator: &'a Allocator, private_key: &'k ByteBuffer, key_offset: u32) -> CryptoResult effects(allocate, foreign) {
    return crypto_result(unsafe { ak_std_crypto_x25519_public_key(move(destination), allocator, private_key, key_offset) });
}

pub fn x25519_derive['d, 'a, 'k, 'p](destination: &'d mut ByteBuffer, allocator: &'a Allocator, private_key: &'k ByteBuffer, key_offset: u32, peer_public_key: &'p ByteBuffer, peer_offset: u32) -> CryptoResult effects(allocate, foreign) {
    return crypto_result(unsafe { ak_std_crypto_x25519_derive(move(destination), allocator, private_key, key_offset, peer_public_key, peer_offset) });
}

pub enum MlKemAlgorithm { MlKem512, MlKem768, MlKem1024 }
pub enum MlDsaAlgorithm { MlDsa44, MlDsa65, MlDsa87 }
pub enum PqcResult {
    Complete, OutOfBounds, LimitExceeded, AllocationFailed, BackendError, Unsupported
}
pub enum PqcVerifyResult { Valid, InvalidSignature, OutOfBounds, BackendError, Unsupported }


extern "c" fn ak_std_crypto_ml_kem_keygen['p, 's, 'a](
    public_key: &'p mut ByteBuffer,
    seed: &'s mut ByteBuffer,
    allocator: &'a Allocator,
    algorithm: u32,
) -> u32 effects(allocate, block, foreign, io, nondeterministic);

extern "c" fn ak_std_crypto_ml_kem_public_key['d, 'a, 'k](
    destination: &'d mut ByteBuffer,
    allocator: &'a Allocator,
    seed: &'k ByteBuffer,
    seed_offset: u32,
    algorithm: u32,
) -> u32 effects(allocate, block, foreign, io, nondeterministic);

extern "c" fn ak_std_crypto_ml_kem_encapsulate['c, 's, 'a, 'k](
    ciphertext: &'c mut ByteBuffer,
    secret: &'s mut ByteBuffer,
    allocator: &'a Allocator,
    public_key: &'k ByteBuffer,
    key_offset: u32,
    algorithm: u32,
) -> u32 effects(allocate, block, foreign, io, nondeterministic);

extern "c" fn ak_std_crypto_ml_kem_decapsulate['d, 'a, 'c, 'k](
    destination: &'d mut ByteBuffer,
    allocator: &'a Allocator,
    ciphertext: &'c ByteBuffer,
    ciphertext_offset: u32,
    seed: &'k ByteBuffer,
    seed_offset: u32,
    algorithm: u32,
) -> u32 effects(allocate, block, foreign, io, nondeterministic);

extern "c" fn ak_std_crypto_ml_dsa_keygen['p, 's, 'a](
    public_key: &'p mut ByteBuffer,
    seed: &'s mut ByteBuffer,
    allocator: &'a Allocator,
    algorithm: u32,
) -> u32 effects(allocate, block, foreign, io, nondeterministic);

extern "c" fn ak_std_crypto_ml_dsa_public_key['d, 'a, 'k](
    destination: &'d mut ByteBuffer,
    allocator: &'a Allocator,
    seed: &'k ByteBuffer,
    seed_offset: u32,
    algorithm: u32,
) -> u32 effects(allocate, foreign);

extern "c" fn ak_std_crypto_ml_dsa_sign['d, 'a, 's, 'k, 'x](
    destination: &'d mut ByteBuffer,
    allocator: &'a Allocator,
    source: &'s ByteBuffer,
    offset: u32,
    count: u32,
    seed: &'k ByteBuffer,
    seed_offset: u32,
    context: &'x ByteBuffer,
    context_offset: u32,
    context_count: u32,
    algorithm: u32,
) -> u32 effects(allocate, block, foreign, io, nondeterministic);

extern "c" fn ak_std_crypto_ml_dsa_verify['s, 'k, 'g, 'x](
    source: &'s ByteBuffer,
    offset: u32,
    count: u32,
    public_key: &'k ByteBuffer,
    key_offset: u32,
    signature: &'g ByteBuffer,
    signature_offset: u32,
    context: &'x ByteBuffer,
    context_offset: u32,
    context_count: u32,
    algorithm: u32,
) -> u32 effects(allocate, foreign);

fn ml_kem_code(algorithm: MlKemAlgorithm) -> u32 {
    match algorithm {
        .MlKem512 { return 0; }
        .MlKem768 { return 1; }
        .MlKem1024 { return 2; }
    }
}

fn ml_dsa_code(algorithm: MlDsaAlgorithm) -> u32 {
    match algorithm {
        .MlDsa44 { return 0; }
        .MlDsa65 { return 1; }
        .MlDsa87 { return 2; }
    }
}

fn pqc_result(status: u32) -> PqcResult {
    if primitive_eq_u32(status, 6) {
        return PqcResult::Unsupported;
    }
    match crypto_result(status) {
        .Complete { return PqcResult::Complete; }
        .OutOfBounds { return PqcResult::OutOfBounds; }
        .LimitExceeded { return PqcResult::LimitExceeded; }
        .AllocationFailed { return PqcResult::AllocationFailed; }
        .BackendError { return PqcResult::BackendError; }
    }
}

fn pqc_verify_result(status: u32) -> PqcVerifyResult {
    if primitive_eq_u32(status, 0) {
        return PqcVerifyResult::Valid;
    }
    if primitive_eq_u32(status, 1) {
        return PqcVerifyResult::OutOfBounds;
    }
    if primitive_eq_u32(status, 5) {
        return PqcVerifyResult::InvalidSignature;
    }
    if primitive_eq_u32(status, 6) {
        return PqcVerifyResult::Unsupported;
    } else {
        return PqcVerifyResult::BackendError;
    }
}

pub fn ml_kem_keygen['p, 's, 'a](
    public_key: &'p mut ByteBuffer,
    seed: &'s mut ByteBuffer,
    allocator: &'a Allocator,
    algorithm: MlKemAlgorithm,
) -> PqcResult effects(allocate, block, foreign, io, nondeterministic) {
    return pqc_result(unsafe {
        ak_std_crypto_ml_kem_keygen(move(public_key), move(seed), allocator, ml_kem_code(algorithm))
    });
}

pub fn ml_kem_public_key['d, 'a, 'k](
    destination: &'d mut ByteBuffer,
    allocator: &'a Allocator,
    seed: &'k ByteBuffer,
    seed_offset: u32,
    algorithm: MlKemAlgorithm,
) -> PqcResult effects(allocate, block, foreign, io, nondeterministic) {
    return pqc_result(unsafe {
        ak_std_crypto_ml_kem_public_key(move(destination), allocator, seed, seed_offset, ml_kem_code(algorithm))
    });
}

pub fn ml_kem_encapsulate['c, 's, 'a, 'k](
    ciphertext: &'c mut ByteBuffer,
    secret: &'s mut ByteBuffer,
    allocator: &'a Allocator,
    public_key: &'k ByteBuffer,
    key_offset: u32,
    algorithm: MlKemAlgorithm,
) -> PqcResult effects(allocate, block, foreign, io, nondeterministic) {
    return pqc_result(unsafe {
        ak_std_crypto_ml_kem_encapsulate(move(ciphertext), move(secret), allocator, public_key, key_offset, ml_kem_code(algorithm))
    });
}

pub fn ml_kem_decapsulate['d, 'a, 'c, 'k](
    destination: &'d mut ByteBuffer,
    allocator: &'a Allocator,
    ciphertext: &'c ByteBuffer,
    ciphertext_offset: u32,
    seed: &'k ByteBuffer,
    seed_offset: u32,
    algorithm: MlKemAlgorithm,
) -> PqcResult effects(allocate, block, foreign, io, nondeterministic) {
    return pqc_result(unsafe {
        ak_std_crypto_ml_kem_decapsulate(move(destination), allocator, ciphertext, ciphertext_offset, seed, seed_offset, ml_kem_code(algorithm))
    });
}

pub fn ml_dsa_keygen['p, 's, 'a](
    public_key: &'p mut ByteBuffer,
    seed: &'s mut ByteBuffer,
    allocator: &'a Allocator,
    algorithm: MlDsaAlgorithm,
) -> PqcResult effects(allocate, block, foreign, io, nondeterministic) {
    return pqc_result(unsafe {
        ak_std_crypto_ml_dsa_keygen(move(public_key), move(seed), allocator, ml_dsa_code(algorithm))
    });
}

pub fn ml_dsa_public_key['d, 'a, 'k](
    destination: &'d mut ByteBuffer,
    allocator: &'a Allocator,
    seed: &'k ByteBuffer,
    seed_offset: u32,
    algorithm: MlDsaAlgorithm,
) -> PqcResult effects(allocate, foreign) {
    return pqc_result(unsafe {
        ak_std_crypto_ml_dsa_public_key(move(destination), allocator, seed, seed_offset, ml_dsa_code(algorithm))
    });
}

pub fn ml_dsa_sign['d, 'a, 's, 'k, 'x](
    destination: &'d mut ByteBuffer,
    allocator: &'a Allocator,
    source: &'s ByteBuffer,
    offset: u32,
    count: u32,
    seed: &'k ByteBuffer,
    seed_offset: u32,
    context: &'x ByteBuffer,
    context_offset: u32,
    context_count: u32,
    algorithm: MlDsaAlgorithm,
) -> PqcResult effects(allocate, block, foreign, io, nondeterministic) {
    return pqc_result(unsafe {
        ak_std_crypto_ml_dsa_sign(move(destination), allocator, source, offset, count, seed, seed_offset, context, context_offset, context_count, ml_dsa_code(algorithm))
    });
}

pub fn ml_dsa_verify['s, 'k, 'g, 'x](
    source: &'s ByteBuffer,
    offset: u32,
    count: u32,
    public_key: &'k ByteBuffer,
    key_offset: u32,
    signature: &'g ByteBuffer,
    signature_offset: u32,
    context: &'x ByteBuffer,
    context_offset: u32,
    context_count: u32,
    algorithm: MlDsaAlgorithm,
) -> PqcVerifyResult effects(allocate, foreign) {
    return pqc_verify_result(unsafe {
        ak_std_crypto_ml_dsa_verify(source, offset, count, public_key, key_offset, signature, signature_offset, context, context_offset, context_count, ml_dsa_code(algorithm))
    });
}
