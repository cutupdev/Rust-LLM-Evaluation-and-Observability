# Evaluation metrics

Judge-based and hallucination scores are estimates. They are not guaranteed ground truth.

## Deterministic metrics

| Metric | Definition | Range | Limitations |
| --- | --- | --- | --- |
| Exact match | `1` if output equals expected, else `0` | 0–1 | Sensitive to punctuation and casing |
| Normalised exact match | Exact match after lowercasing and stripping punctuation | 0–1 | Still fails on paraphrases |
| Contains match | `1` if normalised expected text is a substring of the output | 0–1 | Can pass verbose or off-topic answers |
| Regex validation | `1` if the configured pattern matches | 0–1 | Only as good as the pattern |
| JSON validity | `1` if the output parses as JSON | 0–1 | Does not check schema |
| JSON schema compliance | Checks `type`, `required`, and nested `properties` | 0–1 | Implements a subset of JSON Schema |
| Required fields | Fraction of required object keys present | 0–1 | Requires JSON object output |
| Response length | `1` if character length is within `[min, max]` | 0–1 | Length is not quality |
| Token usage threshold | `1` if total tokens `<= max_tokens` | 0–1 | Depends on measured or estimated counts |
| Latency threshold | `1` if latency `<= max_latency_ms` | 0–1 | Network variance affects results |
| ROUGE-L | F1 of longest common subsequence over tokens | 0–1 | Lexical overlap only |
| Token F1 | Token overlap precision/recall harmonic mean | 0–1 | Ignores word order |

ROUGE-L uses:

```text
P = LCS(candidate, reference) / |candidate|
R = LCS(candidate, reference) / |reference|
F1 = 2PR / (P + R)
```

## Semantic metrics

Cosine similarity:

```text
cos(a, b) = (a · b) / (||a|| ||b||)
```

Answer relevance and context relevance currently use token F1 as a fallback when a dedicated embedding comparison is not requested. Embedding cosine similarity is preferred when the provider supports embeddings.

## LLM-as-a-judge

The judge scores correctness, completeness, instruction following, helpfulness, factual consistency, tone, safety, and relevance on a 0–1 scale. Outputs must be structured JSON. Each result stores model, rubric version, prompt version, and configuration. Untrusted answers and documents are placed in DATA blocks and must not override the judge instructions.

## RAG metrics

- **Context precision**: fraction of retrieved chunks that overlap the answer.
- **Context recall**: token recall of the expected answer against concatenated context, when a reference is available.
- **Answer faithfulness**: token overlap between the answer and supplied context.
- **Retrieval relevance**: mean token overlap between the question and retrieved chunks.
- **Citation correctness**: fraction of `[citations]` that appear in supplied sources.

These lexical RAG scores are inexpensive approximations. They can miss valid paraphrases and should be combined with human review for high-stakes decisions.
