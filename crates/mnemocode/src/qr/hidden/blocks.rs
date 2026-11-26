//! ISO/IEC 18004 level M block layout, and each block put right by reed-solomon-core's cyclic code
//! over GF(256), primitive 0x11d.
use reed_solomon_core::{Correction, CyclicCode, Field};

use super::super::QrError;
use crate::secret::SecretBytes;

// ISO/IEC 18004 level M tables, indexed by version minus one.
const PARITY: [usize; 40] = [
    10, 16, 26, 18, 24, 16, 18, 22, 22, 26, 30, 22, 22, 24, 24, 28, 28, 26, 26, 26, 26, 28, 28, 28,
    28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28,
];
const BLOCKS: [usize; 40] = [
    1, 1, 1, 2, 2, 4, 4, 4, 5, 5, 5, 8, 9, 9, 10, 10, 11, 13, 14, 16, 17, 17, 18, 20, 21, 23, 25,
    26, 28, 29, 31, 33, 35, 37, 38, 40, 43, 45, 47, 49,
];

pub(super) fn layout(version: u8) -> (usize, usize, usize) {
    let v = usize::from(version);
    let mut modules = (16 * v + 128) * v + 64;
    if v >= 2 {
        let align = v / 7 + 2;
        modules -= (25 * align - 10) * align - 55;
        if v >= 7 {
            modules -= 36;
        }
    }
    (modules / 8, BLOCKS[v - 1], PARITY[v - 1])
}

pub(super) fn capacity(version: u8) -> usize {
    let (raw, blocks, parity) = layout(version);
    raw - blocks * parity
}

/// Puts one block right in place with reed-solomon-core's cyclic code in QR's parameters: GF(256)
/// with 0x11D, the generator's roots from α^0 on (ISO/IEC 18004, 7.5.2); a block past its bound is
/// refused and left as it was.
fn repair(bytes: &mut [u8], parity: usize) -> Result<(), QrError> {
    let data = bytes.len().saturating_sub(parity);
    let code = CyclicCode::new(Field::Gf256, data, parity, 0, 1)
        .map_err(|_| QrError::VerificationFailed)?;
    let mut shards: Vec<&mut [u8]> = bytes.iter_mut().map(core::slice::from_mut).collect();
    match code.correct(&mut shards, &[]) {
        Ok(Correction::Agrees | Correction::Corrected(_)) => Ok(()),
        _ => Err(QrError::VerificationFailed),
    }
}

pub(super) fn corrected(raw: &[u8], version: u8) -> Result<SecretBytes, QrError> {
    let (total, count, parity) = layout(version);
    if raw.len() != total {
        return Err(QrError::VerificationFailed);
    }
    let short = total / count;
    let short_count = count - total % count;
    let mut blocks: Vec<SecretBytes> = (0..count)
        .map(|i| SecretBytes::zeroed("QR block", short + usize::from(i >= short_count)))
        .collect();
    let mut at = 0;
    for col in 0..=short - parity {
        for block in &mut blocks {
            if col < block.len() - parity {
                block[col] = raw[at];
                at += 1;
            }
        }
    }
    for col in 0..parity {
        for block in &mut blocks {
            let index = block.len() - parity + col;
            block[index] = raw[at];
            at += 1;
        }
    }
    let mut output = SecretBytes::zeroed("corrected QR data", capacity(version));
    let mut start = 0;
    for block in &mut blocks {
        repair(block, parity)?;
        let length = block.len() - parity;
        output[start..start + length].copy_from_slice(&block[..length]);
        start += length;
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use qrcodegen::{Mask, QrCode, QrCodeEcc, Version};
    #[test]
    fn every_version_corrects_damaged_codewords_against_the_independent_qrcodegen_encoder() {
        for version in 1..=40 {
            let data: Vec<u8> = (0..capacity(version)).map(|i| (i % 251) as u8).collect();
            let code = QrCode::encode_codewords(
                Version::new(version),
                QrCodeEcc::Medium,
                &data,
                Some(Mask::new(0)),
            );
            let grid = rqrr::SimpleGrid::from_func(code.size() as usize, |x, y| {
                code.get_module(x as i32, y as i32)
            });
            let mut raw = super::super::stream::read(&grid, version, 0);
            assert_eq!(&corrected(&raw, version).unwrap()[..], data);
            let (_, count, parity) = layout(version);
            // Interleaved first columns affect every block equally, up to its exact correction bound.
            for (i, b) in raw.iter_mut().take(count * (parity / 2)).enumerate() {
                *b ^= (i % 255 + 1) as u8;
            }
            assert_eq!(
                &corrected(&raw, version).unwrap_or_else(|e| panic!("version {version}: {e}"))[..],
                data,
                "version {version}"
            );
        }
    }
    #[test]
    fn an_uncorrectable_block_is_refused() {
        let mut raw = vec![0; layout(1).0];
        for (i, b) in raw.iter_mut().take(8).enumerate() {
            *b = (i + 1) as u8;
        }
        assert!(corrected(&raw, 1).is_err());
    }
}
