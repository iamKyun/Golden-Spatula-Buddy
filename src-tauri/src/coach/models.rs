//! User-initiated model discovery for the current form. No game data or
//! completion requests. Only validated IDs and allowlisted reasoning metadata
//! are returned to the UI, never a provider response or endpoint credentials.
use super::{endpoint, post, protect, Config};
use anyhow::{bail, ensure, Context, Result};
use reqwest::{blocking::Client, redirect::Policy, Url};
use serde::Serialize;
use serde_json::{json, Value};
use std::{collections::BTreeMap, io::Read, thread, time::Duration};

pub(super) fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 150 && !id.chars().any(char::is_control)
}

fn url(base: &str) -> Result<Url> {
    let mut url = endpoint(base)?;
    let path = url
        .path()
        .strip_suffix("/chat/completions")
        .context("请检查接口 URL")?;
    let dest = format!("{path}/models");
    url.set_path(&dest);
    Ok(url)
}

pub(super) const EFFORTS: [&str; 7] = ["none", "minimal", "low", "medium", "high", "xhigh", "max"];

#[derive(Debug, Serialize)]
struct Capability {
    mode: &'static str,
    wire: &'static str,
    efforts: Vec<&'static str>,
}

#[derive(Debug)]
struct ModelList {
    models: Vec<String>,
    capabilities: BTreeMap<String, Capability>,
}

#[derive(Default)]
struct Declarations {
    // Authoritative choices (schema/explicit support), then legacy hints.
    // Each bit corresponds to one EFFORTS entry, never a provider string.
    levels: Option<(bool, u8)>,
    // Parameter declarations take precedence over generic descriptions. Tie
    // breaking must not depend on ordering of duplicate provider records.
    effort: Option<(u8, &'static str)>,
    toggle: Option<(bool, &'static str)>,
    disabled: bool,
    no_effort: bool,
    no_toggle: bool,
}

impl Declarations {
    fn levels(&mut self, value: &Value, explicit: bool) -> bool {
        // A scalar such as reasoning_effort:"high" is often just the default.
        // Only a list describes choices; never expand defaults into extra levels.
        let Some(list) = value.as_array() else {
            return false;
        };
        if list.len() > 32 {
            if explicit {
                self.levels = Some((true, 0));
            }
            return false;
        }
        let mut mask = 0u8;
        let mut excluded = 0u8;
        for item in list {
            let level = item
                .as_str()
                .or_else(|| item["effort"].as_str())
                .or_else(|| item["level"].as_str())
                .or_else(|| item["value"].as_str())
                .or_else(|| item["id"].as_str());
            if let Some(name) = level.filter(|s| s.len() <= 12) {
                if let Some(i) = EFFORTS.iter().position(|v| v.eq_ignore_ascii_case(name)) {
                    if item["supported"] == false
                        || item["disabled"] == true
                        || item["enabled"] == false
                    {
                        excluded |= 1 << i;
                    } else {
                        mask |= 1 << i;
                    }
                }
            }
        }
        mask &= !excluded;
        if mask == 0 && !explicit {
            return false;
        }
        // Duplicate rows must never widen an explicit list. Conflicting equally
        // authoritative lists have no safe choice, so use the provider default.
        self.levels = Some(match self.levels {
            Some((prior, old)) if prior == explicit => (prior, old & mask),
            Some((true, old)) => (true, old),
            _ => (explicit, mask),
        });
        true
    }

    fn effort_field(&mut self, field: &Value, wire: &'static str, parameter: bool, explicit: bool) {
        if field.is_null() {
            return;
        }
        let explicit = explicit
            || field["enum"].is_array()
            || field["schema"]["enum"].is_array()
            || field["supported_values"].is_array();
        let mut declared = self.levels(field, explicit);
        for key in ["enum", "values", "supported_values", "levels", "options"] {
            declared |= self.levels(&field[key], explicit);
        }
        declared |= self.levels(&field["schema"]["enum"], true);
        if declared
            || field == true
            || field["supported"] == true
            || parameter
                && (matches!(
                    field.as_str(),
                    Some("reasoning_effort" | "reasoning.effort")
                ) || field["type"] == "string"
                    || field["name"].is_string())
        {
            let priority = if parameter { 2 } else { u8::from(explicit) };
            self.effort = self.effort.max(Some((priority, wire)));
        }
        self.no_effort |= field == false || field["supported"] == false;
    }

    fn toggle_field(&mut self, name: &str, parameter: bool) {
        let wire = match name {
            "reasoning.enabled" => "enabled",
            "enable_thinking" => "toggle",
            "chat_template_kwargs.enable_thinking" => "template",
            "thinking.type" | "thinking" => "thinking",
            "reasoning"
            | "supports_reasoning"
            | "supports_thinking"
            | "reasoning_supported"
            | "thinking_supported" => "auto",
            _ => return,
        };
        self.toggle = self.toggle.max(Some((parameter && wire != "auto", wire)));
    }

    fn parameter(&mut self, name: &str, value: &Value) {
        // A provider can describe object-valued parameters by their JSON Schema.
        // Inspect only the two known child paths, never provider-defined keys.
        if matches!(name, "reasoning" | "chat_template_kwargs") && value.is_object() {
            for fields in [value, &value["properties"], &value["schema"]["properties"]] {
                if name == "reasoning" {
                    self.effort_field(&fields["effort"], "nested", true, true);
                    if fields["enabled"] == true || fields["enabled"]["type"] == "boolean" {
                        self.toggle_field("reasoning.enabled", true);
                    }
                } else if fields["enable_thinking"] == true
                    || fields["enable_thinking"]["type"] == "boolean"
                {
                    self.toggle_field("chat_template_kwargs.enable_thinking", true);
                }
            }
        }
        match name {
            "reasoning_effort" => self.effort_field(value, "effort", true, true),
            "reasoning.effort" => self.effort_field(value, "nested", true, true),
            "reasoning"
            | "thinking"
            | "thinking.type"
            | "enable_thinking"
            | "reasoning.enabled"
            | "chat_template_kwargs.enable_thinking" => {
                if value == true || value.as_str() == Some(name) || value.is_object() {
                    self.toggle_field(name, true);
                }
                self.no_toggle |= value == false || value["supported"] == false;
            }
            _ => {}
        }
    }

    fn parameters(&mut self, params: &Value) {
        if let Some(list) = params.as_array().filter(|a| a.len() <= 256) {
            for item in list {
                let name = item.as_str().or_else(|| item["name"].as_str());
                if let Some(name) = name.filter(|s| s.len() <= 64) {
                    self.parameter(name, item);
                }
            }
        } else if let Some(map) = params.as_object().filter(|m| m.len() <= 256) {
            for (name, value) in map {
                self.parameter(name, value);
            }
        }
    }

    fn add(&mut self, row: &Value) {
        // Inspect only known, bounded paths. A default setting (e.g. enabled=false)
        // or an absent field is not a declaration that the feature is unavailable.
        for fields in [row, &row["capabilities"]] {
            if !fields.is_object() {
                continue;
            }
            for key in [
                "reasoning_effort",
                "reasoning_efforts",
                "supports_reasoning_effort",
                "reasoning_effort_supported",
            ] {
                self.effort_field(&fields[key], "effort", false, false);
            }
            for key in [
                "supported_reasoning_efforts",
                "reasoning_effort_levels",
                "supported_reasoning_effort_levels",
            ] {
                self.effort_field(&fields[key], "effort", false, true);
            }
            let reasoning = &fields["reasoning"];
            self.disabled |= fields["reasoning_disabled"] == true || reasoning["disabled"] == true;
            self.effort_field(&fields["reasoning.effort"], "nested", false, false);
            for key in ["effort", "efforts", "supports_effort"] {
                self.effort_field(&reasoning[key], "nested", false, false);
            }
            for key in [
                "supported_efforts",
                "effort_levels",
                "supported_effort_levels",
            ] {
                self.effort_field(&reasoning[key], "nested", false, true);
            }
            for key in [
                "reasoning",
                "thinking",
                "supports_reasoning",
                "supports_thinking",
                "reasoning_supported",
                "thinking_supported",
                "enable_thinking",
                "thinking.type",
                "reasoning.enabled",
                "chat_template_kwargs.enable_thinking",
            ] {
                let v = &fields[key];
                if v == true || v["supported"] == true {
                    self.toggle_field(key, false);
                }
                if matches!(
                    key,
                    "reasoning" | "supports_reasoning" | "reasoning_supported"
                ) {
                    self.disabled |= v == false || v["supported"] == false;
                } else if matches!(key, "thinking" | "supports_thinking" | "thinking_supported") {
                    self.no_toggle |= v == false || v["supported"] == false;
                } else {
                    // Raw enable_thinking:false describes the initial setting.
                    self.no_toggle |= v["supported"] == false;
                }
            }
            if reasoning["enabled"] == true {
                self.toggle_field("reasoning.enabled", false);
            }
            if fields["chat_template_kwargs"]["enable_thinking"] == true {
                self.toggle_field("chat_template_kwargs.enable_thinking", false);
            }
            if matches!(
                fields["thinking"]["type"].as_str(),
                Some("enabled" | "disabled")
            ) {
                self.toggle_field("thinking.type", false);
            }
            self.parameters(&fields["supported_parameters"]);
        }
    }

    fn finish(self) -> Capability {
        let mut efforts = Vec::new();
        let (mode, wire) = if self.disabled || self.levels.is_some_and(|(_, mask)| mask == 0) {
            ("unsupported", "auto")
        } else if let Some((_, wire)) = self.effort.filter(|(priority, _)| {
            !self.no_effort
                && (*priority > 0
                    || self.no_toggle
                    || !self.toggle.is_some_and(|(parameter, _)| parameter))
        }) {
            if let Some((_, mask)) = self.levels {
                efforts.extend(
                    EFFORTS
                        .into_iter()
                        .enumerate()
                        .filter_map(|(i, name)| (mask & (1 << i) != 0).then_some(name)),
                );
            }
            ("effort", wire)
        } else if let Some((_, wire)) = self.toggle.filter(|_| !self.no_toggle) {
            ("toggle", wire)
        } else if self.no_effort || self.no_toggle {
            ("unsupported", "auto")
        } else {
            ("unknown", "auto")
        };
        Capability {
            mode,
            wire,
            efforts,
        }
    }
}

fn parse(data: &Value) -> Result<ModelList> {
    let rows = data["data"]
        .as_array()
        .or_else(|| data["models"].as_array())
        .or_else(|| data.as_array())
        .context("接口未提供模型列表，可手动输入模型 ID")?;
    // The HTTP byte limit alone still allows an oversized list of tiny IDs.
    ensure!(rows.len() <= 32_768, "模型列表过大，请手动输入模型 ID");
    let mut ids = BTreeMap::<String, Declarations>::new();
    for row in rows {
        let Some(id) = row["id"]
            .as_str()
            .or_else(|| row["name"].as_str())
            .or_else(|| row.as_str())
        else {
            continue;
        };
        let id = id.trim();
        if valid_id(id) {
            ids.entry(id.to_owned()).or_default().add(row);
        }
    }
    ensure!(!ids.is_empty(), "未找到可用模型，可手动输入模型 ID");
    Ok(ModelList {
        models: ids.keys().cloned().collect(),
        capabilities: ids.into_iter().map(|(id, d)| (id, d.finish())).collect(),
    })
}

fn fetch(c: &Config) -> Result<ModelList> {
    let dest = url(&c.base)?;
    let client = Client::builder()
        .no_proxy()
        .redirect(Policy::none())
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(12))
        .build()
        .context("初始化模型连接失败")?;
    let mut request = client
        .get(dest)
        .header(reqwest::header::ACCEPT, "application/json");
    if !c.token.is_empty() {
        let key = String::from_utf8(protect(&c.token, false).context("请重新填写 Key")?)
            .context("请重新填写 Key")?;
        request = request.bearer_auth(key);
    }
    let response = request.send().map_err(|e| {
        if e.is_timeout() {
            anyhow::anyhow!("获取模型超时，请检查 URL")
        } else {
            anyhow::anyhow!("无法获取模型，请检查 URL 和网络")
        }
    })?;
    match response.status().as_u16() {
        200..=299 => {}
        401 | 403 => bail!("接口拒绝访问，请检查 Key 和模型权限"),
        404 | 405 => bail!("接口不支持获取模型，请检查 URL 或手动输入模型 ID"),
        429 => bail!("接口请求过多，请稍后获取模型"),
        300..=399 => bail!("接口发生重定向，请直接填写目标 URL"),
        status => bail!("获取模型失败（HTTP {status}），可手动输入模型 ID"),
    }
    const MAX_BYTES: u64 = 4 * 1024 * 1024;
    let mut bytes = Vec::new();
    response
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .context("读取模型列表失败")?;
    ensure!(
        bytes.len() <= MAX_BYTES as usize,
        "模型列表过大，请手动输入模型 ID"
    );
    parse(&serde_json::from_slice(&bytes).context("模型列表格式不兼容，请手动输入模型 ID")?)
}

pub(super) fn request(app: tauri::AppHandle, c: Config, id: u64) {
    thread::spawn(move || {
        crate::low_priority();
        let result = match fetch(&c) {
            Ok(list) => json!({"request":id,"models":list.models,"capabilities":list.capabilities}),
            Err(error) => json!({"request":id,"error":error.to_string()}),
        };
        post(&app, "coachModels", result);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coach::{from_msg, mock};
    use std::net::TcpListener;

    #[test]
    fn model_urls_and_supported_lists() -> Result<()> {
        for base in [
            "https://example.org/llm/v1/",
            "https://example.org/llm/v1/chat/completions",
        ] {
            assert_eq!(url(base)?.as_str(), "https://example.org/llm/v1/models");
        }
        assert_eq!(url("http://localhost:8080")?.path(), "/models");
        assert!(url("http://example.org").is_err());
        assert!(url("https://example.org/v1?token=x").is_err());
        assert_eq!(
            parse(
                &json!({"data":[{"id":"b"},{"id":" a "},{"id":"b"},{"id":" "},{"id":"bad\nvalue"},{"id":"x".repeat(151)},{}]})
            )?.models,
            ["a", "b"]
        );
        assert_eq!(
            parse(&json!({"models":[{"name":"local/35b"},"fast:7b"]}))?.models,
            ["fast:7b", "local/35b"]
        );
        assert!(parse(&json!({"data":[]})).is_err());
        assert!(parse(&json!({"error":"private_text"})).is_err());
        Ok(())
    }

    #[test]
    fn only_declared_efforts_are_exposed_for_the_exact_model() -> Result<()> {
        let result = parse(&json!({"data":[
            {"id":"provider/a","reasoning_efforts":["high","low","low","private_text"]},
            {"id":" provider/a ","supported_reasoning_efforts":["MAX","medium","xhigh"]},
            {"id":"provider/A","reasoning_effort":{"enum":["minimal","none"]}},
            {"id":"provider/b","capabilities":{"reasoning":{"efforts":["medium"]}}},
            {"id":"provider/c","supported_parameters":[
                {"name":"reasoning_effort","schema":{"enum":["high","low"]},"description":"private_text"}
            ]},
            {"id":"provider/d","supported_parameters":{"reasoning_effort":{"enum":["high","xhigh"]}}},
            {"id":"provider/e","supported_parameters":["reasoning_effort","temperature"]},
            {"id":"provider/f","capabilities":{"supports_thinking":true}},
            {"id":"provider/g","supported_parameters":["enable_thinking"]},
            {"id":"provider/h","reasoning":{"enabled":false}},
            {"id":"provider/i","supported_parameters":["temperature"]},
            {"id":"provider/j","supported_parameters":{"reasoning_effort":false}},
            {"id":"provider/k","capabilities":{"reasoning":false}},
            {"id":"provider/k","reasoning_efforts":["medium"]},
            {"id":"provider/l","reasoning_efforts":["custom","private_text"],"private":"private_text"},
            {"id":"provider/n","supported_parameters":[{"name":"thinking","supported":false}]},
            {"id":"provider/o","supported_parameters":{"reasoning_effort":{"type":"string"}}},
            {"id":"x".repeat(151),"reasoning_effort":"high"},
            {"id":"bad\nvalue","reasoning":true},
            "provider/m"
        ]}))?;
        let c = &result.capabilities;
        assert_eq!(result.models.len(), 16);
        assert_eq!(result.models, c.keys().cloned().collect::<Vec<_>>());
        assert_eq!(c["provider/a"].efforts, ["medium", "xhigh", "max"]);
        assert_eq!(c["provider/A"].efforts, ["none", "minimal"]);
        assert_eq!(c["provider/b"].efforts, ["medium"]);
        assert_eq!(c["provider/c"].efforts, ["low", "high"]);
        assert_eq!(c["provider/d"].efforts, ["high", "xhigh"]);
        assert_eq!(c["provider/e"].mode, "effort");
        assert_eq!(c["provider/o"].mode, "effort");
        assert!(c["provider/e"].efforts.is_empty());
        for name in ["provider/f", "provider/g"] {
            assert_eq!(c[name].mode, "toggle");
        }
        for name in ["provider/h", "provider/i", "provider/l", "provider/m"] {
            assert_eq!(c[name].mode, "unknown");
        }
        for name in ["provider/j", "provider/k", "provider/n"] {
            assert_eq!(c[name].mode, "unsupported");
            assert!(c[name].efforts.is_empty());
        }
        assert!(!serde_json::to_string(c)?.contains("private_text"));
        Ok(())
    }

    #[test]
    fn untrusted_metadata_is_bounded_and_never_echoed() -> Result<()> {
        let parsed = parse(&json!([{
            "id":"local",
            "supported_parameters":vec!["reasoning_effort";257],
            "supported_reasoning_efforts":vec!["high";33],
            "reasoning_effort":{"enum":["m".repeat(200),null,"low\n",{"value":"high"}]},
            "capabilities":{"thinking":"false"},
            "unsupported":false,"metadata":{"reasoning_effort":"max"}
        }]))?;
        assert_eq!(
            json!(parsed.capabilities),
            json!({"local":{"efforts":[],"mode":"unsupported","wire":"auto"}})
        );
        assert!(parse(&Value::Array(vec![Value::Null; 32_769])).is_err());
        Ok(())
    }

    #[test]
    fn defaults_do_not_override_named_levels_or_disable_a_supported_protocol() -> Result<()> {
        let parsed = parse(&json!([
            {"id":"flat","reasoning_effort":"max","enable_thinking":false,
             "reasoning_effort_levels":["low","medium"]},
            {"id":"objects","supported_reasoning_efforts":[{"effort":"minimal","description":"private_text"},
                {"value":"low"},{"level":"medium"},"high",{"id":"high","supported":false},{"effort":"xhigh","disabled":true}]},
            {"id":"nested","reasoning":{"effort":"high","enabled":false,
                "supported_efforts":[{"effort":"low"},{"effort":"medium"}]}},
            {"id":"default","reasoning_effort":"high","reasoning":{"effort":"max"},
             "enable_thinking":false,"default_reasoning_effort":"xhigh"},
            {"id":"switch","supports_reasoning_effort":false,"supported_parameters":["enable_thinking"]},
            {"id":"effort","supports_thinking":false,"supported_parameters":[
                {"name":"reasoning_effort","schema":{"default":"high","enum":["none","low"]}}]},
            {"id":"disabled","supports_reasoning":false,"reasoning_effort_levels":["low","high"]},
            {"id":"disabled-nested","reasoning":{"disabled":true,"supported_efforts":["low"]}},
            {"id":"disabled-flag","reasoning_disabled":true,"supported_parameters":["enable_thinking"]},
            {"id":"both","capabilities":{"reasoning":{"supported":true,"effort_levels":[{"value":"low"}]}}}
        ]))?;
        let c = &parsed.capabilities;
        assert_eq!(c["flat"].efforts, ["low", "medium"]);
        assert_eq!(c["objects"].efforts, ["minimal", "low", "medium"]);
        assert_eq!(c["nested"].efforts, ["low", "medium"]);
        assert_eq!(c["nested"].wire, "nested");
        assert_eq!(c["default"].mode, "unknown");
        assert!(c["default"].efforts.is_empty());
        assert_eq!(c["switch"].mode, "toggle");
        assert_eq!(c["switch"].wire, "toggle");
        assert_eq!(c["effort"].efforts, ["none", "low"]);
        assert_eq!(c["disabled"].mode, "unsupported");
        assert_eq!(c["disabled-nested"].mode, "unsupported");
        assert_eq!(c["disabled-flag"].mode, "unsupported");
        assert_eq!(c["both"].efforts, ["low"]);
        assert!(!serde_json::to_string(c)?.contains("private_text"));
        Ok(())
    }

    #[test]
    fn contradictory_or_unusable_explicit_lists_never_enable_all_levels() -> Result<()> {
        let mut rows = vec![
            json!({"id":"prefer","reasoning":{"efforts":["max"]}}),
            json!({"id":"prefer","supported_reasoning_efforts":["low"]}),
            json!({"id":"overlap","reasoning_effort_levels":["minimal","low","medium"]}),
            json!({"id":"overlap","supported_reasoning_efforts":["low","high"]}),
            json!({"id":"conflict","reasoning_effort":{"enum":["max"]}}),
            json!({"id":"conflict","reasoning_effort_levels":["minimal","low"]}),
            json!({"id":"empty","supported_reasoning_efforts":[],"supported_parameters":["reasoning_effort"]}),
            json!({"id":"unsupported","reasoning":{"supported_efforts":["unrecognized"]}}),
        ];
        for _ in 0..2 {
            let c = parse(&json!(rows))?.capabilities;
            assert_eq!(c["prefer"].wire, "effort");
            assert_eq!(c["prefer"].efforts, ["low"]);
            assert_eq!(c["overlap"].efforts, ["low"]);
            for id in ["conflict", "empty", "unsupported"] {
                assert_eq!(c[id].mode, "unsupported");
                assert_eq!(c[id].wire, "auto");
                assert!(c[id].efforts.is_empty());
            }
            rows.reverse();
        }
        Ok(())
    }

    #[test]
    fn parameter_wires_are_explicit_and_never_copied_from_the_provider() -> Result<()> {
        let sample = json!({"models":[
            {"id":"flat","supported_reasoning_efforts":["high","low"]},
            {"id":"nested","reasoning":{"supported_efforts":["medium"]}},
            {"id":"flat-param","supported_parameters":["reasoning_effort"],"reasoning":{"efforts":["max"]}},
            {"id":"nested-param","supported_parameters":["reasoning.effort"],"reasoning_efforts":["high"]},
            {"id":"nested-object","supported_parameters":{"reasoning":{"effort":{"enum":["low","high"]}}}},
            {"id":"enabled","supported_parameters":["reasoning.enabled"]},
            {"id":"toggle","supported_parameters":[{"name":"enable_thinking","type":"boolean"}]},
            {"id":"template","supported_parameters":["chat_template_kwargs.enable_thinking"]},
            {"id":"type","supported_parameters":["thinking.type"]},
            {"id":"thinking","supported_parameters":["thinking"]},
            {"id":"generic","reasoning":true,"wire":"private"},
            {"id":"unknown","supported_parameters":["other"],"wire":"private"},
            {"id":"blocked","supports_reasoning":false,"supported_parameters":["thinking.type"]},
            {"id":"template-map","capabilities":{"supported_parameters":{"chat_template_kwargs":{"enable_thinking":true}}}}
        ]});
        let c = parse(&sample)?.capabilities;
        for (id, mode, wire) in [
            ("flat", "effort", "effort"),
            ("nested", "effort", "nested"),
            ("flat-param", "effort", "effort"),
            ("nested-param", "effort", "nested"),
            ("nested-object", "effort", "nested"),
            ("enabled", "toggle", "enabled"),
            ("toggle", "toggle", "toggle"),
            ("template", "toggle", "template"),
            ("type", "toggle", "thinking"),
            ("thinking", "toggle", "thinking"),
            ("generic", "toggle", "auto"),
            ("unknown", "unknown", "auto"),
            ("blocked", "unsupported", "auto"),
            ("template-map", "toggle", "template"),
        ] {
            assert_eq!((c[id].mode, c[id].wire), (mode, wire), "{id}");
        }
        assert_eq!(c["flat"].efforts, ["low", "high"]);
        assert_eq!(c["nested"].efforts, ["medium"]);
        assert_eq!(c["nested-object"].efforts, ["low", "high"]);
        assert!(!serde_json::to_string(&c)?.contains("private"));
        Ok(())
    }

    #[test]
    fn nested_parameter_schema_outranks_defaults_and_legacy_hints() -> Result<()> {
        let c = parse(&json!([
            {"id":"nested","reasoning_efforts":["max"],"supported_parameters":[
                {"name":"reasoning","schema":{"properties":{"effort":{"type":"string","default":"high",
                    "enum":["low","medium"]}}}}]},
            {"id":"switch","reasoning_efforts":["high"],"supported_parameters":[
                {"name":"reasoning","schema":{"properties":{"enabled":{"type":"boolean","default":false}}}}]},
            {"id":"template","supported_parameters":{"chat_template_kwargs":{
                "properties":{"enable_thinking":{"type":"boolean","default":false}}}}},
            {"id":"list","supported_parameters":["reasoning_effort"],"supported_reasoning_efforts":[
                {"effort":"none"},{"effort":"medium","enabled":false},{"effort":"low"}]}
        ]))?.capabilities;
        assert_eq!(c["nested"].wire, "nested");
        assert_eq!(c["nested"].efforts, ["low", "medium"]);
        assert_eq!(c["switch"].mode, "toggle");
        assert_eq!(c["switch"].wire, "enabled");
        assert!(c["switch"].efforts.is_empty());
        assert_eq!(c["template"].wire, "template");
        assert_eq!(c["list"].efforts, ["none", "low"]);
        Ok(())
    }

    /// Explicit diagnostic only. Reads the active profile and sends one GET /models.
    /// Never print configuration, IDs, errors from providers, or the response body.
    #[test]
    #[ignore = "需显式指定本机当前接口配置目录，访问一次真实模型列表"]
    fn selected_model_metadata() -> Result<()> {
        let dir = std::path::PathBuf::from(
            std::env::var_os("BUDDY_MODEL_LIST_PROFILE_DIR").context("未指定接口配置目录")?,
        );
        ensure!(
            dir.is_absolute()
                && dir.file_name() == Some(std::ffi::OsStr::new("profile"))
                && dir.join("coach.json").is_file(),
            "接口配置目录无效"
        );
        // settings(dir) resolves the sibling profile/coach.json from dir's parent.
        let current = crate::coach::Profiles::load(&dir)
            .map_err(|_| anyhow::anyhow!("无法读取当前接口配置"))?
            .current();
        ensure!(
            !current.base.is_empty() && valid_id(&current.model),
            "尚未选择有效模型"
        );
        let result = fetch(&current).map_err(|_| anyhow::anyhow!("读取当前接口的模型列表失败"))?;
        let declared = result
            .capabilities
            .values()
            .filter(|c| c.mode != "unknown")
            .count();
        let selected = result.capabilities.get(&current.model);
        println!(
            "模型数={} 声明能力数={} 当前模型存在={} 模式={} 档位={:?}",
            result.models.len(),
            declared,
            selected.is_some(),
            selected.map_or("unknown", |c| c.mode),
            selected.map_or(&[][..], |c| c.efforts.as_slice())
        );
        Ok(())
    }

    #[test]
    fn model_fetch_uses_only_form_credentials_and_hides_provider_errors() -> Result<()> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let base = format!("http://{}/v1", listener.local_addr()?);
        let server = thread::spawn(move || -> Result<()> {
            for code in [200, 401, 404] {
                let (socket, _) = listener.accept()?;
                mock::model_list(&socket, (code == 200).then_some("Bearer saved-only"))?;
                mock::respond(
                    &socket,
                    code,
                    &json!({"data":[{"id":"local/fast"}],"private":"private_text"}),
                )?;
            }
            Ok(())
        });
        let saved = from_msg(
            &Config::default(),
            &json!({"base":base,"model":"old","key":"saved-only"}),
        )?;
        let msg = json!({"base":base,"type":"listCoachModels"});
        let existing = from_msg(&saved, &msg)?;
        let fetched = fetch(&existing)?;
        assert_eq!(fetched.models, ["local/fast"]);
        assert_eq!(fetched.capabilities["local/fast"].mode, "unknown");
        let new = from_msg(&Config::default(), &msg)?;
        let deny = fetch(&new).unwrap_err().to_string();
        assert!(deny.contains("Key") && !deny.contains("private"));
        let missing = fetch(&new).unwrap_err().to_string();
        assert!(missing.contains("手动") && !missing.contains("private"));
        server.join().unwrap()
    }
}
