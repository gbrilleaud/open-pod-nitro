// SPDX-License-Identifier: GPL-3.0-or-later
//! Block cipher of the PBDF container.
//!
//! Reader side: every payload dword of every block is combined by XOR with the key and the
//! decrypted dwords must sum to the block's trailing checksum. The writer
//!  uses a rolling cipher for key `23_720` from block 1 on. PODMMX
//! never reads such files, but the cipher is implemented for completeness and round trips.

use crate::PbdfError;

/// Key of a PBDF file. Each file type has its own key (e.g. `3886` for `.BV3`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PbdfKey(pub u32);

impl PbdfKey {
    /// The only key for which the game's writer uses the rolling cipher.
    pub const ROLLING: Self = Self(23_720);

    fn uses_rolling_cipher(self, block_index: usize) -> bool {
        self == Self::ROLLING && block_index > 0
    }
}

/// Size of one PBDF block in bytes (always a positive multiple of 4; last dword = checksum).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BlockSize(usize);

impl BlockSize {
    /// Validates and wraps a block size.
    pub fn new(bytes: usize) -> Result<Self, PbdfError> {
        if bytes >= 8 && bytes.is_multiple_of(4) {
            Ok(Self(bytes))
        } else {
            Err(PbdfError::InvalidBlockSize(bytes))
        }
    }

    /// Block size in bytes.
    pub const fn get(self) -> usize {
        self.0
    }

    /// Payload bytes per block (block size minus the checksum dword).
    pub const fn payload(self) -> usize {
        self.0 - 4
    }

    /// Maps a position in the encrypted file to the decrypted stream (checksums removed).
    pub const fn file_to_plain(self, file_offset: usize) -> usize {
        file_offset - (file_offset / self.0) * 4
    }

    /// Maps a position in the decrypted stream back to the encrypted file.
    pub const fn plain_to_file(self, plain_offset: usize) -> usize {
        plain_offset + (plain_offset / self.payload()) * 4
    }
}

/// Derives the rolling-cipher key from the previous *encrypted* dword.
fn rolling_key(prev: u32) -> u32 {
    match (prev >> 16) & 3 {
        0 => prev.wrapping_add(2_941_998_947), // prev - 1_352_968_349
        1 => 989_268_932_u32.wrapping_sub(prev),
        2 => prev.wrapping_add(118_036_849) << 1,
        _ => 300_315_417_u32.wrapping_sub(prev) << 1,
    }
}

/// Applies (or reverses — every variant is an involution) the rolling-cipher combination.
fn rolling_combine(value: u32, key: u32, prev: u32) -> u32 {
    match prev & 3 {
        0 => !(value ^ key),
        1 => value ^ key,
        2 => value ^ !key,
        _ => value ^ key ^ 0xFFFF,
    }
}

/// Decrypts one block in place and verifies its checksum.
///
/// `block` must be exactly one block (payload dwords + checksum dword).
pub(crate) fn decrypt_block(
    block: &[u8],
    out: &mut Vec<u8>,
    key: PbdfKey,
    index: usize,
) -> Result<(), PbdfError> {
    let words = block
        .as_chunks::<4>()
        .0
        .iter()
        .map(|w| u32::from_le_bytes(*w));
    let dword_count = block.len() / 4;
    let mut checksum = 0u32;
    let mut prev = 0u32;
    for (i, enc) in words.enumerate() {
        if i == dword_count - 1 {
            return if checksum == enc {
                Ok(())
            } else {
                Err(PbdfError::Checksum { block: index })
            };
        }
        let dec = if key.uses_rolling_cipher(index) {
            let dec = rolling_combine(enc, rolling_key(prev), prev);
            prev = enc;
            dec
        } else {
            enc ^ key.0
        };
        checksum = checksum.wrapping_add(dec);
        out.extend_from_slice(&dec.to_le_bytes());
    }
    unreachable!("blocks always contain a checksum dword")
}

/// Encrypts one block of payload (`payload.len() == block_size - 4`) and appends it.
pub(crate) fn encrypt_block(payload: &[u8], out: &mut Vec<u8>, key: PbdfKey, index: usize) {
    let mut checksum = 0u32;
    let mut prev = 0u32;
    for dec in payload
        .as_chunks::<4>()
        .0
        .iter()
        .map(|w| u32::from_le_bytes(*w))
    {
        checksum = checksum.wrapping_add(dec);
        let enc = if key.uses_rolling_cipher(index) {
            let enc = rolling_combine(dec, rolling_key(prev), prev);
            prev = enc;
            enc
        } else {
            dec ^ key.0
        };
        out.extend_from_slice(&enc.to_le_bytes());
    }
    out.extend_from_slice(&checksum.to_le_bytes());
}

/// Recovers the key: the first decrypted dword is the file size.
pub(crate) fn detect_key(file: &[u8]) -> Option<PbdfKey> {
    let first = u32::from_le_bytes(*file.first_chunk::<4>()?);
    Some(PbdfKey(first ^ u32::try_from(file.len()).ok()?))
}

/// Finds the block size by scanning for the first position where the running checksum of
/// decrypted dwords equals the next dword and the file length is a multiple of that size.
pub(crate) fn detect_block_size(file: &[u8], key: PbdfKey) -> Result<BlockSize, PbdfError> {
    let mut checksum = 0u32;
    for (i, word) in file
        .as_chunks::<4>()
        .0
        .iter()
        .map(|w| u32::from_le_bytes(*w))
        .enumerate()
    {
        let size = (i + 1) * 4;
        if word == checksum && file.len().is_multiple_of(size) && size >= 8 {
            return BlockSize::new(size);
        }
        checksum = checksum.wrapping_add(word ^ key.0);
    }
    Err(PbdfError::UnknownBlockSize)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rolling_combine_is_an_involution() {
        for prev in [0u32, 1, 2, 3, 65_538, 3_735_928_559] {
            let key = rolling_key(prev);
            let value = 305_419_896;
            assert_eq!(
                rolling_combine(rolling_combine(value, key, prev), key, prev),
                value
            );
        }
    }

    #[test]
    fn block_round_trip_plain_and_rolling() {
        let payload: Vec<u8> = (0u8..28).collect();
        for (key, index) in [(PbdfKey(3966), 0), (PbdfKey::ROLLING, 3)] {
            let mut enc = Vec::new();
            encrypt_block(&payload, &mut enc, key, index);
            assert_eq!(enc.len(), 32);
            let mut dec = Vec::new();
            decrypt_block(&enc, &mut dec, key, index).unwrap();
            assert_eq!(dec, payload);
        }
    }

    #[test]
    fn corrupted_block_fails_checksum() {
        let mut enc = Vec::new();
        encrypt_block(&[1, 0, 0, 0, 2, 0, 0, 0], &mut enc, PbdfKey(7), 0);
        enc[0] ^= 0xFF;
        let err = decrypt_block(&enc, &mut Vec::new(), PbdfKey(7), 5).unwrap_err();
        assert_eq!(err, PbdfError::Checksum { block: 5 });
    }

    #[test]
    fn offset_mapping_skips_checksums() {
        let bs = BlockSize::new(16).unwrap();
        assert_eq!(bs.file_to_plain(20), 16);
        assert_eq!(bs.plain_to_file(16), 20);
        assert_eq!(bs.plain_to_file(bs.file_to_plain(51)), 51);
    }

    #[test]
    fn invalid_block_sizes_are_rejected() {
        assert!(BlockSize::new(6).is_err());
        assert!(BlockSize::new(4).is_err());
        assert!(BlockSize::new(16_384).is_ok());
    }
}
