#include <math.h>
#include <stdint.h>

#define UNARY(name, function) \
    float ak_std_math_##name##_f32(float value) { return function##f(value); } \
    double ak_std_math_##name##_f64(double value) { return function(value); }

#define BINARY(name, function) \
    float ak_std_math_##name##_f32(float left, float right) { return function##f(left, right); } \
    double ak_std_math_##name##_f64(double left, double right) { return function(left, right); }

UNARY(abs, fabs)
UNARY(round, round)
UNARY(ceil, ceil)
UNARY(floor, floor)
UNARY(trunc, trunc)
UNARY(sqrt, sqrt)
UNARY(sin, sin)
UNARY(cos, cos)
UNARY(tan, tan)
UNARY(asin, asin)
UNARY(acos, acos)
UNARY(atan, atan)
UNARY(sinh, sinh)
UNARY(cosh, cosh)
UNARY(tanh, tanh)
UNARY(exp, exp)
UNARY(exp2, exp2)
UNARY(expm1, expm1)
UNARY(ln, log)
UNARY(log2, log2)
UNARY(log10, log10)
UNARY(log1p, log1p)
BINARY(atan2, atan2)
BINARY(pow, pow)

double ak_std_math_log_f64(double base, double value) {
    if (!isfinite(base) || base <= 0.0 || base == 1.0) {
        return NAN;
    }
    if (base == 2.0) {
        return log2(value);
    }
    if (base == 10.0) {
        return log10(value);
    }
    return log(value) / log(base);
}

float ak_std_math_log_f32(float base, float value) {
    return (float)ak_std_math_log_f64(base, value);
}

uint32_t ak_std_math_is_inf_f32(float value) { return isinf(value) != 0; }
uint32_t ak_std_math_is_inf_f64(double value) { return isinf(value) != 0; }
uint32_t ak_std_math_signbit_f32(float value) { return signbit(value) != 0; }
uint32_t ak_std_math_signbit_f64(double value) { return signbit(value) != 0; }
