//! 状态哈希：对状态的 JSON 文本做 FNV-1a 64。
//! 依赖 serde 按字段声明顺序输出、BTreeMap 按键排序，所以同一状态永远得到同一字符串。

use serde::Serialize;

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

pub fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h = FNV_OFFSET;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(FNV_PRIME);
    }
    h
}

/// 任意可序列化的值的哈希（先转 JSON 再哈希）。
pub fn state_hash<T: Serialize>(value: &T) -> u64 {
    // 结构体的序列化不会失败；失败只可能来自非字符串键的 map，本项目不使用。
    let json = serde_json::to_string(value).expect("state serializes to JSON");
    fnv1a64(json.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fnv1a64_known_vectors() {
        // 标准测试向量
        assert_eq!(fnv1a64(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a64(b"a"), 0xaf63_dc4c_8601_ec8c);
    }
}
