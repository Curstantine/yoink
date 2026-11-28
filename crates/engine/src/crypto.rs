use aes::cipher::{KeyIvInit, StreamCipher, StreamCipherSeek};
use aes::Aes128;

type Aes128Ctr64BE = ctr::Ctr64BE<Aes128>;

/// Mega.nz AES-128-CTR stream decryptor supporting arbitrary byte-offset seeking for resume.
pub struct AesCtrDecryptor {
    key: [u8; 16],
    nonce: [u8; 8],
}

impl AesCtrDecryptor {
    pub fn new(key: [u8; 16], nonce: [u8; 8]) -> Self {
        Self { key, nonce }
    }

    pub fn decrypt_at(&self, byte_offset: u64, buf: &mut [u8]) {
        if buf.is_empty() {
            return;
        }
        let mut iv = [0u8; 16];
        iv[..8].copy_from_slice(&self.nonce);
        let mut cipher = Aes128Ctr64BE::new(&self.key.into(), &iv.into());
        cipher.seek(byte_offset);
        cipher.apply_keystream(buf);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_aes_ctr_seek_resume_matches_full() {
        let key = [0x11u8; 16];
        let nonce = [0x22u8; 8];
        let dec = AesCtrDecryptor::new(key, nonce);

        let plaintext =
            b"Hello Yoink! This is a multi-block AES-128-CTR resume test payload with odd offsets!";
        let mut full_ct = plaintext.to_vec();
        dec.decrypt_at(0, &mut full_ct); // CTR is symmetric

        // Decrypt in two odd-aligned chunks (0..19 and 19..len)
        let mut part1 = full_ct[..19].to_vec();
        let mut part2 = full_ct[19..].to_vec();
        dec.decrypt_at(0, &mut part1);
        dec.decrypt_at(19, &mut part2);

        let mut combined = part1;
        combined.extend_from_slice(&part2);
        assert_eq!(combined.as_slice(), plaintext.as_slice());
    }
}
