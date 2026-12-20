pub struct Matrix2f32 {
    m00: f32, m01: f32, m10: f32, m11: f32
}

pub fn matrix2(a: f32, b: f32, c: f32, d: f32) -> Matrix2f32 {
    return Matrix2f32 { m00: a, m01: b, m10: c, m11: d };
}

pub fn matrix2_mul(a: Matrix2f32, b: Matrix2f32) -> Matrix2f32 {
    return a @ b;
}

pub fn matrix2_transpose(a: Matrix2f32) -> Matrix2f32 {
    return matrix2(a.m00, a.m10, a.m01, a.m11);
}

pub fn matrix2_det(a: Matrix2f32) -> f32 {
    return a.m00 * a.m11 - a.m01 * a.m10;
}

pub fn matrix2_inverse(a: Matrix2f32) -> Matrix2f32 {
    let determinant = matrix2_det(a);
    return matrix2(
        a.m11 / determinant,
        -(a.m01 / determinant),
        -(a.m10 / determinant),
        a.m00 / determinant,
    );
}

pub fn matrix2_symmetric(a: f32, b: f32, c: f32) -> Matrix2f32 {
    return matrix2(a, b, b, c);
}

pub fn matrix2_trace(a: Matrix2f32) -> f32 {
    return a.m00 + a.m11;
}
