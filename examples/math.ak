use std::math::vec2;
use std::math::vec3;
use std::math::dot3;
use std::math::cross3;
use std::math::matrix2;
fn main() -> u32 {
    let a = vec3(1.0f32, 0.0f32, 0.0f32);
    let b = vec3(0.0f32, 1.0f32, 0.0f32);
    let v = -a + 2 * b;
    let normal = cross3(a, b);
    let m = matrix2(1.0f32, 2.0f32, 3.0f32, 4.0f32);
    let p = m @ vec2(1, 2);
    if dot3(v, normal) == 0 and p == vec2(5, 11) and (m @ m).m01 == 10 {
        return 0;
    }
    return 1;
}
