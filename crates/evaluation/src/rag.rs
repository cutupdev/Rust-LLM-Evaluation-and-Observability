use domain::MetricResult;

use crate::metrics::token_f1;
use crate::semantic::lexical_overlap;

pub fn context_precision(answer: &str, contexts: &[String]) -> MetricResult {
    if contexts.is_empty() {
        return rag_metric("context_precision", 0.0, 0.5);
    }
    let relevant = contexts
        .iter()
        .filter(|ctx| lexical_overlap(answer, ctx) >= 0.1)
        .count();
    rag_metric(
        "context_precision",
        relevant as f64 / contexts.len() as f64,
        0.5,
    )
}

pub fn context_recall(expected: &str, contexts: &[String]) -> MetricResult {
    let joined = contexts.join(" ");
    let score = token_f1(&joined, expected).details["recall"]
        .as_f64()
        .unwrap_or(0.0);
    rag_metric("context_recall", score, 0.5)
}

pub fn faithfulness(answer: &str, context: &str) -> MetricResult {
    rag_metric("answer_faithfulness", lexical_overlap(answer, context), 0.4)
}

pub fn retrieval_relevance(question: &str, contexts: &[String]) -> MetricResult {
    if contexts.is_empty() {
        return rag_metric("retrieval_relevance", 0.0, 0.3);
    }
    let score = contexts
        .iter()
        .map(|ctx| lexical_overlap(question, ctx))
        .sum::<f64>()
        / contexts.len() as f64;
    rag_metric("retrieval_relevance", score, 0.1)
}

pub fn citation_correctness(answer: &str, sources: &[String]) -> MetricResult {
    let citations = extract_citations(answer);
    if citations.is_empty() {
        return rag_metric("citation_correctness", 1.0, 1.0);
    }
    let valid = citations
        .iter()
        .filter(|cite| {
            sources
                .iter()
                .any(|source| source.contains(*cite) || cite.contains(source))
        })
        .count();
    rag_metric(
        "citation_correctness",
        valid as f64 / citations.len() as f64,
        1.0,
    )
}

fn extract_citations(answer: &str) -> Vec<&str> {
    let mut cites = Vec::new();
    let mut rest = answer;
    while let Some(start) = rest.find('[') {
        rest = &rest[start + 1..];
        if let Some(end) = rest.find(']') {
            cites.push(&rest[..end]);
            rest = &rest[end + 1..];
        } else {
            break;
        }
    }
    cites
}

fn rag_metric(name: &str, score: f64, threshold: f64) -> MetricResult {
    MetricResult {
        name: name.into(),
        score,
        passed: score + f64::EPSILON >= threshold,
        threshold: Some(threshold),
        details: serde_json::json!({}),
        method: "rag".into(),
    }
}
