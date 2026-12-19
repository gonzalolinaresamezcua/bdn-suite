//! int8 quantization helpers.

use crate::error::{Error, Result};

pub const MAX_DIM: usize = 8192;

#[derive(Clone, Debug)]
pub struct Quantized {
    pub q: Vec<i8>,
    pub scale: f32,
    pub norm: f32,
}

pub fn check_dim(dim: usize) -> Result<u16> {
    if dim == 0 || dim > MAX_DIM {
        return Err(Error::InvalidArgument("dimension out of range"));
    }
    Ok(dim as u16)
}

/// Symmetric int8 quantization of an f32 vector.
pub fn quantize_f32(v: &[f32]) -> Result<Quantized> {
    check_dim(v.len())?;
    let mut max_abs = 0.0f32;
    let mut norm_sq = 0.0f32;
    for &x in v {
        if !x.is_finite() {
            return Err(Error::InvalidArgument("non-finite vector component"));
        }
        max_abs = max_abs.max(x.abs());
        norm_sq += x * x;
    }
    let scale = if max_abs < 1e-12 {
        1.0
    } else {
        max_abs / 127.0
    };
    let mut q = Vec::with_capacity(v.len());
    for &x in v {
        let qi = (x / scale).round().clamp(-127.0, 127.0) as i8;
        q.push(qi);
    }
    Ok(Quantized {
        q,
        scale,
        norm: norm_sq.sqrt(),
    })
}

/// Treat raw int8 components as already quantized (`scale = 1`).
pub fn from_i8(q: &[i8]) -> Result<Quantized> {
    check_dim(q.len())?;
    let mut norm_sq = 0.0f32;
    for &x in q {
        let xf = x as f32;
        norm_sq += xf * xf;
    }
    Ok(Quantized {
        q: q.to_vec(),
        scale: 1.0,
        norm: norm_sq.sqrt(),
    })
}

pub fn cosine_score(dot: i32, a: &Quantized, b_scale: f32, b_norm: f32) -> f32 {
    let denom = a.norm * b_norm;
    if denom < 1e-12 {
        0.0
    } else {
        (dot as f32) * a.scale * b_scale / denom
    }
}
