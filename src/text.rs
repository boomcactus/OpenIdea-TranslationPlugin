use openidea_plugin::{Position, Range, text::offset};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaseStyle {
    Raw,
    Camel,
    Pascal,
    Snake,
    ScreamingSnake,
    Kebab,
}

impl CaseStyle {
    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "raw" => Some(Self::Raw),
            "camelCase" => Some(Self::Camel),
            "PascalCase" => Some(Self::Pascal),
            "snake_case" => Some(Self::Snake),
            "SCREAMING_SNAKE_CASE" => Some(Self::ScreamingSnake),
            "kebab-case" => Some(Self::Kebab),
            _ => None,
        }
    }
}

pub fn contains_cjk(s: &str) -> bool {
    s.chars().any(|c| matches!(c as u32, 0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0xF900..=0xFAFF))
}

fn is_word_char(c: char, inclusive: bool) -> bool {
    if c.is_alphanumeric() || c == '_' {
        return true;
    }
    if inclusive && (c == '-' || c == '.' || c == '\'') {
        return true;
    }
    false
}

/// Extracts the word/identifier at `pos` along with its `Range`.
pub fn extract_word_at(text: &str, pos: Position, inclusive: bool) -> Option<(String, Range)> {
    let byte_idx = offset(text, pos)?;
    let bytes = text.as_bytes();
    let clamped = byte_idx.min(bytes.len());

    // Determine the start byte index
    let mut start = clamped;
    while start > 0 {
        let prev_char = text[..start].chars().next_back()?;
        if is_word_char(prev_char, inclusive) {
            start -= prev_char.len_utf8();
        } else {
            break;
        }
    }

    // Determine the end byte index
    let mut end = clamped;
    while end < text.len() {
        let next_char = text[end..].chars().next()?;
        if is_word_char(next_char, inclusive) {
            end += next_char.len_utf8();
        } else {
            break;
        }
    }

    // Trim leading/trailing punctuation in inclusive mode
    let mut slice = &text[start..end];
    while let Some(c) = slice.chars().next() {
        if c == '-' || c == '.' || c == '\'' {
            start += c.len_utf8();
            slice = &text[start..end];
        } else {
            break;
        }
    }
    while let Some(c) = slice.chars().next_back() {
        if c == '-' || c == '.' || c == '\'' {
            end -= c.len_utf8();
            slice = &text[start..end];
        } else {
            break;
        }
    }

    if slice.is_empty() {
        return None;
    }

    let start_pos = byte_offset_to_position(text, start);
    let end_pos = byte_offset_to_position(text, end);
    Some((slice.to_string(), Range::new(start_pos, end_pos)))
}

/// Converts a UTF-8 byte offset to a 0-based line + UTF-16 column `Position`.
pub fn byte_offset_to_position(text: &str, byte_offset: usize) -> Position {
    let clamped = byte_offset.min(text.len());
    let prefix = &text[..clamped];
    let line = prefix.bytes().filter(|&b| b == b'\n').count() as u32;
    let line_start = prefix.rfind('\n').map(|i| i + 1).unwrap_or(0);
    let col = text[line_start..clamped].encode_utf16().count() as u32;
    Position::new(line, col)
}

/// Splits camelCase, PascalCase, snake_case, SCREAMING_SNAKE_CASE, kebab-case, and dot.case into words.
pub fn split_identifier(input: &str) -> String {
    let mut words: Vec<String> = Vec::new();
    let mut current = String::new();
    let chars: Vec<char> = input.chars().collect();

    for i in 0..chars.len() {
        let c = chars[i];
        if c == '_' || c == '-' || c == '.' || c.is_whitespace() {
            if !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
            continue;
        }

        if c.is_uppercase() && !current.is_empty() {
            let prev = chars[i - 1];
            let next_is_lower = chars.get(i + 1).is_some_and(|n| n.is_lowercase());
            if prev.is_lowercase() || prev.is_ascii_digit() || (prev.is_uppercase() && next_is_lower) {
                words.push(std::mem::take(&mut current));
            }
        }
        current.push(c);
    }

    if !current.is_empty() {
        words.push(current);
    }

    if words.len() <= 1 {
        return input.to_string();
    }

    words
        .into_iter()
        .map(|w| {
            if w.chars().all(|c| c.is_uppercase() || !c.is_alphabetic()) {
                w.to_lowercase()
            } else {
                let mut chars = w.chars();
                match chars.next() {
                    Some(first) if first.is_uppercase() && chars.as_str().chars().all(|c| c.is_lowercase()) => {
                        w.to_lowercase()
                    }
                    _ => w,
                }
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Formats a translated phrase into the requested naming convention.
pub fn to_case_style(input: &str, style: CaseStyle) -> String {
    if style == CaseStyle::Raw {
        return input.trim().to_string();
    }

    let words: Vec<String> = input
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| w.to_lowercase())
        .collect();

    if words.is_empty() {
        return input.trim().to_string();
    }

    match style {
        CaseStyle::Raw => input.trim().to_string(),
        CaseStyle::Camel => {
            let mut out = String::new();
            for (i, w) in words.iter().enumerate() {
                if i == 0 {
                    out.push_str(w);
                } else {
                    out.push_str(&capitalize(w));
                }
            }
            out
        }
        CaseStyle::Pascal => words.iter().map(|w| capitalize(w)).collect::<String>(),
        CaseStyle::Snake => words.join("_"),
        CaseStyle::ScreamingSnake => words.iter().map(|w| w.to_uppercase()).collect::<Vec<_>>().join("_"),
        CaseStyle::Kebab => words.join("-"),
    }
}

fn capitalize(w: &str) -> String {
    let mut chars = w.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
    }
}

/// Extracts comment or documentation block around the cursor line.
pub fn extract_comment_at(text: &str, pos: Position) -> Option<String> {
    extract_comment_with_range(text, pos).map(|(c, _)| c)
}

/// Extracts comment or documentation block around the cursor line along with its `Range`.
pub fn extract_comment_with_range(text: &str, pos: Position) -> Option<(String, Range)> {
    let lines: Vec<&str> = text.lines().collect();
    if lines.is_empty() {
        return None;
    }
    let line_idx = (pos.line as usize).min(lines.len().saturating_sub(1));
    let current = lines[line_idx].trim();

    if let Some(res) = extract_block_comment(&lines, line_idx, "/*", "*/") {
        return Some(res);
    }
    if let Some(res) = extract_block_comment(&lines, line_idx, "\"\"\"", "\"\"\"") {
        return Some(res);
    }

    let prefix = single_line_comment_prefix(current)?;
    let mut start = line_idx;
    while start > 0 && single_line_comment_prefix(lines[start - 1].trim()) == Some(prefix) {
        start -= 1;
    }
    let mut end = line_idx;
    while end + 1 < lines.len() && single_line_comment_prefix(lines[end + 1].trim()) == Some(prefix) {
        end += 1;
    }

    let cleaned: Vec<String> = lines[start..=end]
        .iter()
        .map(|l| strip_single_line_prefix(l.trim()))
        .filter(|l| !l.is_empty())
        .collect();

    if cleaned.is_empty() {
        None
    } else {
        let start_col = lines[start].find(prefix).unwrap_or(0) as u32;
        let end_col = lines[end].encode_utf16().count() as u32;
        let range = Range::new(Position::new(start as u32, start_col), Position::new(end as u32, end_col));
        Some((cleaned.join("\n"), range))
    }
}

fn single_line_comment_prefix(trimmed: &str) -> Option<&'static str> {
    if trimmed.starts_with("///") {
        Some("///")
    } else if trimmed.starts_with("//!") {
        Some("//!")
    } else if trimmed.starts_with("//") {
        Some("//")
    } else if trimmed.starts_with('#') {
        Some("#")
    } else if trimmed.starts_with("--") {
        Some("--")
    } else {
        None
    }
}

fn strip_single_line_prefix(trimmed: &str) -> String {
    let s = trimmed
        .strip_prefix("///")
        .or_else(|| trimmed.strip_prefix("//!"))
        .or_else(|| trimmed.strip_prefix("//"))
        .or_else(|| trimmed.strip_prefix('#'))
        .or_else(|| trimmed.strip_prefix("--"))
        .unwrap_or(trimmed);
    s.trim().to_string()
}

fn extract_block_comment(lines: &[&str], line_idx: usize, open: &str, close: &str) -> Option<(String, Range)> {
    // Search upward for `open` without encountering `close` first (unless on same line)
    let cur = lines[line_idx];
    if cur.contains(open) && cur.contains(close) {
        let s_idx = cur.find(open)?;
        let e_idx = cur.rfind(close)?;
        let s = s_idx + open.len();
        if e_idx >= s {
            let inner = clean_block_line(&cur[s..e_idx]);
            if !inner.is_empty() {
                let start_col = cur[..s_idx].encode_utf16().count() as u32;
                let end_col = cur[..e_idx + close.len()].encode_utf16().count() as u32;
                let range = Range::new(Position::new(line_idx as u32, start_col), Position::new(line_idx as u32, end_col));
                return Some((inner, range));
            }
        }
    }

    let mut start = None;
    for i in (0..=line_idx).rev() {
        if i < line_idx && lines[i].contains(close) && !lines[i].contains(open) {
            break;
        }
        if lines[i].contains(open) {
            start = Some(i);
            break;
        }
    }
    let start = start?;

    let mut end = None;
    for (i, line) in lines.iter().enumerate().skip(start) {
        if (i > start || open != close) && line.contains(close) {
            end = Some(i);
            break;
        }
        if open == close && i > start && line.contains(close) {
            end = Some(i);
            break;
        }
    }
    let end = end?;
    if line_idx < start || line_idx > end {
        return None;
    }

    let mut out = Vec::new();
    for (i, line) in lines[start..=end].iter().enumerate() {
        let mut s = *line;
        if i == 0 {
            if let Some(pos) = s.find(open) {
                s = &s[pos + open.len()..];
            }
        }
        if i == end - start {
            if let Some(pos) = s.rfind(close) {
                s = &s[..pos];
            }
        }
        let cleaned = clean_block_line(s);
        if !cleaned.is_empty() {
            out.push(cleaned);
        }
    }

    if out.is_empty() {
        None
    } else {
        let open_byte = lines[start].find(open).unwrap_or(0);
        let start_col = lines[start][..open_byte].encode_utf16().count() as u32;
        let close_byte = lines[end].rfind(close).map(|p| p + close.len()).unwrap_or(lines[end].len());
        let end_col = lines[end][..close_byte].encode_utf16().count() as u32;
        let range = Range::new(Position::new(start as u32, start_col), Position::new(end as u32, end_col));
        Some((out.join("\n"), range))
    }
}

fn clean_block_line(line: &str) -> String {
    let trimmed = line.trim();
    let without_star = trimmed.strip_prefix('*').unwrap_or(trimmed).trim();
    without_star.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_identifiers() {
        assert_eq!(split_identifier("getUserProfileById"), "get user profile by id");
        assert_eq!(split_identifier("HTTPServerConfig"), "http server config");
        assert_eq!(split_identifier("MAX_RETRY_COUNT"), "max retry count");
        assert_eq!(split_identifier("kebab-case-name"), "kebab case name");
        assert_eq!(split_identifier("hello"), "hello");
    }

    #[test]
    fn converts_case_styles() {
        assert_eq!(to_case_style("get user profile", CaseStyle::Camel), "getUserProfile");
        assert_eq!(to_case_style("get user profile", CaseStyle::Pascal), "GetUserProfile");
        assert_eq!(to_case_style("get user profile", CaseStyle::Snake), "get_user_profile");
        assert_eq!(to_case_style("get user profile", CaseStyle::ScreamingSnake), "GET_USER_PROFILE");
        assert_eq!(to_case_style("get user profile", CaseStyle::Kebab), "get-user-profile");
    }

    #[test]
    fn extracts_word_at_cursor() {
        let doc = "let user_name = getUserId();";
        let (word, range) = extract_word_at(doc, Position::new(0, 6), false).unwrap();
        assert_eq!(word, "user_name");
        assert_eq!(range, Range::new(Position::new(0, 4), Position::new(0, 13)));
    }

    #[test]
    fn extracts_comments() {
        let code = "/// First line\n/// Second line\nfn foo() {}";
        assert_eq!(extract_comment_at(code, Position::new(0, 5)).as_deref(), Some("First line\nSecond line"));

        let block = "/**\n * Hello world\n * @param x value\n */\nfn bar() {}";
        assert_eq!(extract_comment_at(block, Position::new(1, 5)).as_deref(), Some("Hello world\n@param x value"));
    }
}
