/// 随机数来源。服务端用系统随机数，模拟和测试用 [`SeededRng`] 或按顺序吐固定值的实现。
pub trait Rng {
    /// [0, 1) 之间的随机数
    fn next_f64(&mut self) -> f64;
}

impl<R: Rng + ?Sized> Rng for &mut R {
    fn next_f64(&mut self) -> f64 {
        (**self).next_f64()
    }
}

/// 可重复的随机数（SplitMix64）：同一个种子每次出同样的序列，模拟和测试用
#[derive(Debug, Clone)]
pub struct SeededRng {
    state: u64,
}

impl SeededRng {
    pub fn new(seed: u64) -> Self {
        SeededRng { state: seed }
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

impl Rng for SeededRng {
    fn next_f64(&mut self) -> f64 {
        // 取高 53 位，正好是 f64 的精度
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// 在 0..n 里等概率取一个；n 必须大于 0
pub(crate) fn pick_index(rng: &mut impl Rng, n: usize) -> usize {
    debug_assert!(n > 0);
    ((rng.next_f64() * n as f64) as usize).min(n - 1)
}

/// 按权重取一个下标；权重全是 0 时取最后一个
pub(crate) fn pick_weighted(rng: &mut impl Rng, weights: &[u32]) -> usize {
    let total: f64 = weights.iter().map(|&w| f64::from(w)).sum();
    let mut r = rng.next_f64() * total;
    for (i, &w) in weights.iter().enumerate() {
        let w = f64::from(w);
        if r < w {
            return i;
        }
        r -= w;
    }
    weights.len() - 1
}

/// 在 min..=max 里等概率取一个整数
pub(crate) fn pick_between(rng: &mut impl Rng, min: i64, max: i64) -> i64 {
    let span = usize::try_from(max - min + 1).unwrap_or(1);
    min + pick_index(rng, span) as i64
}
