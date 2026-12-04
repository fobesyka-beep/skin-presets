#[cfg(windows)]
pub use windows::{clear, load, save};

#[cfg(not(windows))]
use std::{io, path::Path};

#[cfg(not(windows))]
pub fn load(_root: &Path) -> io::Result<Option<String>> {
    Ok(None)
}

#[cfg(not(windows))]
pub fn save(_root: &Path, _token: &str) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Remembering a Microsoft session requires Windows.",
    ))
}

#[cfg(not(windows))]
pub fn clear(_root: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(windows)]
mod windows {
    use std::{
        fs::{self, File},
        io::{self, Read, Write},
        path::Path,
        ptr::{null, null_mut},
        slice, str,
    };

    use sha2::{Digest, Sha256};
    use tempfile::NamedTempFile;
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::Cryptography::{
            CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
        },
    };
    use zeroize::{Zeroize, Zeroizing};

    const SESSION_FILE: &str = "microsoft-session.bin";
    const SESSION_FORMAT: &[u8] = b"Skin Presets Microsoft session v1\0";
    const MAX_TOKEN_BYTES: usize = 64 * 1024;
    const MAX_CIPHERTEXT_BYTES: usize = 128 * 1024;

    pub fn load(root: &Path) -> io::Result<Option<String>> {
        let file = match File::open(root.join(SESSION_FILE)) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let mut ciphertext = Vec::new();
        file.take(MAX_CIPHERTEXT_BYTES as u64 + 1)
            .read_to_end(&mut ciphertext)?;
        if ciphertext.is_empty() || ciphertext.len() > MAX_CIPHERTEXT_BYTES {
            return Err(invalid_session());
        }

        let input = input_blob(&ciphertext);
        let mut output = CRYPT_INTEGER_BLOB::default();
        // The input stays valid for the call. Only a successful result transfers the output.
        let success = unsafe {
            CryptUnprotectData(
                &input,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if success == 0 {
            return Err(io::Error::last_os_error());
        }
        let output = ProtectedOutput(output);
        let payload = output
            .bytes()?
            .strip_prefix(SESSION_FORMAT)
            .ok_or_else(invalid_session)?;
        let (digest, token) = payload.split_at_checked(32).ok_or_else(invalid_session)?;
        if token.is_empty() || token.len() > MAX_TOKEN_BYTES || digest != &Sha256::digest(token)[..]
        {
            return Err(invalid_session());
        }
        let token = str::from_utf8(token).map_err(|_| invalid_session())?;
        Ok(Some(token.to_owned()))
    }

    pub fn save(root: &Path, token: &str) -> io::Result<()> {
        if token.is_empty() || token.len() > MAX_TOKEN_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Invalid refresh token length.",
            ));
        }
        // Check the plaintext separately after decryption, including its format and contents.
        let mut payload =
            Zeroizing::new(Vec::with_capacity(SESSION_FORMAT.len() + 32 + token.len()));
        payload.extend_from_slice(SESSION_FORMAT);
        payload.extend_from_slice(&Sha256::digest(token.as_bytes()));
        payload.extend_from_slice(token.as_bytes());
        let input = input_blob(&payload);
        let mut output = CRYPT_INTEGER_BLOB::default();
        // Omitting CRYPTPROTECT_LOCAL_MACHINE binds the data to the current Windows user.
        let success = unsafe {
            CryptProtectData(
                &input,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if success == 0 {
            return Err(io::Error::last_os_error());
        }
        drop(payload);
        let output = ProtectedOutput(output);
        let mut temporary = NamedTempFile::new_in(root)?;
        temporary.write_all(output.bytes()?)?;
        temporary.as_file().sync_all()?;
        temporary
            .persist(root.join(SESSION_FILE))
            .map_err(|error| error.error)?;
        Ok(())
    }

    pub fn clear(root: &Path) -> io::Result<()> {
        match fs::remove_file(root.join(SESSION_FILE)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }

    fn input_blob(bytes: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB {
            cbData: bytes.len() as u32,
            // Windows declares pbData as mutable, but the input blob is read-only.
            pbData: bytes.as_ptr().cast_mut(),
        }
    }

    fn invalid_session() -> io::Error {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "Invalid Microsoft session data.",
        )
    }

    struct ProtectedOutput(CRYPT_INTEGER_BLOB);

    impl ProtectedOutput {
        fn bytes(&self) -> io::Result<&[u8]> {
            let len = self.0.cbData as usize;
            if self.0.pbData.is_null() || len == 0 || len > MAX_CIPHERTEXT_BYTES {
                return Err(invalid_session());
            }
            // DPAPI allocated this buffer and it is owned by self until Drop.
            Ok(unsafe { slice::from_raw_parts(self.0.pbData, len) })
        }
    }

    impl Drop for ProtectedOutput {
        fn drop(&mut self) {
            let data = self.0.pbData;
            let len = self.0.cbData as usize;
            if !data.is_null() {
                // DPAPI output may hold plaintext. Clear it before freeing the allocation.
                unsafe {
                    if len <= isize::MAX as usize {
                        slice::from_raw_parts_mut(data, len).zeroize();
                    }
                    LocalFree(data.cast());
                }
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn saves_and_replaces_the_token_as_ciphertext() {
            let directory = tempfile::tempdir().unwrap();
            let root = directory.path();
            let token = "synthetic-refresh-token-first";
            assert_eq!(load(root).unwrap(), None);

            save(root, token).unwrap();
            let bytes = fs::read(root.join(SESSION_FILE)).unwrap();
            assert!(
                !bytes
                    .windows(token.len())
                    .any(|part| part == token.as_bytes())
            );
            assert_eq!(load(root).unwrap().as_deref(), Some(token));

            let replacement = "synthetic-refresh-token-rotated";
            save(root, replacement).unwrap();
            assert_eq!(load(root).unwrap().as_deref(), Some(replacement));
        }

        #[test]
        fn clears_the_session_and_can_clear_it_again() {
            let directory = tempfile::tempdir().unwrap();
            let root = directory.path();
            save(root, "synthetic-refresh-token").unwrap();

            clear(root).unwrap();
            assert!(!root.join(SESSION_FILE).exists());
            assert_eq!(load(root).unwrap(), None);
            clear(root).unwrap();
        }

        #[test]
        fn rejects_a_corrupt_ciphertext_file() {
            let directory = tempfile::tempdir().unwrap();
            let root = directory.path();
            fs::write(root.join(SESSION_FILE), b"invalid session data").unwrap();
            assert!(load(root).is_err());
        }
    }
}
