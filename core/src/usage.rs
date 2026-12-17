use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Default, Serialize, Debug)]
pub struct Usage {
    input: Option<u64>,
    output: Option<u64>,
}

impl Usage {
    pub fn observe(&mut self, event: &Value) {
        let u = event.pointer("/message/usage").unwrap_or(&event["usage"]);
        if let Some(n) = u["input_tokens"]
            .as_u64()
            .or_else(|| u["prompt_tokens"].as_u64())
        {
            self.input = Some(
                n.saturating_add(u["cache_read_input_tokens"].as_u64().unwrap_or(0))
                    .saturating_add(u["cache_creation_input_tokens"].as_u64().unwrap_or(0)),
            );
        }
        if let Some(n) = u["output_tokens"]
            .as_u64()
            .or_else(|| u["completion_tokens"].as_u64())
        {
            self.output = Some(n);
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
