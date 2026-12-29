use aes::Aes128;
use base64::Engine as _;
use cbc::cipher::block_padding::Pkcs7;
use cbc::cipher::{BlockDecryptMut, KeyIvInit};
use pbkdf2::pbkdf2_hmac;
use serde_json::Value;
use sha1::Sha1;

use super::credentials::read_cursor_keyring_password;
use super::credentials::read_secret_service_secret;
use crate::util::{is_jwt, parse_jwt_payload};

type Aes128CbcDec = cbc::Decryptor<Aes128>;
const SEALED_PREFIX: &str = "cursor-safe-storage:v1:";

fn decode_sealed(stored: &str, password: Option<&str>) -> Option<Vec<u8>> {
    if !stored.starts_with(SEALED_PREFIX) {
        return None;
    }
    let encoded = &stored[SEALED_PREFIX.len()..];
    if encoded.len() > 32_768
        || encoded.is_empty()
        || !encoded
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '+' | '/' | '='))
    {
        return None;
    }
    let encrypted = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .ok()?;
    if encrypted.len() <= 3 || (encrypted.len() - 3) % 16 != 0 {
        return None;
    }
    let version = &encrypted[..3];
    if version != b"v10" && version != b"v11" {
        return None;
    }
    let password = password?;
    let mut key = [0u8; 16];
    pbkdf2_hmac::<Sha1>(password.as_bytes(), b"saltysalt", 1, &mut key);
    let iv = [0x20u8; 16];
    let mut buffer = encrypted[3..].to_vec();
    let plaintext = Aes128CbcDec::new(&key.into(), &iv.into())
        .decrypt_padded_mut::<Pkcs7>(&mut buffer)
        .ok()?
        .to_vec();
    Some(plaintext)
}

/// Decrypts a token stored as `cursor-safe-storage:v1:<base64>`. The caller
/// may pass the keyring password directly (used by tests); otherwise the
/// password is read from the Linux Secret Service.
pub async fn decrypt_cursor_token(stored: &str) -> Option<String> {
    if is_jwt(stored) {
        return Some(stored.to_string());
    }
    let password = read_cursor_keyring_password().await;
    decrypt_with_password(stored, password.as_deref())
}

pub fn decrypt_with_password(stored: &str, password: Option<&str>) -> Option<String> {
    if is_jwt(stored) {
        return Some(stored.to_string());
    }
    let plaintext = decode_sealed(stored, password)?;
    let token = String::from_utf8(plaintext).ok()?;
    if is_jwt(&token) && parse_jwt_payload(&token).is_some() {
        Some(token)
    } else {
        None
    }
}

pub struct CursorCliToken {
    pub access_token: String,
    pub email: Option<String>,
    pub plan: Option<String>,
}

/// Cursor CLI may keep its sign-in in the Secret Service
/// (`service=cursor-credentials`, `account=cursor-user`) and leave only a
/// marker file in auth.json.
pub async fn read_cursor_cli_keyring_token() -> Option<CursorCliToken> {
    let secret = read_secret_service_secret(
        &[
            ("service", "cursor-credentials"),
            ("account", "cursor-user"),
        ],
        "",
    )
    .await?;
    let trimmed = secret.trim();
    if trimmed.is_empty() {
        return None;
    }
    if is_jwt(trimmed) {
        return Some(CursorCliToken {
            access_token: trimmed.to_string(),
            email: None,
            plan: None,
        });
    }
    let parsed: Value = serde_json::from_str(trimmed).ok()?;
    let token = parsed
        .get("accessToken")
        .or_else(|| parsed.get("access_token"))
        .or_else(|| parsed.get("token"))
        .and_then(Value::as_str)?
        .trim()
        .to_string();
    if token.is_empty() {
        return None;
    }
    let string_field = |name: &str| {
        parsed
            .get(name)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
    };
    Some(CursorCliToken {
        access_token: token,
        email: string_field("email"),
        plan: string_field("membershipType").or_else(|| string_field("plan")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use cbc::cipher::block_padding::Pkcs7;
    use cbc::cipher::{BlockEncryptMut, KeyIvInit};
    use serde_json::json;

    type Aes128CbcEnc = cbc::Encryptor<Aes128>;

    fn fake_jwt(exp: i64) -> String {
        let header = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(r#"{"alg":"RS256"}"#);
        let payload = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .encode(serde_json::to_vec(&json!({ "exp": exp, "sub": "user" })).unwrap());
        format!("{header}.{payload}.signature")
    }

    fn sealed(token: &str, password: &str, version: &str) -> String {
        let mut key = [0u8; 16];
        pbkdf2_hmac::<Sha1>(password.as_bytes(), b"saltysalt", 1, &mut key);
        let iv = [0x20u8; 16];
        let encrypted = Aes128CbcEnc::new(&key.into(), &iv.into())
            .encrypt_padded_vec_mut::<Pkcs7>(token.as_bytes());
        let mut bytes = version.as_bytes().to_vec();
        bytes.extend_from_slice(&encrypted);
        format!("{SEALED_PREFIX}{}", base64::engine::general_purpose::STANDARD.encode(bytes))
    }

    #[test]
    fn decrypts_v11_token_with_keyring_password() {
        let token = fake_jwt(2_000_000_000);
        let stored = sealed(&token, "test-password", "v11");
        assert_eq!(decrypt_with_password(&stored, Some("test-password")), Some(token));
    }

    #[test]
    fn rejects_wrong_password_wrong_version_and_garbage() {
        let token = fake_jwt(2_000_000_000);
        let stored = sealed(&token, "test-password", "v11");
        assert_eq!(decrypt_with_password(&stored, Some("other-password")), None);
        assert_eq!(decrypt_with_password(&sealed(&token, "test-password", "v10"), None), None);
        assert_eq!(decrypt_with_password("cursor-safe-storage:v2:AAAA", Some("x")), None);
        assert_eq!(decrypt_with_password("cursor-safe-storage:v1:!!!!", Some("x")), None);
    }

    #[test]
    fn passes_plain_jwt_through() {
        let token = fake_jwt(2_000_000_000);
        assert_eq!(decrypt_with_password(&token, None), Some(token));
    }
}
