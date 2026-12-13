//! Safe text decoding (UTF-8, UTF-16 BOM, CP437 `.nfo`), JSON pretty-printing, truncation capping, and HTML
//! sanitization for sandboxed preview frames.

use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use super::classify::TextFormat;

/// Maximum decoded text size handed to the UI (2 MiB).
pub const MAX_TEXT_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedText {
    pub text: String,
    pub sanitized_html: Option<String>,
    pub truncated: bool,
}

static CP437_HIGH: [char; 128] = [
    'Ç', 'ü', 'é', 'â', 'ä', 'à', 'å', 'ç', 'ê', 'ë', 'è', 'ï', 'î', 'ì', 'Ä', 'Å', 'É', 'æ', 'Æ',
    'ô', 'ö', 'ò', 'û', 'ù', 'ÿ', 'Ö', 'Ü', '¢', '£', '¥', '₧', 'ƒ', 'á', 'í', 'ó', 'ú', 'ñ', 'Ñ',
    'ª', 'º', '¿', '⌐', '¬', '½', '¼', '¡', '«', '»', '░', '▒', '▓', '│', '┤', '╡', '╢', '╖', '╕',
    '╣', '║', '╗', '╝', '╜', '╛', '┐', '└', '┴', '┬', '├', '─', '┼', '╞', '╟', '╚', '╔', '╩', '╦',
    '╠', '═', '╬', '╧', '╨', '╤', '╥', '╙', '╘', '╒', '╓', '╫', '╪', '┘', '┌', '█', '▄', '▌', '▐',
    '▀', 'α', 'ß', 'Γ', 'π', 'Σ', 'σ', 'µ', 'τ', 'Φ', 'Θ', 'Ω', 'δ', '∞', 'φ', 'ε', '∩', '≡', '±',
    '≥', '≤', '⌠', '⌡', '÷', '≈', '°', '∙', '·', '√', 'ⁿ', '²', '■', '\u{00A0}',
];

static TAG_BLOCK_STRIP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)<(script|iframe|object|embed|applet|base)[^>]*>.*?</\s*(script|iframe|object|embed|applet|base)\s*>")
        .expect("valid regex")
});
static TAG_SELF_STRIP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)<(script|iframe|object|embed|applet|base|meta\b[^>]*http-equiv\s*=)[^>]*/?>")
        .expect("valid regex")
});
static EVENT_HANDLER_STRIP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?is)\s+on[a-z]+\s*=\s*(?:"[^"]*"|'[^']*'|[^\s>]+)"#).expect("valid regex")
});
static JS_URL_STRIP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?is)(href|src|xlink:href)\s*=\s*(?:"\s*javascript:[^"]*"|'\s*javascript:[^']*')"#,
    )
    .expect("valid regex")
});

pub fn read_text_file(path: &Path, format: TextFormat) -> std::io::Result<DecodedText> {
    let mut file = File::open(path)?;
    let mut raw = Vec::new();
    let limit = u64::try_from(MAX_TEXT_BYTES.saturating_add(1)).unwrap_or(u64::MAX);
    (&mut file).take(limit).read_to_end(&mut raw)?;
    Ok(decode_text_bytes(&raw, format))
}

pub fn decode_text_bytes(raw: &[u8], format: TextFormat) -> DecodedText {
    let truncated = raw.len() > MAX_TEXT_BYTES;
    let slice = if truncated {
        &raw[..MAX_TEXT_BYTES]
    } else {
        raw
    };
    let mut text = decode_with_charset(slice, format);
    if !truncated
        && format == TextFormat::Json
        && let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&text)
        && let Ok(pretty) = serde_json::to_string_pretty(&parsed)
    {
        text = pretty;
    }
    let sanitized_html = (format == TextFormat::Html).then(|| sanitize_html(&text));
    DecodedText {
        text,
        sanitized_html,
        truncated,
    }
}

fn decode_with_charset(bytes: &[u8], format: TextFormat) -> String {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(&bytes[3..]).into_owned();
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        return decode_utf16(&bytes[2..], true);
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        return decode_utf16(&bytes[2..], false);
    }
    if format == TextFormat::Nfo {
        return decode_cp437(bytes);
    }
    String::from_utf8_lossy(bytes).into_owned()
}

fn decode_utf16(bytes: &[u8], little_endian: bool) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            if little_endian {
                u16::from_le_bytes([pair[0], pair[1]])
            } else {
                u16::from_be_bytes([pair[0], pair[1]])
            }
        })
        .collect();
    String::from_utf16_lossy(&units)
}

fn decode_cp437(bytes: &[u8]) -> String {
    if let Ok(utf8) = std::str::from_utf8(bytes) {
        return utf8.to_owned();
    }
    bytes
        .iter()
        .map(|&byte| {
            if byte < 128 {
                byte as char
            } else {
                CP437_HIGH[usize::from(byte - 128)]
            }
        })
        .collect()
}

/// Strips active scripting vectors so HTML/EPUB content stays inert inside `<iframe sandbox="" srcDoc>`.
pub fn sanitize_html(html: &str) -> String {
    let step1 = TAG_BLOCK_STRIP.replace_all(html, "");
    let step2 = TAG_SELF_STRIP.replace_all(&step1, "");
    let step3 = EVENT_HANDLER_STRIP.replace_all(&step2, "");
    JS_URL_STRIP.replace_all(&step3, "$1=\"#\"").into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_utf16_cp437_and_pretty_prints_json() {
        let mut utf16 = vec![0xFF, 0xFE];
        for ch in "Hello".encode_utf16() {
            utf16.extend_from_slice(&ch.to_le_bytes());
        }
        assert_eq!(decode_text_bytes(&utf16, TextFormat::Plain).text, "Hello");

        let nfo = b"\xC9\xCD\xBB\r\n\xBAhi\xBA";
        assert_eq!(decode_text_bytes(nfo, TextFormat::Nfo).text, "╔═╗\r\n║hi║");

        let json = br#"{"a":1,"b":[true]}"#;
        let pretty = decode_text_bytes(json, TextFormat::Json);
        assert!(pretty.text.contains('\n'));
    }

    #[test]
    fn sanitizes_scripts_handlers_and_javascript_urls() {
        let dirty = r#"<div onclick="alert(1)"><script>evil()</script><a href="javascript:steal()">link</a><p>Safe</p></div>"#;
        let clean = sanitize_html(dirty);
        assert!(!clean.contains("script"));
        assert!(!clean.contains("onclick"));
        assert!(!clean.contains("javascript:"));
        assert!(clean.contains("<p>Safe</p>"));
    }
}
