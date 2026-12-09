//! mulberry32 随机数，与原型 index.html 中的 `mulberry32` 逐位一致。

/// 确定性伪随机数生成器。状态只有一个 u32，同种子同序列。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rng {
    a: u32,
}

impl Rng {
    pub fn new(seed: u32) -> Self {
        Rng { a: seed }
    }

    /// 返回下一个 32 位无符号整数（与 JS 版本除以 2^32 之前的值一致）。
    pub fn next_u32(&mut self) -> u32 {
        self.a = self.a.wrapping_add(0x6D2B_79F5);
        let mut t = (self.a ^ (self.a >> 15)).wrapping_mul(1 | self.a);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        t ^ (t >> 14)
    }

    /// 返回 [0, n) 内的整数。n 为 0 时返回 0。
    pub fn below(&mut self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        self.next_u32() % n
    }

    /// [0, 1) 的浮点随机数，与原型 `r()`（mulberry32 的 32 位结果除以 2^32）逐位一致。
    /// 设置环境变量 SIM_DRAWS=1 时把每次消耗打到 stderr（比对调试用）。
    pub fn frac(&mut self) -> f64 {
        let v = f64::from(self.next_u32()) / 4294967296.0;
        #[cfg(not(target_arch = "wasm32"))]
        if std::env::var_os("SIM_DRAWS").is_some() {
            eprintln!("draw {v}");
        }
        v
    }

    /// 原型里 `Math.floor(r() * n)` 的逐位一致实现（数组取下标的通用写法）。
    /// 与 `below`（取模）在一般情况下结果不同，移植玩法时必须用这个。
    /// n 为 0 时结果恒为 0，但照样消耗一次随机数（JS 会先算 r()）。
    pub fn js_below(&mut self, n: u32) -> u32 {
        (self.frac() * f64::from(n)) as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seed_one_matches_prototype() {
        let mut r = Rng::new(1);
        assert_eq!(r.next_u32(), 2_693_262_067);
        assert_eq!(r.next_u32(), 11_749_833);
        assert_eq!(r.next_u32(), 2_265_367_787);
    }

    #[test]
    fn same_seed_same_sequence() {
        let mut x = Rng::new(42);
        let mut y = Rng::new(42);
        for _ in 0..100 {
            assert_eq!(x.next_u32(), y.next_u32());
        }
    }

    #[test]
    fn below_zero_is_zero() {
        assert_eq!(Rng::new(7).below(0), 0);
    }

    #[test]
    fn frac_and_js_below_match_js_floor_semantics() {
        // 种子 1 的前三个 32 位输出是 2693262067、11749833、2265367787（见上面的测试）。
        // 第一个被 frac() 用掉；之后：
        // Math.floor(11749833/2^32 * 3) = 0，Math.floor(2265367787/2^32 * 5) = 2。
        let mut r = Rng::new(1);
        assert!((r.frac() - 2693262067.0 / 4294967296.0).abs() < 1e-12);
        assert_eq!(r.js_below(3), 0);
        assert_eq!(r.js_below(5), 2);
    }
}
