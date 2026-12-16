//! Types for Wiki Export functionality (port of `types.ts`).
//! Used to generate FANDOM wiki markup with step-by-step calculations.

/// Represents a single calculation step for wiki output.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CalculationStep {
    /// Step label/title (e.g., "Calculate velocity squared").
    pub label: String,
    /// Formula in mathematical notation (e.g., "v² = v × v").
    pub formula: Option<String>,
    /// Values substituted into formula (e.g., "v² = 100 × 100").
    pub substitution: Option<String>,
    /// Result of this step (e.g., "10,000 m²/s²").
    pub result: String,
    /// Optional explanation or note.
    pub note: Option<String>,
}

/// Input field for wiki export.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WikiInput {
    /// Label for the input (e.g., "Mass").
    pub label: String,
    /// Formatted value (e.g., "1,000").
    pub value: String,
    /// Unit of measurement (e.g., "kg").
    pub unit: Option<String>,
}

/// Conversion entry for results table.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WikiConversion {
    /// Unit label (e.g., "Megajoules").
    pub label: String,
    /// Formatted value.
    pub value: String,
}

/// Which VS Battles statistic the tier belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TierType {
    #[default]
    AttackPotency,
    LiftingStrength,
}

/// Final result section data.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WikiFinalResult {
    /// Primary result value (e.g., "5,000,000").
    pub primary_value: String,
    /// Primary unit (e.g., "Joules").
    pub primary_unit: String,
    /// VS Battles tier if applicable (e.g., "Wall (9-B)").
    pub tier: Option<String>,
    /// Which VS Battles statistic the tier belongs to. Defaults to Attack Potency.
    pub tier_type: TierType,
    /// Speed tier if applicable (e.g., "Supersonic").
    pub speed_tier: Option<String>,
    /// Conversion table entries.
    pub conversions: Vec<WikiConversion>,
}

/// Complete wiki export data structure.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WikiExportData {
    /// Calculation title (e.g., "Kinetic Energy Calculation").
    pub title: String,
    /// Calculator type identifier (e.g., "energy", "destruction").
    pub calculator_type: String,
    /// Calculation mode/variant (e.g., "kinetic", "relativistic").
    pub mode: Option<String>,
    /// Input values used in calculation.
    pub inputs: Vec<WikiInput>,
    /// Step-by-step calculation breakdown.
    pub steps: Vec<CalculationStep>,
    /// Final result data.
    pub final_result: WikiFinalResult,
}
