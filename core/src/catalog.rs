use serde::Deserialize;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Opencode,
    Anthropic,
    Codex,
}

impl Provider {
    pub fn accepts(self, id: &str) -> bool {
        if id.len() > 128
            || !id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-._".contains(&c))
        {
            return false;
        }
        match self {
            Self::Opencode => {
                id == crate::inference::DEFAULT_MODEL || id == crate::inference::CONSOLE_MODEL
            }
            Self::Anthropic => id.starts_with("claude-"),
            Self::Codex => id.starts_with("gpt-"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Provider::*;
    #[test]
    fn rejects_cross_provider_requests() {
        assert!(Opencode.accepts("deepseek-v4.1-flash-free"));
        assert!(Opencode.accepts("deepseek-v4.1-flash"));
        assert!(!Opencode.accepts("claude-opus-5-5"));
        assert!(Anthropic.accepts("claude-sonnet-5-5"));
        assert!(!Anthropic.accepts("gpt-6.3-astra"));
        assert!(Codex.accepts("gpt-6.3-astra"));
        assert!(!Codex.accepts("gpt-5 --help"));
        assert!(!Codex.accepts("deepseek-v4.1-flash"));
        assert!(!Codex.accepts("deepseek-v4.1-flash-free"));
    }
}
