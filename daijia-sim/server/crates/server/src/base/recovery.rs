//! 恢复码（DS-79）：80 位随机数，编码成 16 个字符，分 4 组显示便于抄写。
//! 库里只存 SHA-256，不存明文。字母表去掉了 0/1/I/O，避免抄错。

use hmac::{Hmac, Mac};
use rand::RngCore;
use sha2::Sha256;

type HmacSha256 = Hmac<Sha256>;

const ALPHABET: &[u8; 32] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";
const CHARS: usize = 16;

/// 生成新的恢复码，形如 `ABCD-EFGH-JKLM-NPQR`。
pub fn new_code() -> String {
    let mut bytes = [0u8; 10];
    rand::thread_rng().fill_bytes(&mut bytes);
    let bits = bytes.iter().fold(0u128, |acc, b| (acc << 8) | *b as u128);
    let raw: String = (0..CHARS)
        .rev()
        .map(|i| ALPHABET[((bits >> (i * 5)) & 31) as usize] as char)
        .collect();
    raw.as_bytes()
        .chunks(4)
        .map(|c| std::str::from_utf8(c).expect("ASCII"))
        .collect::<Vec<_>>()
        .join("-")
}

/// 用户输入的规范化：去掉连字符和空白，转大写。格式不对返回 None。
pub fn normalize(input: &str) -> Option<String> {
    let s: String = input
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if s.len() == CHARS && s.bytes().all(|b| ALPHABET.contains(&b)) {
        Some(s)
    } else {
        None
    }
}

/// 库里存的哈希：HMAC-SHA256(pepper, 规范化的码)。pepper 只在主机配置里，库泄露也不能离线爆破。
pub fn hash(pepper: &[u8], normalized: &str) -> [u8; 32] {
    let mut mac = HmacSha256::new_from_slice(pepper).expect("HMAC 接受任意长度的密钥");
    mac.update(normalized.as_bytes());
    mac.finalize().into_bytes().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_code_is_grouped_and_uses_the_alphabet() {
        let code = new_code();
        let parts: Vec<&str> = code.split('-').collect();
        assert_eq!(parts.len(), 4);
        assert!(parts.iter().all(|p| p.len() == 4));
        assert!(normalize(&code).is_some());
        assert!(!code.contains(['0', '1', 'I', 'O']));
    }

    #[test]
    fn codes_are_not_repeated() {
        let a = new_code();
        let b = new_code();
        assert_ne!(a, b);
    }

    #[test]
    fn normalize_accepts_lowercase_spaces_and_dashes() {
        let n = normalize("abcd-efgh jkln npqr").expect("合法");
        assert_eq!(n, "ABCDEFGHJKLNNPQR");
        let pepper = [7u8; 32];
        assert_eq!(
            hash(&pepper, &n),
            hash(&pepper, &normalize("ABCDEFGHJKLNNPQR").expect("合法"))
        );
        assert_ne!(
            hash(&pepper, &n),
            hash(&[8u8; 32], &n),
            "换了 pepper，哈希就不同"
        );
    }

    #[test]
    fn normalize_rejects_wrong_length_or_characters() {
        assert_eq!(normalize("ABCD-EFGH"), None);
        assert_eq!(
            normalize("ABCD-EFGH-JKLM-NPQO"),
            None,
            "字母 O 不在字母表里"
        );
        assert_eq!(normalize(""), None);
    }
}
