//! Kohjoh's own `3ds/kohjoh/config.txt` is a user-editable file, not a
//! Johjoh-generated artifact. One managed setting is exposed to the appliance:
//! the overworld display scale. Everything else in the file is preserved.

use crate::{Error, ErrorKind};

/// The three choices shown by Johjoh's one display-scaling control.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum FieldScaleChoice {
    /// 1×, sharper but wider perspective.
    SharpWide,
    /// 1.25×, Kohjoh's `legacy` original perspective (the appliance default).
    Original125,
    /// 2×, sharp with bigger sprites.
    SharpLarge,
}

impl FieldScaleChoice {
    /// Kohjoh's `cleanup-2` parser accepts `legacy`, `1x` and `2x`. `legacy` is
    /// the existing 1.25× presentation. Do not write a Sinjoh setting.
    pub fn as_config_value(self) -> &'static str {
        match self {
            Self::SharpWide => "1x",
            Self::Original125 => "legacy",
            Self::SharpLarge => "2x",
        }
    }
}

/// Johjoh-managed path inside the destination, '/'-separated.
pub const CONFIG_REL_PATH: &str = "3ds/kohjoh/config.txt";
/// Kohjoh's own parser refuses a larger file; refuse it too instead of
/// truncating a user's edits.
pub const MAX_CONFIG_BYTES: usize = 4096;

fn is_field_scale_assignment(line: &str) -> bool {
    let trimmed = line.trim_start();
    let rest = trimmed.strip_prefix("field_scale").unwrap_or(trimmed);
    if rest.len() == trimmed.len() {
        return false;
    }
    rest.trim_start().starts_with('=')
}

/// Remove every existing assignment and append exactly one canonical one.
/// Blank lines, comments, `text_renderer` and unknown future keys survive in
/// their original order. The whole file is refused if it exceeds Kohjoh's
/// parser limit.
pub fn merge_field_scale(existing: &str, choice: FieldScaleChoice) -> Result<String, Error> {
    if existing.len() > MAX_CONFIG_BYTES {
        return Err(Error::new(
            ErrorKind::InvalidArguments,
            format!("3ds/kohjoh/config.txt is larger than the {MAX_CONFIG_BYTES} bytes Kohjoh can read; Johjoh will not truncate it"),
        ));
    }
    if !existing.is_ascii() {
        return Err(Error::new(ErrorKind::InvalidArguments, "3ds/kohjoh/config.txt has non-ASCII content Johjoh cannot merge safely"));
    }
    let trailing = existing.ends_with('\n');
    let mut kept: Vec<&str> = existing.split('\n').filter(|line| !is_field_scale_assignment(line)).collect();
    if trailing {
        // `split` emits a final empty segment after the trailing newline.
        if kept.last() == Some(&"") {
            kept.pop();
        }
    }
    let mut out = kept.join("\n");
    if !out.is_empty() {
        out.push('\n');
    }
    out.push_str("field_scale = ");
    out.push_str(choice.as_config_value());
    out.push('\n');
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_map_to_kohjohs_own_values() {
        assert_eq!(FieldScaleChoice::SharpWide.as_config_value(), "1x");
        assert_eq!(FieldScaleChoice::Original125.as_config_value(), "legacy");
        assert_eq!(FieldScaleChoice::SharpLarge.as_config_value(), "2x");
    }

    #[test]
    fn merge_preserves_everything_but_field_scale() {
        let existing = "\
# Kohjoh settings
text_renderer = native

field_scale = 2x
future_key = keep me
";
        let merged = merge_field_scale(existing, FieldScaleChoice::Original125).unwrap();
        assert_eq!(merged, "# Kohjoh settings\ntext_renderer = native\n\nfuture_key = keep me\nfield_scale = legacy\n");
        assert_eq!(merged.matches("field_scale =").count(), 1);
        assert!(merged.contains("text_renderer = native"));
        assert!(merged.contains("future_key = keep me"));
        assert!(merged.contains("# Kohjoh settings"));
    }

    #[test]
    fn merge_replaces_multiple_assignments_and_handles_an_empty_file() {
        let merged = merge_field_scale("field_scale=1x\nfield_scale = legacy\n", FieldScaleChoice::SharpLarge).unwrap();
        assert_eq!(merged, "field_scale = 2x\n");
        assert_eq!(merge_field_scale("", FieldScaleChoice::Original125).unwrap(), "field_scale = legacy\n");
    }

    #[test]
    fn merge_refuses_an_oversize_or_unreadable_file() {
        let too_big = "x".repeat(MAX_CONFIG_BYTES + 1);
        assert_eq!(merge_field_scale(&too_big, FieldScaleChoice::SharpWide).unwrap_err().kind, ErrorKind::InvalidArguments);
        assert!(merge_field_scale("text_renderer = é", FieldScaleChoice::SharpWide).is_err());
    }
}
