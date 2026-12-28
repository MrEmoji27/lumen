//! AES-256-GCM and the system's own random numbers.

use std::ffi::c_void;

use windows::Win32::Security::Cryptography::*;

pub const NONCE: usize = 12;
pub const TAG: usize = 16;

pub fn random(into: &mut [u8]) -> Option<()> {
    unsafe { BCryptGenRandom(None, into, BCRYPT_USE_SYSTEM_PREFERRED_RNG).ok().ok() }
}

/// The text and its tag. `with` is not hidden, but a change to it is noticed.
pub fn seal(key: &[u8; 32], nonce: &[u8; NONCE], with: &[u8], text: &[u8]) -> Option<Vec<u8>> {
    let mut tag = [0u8; TAG];
    let mut out = run(key, nonce, with, text, &mut tag, true)?;
    out.extend_from_slice(&tag);
    Some(out)
}

pub fn open(key: &[u8; 32], nonce: &[u8; NONCE], with: &[u8], sealed: &[u8]) -> Option<Vec<u8>> {
    let (text, tag) = sealed.split_at_checked(sealed.len().checked_sub(TAG)?)?;
    let mut tag: [u8; TAG] = tag.try_into().ok()?;
    run(key, nonce, with, text, &mut tag, false)
}

fn run(key: &[u8; 32], nonce: &[u8; NONCE], with: &[u8], text: &[u8], tag: &mut [u8; TAG], seal: bool) -> Option<Vec<u8>> {
    let mut out = vec![0u8; text.len()];
    unsafe {
        let mut k = BCRYPT_KEY_HANDLE::default();
        BCryptGenerateSymmetricKey(BCRYPT_AES_GCM_ALG_HANDLE, &mut k, None, key, 0).ok().ok()?;
        let mode = BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
            cbSize: size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as u32,
            dwInfoVersion: BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO_VERSION,
            pbNonce: nonce.as_ptr() as *mut u8,
            cbNonce: NONCE as u32,
            pbAuthData: with.as_ptr() as *mut u8,
            cbAuthData: with.len() as u32,
            pbTag: tag.as_mut_ptr(),
            cbTag: TAG as u32,
            ..Default::default()
        };
        let (mode, mut n) = (Some(&mode as *const _ as *const c_void), 0);
        let done = if seal {
            BCryptEncrypt(k, Some(text), mode, None, Some(&mut out), &mut n, BCRYPT_FLAGS(0))
        } else {
            BCryptDecrypt(k, Some(text), mode, None, Some(&mut out), &mut n, BCRYPT_FLAGS(0))
        };
        let _ = BCryptDestroyKey(k);
        done.ok().ok()?;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }

    /// Test case 16 of the GCM paper (McGrew and Viega), 256-bit key with data beside the text.
    #[test]
    fn it_is_the_real_gcm() {
        let key: [u8; 32] = hex("feffe9928665731c6d6a8f9467308308feffe9928665731c6d6a8f9467308308").try_into().unwrap();
        let nonce: [u8; 12] = hex("cafebabefacedbaddecaf888").try_into().unwrap();
        let with = hex("feedfacedeadbeeffeedfacedeadbeefabaddad2");
        let text = hex("d9313225f88406e5a55909c5aff5269a86a7a9531534f7da2e4c303d8a318a721c3c0c95956809532fcf0e2449a6b525b16aedf5aa0de657ba637b39");
        let want = "522dc1f099567d07f47f37a32a84427d643a8cdcbfe5c0c97598a2bd2555d1aa8cb08e48590dbb3da7b08b1056828838c5f61e6393ba7a0abcc9f662";
        let sealed = seal(&key, &nonce, &with, &text).unwrap();
        assert_eq!(sealed, [hex(want), hex("76fc6ece0f4e1768cddf8853bb2d551b")].concat());
        assert_eq!(open(&key, &nonce, &with, &sealed).unwrap(), text);
    }

    #[test]
    fn one_changed_byte_anywhere_and_it_stays_shut() {
        let (key, nonce) = ([7u8; 32], [9u8; 12]);
        let sealed = seal(&key, &nonce, b"head", b"the text").unwrap();
        for i in 0..sealed.len() {
            let mut bad = sealed.clone();
            bad[i] ^= 1;
            assert!(open(&key, &nonce, b"head", &bad).is_none());
        }
        assert!(open(&key, &nonce, b"Head", &sealed).is_none());
        assert!(open(&[8u8; 32], &nonce, b"head", &sealed).is_none());
        assert!(open(&key, &nonce, b"head", b"short").is_none());
        assert_eq!(open(&key, &nonce, b"", &seal(&key, &nonce, b"", b"").unwrap()), Some(Vec::new()));
    }
}
