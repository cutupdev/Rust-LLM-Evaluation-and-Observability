# ADR 0003: Deterministic metrics first, model judges as estimates

## Status

Accepted

## Context

LLM evaluation can be cheap and reproducible, or flexible and model-dependent. Mixing those without labelling the method produces misleading quality scores.

## Decision

- Deterministic metrics are the default for CI and regression gates.
- Semantic metrics use embeddings when a provider supports them.
- LLM-as-a-judge uses versioned rubrics and structured JSON output.
- Every stored result records method, model, rubric version, prompt version, and configuration.
- Hallucination detection returns evidence and a confidence score, and can return `insufficient_evidence`.

## Consequences

- Mock providers can run the full evaluation pipeline without paid APIs.
- Judge scores are displayed as estimates, not ground truth.
- Untrusted model output and retrieved documents are isolated from evaluator instructions.
