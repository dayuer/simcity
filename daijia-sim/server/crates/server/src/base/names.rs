//! 公司名校验（roadmap B6）：2–8 个字，只允许汉字和字母数字，屏蔽词表里的词一律拒绝。

pub const MIN_CHARS: usize = 2;
pub const MAX_CHARS: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NameError {
    /// 长度不在 2–8 个字之间。
    Length,
    /// 含有不允许的字符（如 `<`、空格、标点）。
    Charset,
    /// 含屏蔽词。
    Blocked,
}

fn is_allowed(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || ('\u{4E00}'..='\u{9FFF}').contains(&c)
        || ('\u{3400}'..='\u{4DBF}').contains(&c)
}

/// 校验并返回去掉首尾空白后的名字。
pub fn validate(raw: &str, blocked_words: &[String]) -> Result<String, NameError> {
    let name = raw.trim();
    let len = name.chars().count();
    if !(MIN_CHARS..=MAX_CHARS).contains(&len) {
        return Err(NameError::Length);
    }
    if !name.chars().all(is_allowed) {
        return Err(NameError::Charset);
    }
    let lower = name.to_lowercase();
    if blocked_words.iter().any(|w| !w.is_empty() && lower.contains(&w.to_lowercase())) {
        return Err(NameError::Blocked);
    }
    Ok(name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn default_blocked() -> Vec<String> {
        ["官方", "客服", "管理员", "admin", "official"]
            .into_iter()
            .map(str::to_string)
            .collect()
    }

    #[test]
    fn accepts_chinese_and_alphanumeric_names() {
        let blocked = default_blocked();
        assert_eq!(validate("夜鹰一号", &blocked), Ok("夜鹰一号".to_string()));
        assert_eq!(validate("Ye7", &blocked), Ok("Ye7".to_string()));
        assert_eq!(validate("  江城快车  ", &blocked), Ok("江城快车".to_string()));
        assert_eq!(
            validate("一二三四五六七八", &blocked),
            Ok("一二三四五六七八".to_string())
        );
    }

    #[test]
    fn length_is_counted_in_characters_between_2_and_8() {
        let blocked = default_blocked();
        assert_eq!(validate("夜", &blocked), Err(NameError::Length));
        assert_eq!(validate("一二三四五六七八九", &blocked), Err(NameError::Length));
        assert_eq!(validate("", &blocked), Err(NameError::Length));
        assert_eq!(validate("   ", &blocked), Err(NameError::Length));
    }

    #[test]
    fn markup_and_punctuation_are_refused() {
        let blocked = default_blocked();
        assert_eq!(validate("<b>x</b>", &blocked), Err(NameError::Charset));
        assert_eq!(validate("夜鹰!", &blocked), Err(NameError::Charset));
        assert_eq!(validate("夜 鹰", &blocked), Err(NameError::Charset));
        assert_eq!(validate("a\"b", &blocked), Err(NameError::Charset));
    }

    #[test]
    fn blocked_words_are_refused_anywhere_in_the_name() {
        let blocked = default_blocked();
        assert_eq!(validate("官方车队", &blocked), Err(NameError::Blocked));
        assert_eq!(validate("车队官方", &blocked), Err(NameError::Blocked));
        assert_eq!(validate("ADMIN", &blocked), Err(NameError::Blocked));
        assert_eq!(validate("官方车", &blocked), Err(NameError::Blocked));
    }
}
