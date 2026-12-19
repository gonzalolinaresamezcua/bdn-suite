//! SIMD-friendly int8 dot product and top-k selection.

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use crate::quant::Quantized;

#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub rec_id: u32,
    pub score: f32,
}

#[derive(Clone, Copy)]
struct Candidate {
    score: f32,
    rec_id: u32,
}

impl PartialEq for Candidate {
    fn eq(&self, other: &Self) -> bool {
        self.score == other.score && self.rec_id == other.rec_id
    }
}
impl Eq for Candidate {}
impl PartialOrd for Candidate {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Candidate {
    fn cmp(&self, other: &Self) -> Ordering {
        // Min-heap by score: reverse the natural order.
        other
            .score
            .partial_cmp(&self.score)
            .unwrap_or(Ordering::Equal)
            .then_with(|| other.rec_id.cmp(&self.rec_id))
    }
}

/// int8 dot product accumulated into i32. Auto-vectorized scalar path plus AVX2.
#[inline]
pub fn dot_i8(a: &[i8], b: &[i8]) -> i32 {
    debug_assert_eq!(a.len(), b.len());
    #[cfg(target_arch = "x86_64")]
    {
        if is_x86_feature_detected!("avx2") {
            return unsafe { dot_i8_avx2(a, b) };
        }
    }
    dot_i8_scalar(a, b)
}

#[inline]
pub fn dot_i8_scalar(a: &[i8], b: &[i8]) -> i32 {
    let n = a.len();
    let mut acc: i32 = 0;
    let mut i = 0usize;
    while i + 8 <= n {
        acc += a[i] as i32 * b[i] as i32;
        acc += a[i + 1] as i32 * b[i + 1] as i32;
        acc += a[i + 2] as i32 * b[i + 2] as i32;
        acc += a[i + 3] as i32 * b[i + 3] as i32;
        acc += a[i + 4] as i32 * b[i + 4] as i32;
        acc += a[i + 5] as i32 * b[i + 5] as i32;
        acc += a[i + 6] as i32 * b[i + 6] as i32;
        acc += a[i + 7] as i32 * b[i + 7] as i32;
        i += 8;
    }
    while i < n {
        acc += a[i] as i32 * b[i] as i32;
        i += 1;
    }
    acc
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn dot_i8_avx2(a: &[i8], b: &[i8]) -> i32 {
    use std::arch::x86_64::*;
    let n = a.len();
    let mut i = 0usize;
    let mut acc = _mm256_setzero_si256();

    while i + 32 <= n {
        let va = _mm256_loadu_si256(a.as_ptr().add(i) as *const __m256i);
        let vb = _mm256_loadu_si256(b.as_ptr().add(i) as *const __m256i);

        let va_lo = _mm256_cvtepi8_epi16(_mm256_castsi256_si128(va));
        let vb_lo = _mm256_cvtepi8_epi16(_mm256_castsi256_si128(vb));
        let va_hi = _mm256_cvtepi8_epi16(_mm256_extracti128_si256(va, 1));
        let vb_hi = _mm256_cvtepi8_epi16(_mm256_extracti128_si256(vb, 1));

        acc = _mm256_add_epi32(acc, _mm256_madd_epi16(va_lo, vb_lo));
        acc = _mm256_add_epi32(acc, _mm256_madd_epi16(va_hi, vb_hi));
        i += 32;
    }

    let mut lanes = [0i32; 8];
    _mm256_storeu_si256(lanes.as_mut_ptr() as *mut __m256i, acc);
    let mut sum = lanes.iter().copied().sum::<i32>();
    while i < n {
        sum += *a.get_unchecked(i) as i32 * *b.get_unchecked(i) as i32;
        i += 1;
    }
    sum
}

pub struct TopK {
    k: usize,
    heap: BinaryHeap<Candidate>,
}

impl TopK {
    pub fn new(k: usize) -> Self {
        Self {
            k,
            heap: BinaryHeap::with_capacity(k.saturating_add(1)),
        }
    }

    pub fn push(&mut self, rec_id: u32, score: f32) {
        if self.k == 0 {
            return;
        }
        if self.heap.len() < self.k {
            self.heap.push(Candidate { score, rec_id });
            return;
        }
        if let Some(worst) = self.heap.peek() {
            if score > worst.score || (score == worst.score && rec_id < worst.rec_id) {
                self.heap.pop();
                self.heap.push(Candidate { score, rec_id });
            }
        }
    }

    pub fn into_sorted(self) -> Vec<Hit> {
        let mut hits: Vec<Hit> = self
            .heap
            .into_iter()
            .map(|c| Hit {
                rec_id: c.rec_id,
                score: c.score,
            })
            .collect();
        hits.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(Ordering::Equal)
                .then_with(|| a.rec_id.cmp(&b.rec_id))
        });
        hits
    }
}

pub fn score_against(
    query: &Quantized,
    stored_q: &[i8],
    stored_scale: f32,
    stored_norm: f32,
) -> f32 {
    let dot = dot_i8(&query.q, stored_q);
    crate::quant::cosine_score(dot, query, stored_scale, stored_norm)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scalar_matches_avx_and_naive() {
        let a: Vec<i8> = (0..384).map(|i| ((i * 17) % 255) as i8).collect();
        let b: Vec<i8> = (0..384).map(|i| ((i * 31) % 255) as i8).collect();
        let naive: i32 = a.iter().zip(&b).map(|(x, y)| *x as i32 * *y as i32).sum();
        assert_eq!(dot_i8_scalar(&a, &b), naive);
        assert_eq!(dot_i8(&a, &b), naive);
    }

    #[test]
    fn topk_keeps_best() {
        let mut t = TopK::new(2);
        t.push(1, 0.1);
        t.push(2, 0.9);
        t.push(3, 0.5);
        let hits = t.into_sorted();
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].rec_id, 2);
        assert_eq!(hits[1].rec_id, 3);
    }
}
