use std::math::sqrt_f32;
pub struct Vec2f32 {
    x: f32, y: f32
}

pub struct Vec3f32 {
    x: f32, y: f32, z: f32
}

pub struct Vec4f32 {
    x: f32, y: f32, z: f32, w: f32
}

pub fn vec2(x: f32, y: f32) -> Vec2f32 {
    return Vec2f32 { x: x, y: y };
}

pub fn vec3(x: f32, y: f32, z: f32) -> Vec3f32 {
    return Vec3f32 { x: x, y: y, z: z };
}

pub fn vec4(x: f32, y: f32, z: f32, w: f32) -> Vec4f32 {
    return Vec4f32 { x: x, y: y, z: z, w: w };
}

pub fn dot2(a: Vec2f32, b: Vec2f32) -> f32 {
    return a.x * b.x + a.y * b.y;
}

pub fn dot3(a: Vec3f32, b: Vec3f32) -> f32 {
    return a.x * b.x + a.y * b.y + a.z * b.z;
}

pub fn dot4(a: Vec4f32, b: Vec4f32) -> f32 {
    return a.x * b.x + a.y * b.y + a.z * b.z + a.w * b.w;
}

pub fn cross3(a: Vec3f32, b: Vec3f32) -> Vec3f32 {
    return vec3(
        a.y * b.z - a.z * b.y,
        a.z * b.x - a.x * b.z,
        a.x * b.y - a.y * b.x,
    );
}

pub fn length2(v: Vec2f32) -> f32 effects(foreign) {
    return sqrt_f32(dot2(v, v));
}

pub fn length3(v: Vec3f32) -> f32 effects(foreign) {
    return sqrt_f32(dot3(v, v));
}

pub fn length4(v: Vec4f32) -> f32 effects(foreign) {
    return sqrt_f32(dot4(v, v));
}

pub fn normalize2(v: Vec2f32) -> Vec2f32 effects(foreign) {
    let length = length2(v);
    if length == 0.0f32 {
        return vec2(0.0f32, 0.0f32);
    }
    return v / length;
}

pub fn normalize3(v: Vec3f32) -> Vec3f32 effects(foreign) {
    let length = length3(v);
    if length == 0.0f32 {
        return vec3(0.0f32, 0.0f32, 0.0f32);
    }
    return v / length;
}

pub fn normalize4(v: Vec4f32) -> Vec4f32 effects(foreign) {
    let length = length4(v);
    if length == 0.0f32 {
        return vec4(0.0f32, 0.0f32, 0.0f32, 0.0f32);
    }
    return v / length;
}

pub fn lerp2(a: Vec2f32, b: Vec2f32, t: f32) -> Vec2f32 {
    return a + (b - a) * t;
}

pub fn lerp3(a: Vec3f32, b: Vec3f32, t: f32) -> Vec3f32 {
    return a + (b - a) * t;
}

pub fn lerp4(a: Vec4f32, b: Vec4f32, t: f32) -> Vec4f32 {
    return a + (b - a) * t;
}
