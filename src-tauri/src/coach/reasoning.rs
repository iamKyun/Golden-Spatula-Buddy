//! Per-profile reasoning preferences. Capability reports can choose only
//! allowlisted fields, never arbitrary keys in an outbound request.
use super::Config;
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
enum Effort {
    #[default]
    Auto,
    Default,
    None,
    Minimal,
    Low,
    Medium,
    High,
    Xhigh,
    Max,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
enum Mode {
    #[default]
    Unknown,
    Effort,
    Toggle,
    Unsupported,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
enum Wire {
    #[default]
    Auto,
    Effort,
    Nested,
    Enabled,
    Toggle,
    Template,
    Thinking,
}
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct Settings {
    reasoning_effort: Effort,
    reasoning_mode: Mode,
    reasoning_options: Vec<Effort>,
    reasoning_wire: Wire,
}
impl Settings {
    pub fn from_form(old: Option<&Self>, msg: &Value) -> Result<Self> {
        if msg["type"] == "listCoachModels" {
            return Ok(Self::default());
        }
        if msg.get("reasoningEffort").is_none() {
            return Ok(old.cloned().unwrap_or_default());
        }
        let mut next: Self =
            serde_json::from_value(msg.clone()).context("思考强度或模型声明无效")?;
        ensure!(
            next.reasoning_options.len() <= 7
                && next
                    .reasoning_options
                    .iter()
                    .all(|e| !matches!(e, Effort::Auto | Effort::Default)),
            "思考强度列表无效"
        );
        match next.reasoning_mode {
            Mode::Unknown | Mode::Unsupported => {
                next.reasoning_options.clear();
                next.reasoning_wire = Wire::Auto;
            }
            Mode::Toggle => {
                next.reasoning_options.clear();
                ensure!(
                    !matches!(next.reasoning_wire, Wire::Effort | Wire::Nested),
                    "模型只声明了思考开关"
                );
            }
            Mode::Effort => ensure!(
                matches!(
                    next.reasoning_wire,
                    Wire::Auto | Wire::Effort | Wire::Nested
                ),
                "模型档位格式无效"
            ),
        }
        ensure!(
            next.supports(next.reasoning_effort),
            "此模型没有声明所选思考强度，请重新选择"
        );
        Ok(next)
    }
    fn supports(&self, level: Effort) -> bool {
        if matches!(level, Effort::Auto | Effort::Default) {
            return true;
        }
        match self.reasoning_mode {
            Mode::Unsupported => false,
            Mode::Toggle => matches!(level, Effort::None | Effort::Medium),
            _ => {
                if self.reasoning_options.is_empty() {
                    level != Effort::Max
                } else {
                    self.reasoning_options.contains(&level)
                }
            }
        }
    }
    fn resolve(&self, complex: bool, qwen: bool) -> Effort {
        use Effort::*;
        if self.reasoning_mode == Mode::Unsupported || !self.supports(self.reasoning_effort) {
            return Default;
        }
        if self.reasoning_effort != Auto {
            return self.reasoning_effort;
        }
        if self.reasoning_mode == Mode::Unknown && !complex && !qwen {
            return Default;
        }
        if self.reasoning_mode == Mode::Toggle || (self.reasoning_mode == Mode::Unknown && qwen) {
            return if complex { Medium } else { None };
        }
        let preferred = if complex {
            [Medium, High, Low, Minimal, Xhigh, Max]
        } else {
            [Low, Minimal, None, Medium, High, Xhigh]
        };
        preferred
            .into_iter()
            .find(|e| self.supports(*e))
            .unwrap_or(Default)
    }
}

pub(super) struct Request {
    pub params: Value,
    pub tokens: u64,
    // This reports the option we actually sent, never inferred provider behavior.
    pub sent: &'static str,
}
impl Request {
    pub fn plain() -> Self {
        Self {
            params: json!({}),
            tokens: 300,
            sent: "default",
        }
    }
    pub fn active(&self) -> bool {
        self.params.as_object().is_some_and(|o| !o.is_empty())
    }
    pub fn new(c: &Config, complex: bool) -> Self {
        use Effort::*;
        let s = &c.reasoning;
        let qwen = c
            .model
            .rsplit('/')
            .next()
            .is_some_and(|m| m.eq_ignore_ascii_case("qwen4-35b-a3b"));
        let level = s.resolve(complex, qwen);
        if matches!(level, Default | Auto) {
            return Self::plain();
        }
        let enabled = level != None;
        let host = reqwest::Url::parse(&c.base).ok();
        let host = host.as_ref().and_then(reqwest::Url::host_str).unwrap_or("");
        let wire = match s.reasoning_wire {
            Wire::Auto if host == "openrouter.ai" => {
                if s.reasoning_mode == Mode::Toggle {
                    Wire::Enabled
                } else {
                    Wire::Nested
                }
            }
            Wire::Auto if qwen && s.reasoning_mode != Mode::Effort => Wire::Template,
            Wire::Auto if s.reasoning_mode == Mode::Toggle => Wire::Toggle,
            other => other,
        };
        let params = match wire {
            Wire::Auto | Wire::Effort => json!({"reasoning_effort":level}),
            Wire::Nested => json!({"reasoning":{"effort":level}}),
            Wire::Enabled => json!({"reasoning":{"enabled":enabled}}),
            Wire::Toggle => json!({"enable_thinking":enabled}),
            Wire::Template => json!({"chat_template_kwargs":{"enable_thinking":enabled}}),
            Wire::Thinking => json!({"thinking":{"type":if enabled{"enabled"}else{"disabled"}}}),
        };
        let tokens = match level {
            Minimal => 512,
            Low => 768,
            Medium => 1280,
            High => 2048,
            Xhigh | Max => 3072,
            _ => 300,
        };
        let sent = match wire {
            Wire::Enabled | Wire::Toggle | Wire::Template | Wire::Thinking if enabled => "enabled",
            _ => match level {
                None => "none",
                Minimal => "minimal",
                Low => "low",
                Medium => "medium",
                High => "high",
                Xhigh => "xhigh",
                Max => "max",
                Auto | Default => "default",
            },
        };
        Self {
            params,
            tokens,
            sent,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn form(mode: &str, wire: &str, choice: &str, options: Value) -> Result<Config> {
        Ok(Config {
            reasoning: Settings::from_form(
                None,
                &json!({"reasoningMode":mode,"reasoningEffort":choice,
            "reasoningWire":wire,"reasoningOptions":options}),
            )?,
            ..Default::default()
        })
    }
    #[test]
    fn explicit_choices_and_unreported_capabilities() -> Result<()> {
        for choice in ["minimal", "low", "medium", "high", "xhigh", "none"] {
            let c = form("unknown", "auto", choice, json!([]))?;
            for complex in [false, true] {
                assert_eq!(Request::new(&c, complex).sent, choice);
                assert_eq!(
                    Request::new(&c, complex).params,
                    json!({"reasoning_effort":choice})
                );
            }
        }
        let c = form("unknown", "auto", "auto", json!([]))?;
        assert!(!Request::new(&c, false).active());
        assert_eq!(
            Request::new(&c, true).params,
            json!({"reasoning_effort":"medium"})
        );
        for mode in ["unknown", "toggle", "unsupported", "effort"] {
            assert!(!Request::new(&form(mode, "auto", "default", json!([]))?, true).active());
        }
        assert!(!Request::new(&form("unsupported", "auto", "auto", json!([]))?, true).active());
        assert!(form("effort", "effort", "high", json!(["low", "medium"])).is_err());
        assert!(form("unknown", "auto", "max", json!([])).is_err());
        assert!(form("toggle", "auto", "low", json!([])).is_err());
        assert!(form("unknown", "override", "auto", json!([])).is_err());
        assert!(form("unknown", "auto", "override", json!([])).is_err());
        Ok(())
    }
    #[test]
    fn advertised_protocols_and_adaptive_selection() -> Result<()> {
        let c = form("effort", "nested", "auto", json!(["low", "high"]))?;
        assert_eq!(
            Request::new(&c, true).params,
            json!({"reasoning":{"effort":"high"}})
        );
        assert_eq!(
            Request::new(&c, false).params,
            json!({"reasoning":{"effort":"low"}})
        );
        assert_eq!(
            Request::new(&form("effort", "effort", "max", json!(["max"]))?, true).params,
            json!({"reasoning_effort":"max"})
        );
        for (wire, enabled, disabled) in [
            (
                "toggle",
                json!({"enable_thinking":true}),
                json!({"enable_thinking":false}),
            ),
            (
                "enabled",
                json!({"reasoning":{"enabled":true}}),
                json!({"reasoning":{"enabled":false}}),
            ),
            (
                "template",
                json!({"chat_template_kwargs":{"enable_thinking":true}}),
                json!({"chat_template_kwargs":{"enable_thinking":false}}),
            ),
            (
                "thinking",
                json!({"thinking":{"type":"enabled"}}),
                json!({"thinking":{"type":"disabled"}}),
            ),
        ] {
            let c = form("toggle", wire, "auto", json!([]))?;
            assert_eq!(Request::new(&c, true).sent, "enabled");
            assert_eq!(Request::new(&c, true).params, enabled);
            assert_eq!(Request::new(&c, false).params, disabled);
        }
        Ok(())
    }
}
