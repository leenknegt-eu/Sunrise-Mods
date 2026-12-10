//! Small text helpers, ported from upstream's `util/TextUtils.java`.

/// Upstream's `formatInt(int, ",")`: groups the digits three at a time.
pub fn format_int(num: i32) -> String {
    format_int_with(num, ",")
}

/// Upstream's `formatInt(int, String)`, exactly as it groups: the digits are
/// cut three at a time from the right, but the leading chunk is measured on
/// the whole string, so a minus sign is grouped as if it were a digit
/// (`-123456` becomes `-,123,456`). Upstream only formats non-negative
/// amounts; tests pin the quirk so it stays faithful.
pub fn format_int_with(num: i32, separator: &str) -> String {
    let raw = num.to_string();
    if raw.len() <= 3 {
        return raw;
    }
    let start = raw.len() % 3;
    let mut out = String::with_capacity(raw.len() + raw.len() / 3 * separator.len());
    out.push_str(&raw[..start]);
    for i in 0..raw.len() / 3 {
        if i != 0 || start != 0 {
            out.push_str(separator);
        }
        out.push_str(&raw[i * 3 + start..i * 3 + start + 3]);
    }
    out
}

/// Upstream's `titleCaseConversion`: underscores become spaces and each word
/// is capitalised.
#[allow(dead_code)] // Used by tests; item names come from the jar's language file.
pub fn title_case(input: &str) -> String {
    if input.trim().is_empty() {
        return String::new();
    }
    input
        .replace('_', " ")
        .split(' ')
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + &chars.as_str().to_lowercase(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .to_owned()
}

/// A fresh bank-account id, mixing the world time, the block position and a
/// caller counter. Upstream draws a random UUID; only uniqueness matters.
pub fn account_id(game_time: i64, pos: [i32; 3], counter: u64) -> u128 {
    fn mix(mut z: u64) -> u64 {
        z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    let seed = (game_time as u64)
        ^ ((pos[0] as u32 as u64) << 40)
        ^ ((pos[1] as u32 as u64) << 20)
        ^ (pos[2] as u32 as u64)
        ^ counter.wrapping_mul(0x2545_f491_4f6c_dd1d);
    let high = mix(seed);
    let low = mix(seed ^ 0xa5a5_a5a5_a5a5_a5a5);
    ((high as u128) << 64) | low as u128
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_numbers_are_not_grouped() {
        assert_eq!(format_int(0), "0");
        assert_eq!(format_int(999), "999");
        // Four characters already group, minus sign included, as Java does.
        assert_eq!(format_int(-999), "-,999");
    }

    #[test]
    fn long_numbers_group_by_three() {
        assert_eq!(format_int(1000), "1,000");
        assert_eq!(format_int(1234), "1,234");
        assert_eq!(format_int(1234567), "1,234,567");
        assert_eq!(format_int(-1234567), "-1,234,567");
        assert_eq!(format_int_with(1234, " "), "1 234");
        assert_eq!(format_int_with(1234, ""), "1234");
        assert_eq!(format_int(i32::MAX), "2,147,483,647");
        assert_eq!(format_int(i32::MIN), "-2,147,483,648");
        // Java groups the minus sign as a digit; kept for fidelity.
        assert_eq!(format_int(-123456), "-,123,456");
        assert_eq!(format_int(-12345), "-12,345");
    }

    #[test]
    fn account_ids_are_unique_per_input() {
        let a = account_id(100, [1, 2, 3], 0);
        let b = account_id(100, [1, 2, 3], 1);
        let c = account_id(101, [1, 2, 3], 0);
        let d = account_id(100, [1, 2, 4], 0);
        assert_ne!(a, b);
        assert_ne!(a, c);
        assert_ne!(a, d);
        assert_eq!(a, account_id(100, [1, 2, 3], 0));
        assert_ne!(a, 0);
    }

    #[test]
    fn titles_capitalise_each_word() {
        assert_eq!(title_case("light_blue_card"), "Light Blue Card");
        assert_eq!(title_case("cog"), "Cog");
        assert_eq!(title_case(""), "");
        assert_eq!(title_case("  "), "");
        assert_eq!(title_case("a_b_c"), "A B C");
    }
}
