//! Deterministic lightweight text-to-vector embedding for BDN search.

pub const EMBED_DIM: usize = 128;

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x1[REDACTED]1b3);
    }
    hash
}

fn fold_char(c: char) -> char {
    match c {
        'á' | 'à' | 'ä' | 'â' | 'Á' | 'À' | 'Ä' | 'Â' => 'a',
        'é' | 'è' | 'ë' | 'ê' | 'É' | 'È' | 'Ë' | 'Ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' | 'Í' | 'Ì' | 'Ï' | 'Î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' | 'Ó' | 'Ò' | 'Ö' | 'Ô' => 'o',
        'ú' | 'ù' | 'ü' | 'û' | 'Ú' | 'Ù' | 'Ü' | 'Û' => 'u',
        'ñ' | 'Ñ' => 'n',
        'ç' | 'Ç' => 'c',
        other => other.to_ascii_lowercase(),
    }
}

pub fn normalize_text(text: &str) -> String {
    text.chars().map(fold_char).collect()
}

fn tokens(text: &str) -> Vec<String> {
    let norm = normalize_text(text);
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in norm.chars() {
        if c.is_ascii_alphanumeric() {
            cur.push(c);
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn add_feature(vec: &mut [f32], feature: &str, weight: f32) {
    let h = fnv1a64(feature.as_bytes());
    let idx = (h as usize) % vec.len();
    let sign = if (h >> 8) & 1 == 0 { 1.0 } else { -1.0 };
    vec[idx] += sign * weight;
    let idx2 = ((h >> 17) as usize) % vec.len();
    let sign2 = if (h >> 24) & 1 == 0 { 1.0 } else { -1.0 };
    vec[idx2] += sign2 * (weight * 0.5);
}

/// Hashing trick over tokens, token bigrams and character trigrams.
pub fn embed_text(text: &str) -> Vec<f32> {
    let mut vec = vec![0.0f32; EMBED_DIM];
    let toks = tokens(text);
    for tok in &toks {
        add_feature(&mut vec, tok, 1.0);
        if tok.len() >= 3 {
            let chars: Vec<char> = tok.chars().collect();
            for w in chars.windows(3) {
                let gram: String = w.iter().collect();
                add_feature(&mut vec, &format!("#{gram}"), 0.35);
            }
        }
    }
    for pair in toks.windows(2) {
        add_feature(&mut vec, &format!("{} {}", pair[0], pair[1]), 0.7);
    }
    if toks.is_empty() {
        vec[0] = 1.0;
    }
    let mut norm = 0.0f32;
    for x in &vec {
        norm += x * x;
    }
    let norm = norm.sqrt();
    if norm > 1e-8 {
        for x in &mut vec {
            *x /= norm;
        }
    }
    vec
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedding_is_deterministic_and_normalized() {
        let a = embed_text("Factura cliente Acme");
        let b = embed_text("Factura cliente Acme");
        assert_eq!(a, b);
        assert_eq!(a.len(), EMBED_DIM);
        let n: f32 = a.iter().map(|x| x * x).sum::<f32>().sqrt();
        assert!((n - 1.0).abs() < 1e-4);
    }

    #[test]
    fn similar_queries_are_closer_than_unrelated() {
        let q = embed_text("ticket impresora oficina");
        let near = embed_text("incidencia impresora de oficina sin toner");
        let far = embed_text("presupuesto marketing trimestre");
        let dot = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>();
        assert!(dot(&q, &near) > dot(&q, &far));
    }
}
