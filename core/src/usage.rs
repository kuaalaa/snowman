use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Default, Serialize, Debug)]
pub struct Usage {
    input: Option<u64>,
    output: Option<u64>,
    #[serde(rename = "cacheRead", skip_serializing_if = "Option::is_none")]
    cache_read: Option<u64>,
    #[serde(rename = "cacheWrite", skip_serializing_if = "Option::is_none")]
    cache_write: Option<u64>,
    #[serde(rename = "reasoning", skip_serializing_if = "Option::is_none")]
    reasoning: Option<u64>,
}

/// Snapshot used by the persistent token analytics ledger.
#[derive(Default, Clone, Copy, Debug, Serialize)]
pub struct Report {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub reasoning: u64,
}

impl Usage {
    pub fn report(&self) -> Report {
        Report {
            input: self.input.unwrap_or(0),
            output: self.output.unwrap_or(0),
            cache_read: self.cache_read.unwrap_or(0),
            cache_write: self.cache_write.unwrap_or(0),
            reasoning: self.reasoning.unwrap_or(0),
        }
    }

    pub fn merge(&mut self, other: &Usage) {
        fn add(target: &mut Option<u64>, value: Option<u64>) {
            if let Some(value) = value {
                *target = Some(target.unwrap_or(0).saturating_add(value));
            }
        }
        add(&mut self.input, other.input);
        add(&mut self.output, other.output);
        add(&mut self.cache_read, other.cache_read);
        add(&mut self.cache_write, other.cache_write);
        add(&mut self.reasoning, other.reasoning);
    }

    pub fn observe(&mut self, event: &Value) {
        let u = event.pointer("/message/usage").unwrap_or(&event["usage"]);
        // Anthropic-style cache reads are reported outside input_tokens; OpenAI-style
        // cached token counts are already included in prompt_tokens and must not be added.
        let cache_read_additive = u["cache_read_input_tokens"].as_u64();
        let cache_read = cache_read_additive
            .or_else(|| u["cached_input_tokens"].as_u64())
            .or_else(|| u["prompt_tokens_details"]["cached_tokens"].as_u64());
        let cache_write = u["cache_creation_input_tokens"].as_u64();
        if let Some(n) = u["input_tokens"]
            .as_u64()
            .or_else(|| u["prompt_tokens"].as_u64())
        {
            self.input = Some(
                n.saturating_add(cache_read_additive.unwrap_or(0))
                    .saturating_add(cache_write.unwrap_or(0)),
            );
        }
        if let Some(n) = u["output_tokens"]
            .as_u64()
            .or_else(|| u["completion_tokens"].as_u64())
        {
            self.output = Some(n);
        }
        if let Some(n) = cache_read {
            self.cache_read = Some(n);
        }
        if let Some(n) = cache_write {
            self.cache_write = Some(n);
        }
        if let Some(n) = u["reasoning_tokens"]
            .as_u64()
            .or_else(|| u["output_tokens_details"]["reasoning_tokens"].as_u64())
            .or_else(|| u["completion_tokens_details"]["reasoning_tokens"].as_u64())
        {
            self.reasoning = Some(n);
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Window {
    used_percent: f64,
    window_duration_mins: Option<u64>,
    resets_at: Option<i64>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn collects_cumulative_counts_without_double_counting() {
        let mut usage = Usage::default();
        usage.observe(&json!({"message":{"usage":{"input_tokens":10,"cache_read_input_tokens":4,"output_tokens":1}}}));
        usage.observe(&json!({"usage":{"output_tokens":7}}));
        assert_eq!((usage.input, usage.output), (Some(14), Some(7)));
        usage.observe(&json!({"usage":{"prompt_tokens":12,"completion_tokens":9}}));
        assert_eq!((usage.input, usage.output), (Some(12), Some(9)));
        usage.observe(
            &json!({"usage":{"input_tokens":20,"cached_input_tokens":8,"output_tokens":5}}),
        );
        assert_eq!((usage.input, usage.output), (Some(20), Some(5)));
    }
}
