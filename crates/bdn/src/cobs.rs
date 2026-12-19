//! Consistent Overhead Byte Stuffing.
//!
//! Encoded output never contains `0x00`. On disk, `0x00` is reserved exclusively
//! as the frame delimiter.

use crate::error::{Error, Result};

/// Encode `input` into `output`. `output` is cleared first.
/// The encoded buffer never contains a `0x00` byte.
pub fn encode(input: &[u8], output: &mut Vec<u8>) {
    output.clear();
    encode_append(input, output);
}

/// Append a COBS encoding of `input` to `output` without clearing it.
pub fn encode_append(input: &[u8], output: &mut Vec<u8>) {
    output.reserve(input.len() + input.len() / 254 + 2);

    let mut code_idx = output.len();
    output.push(0);
    let mut code: u8 = 1;

    for &byte in input {
        if byte == 0 {
            output[code_idx] = code;
            code_idx = output.len();
            output.push(0);
            code = 1;
        } else {
            output.push(byte);
            code = code.wrapping_add(1);
            if code == 0xFF {
                output[code_idx] = code;
                code_idx = output.len();
                output.push(0);
                code = 1;
            }
        }
    }
    output[code_idx] = code;
}

/// Decode a COBS frame (without the trailing delimiter).
pub fn decode(input: &[u8]) -> Result<Vec<u8>> {
    if input.is_empty() {
        return Err(Error::Cobs);
    }
    if input.contains(&0) {
        return Err(Error::Cobs);
    }

    let mut output = Vec::with_capacity(input.len());
    let mut i = 0usize;
    while i < input.len() {
        let code = input[i];
        if code == 0 {
            return Err(Error::Cobs);
        }
        i += 1;
        let copy = (code as usize).saturating_sub(1);
        if i + copy > input.len() {
            return Err(Error::Cobs);
        }
        output.extend_from_slice(&input[i..i + copy]);
        i += copy;
        if code != 0xFF && i < input.len() {
            output.push(0);
        }
    }
    Ok(output)
}

/// Encode `input` and append the exclusive `0x00` delimiter.
/// Does not clear `output`, so several frames can share one buffer.
pub fn encode_frame(input: &[u8], output: &mut Vec<u8>) {
    encode_append(input, output);
    output.push(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roundtrip(data: &[u8]) {
        let mut enc = Vec::new();
        encode(data, &mut enc);
        assert!(
            !enc.contains(&0),
            "COBS output must never contain 0x00, input={data:?} enc={enc:?}"
        );
        let dec = decode(&enc).expect("decode");
        assert_eq!(dec, data);
    }

    #[test]
    fn empty_and_zeros() {
        roundtrip(&[]);
        roundtrip(&[0]);
        roundtrip(&[0, 0, 0]);
        roundtrip(&[1, 0, 2, 0, 3]);
        roundtrip(&[0, 1, 0]);
    }

    #[test]
    fn no_zeros_and_long_runs() {
        roundtrip(&[1, 2, 3, 4, 5]);
        let long: Vec<u8> = (1..=254).collect();
        roundtrip(&long);
        let longer: Vec<u8> = (0..=255).cycle().take(1000).collect();
        roundtrip(&longer);
        let all_nonzero = vec![0xFFu8; 600];
        roundtrip(&all_nonzero);
    }

    #[test]
    fn delimiter_is_exclusive() {
        let mut framed = Vec::new();
        encode_frame(&[0, 1, 0, 2], &mut framed);
        assert_eq!(framed.last().copied(), Some(0));
        assert!(!framed[..framed.len() - 1].contains(&0));
    }

    #[test]
    fn rejects_embedded_zero() {
        assert!(decode(&[1, 0, 1]).is_err());
        assert!(decode(&[]).is_err());
    }
}
