//! Create's item-description tooltip (`ItemDescription`) for the pattern schematic items.
//!
//! Upstream registers Create's tooltip modifier on its three items, so Create shows each
//! item's summary under Shift, and its behaviours under their conditions. The jar's lang
//! entries are read from the player's copy of it; this module reproduces Create's format
//! (`TooltipHelper.cutTextComponent`, `ItemDescription.Builder`) around them.

use mod_api::{ClientHost, ItemPart, Text, TooltipEvent};

/// `FontHelper.Palette.STANDARD_CREATE`: the primary and highlight colours.
const PRIMARY: &str = "#C9974C";
const HIGHLIGHT: &str = "#F1DD79";
/// `TooltipHelper.MAX_WIDTH_PER_LINE`.
const MAX_WIDTH: i32 = 200;

/// The items upstream gives the tooltip modifier.
pub const ITEMS: [&str; 3] = [
    "create_pattern_schematics:empty_pattern_schematic",
    "create_pattern_schematics:pattern_schematic",
    "create_pattern_schematics:pattern_schematic_and_quill",
];

/// Registers the description part on each item.
pub fn register(r: &mut dyn mod_api::Registrar) {
    for id in ITEMS {
        let key = r.item_key(id);
        r.item_part(key, Description { id });
    }
}

struct Description {
    id: &'static str,
}

#[mod_api::sunrise_part]
impl ItemPart for Description {
    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let translate = |key: &str| host.translate(key);
        let width = |s: &str| host.text_width(&Text::literal(s));
        let modifiers = host.modifiers();
        let key = format!("item.{}.tooltip", self.id.replacen(':', ".", 1));
        for (line, color) in build(&translate, &width, &key, modifiers.shift(), modifiers.control())
            .unwrap_or_default()
        {
            let _ = event.lines.push((line, color));
        }
    }
}

/// A text run in `color`, as Create's palette styles it.
fn styled(text: impl Into<String>, color: &str) -> Text {
    let mut text = Text::literal(text);
    text.style.color = Some(color.to_owned());
    text
}

/// `ItemDescription`'s lines for the tooltip key `key` (`item.ns.path.tooltip`), as
/// `getCurrentLines` picks them: under Shift the description, else under Ctrl the controls,
/// else the hold hints only.
fn build(
    translate: &dyn Fn(&str) -> Option<String>,
    width: &dyn Fn(&str) -> i32,
    key: &str,
    shift: bool,
    ctrl: bool,
) -> Option<Vec<(Text, u32)>> {
    let tr = |k: String| translate(&k);
    let summary = tr(format!("{key}.summary"))?;
    let mut on_shift = cut(width, &summary, 0);
    let mut behaviours = Vec::new();
    for i in 1..100 {
        let Some(condition) = tr(format!("{key}.condition{i}")) else {
            break;
        };
        let behaviour = tr(format!("{key}.behaviour{i}")).unwrap_or_default();
        behaviours.push((condition, behaviour));
    }
    if !behaviours.is_empty() {
        on_shift.push((Text::literal(""), u32::MAX));
    }
    for (condition, behaviour) in behaviours {
        on_shift.push((styled(condition, "gray"), u32::MAX));
        on_shift.extend(cut(width, &behaviour, 1));
    }
    let mut on_ctrl = Vec::new();
    for i in 1..100 {
        let Some(control) = tr(format!("{key}.control{i}")) else {
            break;
        };
        let action = tr(format!("{key}.action{i}")).unwrap_or_default();
        on_ctrl.push((styled(control, "gray"), u32::MAX));
        on_ctrl.extend(cut(width, &action, 1));
    }

    let has_description = !on_shift.is_empty();
    let has_controls = !on_ctrl.is_empty();
    let mut lines = Vec::new();
    if has_description || has_controls {
        let hold = |kind: &str| tr(format!("create.tooltip.{kind}")).unwrap_or_default();
        let (hold_desc, hold_ctrl) = (hold("holdForDescription"), hold("holdForControls"));
        let desc = split(&hold_desc);
        let ctrl = split(&hold_ctrl);
        let key_shift = tr("create.tooltip.keyShift".to_owned()).unwrap_or_default();
        let key_ctrl = tr("create.tooltip.keyCtrl".to_owned()).unwrap_or_default();
        for (list, is_shift, is_ctrl) in [
            (&mut lines, false, false),
            (&mut on_shift, true, false),
            (&mut on_ctrl, false, true),
        ] {
            let (Some((desc_before, desc_after)), Some((ctrl_before, ctrl_after))) =
                (desc, ctrl)
            else {
                list.insert(0, (Text::literal("Invalid lang formatting!"), u32::MAX));
                continue;
            };
            if has_controls {
                let line = styled(ctrl_before, "dark_gray")
                    .append(styled(
                        key_ctrl.clone(),
                        if is_ctrl { "white" } else { "gray" },
                    ))
                    .append(styled(ctrl_after, "dark_gray"));
                list.insert(0, (line, u32::MAX));
            }
            if has_description {
                let line = styled(desc_before, "dark_gray")
                    .append(styled(
                        key_shift.clone(),
                        if is_shift { "white" } else { "gray" },
                    ))
                    .append(styled(desc_after, "dark_gray"));
                list.insert(0, (line, u32::MAX));
            }
            if is_shift || is_ctrl {
                let at = if has_description && has_controls { 2 } else { 1 };
                if at <= list.len() {
                    list.insert(at, (Text::literal(""), u32::MAX));
                }
            }
        }
    }
    if !has_description {
        on_ctrl.clear();
        on_shift.extend(lines.iter().cloned());
    }
    if !has_controls {
        on_ctrl.clear();
        on_ctrl.extend(lines.iter().cloned());
    }
    if shift {
        Some(on_shift)
    } else if ctrl {
        Some(on_ctrl)
    } else {
        Some(lines)
    }
}

/// A hold hint around its `%1$s` placeholder; None when the translation lacks one.
fn split(text: &str) -> Option<(&str, &str)> {
    text.split_once("%1$s")
}

/// `TooltipHelper.cutTextComponent`: `s` broken into lines at most `MAX_WIDTH` wide (an
/// underscore takes no width), each starting with `indent` spaces; every underscore toggles
/// between the primary and the highlight colour, across lines too.
fn cut(width: &dyn Fn(&str) -> i32, s: &str, indent: usize) -> Vec<(Text, u32)> {
    // `BreakIterator.getLineInstance`: a break after each run of spaces and after a hyphen.
    let mut words: Vec<String> = Vec::new();
    let mut word = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        word.push(c);
        let next = chars.peek().copied();
        let ends = match next {
            None => true,
            Some(n) => (c == ' ' && n != ' ') || (c == '-' && n != ' '),
        };
        if ends {
            words.push(std::mem::take(&mut word));
        }
    }
    let mut lines: Vec<String> = Vec::new();
    let (mut current, mut w) = (String::new(), 0);
    for word in words {
        let nw = width(&word.replace('_', ""));
        if w + nw > MAX_WIDTH {
            if w > 0 {
                lines.push(std::mem::take(&mut current));
                w = 0;
            } else {
                lines.push(word);
                continue;
            }
        }
        current.push_str(&word);
        w += nw;
    }
    if w > 0 {
        lines.push(current);
    }
    let mut highlighted = false;
    lines
        .into_iter()
        .map(|l| {
            let mut parts = vec![styled(" ".repeat(indent), PRIMARY)];
            for part in l.split('_') {
                parts.push(styled(part, if highlighted { HIGHLIGHT } else { PRIMARY }));
                highlighted = !highlighted;
            }
            highlighted = !highlighted;
            let mut text = Text::literal("");
            for part in parts {
                text = text.append(part);
            }
            (text, u32::MAX)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn lang(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        move |key: &str| map.get(key).cloned()
    }

    /// Every character is one pixel.
    fn width(s: &str) -> i32 {
        s.chars().count() as i32
    }

    fn plain(text: &Text) -> String {
        let mut out = String::new();
        let mut stack = vec![text];
        while let Some(t) = stack.pop() {
            if let mod_api::text::TextContent::Literal(s) = &t.content {
                out.push_str(s);
            }
            for child in t.children.iter().rev() {
                stack.push(child);
            }
        }
        out
    }

    #[test]
    fn text_wraps_at_the_width_boundary() {
        // 199 characters fit; the next word starts a new line.
        let long = "a".repeat(199);
        let lines = cut(&width, &format!("{long} bb"), 0);
        assert_eq!(lines.len(), 2);
        assert_eq!(plain(&lines[0].0), format!("{long} "));
        assert_eq!(plain(&lines[1].0), "bb");
        // One line under the bound.
        assert_eq!(cut(&width, "short", 0).len(), 1);
        // An empty text has no lines.
        assert!(cut(&width, "", 0).is_empty());
    }

    #[test]
    fn underscores_toggle_the_palette_and_take_no_width() {
        let lines = cut(&width, "a_b", 0);
        let parts: Vec<_> = lines[0].0.children.iter().collect();
        assert_eq!(plain(&lines[0].0), "ab");
        assert_eq!(parts[0].style.color.as_deref(), Some(PRIMARY));
        assert_eq!(parts[1].style.color.as_deref(), Some(PRIMARY));
        assert_eq!(parts[2].style.color.as_deref(), Some(HIGHLIGHT));
        // A second line starts with the opposite of where the toggle ended, as Create's
        // extra flip after each line does.
        let lines = cut(&width, &format!("a_b {}", "x".repeat(210)), 0);
        assert_eq!(lines.len(), 2);
        let second: Vec<_> = lines[1].0.children.iter().collect();
        assert_eq!(second[0].style.color.as_deref(), Some(PRIMARY));
        assert_eq!(second[1].style.color.as_deref(), Some(HIGHLIGHT));
    }

    #[test]
    fn indent_is_spaces_before_the_text() {
        let lines = cut(&width, "x", 3);
        assert_eq!(plain(&lines[0].0), "   x");
    }

    #[test]
    fn no_summary_means_no_description() {
        assert_eq!(build(&lang(&[]), &width, "item.a.b.tooltip", true, false), None);
    }

    #[test]
    fn without_modifiers_only_the_hold_hint_shows() {
        let tr = lang(&[
            ("item.a.b.tooltip.summary", "does _things_"),
            ("create.tooltip.holdForDescription", "Hold [%1$s] for Summary"),
            ("create.tooltip.holdForControls", "Hold [%1$s] for Controls"),
            ("create.tooltip.keyShift", "Shift"),
            ("create.tooltip.keyCtrl", "Ctrl"),
        ]);
        let lines = build(&tr, &width, "item.a.b.tooltip", false, false).unwrap();
        assert_eq!(lines.len(), 1);
        assert_eq!(plain(&lines[0].0), "Hold [Shift] for Summary");
    }

    #[test]
    fn shift_shows_the_summary_after_a_blank_line() {
        let tr = lang(&[
            ("item.a.b.tooltip.summary", "does _things_"),
            ("create.tooltip.holdForDescription", "Hold [%1$s] for Summary"),
            ("create.tooltip.holdForControls", "Hold [%1$s] for Controls"),
            ("create.tooltip.keyShift", "Shift"),
            ("create.tooltip.keyCtrl", "Ctrl"),
        ]);
        let lines = build(&tr, &width, "item.a.b.tooltip", true, false).unwrap();
        let texts: Vec<_> = lines.iter().map(|(t, _)| plain(t)).collect();
        assert_eq!(texts, ["Hold [Shift] for Summary", "", "does things"]);
        // The hint's key is white while Shift is held.
        let hint = &lines[0].0;
        assert_eq!(hint.children[0].style.color.as_deref(), Some("white"));
    }

    #[test]
    fn a_hold_hint_without_its_placeholder_is_reported() {
        let tr = lang(&[
            ("item.a.b.tooltip.summary", "s"),
            ("create.tooltip.holdForDescription", "Hold for Summary"),
            ("create.tooltip.holdForControls", "Hold [%1$s] for Controls"),
        ]);
        let lines = build(&tr, &width, "item.a.b.tooltip", false, false).unwrap();
        assert_eq!(plain(&lines[0].0), "Invalid lang formatting!");
    }

    #[test]
    fn behaviours_follow_their_condition() {
        let tr = lang(&[
            ("item.a.b.tooltip.summary", "s"),
            ("item.a.b.tooltip.condition1", "When used"),
            ("item.a.b.tooltip.behaviour1", "it works"),
            ("create.tooltip.holdForDescription", "Hold [%1$s] for Summary"),
            ("create.tooltip.holdForControls", "Hold [%1$s] for Controls"),
            ("create.tooltip.keyShift", "Shift"),
            ("create.tooltip.keyCtrl", "Ctrl"),
        ]);
        let lines = build(&tr, &width, "item.a.b.tooltip", true, false).unwrap();
        let texts: Vec<_> = lines.iter().map(|(t, _)| plain(t)).collect();
        assert_eq!(
            texts,
            ["Hold [Shift] for Summary", "", "s", "", "When used", " it works"]
        );
        // The condition is gray, the behaviour indented.
        assert_eq!(lines[4].0.style.color.as_deref(), Some("gray"));
        assert_eq!(lines[5].0.children[0].style.color.as_deref(), Some(PRIMARY));
    }
}
