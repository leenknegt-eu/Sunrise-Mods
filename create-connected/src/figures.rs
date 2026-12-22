//! How figures and progress bars are written, on displays and in goggles.

use mod_api::Text;
use mod_api::text::TextStyle;

/// `LangNumberFormat`: at most two decimals, thousands apart.
pub fn number(n: f64) -> String {
    let hundredths = (n.abs() * 100.0).round() as u64;
    let whole = (hundredths / 100).to_string();
    let mut text = String::new();
    if n < 0.0 && hundredths > 0 {
        text.push('-');
    }
    for (i, digit) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            text.push(',');
        }
        text.push(digit);
    }
    match hundredths % 100 {
        0 => {}
        rest if rest % 10 == 0 => text += &format!(".{}", rest / 10),
        rest => text += &format!(".{rest:02}"),
    }
    text
}

/// `PercentOrProgressBarDisplaySource`'s bar for a target `columns` wide. Its characters are
/// wider than others: 9 against a sign's 6 or a display board's 7. The API doesn't say which
/// target it is; a sign has 15 columns.
pub fn progress_bar(full: f32, columns: i32) -> String {
    let width = if columns <= 15 { 6 } else { 7 };
    let length = (columns.clamp(0, 128) * width / 9) as usize;
    let filled = ((full * length as f32) as usize).min(length);
    "█".repeat(filled) + &"▒".repeat(length - filled)
}

pub fn percent(full: f32) -> String {
    format!("{}%", ((full * 100.0) as i32).clamp(0, 100))
}

pub fn translate(key: &str) -> Text {
    Text::translate(key, Vec::new())
}

pub fn styled(text: Text, color: &str) -> Text {
    let mut style = TextStyle::default();
    style.color = Some(color.to_owned());
    text.with_style(style)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn figures_are_written_as_create_writes_them() {
        for (n, text) in [
            (0.0, "0"),
            (512.0, "512"),
            (0.5, "0.5"),
            (12.345, "12.35"),
            (3.004, "3"),
            (1234567.0, "1,234,567"),
            (16_384.25, "16,384.25"),
        ] {
            assert_eq!(number(n), text);
        }
        assert_eq!((percent(0.256), percent(1.0)), ("25%".into(), "100%".into()));
        assert_eq!(progress_bar(0.5, 15), "█████▒▒▒▒▒");
        assert_eq!(progress_bar(0.5, 0), "");
    }
}
