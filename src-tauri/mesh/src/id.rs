//! 安装级身份：Ed25519 签名密钥（只落盘一次到本机配置目录）、`fp4` 短指纹与安全码。

use std::fs;
use std::path::Path;

use ed25519_dalek::SigningKey;
use rand::RngCore;
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

const EMOJI: [&str; 8] = ["☕", "🐟", "🍉", "📎", "🖨", "🎧", "🌙", "🍜"];

/// 本机身份。私钥只在内存里（`Zeroizing`），落盘的是 32 字节种子（十六进制）。
pub struct Identity {
    signing: SigningKey,
}

impl Identity {
    pub fn generate() -> Self {
        let mut seed = Zeroizing::new([0u8; 32]);
        rand::rngs::OsRng.fill_bytes(&mut *seed);
        Self {
            signing: SigningKey::from_bytes(&seed),
        }
    }

    pub fn from_seed_hex(hex: &str) -> Option<Self> {
        let bytes = from_hex(hex)?;
        if bytes.len() != 32 {
            return None;
        }
        let mut seed = Zeroizing::new([0u8; 32]);
        seed.copy_from_slice(&bytes);
        Some(Self {
            signing: SigningKey::from_bytes(&seed),
        })
    }

    pub fn seed_hex(&self) -> Zeroizing<String> {
        Zeroizing::new(to_hex(&self.signing.to_bytes()))
    }

    /// 身份公钥（32 字节 → 64 位小写十六进制）。
    pub fn public_hex(&self) -> String {
        to_hex(self.signing.verifying_key().as_bytes())
    }

    /// 身份短指纹：公钥 SHA-256 前 4 位十六进制（大写）。
    pub fn fp4(&self) -> String {
        fp4_of(&self.public_hex())
    }

    /// 由身份公钥派生的稳定节点 ID（12 位小写十六进制，满足发现协议 `valid_node_id`）。
    pub fn node_id(&self) -> String {
        let h = sha256(&[b"gws-node-v1|", self.public_hex().as_bytes()]);
        to_hex(&h[..6])
    }

    /// 读取本机身份；不存在 / 损坏则生成新身份并尽力写盘。返回 `(身份, 是否新建)`。
    pub fn load_or_create(path: &Path) -> (Self, bool) {
        if let Ok(text) = fs::read_to_string(path)
            && let Ok(v) = serde_json::from_str::<serde_json::Value>(&text)
            && let Some(seed) = v.get("seed").and_then(|s| s.as_str())
            && let Some(id) = Self::from_seed_hex(seed)
        {
            return (id, false);
        }
        let id = Self::generate();
        let _ = id.save(path);
        (id, true)
    }

    /// 原子写入（先临时文件再改名）。文件只含身份种子，不含任何聊天内容。
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let body = serde_json::json!({ "v": 1, "seed": self.seed_hex().as_str() });
        let tmp = path.with_extension("key.tmp");
        fs::write(&tmp, serde_json::to_string_pretty(&body).unwrap_or_default())?;
        fs::rename(&tmp, path)
    }
}

pub fn fp4_of(pub_hex: &str) -> String {
    let h = sha256(&[pub_hex.as_bytes()]);
    to_hex(&h[..2]).to_uppercase()
}

pub fn valid_pub_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// 双方安全码：把两方身份公钥排序后散列，得 4 个表情 + 6 位数字。两端结果一致，中间人会导致不一致。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SafetyCode {
    pub emojis: String,
    pub digits: String,
}

impl SafetyCode {
    pub fn display(&self) -> String {
        format!("{} {}", self.emojis, self.digits)
    }
}

pub fn safety_code(a_pub_hex: &str, b_pub_hex: &str) -> SafetyCode {
    let (x, y) = if a_pub_hex <= b_pub_hex {
        (a_pub_hex, b_pub_hex)
    } else {
        (b_pub_hex, a_pub_hex)
    };
    let h = sha256(&[b"gws-safety-v1|", x.as_bytes(), b"|", y.as_bytes()]);
    let mut emojis = String::new();
    for i in 0..4 {
        emojis.push_str(EMOJI[(h[i] as usize) % EMOJI.len()]);
    }
    let n = ((h[4] as u32) << 16 | (h[5] as u32) << 8 | h[6] as u32) % 1_000_000;
    SafetyCode {
        emojis,
        digits: format!("{n:06}"),
    }
}

pub fn sha256(parts: &[&[u8]]) -> [u8; 32] {
    let mut h = Sha256::new();
    for p in parts {
        h.update(p);
    }
    let out = h.finalize();
    let mut r = [0u8; 32];
    r.copy_from_slice(&out);
    r
}

pub fn to_hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

pub fn from_hex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    let mut out = Vec::with_capacity(s.len() / 2);
    let b = s.as_bytes();
    for i in (0..b.len()).step_by(2) {
        let hi = (b[i] as char).to_digit(16)?;
        let lo = (b[i + 1] as char).to_digit(16)?;
        out.push((hi * 16 + lo) as u8);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_is_stable_and_fp4_is_four_hex() {
        let id = Identity::generate();
        let hex = id.public_hex();
        assert!(valid_pub_hex(&hex));
        assert_eq!(id.fp4().len(), 4);
        assert!(id.fp4().bytes().all(|b| b.is_ascii_hexdigit()));
        // 种子往返得到同一身份
        let again = Identity::from_seed_hex(&id.seed_hex()).unwrap();
        assert_eq!(again.public_hex(), hex);
        assert_eq!(again.fp4(), id.fp4());
        assert_eq!(again.node_id(), id.node_id());
        // 节点 ID 满足发现协议约束（1..=12，字母数字）
        let nid = id.node_id();
        assert_eq!(nid.len(), 12);
        assert!(nid.bytes().all(|b| b.is_ascii_alphanumeric()));
    }

    #[test]
    fn save_and_load_identity_round_trip() {
        let dir = std::env::temp_dir().join(format!("gws-mesh-id-{}", std::process::id()));
        let path = dir.join("identity.key");
        let _ = fs::remove_file(&path);
        let (a, created) = Identity::load_or_create(&path);
        assert!(created);
        let (b, created2) = Identity::load_or_create(&path);
        assert!(!created2);
        assert_eq!(a.public_hex(), b.public_hex());
        // 损坏文件会重新生成，不 panic
        fs::write(&path, "not json").unwrap();
        let (_c, created3) = Identity::load_or_create(&path);
        assert!(created3);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn safety_code_is_symmetric_and_depends_on_both_keys() {
        let a = Identity::generate();
        let b = Identity::generate();
        let c = Identity::generate();
        let ab = safety_code(&a.public_hex(), &b.public_hex());
        let ba = safety_code(&b.public_hex(), &a.public_hex());
        assert_eq!(ab, ba);
        assert_eq!(ab.digits.len(), 6);
        assert_eq!(ab.emojis.chars().count(), 4);
        let ac = safety_code(&a.public_hex(), &c.public_hex());
        assert_ne!(ab, ac);
    }

    #[test]
    fn hex_helpers() {
        assert_eq!(to_hex(&[0x0f, 0xa0]), "0fa0");
        assert_eq!(from_hex("0fa0"), Some(vec![0x0f, 0xa0]));
        assert_eq!(from_hex("xyz"), None);
    }
}
