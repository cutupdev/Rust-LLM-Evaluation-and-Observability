use domain::{ClaimClassification, HallucinationClaim, HallucinationReport};

pub fn detect_hallucinations(
    answer: &str,
    context: Option<&str>,
    sources: &[String],
    confidence_threshold: f64,
) -> HallucinationReport {
    let context = context.unwrap_or("").trim();
    if context.is_empty() && sources.is_empty() {
        return HallucinationReport {
            groundedness: 0.0,
            claims: extract_claims(answer)
                .into_iter()
                .map(|claim| HallucinationClaim {
                    claim,
                    supporting_evidence: None,
                    source_reference: None,
                    classification: ClaimClassification::InsufficientEvidence,
                    confidence: 0.4,
                    method: "lexical_grounding".into(),
                })
                .collect(),
            insufficient_evidence: true,
            method: "lexical_grounding".into(),
            notes: "No reference context or sources were supplied, so claims cannot be verified. This detector is not infallible.".into(),
        };
    }

    let haystack = format!("{} {}", context, sources.join(" "));
    let claims = extract_claims(answer);
    let mut scored = Vec::new();
    for claim in claims {
        scored.push(classify_claim(
            &claim,
            &haystack,
            sources,
            confidence_threshold,
        ));
    }
    let groundedness = if scored.is_empty() {
        1.0
    } else {
        scored
            .iter()
            .filter(|claim| claim.classification == ClaimClassification::Supported)
            .count() as f64
            / scored.len() as f64
    };
    HallucinationReport {
        groundedness,
        claims: scored,
        insufficient_evidence: false,
        method: "lexical_grounding".into(),
        notes: "Classifications are estimates based on supplied evidence and can miss paraphrases or subtle contradictions.".into(),
    }
}

pub fn extract_claims(answer: &str) -> Vec<String> {
    let mut claims = Vec::new();
    let mut current = String::new();
    for ch in answer.chars() {
        current.push(ch);
        if matches!(ch, '.' | '!' | '?') {
            let claim = current.trim().to_string();
            if claim.len() > 8 {
                claims.push(claim);
            }
            current.clear();
        }
    }
    let tail = current.trim();
    if tail.len() > 8 {
        claims.push(tail.to_string());
    }
    claims
}

fn classify_claim(
    claim: &str,
    haystack: &str,
    sources: &[String],
    confidence_threshold: f64,
) -> HallucinationClaim {
    let overlap = token_overlap(claim, haystack);
    let contradicted = looks_contradicted(claim, haystack);
    let citation = citation_in_claim(claim);
    let citation_ok = citation
        .as_ref()
        .map(|cite| {
            sources
                .iter()
                .any(|source| source.contains(cite) || haystack.contains(cite))
        })
        .unwrap_or(true);

    let (classification, confidence, evidence) = if contradicted {
        (
            ClaimClassification::Contradicted,
            0.7,
            Some(best_sentence(haystack, claim)),
        )
    } else if overlap >= 0.45 && citation_ok {
        (
            ClaimClassification::Supported,
            overlap.max(0.55),
            Some(best_sentence(haystack, claim)),
        )
    } else if overlap < 0.15 {
        (ClaimClassification::Unsupported, 0.65, None)
    } else {
        (
            ClaimClassification::InsufficientEvidence,
            overlap,
            Some(best_sentence(haystack, claim)),
        )
    };

    let classification = if confidence < confidence_threshold
        && classification != ClaimClassification::Contradicted
    {
        ClaimClassification::InsufficientEvidence
    } else {
        classification
    };

    HallucinationClaim {
        claim: claim.to_string(),
        supporting_evidence: evidence.filter(|item| !item.is_empty()),
        source_reference: citation.or_else(|| sources.first().cloned()),
        classification,
        confidence,
        method: "lexical_grounding".into(),
    }
}

fn token_overlap(a: &str, b: &str) -> f64 {
    let left = tokens(a);
    let right = tokens(b);
    if left.is_empty() {
        return 0.0;
    }
    let hits = left.iter().filter(|token| right.contains(token)).count();
    hits as f64 / left.len() as f64
}

fn tokens(value: &str) -> Vec<String> {
    value
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|item| item.len() > 2)
        .map(|item| item.to_ascii_lowercase())
        .collect()
}

fn looks_contradicted(claim: &str, context: &str) -> bool {
    let claim_l = claim.to_ascii_lowercase();
    let context_l = context.to_ascii_lowercase();
    let negations = [" not ", " never ", " no "];
    let claim_neg = negations.iter().any(|item| claim_l.contains(item));
    let context_neg = negations.iter().any(|item| context_l.contains(item));
    claim_neg != context_neg && token_overlap(claim, context) > 0.4
}

fn best_sentence(context: &str, claim: &str) -> String {
    extract_claims(context)
        .into_iter()
        .max_by(|a, b| {
            token_overlap(claim, a)
                .partial_cmp(&token_overlap(claim, b))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .unwrap_or_else(|| context.chars().take(240).collect())
}

fn citation_in_claim(claim: &str) -> Option<String> {
    let start = claim.find('[')?;
    let end = claim[start + 1..].find(']')?;
    Some(claim[start + 1..start + 1 + end].to_string())
}

pub fn isolate_untrusted(text: &str) -> String {
    format!(
        "DATA_BLOCK_START\n{}\nDATA_BLOCK_END",
        text.replace("DATA_BLOCK_END", "")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supported_claim_is_detected() {
        let report = detect_hallucinations(
            "Paris is the capital of France.",
            Some("Paris is the capital of France and a major European city."),
            &[],
            0.3,
        );
        assert!(report.groundedness > 0.0);
        assert_eq!(
            report.claims[0].classification,
            ClaimClassification::Supported
        );
    }

    #[test]
    fn missing_context_is_insufficient() {
        let report = detect_hallucinations("The moon is made of cheese.", None, &[], 0.5);
        assert!(report.insufficient_evidence);
        assert_eq!(
            report.claims[0].classification,
            ClaimClassification::InsufficientEvidence
        );
    }
}
