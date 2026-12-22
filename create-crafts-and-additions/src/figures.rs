//! How the mod writes figures, on displays and in goggles (`Util.format`, `Util.formatTime`), and
//! the goggle text styles.

use mod_api::Text;
use mod_api::text::TextStyle;

/// `Util.format`: thousands, millions and billions to one decimal.
pub fn short(n: i64) -> String {
    let tenths = |unit: i64| {
        // `Math.round`: half goes up.
        let t = (n as f64 / (unit / 10) as f64 + 0.5).floor() as i64;
        format!("{}.{}", t / 10, t % 10)
    };
    if n >= 1_000_000_000 {
        tenths(1_000_000_000) + "G"
    } else if n >= 1_000_000 {
        tenths(1_000_000) + "M"
    } else if n >= 1_000 {
        tenths(1_000) + "K"
    } else {
        n.to_string()
    }
}

/// `Util.formatTime`: whole minutes, seconds or ticks.
pub fn time(ticks: i64) -> String {
    match ticks {
        t if t > 1200 => format!("{}m", t / 1200),
        t if t > 20 => format!("{}s", t / 20),
        t => format!("{t}t"),
    }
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
    fn figures_are_written_as_upstream_writes_them() {
        for (n, text) in [
            (0, "0"),
            (999, "999"),
            (1_000, "1.0K"),
            (1_250, "1.3K"),
            (4_096, "4.1K"),
            (2_000_000, "2.0M"),
            (1_500_000_000, "1.5G"),
        ] {
            assert_eq!(short(n), text);
        }
        assert_eq!((time(20), time(21), time(1200)), ("20t".into(), "1s".into(), "60s".into()));
        assert_eq!(time(2500), "2m");
    }
}
