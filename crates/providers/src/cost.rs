use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::TokenUsage;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelPrice {
    pub provider: String,
    pub model: String,
    pub version: String,
    pub input_per_million: Decimal,
    pub output_per_million: Decimal,
    pub cached_per_million: Decimal,
}

impl ModelPrice {
    pub fn builtin(provider: &str, model: &str) -> Self {
        let (input, output, cached) = match (provider, model) {
            ("openai", "gpt-4o") => ("2.50", "10.00", "1.25"),
            ("openai", _) => ("0.15", "0.60", "0.075"),
            ("anthropic", _) => ("3.00", "15.00", "0.30"),
            _ => ("0", "0", "0"),
        };
        Self {
            provider: provider.into(),
            model: model.into(),
            version: "2026-01".into(),
            input_per_million: input.parse().unwrap(),
            output_per_million: output.parse().unwrap(),
            cached_per_million: cached.parse().unwrap(),
        }
    }
}

pub fn estimate_tokens(text: &str) -> u32 {
    let chars = text.chars().count() as u32;
    chars.div_ceil(4).max(1)
}

pub fn estimate_cost(price: &ModelPrice, usage: &TokenUsage) -> Decimal {
    let million = Decimal::from(1_000_000u32);
    let input = Decimal::from(usage.input_tokens) * price.input_per_million / million;
    let output = Decimal::from(usage.output_tokens) * price.output_per_million / million;
    let cached = Decimal::from(usage.cached_tokens) * price.cached_per_million / million;
    (input + output + cached).round_dp(8)
}

pub fn usage_from_text(input: &str, output: &str, reported: Option<TokenUsage>) -> TokenUsage {
    if let Some(usage) = reported {
        if usage.total_tokens > 0 || usage.input_tokens > 0 || usage.output_tokens > 0 {
            return TokenUsage {
                estimated: false,
                total_tokens: if usage.total_tokens == 0 {
                    usage.input_tokens + usage.output_tokens
                } else {
                    usage.total_tokens
                },
                ..usage
            };
        }
    }
    let input_tokens = estimate_tokens(input);
    let output_tokens = estimate_tokens(output);
    TokenUsage {
        input_tokens,
        output_tokens,
        cached_tokens: 0,
        total_tokens: input_tokens + output_tokens,
        estimated: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cost_uses_decimal_arithmetic() {
        let price = ModelPrice::builtin("openai", "gpt-4o-mini");
        let usage = TokenUsage {
            input_tokens: 1_000_000,
            output_tokens: 1_000_000,
            cached_tokens: 0,
            total_tokens: 2_000_000,
            estimated: false,
        };
        let cost = estimate_cost(&price, &usage);
        assert_eq!(cost, Decimal::new(75, 2));
    }
}
