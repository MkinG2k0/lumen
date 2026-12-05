use base64::{engine::general_purpose::STANDARD, Engine as _};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Security::Cryptography::{
    CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
};

const PREFIX: &str = "dpapi:";

/// Шифрует строку через Windows DPAPI текущего пользователя.
/// Пустую строку возвращает пустой, непустую — с префиксом `"dpapi:<base64>"`.
pub fn protect_string(plain: &str) -> Result<String, String> {
    if plain.is_empty() {
        return Ok(String::new());
    }
    let bytes = plain.as_bytes();
    let input = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(bytes.len()).map_err(|_| "Секрет слишком длинный".to_string())?,
        pbData: bytes.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptProtectData(
            &input,
            PCWSTR::null(),
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
        .map_err(|err| format!("DPAPI protect: {err}"))?;
    }
    let encoded = unsafe {
        let slice = std::slice::from_raw_parts(output.pbData, output.cbData as usize);
        let b64 = STANDARD.encode(slice);
        let _ = LocalFree(Some(HLOCAL(output.pbData as _)));
        b64
    };
    Ok(format!("{PREFIX}{encoded}"))
}

/// Расшифровывает строку, зашифрованную `protect_string`.
/// Значения без префикса `"dpapi:"` возвращает как есть (совместимость со старыми файлами).
pub fn unprotect_string(stored: &str) -> Result<String, String> {
    let Some(rest) = stored.strip_prefix(PREFIX) else {
        return Ok(stored.to_string());
    };
    let cipher = STANDARD
        .decode(rest.trim())
        .map_err(|err| format!("DPAPI base64: {err}"))?;
    if cipher.is_empty() {
        return Ok(String::new());
    }
    let input = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(cipher.len()).map_err(|_| "Шифротекст слишком длинный".to_string())?,
        pbData: cipher.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptUnprotectData(
            &input,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
        .map_err(|err| format!("DPAPI unprotect: {err}"))?;
    }
    let plain_bytes = unsafe {
        let slice = std::slice::from_raw_parts(output.pbData, output.cbData as usize);
        let copy = slice.to_vec();
        let _ = LocalFree(Some(HLOCAL(output.pbData as _)));
        copy
    };
    String::from_utf8(plain_bytes).map_err(|err| format!("DPAPI utf8: {err}"))
}

#[cfg(test)]
mod tests {
    use super::{protect_string, unprotect_string};

    #[test]
    fn roundtrip_non_empty_string() {
        let secret = "sk-test-token-12345_абв";
        let encrypted = protect_string(secret).expect("protect");
        assert!(encrypted.starts_with("dpapi:"));
        assert_ne!(encrypted, secret);
        let decrypted = unprotect_string(&encrypted).expect("unprotect");
        assert_eq!(decrypted, secret);
    }

    #[test]
    fn empty_string_stays_empty() {
        let encrypted = protect_string("").expect("protect empty");
        assert!(encrypted.is_empty());
        let decrypted = unprotect_string(&encrypted).expect("unprotect empty");
        assert!(decrypted.is_empty());
    }

    #[test]
    fn legacy_plaintext_passthrough() {
        let legacy = "plain-legacy-secret-123";
        let decrypted = unprotect_string(legacy).expect("passthrough");
        assert_eq!(decrypted, legacy);
    }
}
