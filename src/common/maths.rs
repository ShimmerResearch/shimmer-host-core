//! Arithmetic as the Java driver does it, where Rust's own would round differently.

/// Math.pow(x, n) for n = 2, 3, 4, rounded once, as Math.pow is. Some fits cancel terms of some
/// 10^5 down to a percentage, so a power rounded twice, as `powf` or repeated multiplication may
/// give, moves the result by about 1e-10. The square is kept exactly as a double-double (hi + lo)
/// and multiplied out with fused multiply-adds.
pub fn math_pow(x: f64, n: u32) -> f64 {
    let hi = x * x;
    let lo = x.mul_add(x, -hi);
    match n {
        2 => hi,
        3 => {
            let p = hi * x;
            p + (hi.mul_add(x, -p) + lo * x)
        }
        4 => {
            let p = hi * hi;
            p + (hi.mul_add(hi, -p) + 2.0 * hi * lo)
        }
        _ => unreachable!("only squares, cubes and fourth powers"),
    }
}
