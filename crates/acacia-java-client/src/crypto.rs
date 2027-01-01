//! Protocol encryption: AES-128/CFB8 over each direction of the stream.

use aes::Aes128;
use aes::cipher::{BlockEncrypt, KeyInit};

use crate::key_exchange::StreamKey;

/// One direction of the stream.
pub(crate) struct Cfb8 {
    cipher: Aes128,
    iv: [u8; 16],
}

impl Cfb8 {
    pub(crate) fn new(stream: &StreamKey) -> Self {
        Self { cipher: Aes128::new((&stream.key).into()), iv: stream.iv }
    }

    fn keystream_byte(&self) -> u8 {
        let mut block = self.iv.into();
        self.cipher.encrypt_block(&mut block);
        block[0]
    }

    fn shift_in(&mut self, ciphertext: u8) {
        self.iv.copy_within(1.., 0);
        self.iv[15] = ciphertext;
    }

    pub(crate) fn encrypt(&mut self, data: &mut [u8]) {
        for byte in data {
            *byte ^= self.keystream_byte();
            self.shift_in(*byte);
        }
    }

    pub(crate) fn decrypt(&mut self, data: &mut [u8]) {
        for byte in data {
            let ciphertext = *byte;
            *byte ^= self.keystream_byte();
            self.shift_in(ciphertext);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cfb8_matches_nist_sp800_38a() {
        let key = [0x2b, 0x7e, 0x15, 0x16, 0x28, 0xae, 0xd2, 0xa6, 0xab, 0xf7, 0x15, 0x88, 0x09, 0xcf, 0x4f, 0x3c];
        let iv: [u8; 16] = std::array::from_fn(|i| i as u8);
        let plain = [0x6b, 0xc1, 0xbe, 0xe2, 0x2e, 0x40, 0x9f, 0x96, 0xe9, 0x3d, 0x7e, 0x11, 0x73, 0x93, 0x17, 0x2a, 0xae, 0x2d];
        let expected = [0x3b, 0x79, 0x42, 0x4c, 0x9c, 0x0d, 0xd4, 0x36, 0xba, 0xce, 0x9e, 0x0e, 0xd4, 0x58, 0x6a, 0x4f, 0x32, 0xb9];
        let make = || Cfb8::new(&StreamKey { key, iv });
        let mut data = plain;
        make().encrypt(&mut data);
        assert_eq!(data, expected);
        make().decrypt(&mut data);
        assert_eq!(data, plain);
    }
}
