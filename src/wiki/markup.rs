//! FANDOM Wiki Markup Generator (port of `wikiMarkupGenerator.ts`).
//! Converts [`WikiExportData`] to FANDOM-compatible wiki markup.

use crate::wiki::types::{CalculationStep, TierType, WikiExportData};

fn group_thousands_commas(int_part: &str) -> String {
    let bytes = int_part.as_bytes();
    let mut out = String::with_capacity(int_part.len() + int_part.len() / 3);
    for (i, b) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(*b as char);
    }
    out
}

/// Format a number for wiki display.
///
/// NaN becomes `NaN` (invalid value stays visible for reviewers), and ±Infinity becomes
/// `Infinity` / `-Infinity`. Uses scientific notation for very large/small numbers.
pub fn format_wiki_number(num: f64) -> String {
    if num.is_nan() {
        return "NaN".to_string();
    }
    if num == f64::INFINITY {
        return "Infinity".to_string();
    }
    if num == f64::NEG_INFINITY {
        return "-Infinity".to_string();
    }
    if num == 0.0 {
        return "0".to_string();
    }

    let abs = num.abs();

    // Very large or very small numbers use scientific notation.
    if abs >= 1e9 || (abs < 0.001 && num != 0.0) {
        let exp = crate::format::to_exponential(num, 4);
        // Convert e notation to wiki-friendly format: 1.2345e+10 -> 1.2345 × 10^10
        return exp.replacen("e+", " × 10^", 1).replacen("e-", " × 10^-", 1);
    }

    // Large numbers with en-US locale formatting (maximumFractionDigits: 4).
    if abs >= 1000.0 {
        let text = crate::format::to_locale_fixed_abs(abs, 4);
        let (int_part, frac_part) = match text.split_once('.') {
            Some((i, f)) => (i.to_string(), Some(f.to_string())),
            None => (text.clone(), None),
        };
        let grouped = group_thousands_commas(&int_part);
        let mut out = match frac_part {
            Some(f) if !f.is_empty() => format!("{}.{}", grouped, f),
            _ => grouped,
        };
        if num < 0.0 {
            out.insert(0, '-');
        }
        return out;
    }

    // Regular numbers: toFixed(4) with trailing zeros (and dot) trimmed.
    let mut text = crate::format::to_fixed_trimmed_abs(abs, 4);
    if num < 0.0 && text != "0" {
        text.insert(0, '-');
    }
    text
}

/// Escape free text for FANDOM markup.
/// `|` breaks tables and links (becomes &#124;), `<` opens HTML (becomes &lt;),
/// and line breaks break tables and lists (become a space).
pub fn escape_wiki_text(text: &str) -> String {
    let mut newline_normalized = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                newline_normalized.push(' ');
            }
            '\n' => newline_normalized.push(' '),
            _ => newline_normalized.push(c),
        }
    }
    newline_normalized
        .replace('|', "&#124;")
        .replace('<', "&lt;")
}

fn generate_step_markup(step: &CalculationStep, step_number: usize) -> Vec<String> {
    let mut lines = Vec::new();

    lines.push(format!(
        "'''Step {}: {}'''",
        step_number,
        escape_wiki_text(&step.label)
    ));

    if let Some(substitution) = step.substitution.as_deref().filter(|s| !s.is_empty()) {
        lines.push(format!(":<code>{}</code>", escape_wiki_text(substitution)));
    }

    lines.push(format!(":'''Result:''' {}", escape_wiki_text(&step.result)));
    lines
}

/// Generate FANDOM wiki markup from export data.
pub fn generate_wiki_markup(data: &WikiExportData) -> String {
    let mut lines: Vec<String> = Vec::new();

    // Title section
    lines.push(format!("== {} ==", escape_wiki_text(&data.title)));
    lines.push(String::new());

    // Inputs section
    lines.push("=== Inputs ===".to_string());
    for input in &data.inputs {
        let unit_str = match input.unit.as_deref().filter(|u| !u.is_empty()) {
            Some(unit) => format!(" {}", escape_wiki_text(unit)),
            None => String::new(),
        };
        lines.push(format!(
            "* '''{}:''' {}{}",
            escape_wiki_text(&input.label),
            escape_wiki_text(&input.value),
            unit_str
        ));
    }
    lines.push(String::new());

    // Calculation steps section
    lines.push("=== Calculation ===".to_string());
    for (i, step) in data.steps.iter().enumerate() {
        lines.extend(generate_step_markup(step, i + 1));
        lines.push(String::new());
    }

    // Final result section
    lines.push("=== Result ===".to_string());
    lines.push(format!(
        "'''{} {}'''",
        escape_wiki_text(&data.final_result.primary_value),
        escape_wiki_text(&data.final_result.primary_unit)
    ));

    // VS Battles tier (if applicable). Missing tiers (null) do not appear.
    if let Some(tier) = data.final_result.tier.as_deref().filter(|t| !t.is_empty()) {
        let (tier_label, tier_page) = match data.final_result.tier_type {
            TierType::LiftingStrength => ("Lifting Strength", "Lifting Strength"),
            TierType::AttackPotency => ("Attack Potency", "Attack Potency"),
        };

        lines.push(String::new());
        lines.push(format!(
            "'''{}:''' [[{}|{}]]",
            tier_label,
            tier_page,
            escape_wiki_text(tier)
        ));
    }

    // Speed tier (if applicable)
    if let Some(speed_tier) = data
        .final_result
        .speed_tier
        .as_deref()
        .filter(|t| !t.is_empty())
    {
        lines.push(String::new());
        lines.push(format!(
            "'''Speed:''' [[Speed|{}]]",
            escape_wiki_text(speed_tier)
        ));
    }

    // Conversions table (if applicable)
    if !data.final_result.conversions.is_empty() {
        lines.push(String::new());
        lines.push("{| class=\"wikitable\"".to_string());
        lines.push("|-".to_string());
        lines.push("! Unit !! Value".to_string());
        for conv in &data.final_result.conversions {
            lines.push("|-".to_string());
            lines.push(format!(
                "| {} || {}",
                escape_wiki_text(&conv.label),
                escape_wiki_text(&conv.value)
            ));
        }
        lines.push("|}".to_string());
    }

    lines.join("\n")
}
