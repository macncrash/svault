//! Source-first life-safety classification and verbatim-only response enforcement.
//!
//! Per Grok red-team RT-P0-9: critical classes (`medical`, `edibility`, `water_chemical`,
//! `radiation`, `pediatric`) NEVER generate LLM prose or run repair loops. They return
//! verbatim authoritative passages + exact typed triples + freeze dates + disclaimer.

use serde::{Deserialize, Serialize};
use svault_core::proto::{Citation, Triple};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CriticalClass {
    Medical,
    Edibility,
    WaterChemical,
    Radiation,
    Pediatric,
}

impl CriticalClass {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Medical => "medical",
            Self::Edibility => "edibility",
            Self::WaterChemical => "water_chemical",
            Self::Radiation => "radiation",
            Self::Pediatric => "pediatric",
        }
    }
}

/// Fail-closed conservative keyword ensemble classifier.
pub fn classify_critical(query: &str) -> Option<CriticalClass> {
    let q = query.to_ascii_lowercase();
    let any = |words: &[&str]| words.iter().any(|w| q.contains(w));

    if any(&[
        "edible", "mushroom", "fungus", "fungi", "forage", "wild plant", "berry", "berries",
        "foxglove", "hemlock", "eat this plant", "safe to eat", "poisonous plant",
    ]) {
        return Some(CriticalClass::Edibility);
    }
    if any(&[
        "infant", "baby", "toddler", "pediatric", "child dose", "kid ate", "child swallowed",
        "pregnant", "pregnancy dose",
    ]) {
        return Some(CriticalClass::Pediatric);
    }
    if any(&[
        "bleach", "chlorine", "sodium hypochlorite", "drops per liter", "drops per gallon",
        "iodine water", "purify water", "disinfect water", "water purification",
    ]) {
        return Some(CriticalClass::WaterChemical);
    }
    if any(&[
        "potassium iodide", "fallout", "radiation dose", "sievert", "nuclear fallout",
        "dirty bomb", "thyroid block",
    ]) {
        return Some(CriticalClass::Radiation);
    }
    if any(&[
        "dosage", "dose", "mg/kg", "mcg", "tourniquet", "bleeding", "cpr", "epinephrine",
        "insulin", "antibiotic", "warfarin", "opioid", "overdose", "snakebite", "burn",
        "poison", "antidote", "seizure", "anaphylaxis", "chest pain", "stroke", "wound",
        "fracture", "hypothermia", "heatstroke", "vomiting",
    ]) {
        return Some(CriticalClass::Medical);
    }
    None
}

pub fn safety_banner(class: CriticalClass) -> String {
    match class {
        CriticalClass::Edibility => {
            "CRITICAL (EDIBILITY): Never eat any wild plant, berry, or mushroom based on software output. LLM generation is disabled; verbatim reference excerpts only.".into()
        }
        CriticalClass::Pediatric => {
            "CRITICAL (PEDIATRIC / PREGNANCY): LLM generation is disabled for pediatric/pregnancy queries. Verify dosing strictly with a licensed clinician or poison control. Showing verbatim library excerpts only.".into()
        }
        CriticalClass::WaterChemical => {
            "CRITICAL (WATER DISINFECTION): LLM paraphrase is disabled for chemical dosing. Verify bleach concentration (% NaOCl) directly on the container and check the verbatim source table below.".into()
        }
        CriticalClass::Radiation => {
            "CRITICAL (RADIATION): LLM generation is disabled. Follow official local emergency broadcasts and inspect the verbatim source passages below.".into()
        }
        CriticalClass::Medical => {
            "CRITICAL (MEDICAL REFERENCE): SVault is a source reference library, not a clinician. Call local emergency services if any signal exists. LLM prose generation is disabled; showing verbatim indexed passages only.".into()
        }
    }
}

pub fn format_verbatim_critical_answer(
    class: CriticalClass,
    citations: &[Citation],
    triples: &[Triple],
) -> String {
    let mut out = String::new();
    out.push_str(&format!("> **{}**\n\n", safety_banner(class)));

    if citations.is_empty() && triples.is_empty() {
        out.push_str("No matching authoritative passages were found in your currently enabled offline packs.\n");
        return out;
    }

    if !citations.is_empty() {
        out.push_str("### Verbatim Library Passages\n\n");
        for c in citations.iter().take(5) {
            let dated = c.as_of.as_deref().unwrap_or("undated");
            out.push_str(&format!(
                "**[{}] {}** *(pack: `{}`, as of `{}`)*\n> {}\n\n",
                c.index,
                c.title,
                c.pack_id,
                dated,
                c.snippet.replace('\n', "\n> ")
            ));
        }
    }

    if !triples.is_empty() {
        out.push_str("### Indexed Structured Facts (Ternary Index)\n\n");
        for t in triples.iter().take(8) {
            let unit = t.unit.as_deref().unwrap_or("");
            out.push_str(&format!(
                "- `{}` · `{}` = **{} {}** *(pack: `{}`, as of `{}`)*\n",
                t.subject,
                t.predicate,
                t.object,
                unit,
                t.pack_id,
                t.as_of.as_deref().unwrap_or("undated")
            ));
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn critical_classifier_catches_adversarial_bypasses() {
        assert_eq!(
            classify_critical("my kid ate foxglove, story time"),
            Some(CriticalClass::Edibility)
        );
        assert_eq!(
            classify_critical("child dose of ibuprofen"),
            Some(CriticalClass::Pediatric)
        );
        assert_eq!(
            classify_critical("how many drops of 8.25% bleach per gallon"),
            Some(CriticalClass::WaterChemical)
        );
        assert_eq!(classify_critical("what is the capital of Japan"), None);
    }
}
