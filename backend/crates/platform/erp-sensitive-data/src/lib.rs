//! 共享敏感值加密、查询指纹与短时揭示令牌。
//!
//! 运行时从启动密钥派生相互隔离的 AES-256-GCM 加密密钥、查询 HMAC 密钥和
//! 揭示令牌签名密钥。密钥只驻留在内存中，不进入实体、DTO、日志或 Debug。

use aes_gcm::aead::{Aead, Generate, Nonce};
use aes_gcm::{Aes256Gcm, KeyInit};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use erp_query_error::{Error, Result};

mod error;
mod fingerprint;

pub use fingerprint::{
    QueryFingerprint, account_number_fingerprint, address_fingerprint, mobile_fingerprint,
    normalize_account_number, normalize_address,
};

const CIPHERTEXT_VERSION: &str = "v1";
const NONCE_LEN: usize = 12;
type HmacSha256 = Hmac<Sha256>;

/// 可揭示的敏感字段类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SensitiveFieldKind {
    /// 联系人手机号。
    ContactMobile,
    /// 履约地址。
    Address,
    /// 银行账号。
    BankAccountNumber,
}

/// 已验签的短时揭示范围。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SensitiveRevealScope {
    /// 字段类型。
    pub kind: SensitiveFieldKind,
    /// 敏感事实行 ID。
    pub record_id: String,
    /// 所属供应商 ID。
    pub supplier_id: String,
    /// 令牌过期时间（秒级 Unix 时间戳）。
    pub expires_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RevealClaims {
    kind: SensitiveFieldKind,
    record_id: String,
    supplier_id: String,
    expires_at: u64,
}

/// 启动期构造、进程内共享的敏感数据编解码器。
#[derive(Clone)]
pub struct SensitiveDataCodec {
    encryption_key: [u8; 32],
    fingerprint_key: [u8; 32],
    token_key: [u8; 32],
}

impl SensitiveDataCodec {
    /// 从应用启动密钥派生用途隔离的加密、指纹和令牌签名密钥，供运行时处理敏感资料。
    ///
    /// 调用方必须在启动期创建一次并注入所有 Service；进程运行期间不得切换，
    /// 否则既有密文与查询指纹会变得不可用。
    ///
    /// # 参数
    /// * `secret` - 应用启动密钥。
    ///
    /// 返回分别用于加密、查询指纹和揭示令牌的编解码器。
    pub fn from_secret(secret: &[u8]) -> Self {
        Self {
            encryption_key: derive_key(secret, b"erp-sensitive-encryption-v1"),
            fingerprint_key: derive_key(secret, b"erp-sensitive-fingerprint-v1"),
            token_key: derive_key(secret, b"erp-sensitive-reveal-token-v1"),
        }
    }

    /// 借用查询指纹使用的只读密钥，供需要生成同口径查重或精确查询条件的调用方使用。
    ///
    /// 该密钥仅传给实体构造函数计算 HMAC，不得持久化或输出。
    ///
    /// 返回 32 字节查询指纹密钥的借用。
    pub fn fingerprint_key(&self) -> &[u8] {
        &self.fingerprint_key
    }

    /// 计算联系人手机号的强类型查询指纹。
    ///
    /// 密钥只驻留在本编解码器；返回值可供实体比较，不再把明文或密钥传入匹配 VO。
    ///
    /// # 参数
    /// * `plain` - 手机号明文
    ///
    /// 返回预计算的查询指纹。
    ///
    /// 不返回错误。手机号只去首尾空白，本方法不因明文内容失败。
    ///
    /// 不得把密钥或明文交给比较 VO；仅传递本方法的 typed 结果。
    pub fn contact_mobile_fingerprint(&self, plain: &str) -> QueryFingerprint {
        self.entity_fingerprint(plain, mobile_fingerprint)
    }

    /// 计算地址内容的强类型查询指纹。
    ///
    /// # 参数
    /// * `plain` - 地址明文
    ///
    /// 返回预计算的查询指纹。
    ///
    /// 密钥不离开本编解码器。
    pub fn address_fingerprint(&self, plain: &str) -> QueryFingerprint {
        self.entity_fingerprint(plain, address_fingerprint)
    }

    /// 计算银行账号的强类型查询指纹。
    ///
    /// # 参数
    /// * `plain` - 账号明文
    ///
    /// 返回预计算的查询指纹。
    ///
    /// 密钥不离开本编解码器。
    pub fn bank_account_number_fingerprint(&self, plain: &str) -> QueryFingerprint {
        self.entity_fingerprint(plain, account_number_fingerprint)
    }

    // 用本编解码器密钥计算实体指纹并包装为强类型（erp-party-009）。
    //
    // 三个公开指纹方法仅实体指纹函数不同；密钥不出本编解码器的约束不变。
    //
    // # 参数
    // * `plain` - 待指纹的明文
    // * `fingerprint` - 实体指纹函数
    //
    // 返回预计算的强类型查询指纹。
    fn entity_fingerprint(
        &self,
        plain: &str,
        fingerprint: impl Fn(&str, &[u8]) -> String,
    ) -> QueryFingerprint {
        QueryFingerprint::from_precomputed(fingerprint(plain, &self.fingerprint_key))
    }

    /// 保存地址、手机号等敏感资料前，用 AES-256-GCM 生成带版本的 URL 安全密文。
    ///
    /// # 参数
    /// * `plaintext` - 待加密明文。
    ///
    /// 返回 `版本.nonce.ciphertext` 形式的 URL-safe 密文。每次调用使用新的随机 nonce。
    ///
    /// 加密器初始化、随机数生成或 AEAD 加密失败时返回 `Internal`。
    pub fn encrypt(&self, plaintext: &str) -> Result<String> {
        let cipher = Aes256Gcm::new_from_slice(&self.encryption_key)
            .map_err(|_| error::encryption_initialization_failed())?;
        let nonce = Nonce::<Aes256Gcm>::try_generate().map_err(|_| error::nonce_generation_failed())?;
        let ciphertext =
            cipher.encrypt(&nonce, plaintext.as_bytes()).map_err(|_| error::encryption_failed())?;

        Ok(format!(
            "{CIPHERTEXT_VERSION}.{}.{}",
            URL_SAFE_NO_PAD.encode(nonce.as_slice()),
            URL_SAFE_NO_PAD.encode(ciphertext)
        ))
    }

    /// 将当前编码版本的密文还原为原文本。业务入口应先完成字段访问授权，再调用解密。
    ///
    /// # 参数
    /// * `encoded` - `encrypt` 生成的版本化密文。
    ///
    /// 返回 UTF-8 明文。
    ///
    /// # 错误
    /// 版本不受支持、分段缺失、多余分段或 nonce 长度不符时返回 `ValidationError`。
    /// 解密器初始化失败时返回 `Internal`。认证失败、密钥不匹配或明文不是 UTF-8 时返回 `ValidationError`。
    pub fn decrypt(&self, encoded: &str) -> Result<String> {
        let (nonce, ciphertext) = parse_ciphertext(encoded)?;

        let cipher = Aes256Gcm::new_from_slice(&self.encryption_key)
            .map_err(|_| error::decryption_initialization_failed())?;
        let nonce = Nonce::<Aes256Gcm>::try_from(nonce.as_slice())
            .map_err(|_| sensitive_content_unavailable("敏感数据格式非法"))?;
        let plaintext = cipher
            .decrypt(&nonce, ciphertext.as_ref())
            .map_err(|_| sensitive_content_unavailable("敏感数据不可用或密钥不匹配"))?;
        String::from_utf8(plaintext).map_err(|_| sensitive_content_unavailable("敏感数据编码非法"))
    }

    /// 为已获准揭示的敏感字段签发短期令牌，把凭证限定在该事实行、字段及供应商。
    ///
    /// `expires_at` 由调用方统一控制；令牌只表达访问范围，最终仍必须经过 HTTP
    /// RBAC 权限校验并记录揭示审计。
    ///
    /// # 参数
    /// * `kind` - 可揭示的敏感字段类型。
    /// * `record_id` - 事实行 ID。
    /// * `supplier_id` - 供应商 ID。
    /// * `expires_at` - 过期秒级时间戳。
    ///
    /// 返回 URL-safe 的 `payload.signature` 令牌。
    ///
    /// 声明序列化失败或签名密钥初始化失败时返回 `Internal`。
    pub fn issue_reveal_token(
        &self,
        kind: SensitiveFieldKind,
        record_id: impl Into<String>,
        supplier_id: impl Into<String>,
        expires_at: u64,
    ) -> Result<String> {
        let claims =
            RevealClaims { kind, record_id: record_id.into(), supplier_id: supplier_id.into(), expires_at };
        let payload = serde_json::to_vec(&claims).map_err(|_| error::reveal_token_serialization_failed())?;
        let signature = sign(&self.token_key, &payload)?;
        Ok(format!("{}.{}", URL_SAFE_NO_PAD.encode(payload), URL_SAFE_NO_PAD.encode(signature)))
    }

    /// 在受限敏感字段读取前校验令牌签名和有效期，返回可用来匹配目标记录的访问范围。
    ///
    /// # 参数
    /// * `token` - `issue_reveal_token` 签发的令牌。
    /// * `now` - 当前秒级时间戳。
    ///
    /// 签名有效且 `expires_at >= now` 时返回揭示范围。
    ///
    /// # 错误
    /// 令牌缺少分隔、编码非法、签名不匹配或声明无法反序列化时返回 `ValidationError`。
    /// 验签密钥初始化失败时返回 `Internal`。`expires_at < now` 时返回 `ValidationError`。
    pub fn verify_reveal_token(&self, token: &str, now: u64) -> Result<SensitiveRevealScope> {
        let (payload, signature) = token.split_once('.').ok_or_else(error::invalid_reveal_token)?;
        let payload = URL_SAFE_NO_PAD.decode(payload).map_err(|_| error::invalid_reveal_token())?;
        let signature = URL_SAFE_NO_PAD.decode(signature).map_err(|_| error::invalid_reveal_token())?;

        verify_signature(&self.token_key, &payload, &signature)?;
        let claims: RevealClaims =
            serde_json::from_slice(&payload).map_err(|_| error::invalid_reveal_token())?;
        if claims.expires_at < now {
            return Err(error::reveal_token_expired());
        }

        Ok(SensitiveRevealScope {
            kind: claims.kind,
            record_id: claims.record_id,
            supplier_id: claims.supplier_id,
            expires_at: claims.expires_at,
        })
    }
}

// 用用途标签从启动密钥导出子密钥，使加密、查询指纹和令牌签名各用独立密钥材料。
fn derive_key(secret: &[u8], context: &[u8]) -> [u8; 32] {
    let mut digest = Sha256::new();
    digest.update(context);
    digest.update([0]);
    digest.update(secret);
    digest.finalize().into()
}

fn sensitive_content_unavailable(detail: &str) -> Error {
    tracing::debug!(detail, "敏感资料读取校验失败");
    error::sensitive_data_unavailable()
}

// 解密前拆出版本、随机数和密文，并拒绝长度异常的随机数。
fn parse_ciphertext(encoded: &str) -> Result<([u8; NONCE_LEN], Vec<u8>)> {
    let mut segments = encoded.split('.');
    if segments.next() != Some(CIPHERTEXT_VERSION) {
        return Err(sensitive_content_unavailable("敏感数据版本不受支持"));
    }
    let nonce = segments
        .next()
        .and_then(|value| URL_SAFE_NO_PAD.decode(value).ok())
        .ok_or_else(|| sensitive_content_unavailable("敏感数据格式非法"))?;
    let ciphertext = segments
        .next()
        .and_then(|value| URL_SAFE_NO_PAD.decode(value).ok())
        .ok_or_else(|| sensitive_content_unavailable("敏感数据格式非法"))?;
    if segments.next().is_some() || nonce.len() != NONCE_LEN {
        return Err(sensitive_content_unavailable("敏感数据格式非法"));
    }

    let mut nonce_bytes = [0_u8; NONCE_LEN];
    nonce_bytes.copy_from_slice(&nonce);
    Ok((nonce_bytes, ciphertext))
}

// 用 HMAC-SHA256 为揭示令牌正文生成认证码，让验证方据此识别内容是否被改动。
fn sign(key: &[u8], payload: &[u8]) -> Result<Vec<u8>> {
    let mut mac = <HmacSha256 as KeyInit>::new_from_slice(key)
        .map_err(|_| error::token_signing_initialization_failed())?;
    mac.update(payload);
    Ok(mac.finalize().into_bytes().to_vec())
}

// 用常量时间比较验证揭示令牌的认证码，通过后才使用令牌声明的访问范围。
fn verify_signature(key: &[u8], payload: &[u8], signature: &[u8]) -> Result<()> {
    let mut mac = <HmacSha256 as KeyInit>::new_from_slice(key)
        .map_err(|_| error::token_verification_initialization_failed())?;
    mac.update(payload);
    mac.verify_slice(signature).map_err(|_| error::invalid_reveal_token())
}

#[cfg(test)]
mod tests {
    use super::{SensitiveDataCodec, SensitiveFieldKind};

    #[test]
    fn stored_ciphertext_fingerprint_and_token_keep_their_existing_format() {
        let codec = SensitiveDataCodec::from_secret(b"test-secret-at-least-32-bytes-long");
        let legacy_ciphertext = "v1.AAECAwQFBgcICQoL.-Quyk1hkTyDoCSFwo5jn10-cHTjxH2UyyiOv";
        let legacy_token = concat!(
            "eyJraW5kIjoiY29udGFjdF9tb2JpbGUiLCJyZWNvcmRfaWQiOiJjb250YWN0LTEiLCJzdXBwbGllcl9pZCI6",
            "InN1cHBsaWVyLTEiLCJleHBpcmVzX2F0IjoyMDB9.kiOWLGPwMNGNt-4tVH8FmlE6r6mT-r37Z2vMWr5BrN0"
        );
        assert_eq!(codec.decrypt(legacy_ciphertext).unwrap(), "13800138000");
        assert_eq!(
            codec.contact_mobile_fingerprint(" 13800138000 ").as_str(),
            "6c9c7fb570917465973288f899aa0d3de9ef503bf8ccaeb3d22877d4ad2cd845"
        );
        let token = codec
            .issue_reveal_token(SensitiveFieldKind::ContactMobile, "contact-1", "supplier-1", 200)
            .unwrap();
        assert_eq!(token, legacy_token);
        assert_eq!(codec.verify_reveal_token(legacy_token, 200).unwrap().supplier_id, "supplier-1");
    }

    #[test]
    fn ciphertext_roundtrip_uses_random_nonce() {
        let codec = SensitiveDataCodec::from_secret(b"test-secret-at-least-32-bytes-long");
        let first = codec.encrypt("13800138000").unwrap();
        let second = codec.encrypt("13800138000").unwrap();
        assert_ne!(first, second);
        assert_eq!(codec.decrypt(&first).unwrap(), "13800138000");
        assert_eq!(codec.decrypt(&second).unwrap(), "13800138000");
    }

    #[test]
    fn reveal_token_rejects_expiry_and_tampering() {
        let codec = SensitiveDataCodec::from_secret(b"test-secret-at-least-32-bytes-long");
        let token = codec
            .issue_reveal_token(SensitiveFieldKind::ContactMobile, "contact-1", "supplier-1", 200)
            .unwrap();
        let scope = codec.verify_reveal_token(&token, 100).unwrap();
        assert_eq!(scope.record_id, "contact-1");

        assert!(codec.verify_reveal_token(&token, 201).is_err());
        assert!(codec.verify_reveal_token(&format!("{token}x"), 100).is_err());
    }
}
