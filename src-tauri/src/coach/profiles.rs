//! Local endpoint profiles. Only the current endpoint is used by the agent.
//! Secrets are DPAPI blobs, never exposed in a settings event or copied
//! between entries, even if they point at the same provider.
use super::{data, endpoint, from_msg, models, public, settings, Config};
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{fs, path::Path};

#[derive(Deserialize, Serialize)]
struct Profile {
    id: u64,
    name: String,
    #[serde(flatten)]
    config: Config,
}

#[derive(Deserialize, Serialize)]
pub(super) struct Profiles {
    active: u64,
    next_id: u64,
    enabled: bool,
    profiles: Vec<Profile>,
}
impl Profiles {
    fn empty() -> Self {
        Self {
            active: 0,
            next_id: 1,
            enabled: false,
            profiles: vec![],
        }
    }
    pub fn load(root: &Path) -> Result<Self> {
        let bytes = match fs::read(settings(root)) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::empty()),
            Err(e) => return Err(e).context("AI 接口设置读取失败，原文件已保留"),
        };
        let invalid = "AI 接口配置异常，原文件已保留";
        let value: Value = serde_json::from_slice(&bytes).context(invalid)?;
        if value.get("profiles").is_some() {
            let saved: Self = serde_json::from_value(value).context(invalid)?;
            ensure!(
                saved.profiles.iter().any(|p| p.id == saved.active)
                    && saved.profiles.iter().enumerate().all(|(i, p)| {
                        p.id > 0
                            && p.id < saved.next_id
                            && !p.config.model.is_empty()
                            && !p.config.base.is_empty()
                            && !saved.profiles[..i].iter().any(|old| old.id == p.id)
                    }),
                invalid
            );
            return Ok(saved);
        }
        // Read a single legacy endpoint without touching its file or
        // decrypting the saved token. Migrate on the first explicit write.
        ensure!(
            value["base"].is_string() && value["model"].is_string(),
            invalid
        );
        let config: Config = serde_json::from_value(value).context(invalid)?;
        if config.base.is_empty() && config.model.is_empty() && config.token.is_empty() {
            return Ok(Self::empty());
        }
        ensure!(!config.base.is_empty() && !config.model.is_empty(), invalid);
        Ok(Self {
            active: 1,
            next_id: 2,
            enabled: config.enabled,
            profiles: vec![Profile {
                id: 1,
                name: config.model.chars().take(40).collect(),
                config,
            }],
        })
    }
    pub fn persist(&self, root: &Path) -> Result<()> {
        let file = settings(root);
        if self.profiles.is_empty() {
            if file.is_file() {
                fs::remove_file(file)?;
            }
            return Ok(());
        }
        fs::create_dir_all(file.parent().unwrap())?;
        data::atomic(&file, &serde_json::to_vec(self)?)
    }
    fn active(&self) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.id == self.active)
    }
    pub fn current(&self) -> Config {
        let mut c = self.active().map(|p| p.config.clone()).unwrap_or_default();
        c.enabled = self.enabled;
        c
    }
    pub fn public(&self) -> Value {
        let mut view = public(&self.current());
        view["profileId"] = json!(self.active);
        view["name"] = json!(self.active().map(|p| p.name.as_str()).unwrap_or_default());
        view["profiles"] = Value::Array(
            self.profiles
                .iter()
                .map(|p| json!({"id":p.id,"name":p.name,"model":p.config.model}))
                .collect(),
        );
        view
    }
    pub fn check_active(&self, msg: &Value) -> Result<()> {
        if let Some(id) = msg.get("profileId") {
            ensure!(
                id.as_u64() == Some(self.active),
                "当前接口已变化，请重新选择"
            );
        } else {
            ensure!(self.profiles.len() <= 1, "请先选择接口");
        }
        Ok(())
    }
    pub fn form(&self, msg: &Value) -> Result<Config> {
        self.check_active(msg)?;
        if msg["newProfile"] == true {
            return from_msg(&Config::default(), msg);
        }
        from_msg(&self.current(), msg)
    }
    pub fn update(&mut self, mode: &str, msg: &Value) -> Result<()> {
        self.check_active(msg)?;
        match mode {
            "saveCoach" => {
                let config = self.form(msg)?;
                let name = msg["name"].as_str().unwrap_or("").trim();
                ensure!(
                    name.chars().count() <= 40 && !name.chars().any(char::is_control),
                    "接口名称最多 40 个字"
                );
                let name = if name.is_empty() {
                    config.model.chars().take(40).collect()
                } else {
                    name.to_owned()
                };
                self.enabled = config.enabled;
                if self.active == 0 || msg["newProfile"] == true {
                    let id = self.next_id;
                    self.next_id = id.checked_add(1).context("接口编号已用尽")?;
                    self.profiles.push(Profile { id, name, config });
                    self.active = id;
                } else {
                    let p = self
                        .profiles
                        .iter_mut()
                        .find(|p| p.id == self.active)
                        .context("接口已删除")?;
                    p.config = config;
                    p.name = name;
                }
            }
            "selectCoach" => {
                let next = msg["nextId"].as_u64().context("请选择要使用的接口")?;
                ensure!(self.profiles.iter().any(|p| p.id == next), "未找到这个接口");
                self.active = next;
            }
            "enableCoach" => {
                // Unlike legacy form submissions, enabling live requests always
                // requires the explicit saved profile the player just saw.
                let saved = self
                    .active()
                    .context("请先在「大模型 API 设置」保存一个接口")?;
                ensure!(msg.get("profileId").is_some(), "请先选择接口");
                let c = &saved.config;
                ensure!(
                    c.base.len() <= 500 && !c.model.trim().is_empty() && models::valid_id(&c.model),
                    "请在「大模型 API 设置」检查接口地址和模型 ID"
                );
                endpoint(&c.base)?;
                self.enabled = true;
            }
            "disableCoach" => self.enabled = false,
            "resetCoach" => {
                // Deleting an active profile must not start billing a different provider.
                self.profiles.retain(|p| p.id != self.active);
                self.active = self.profiles.first().map_or(0, |p| p.id);
                self.enabled = false;
            }
            _ => bail!("未知接口操作"),
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::super::protect;
    use super::*;

    #[test]
    fn enable_only_resumes_the_saved_active_profile() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = &temp.path().join("data");
        let file = settings(root);
        let mut a = Profiles::load(root)?;
        let mut form = json!({"profileId":0,"newProfile":true,"name":"本机",
            "base":"http://127.0.0.1:61000/v1","model":"offline","enabled":false});
        assert!(a.update("enableCoach", &form).is_err());
        assert!(!a.current().enabled && !file.exists());
        a.update("saveCoach", &form)?;
        a.persist(root)?;
        assert!(a.update("enableCoach", &json!({})).is_err());
        assert!(a.update("enableCoach", &json!({"profileId":0})).is_err());
        // A local endpoint may legitimately have no API key.
        a.update("enableCoach", &json!({"profileId":1}))?;
        assert!(a.current().enabled && a.current().token.is_empty());
        let other = json!({"profileId":1,"newProfile":true,"name":"备用",
            "base":"http://localhost:61001/v1","model":"second","key":"second-test-key",
            "enabled":true,"reasoningMode":"effort","reasoningEffort":"high",
            "reasoningWire":"nested","reasoningOptions":["low","high"]});
        a.update("saveCoach", &other)?;
        a.persist(root)?;
        let before = fs::read(&file)?;
        a.update("disableCoach", &json!({"profileId":2}))?;
        a.persist(root)?;
        let mut a = Profiles::load(root)?;
        assert!(!a.current().enabled);
        assert!(a.update("enableCoach", &json!({"profileId":1})).is_err());
        assert!(!a.current().enabled);
        // A stale editor cannot create, switch or replace the saved endpoint.
        form["profileId"] = json!(2);
        form["nextId"] = json!(1);
        form["clearKey"] = json!(true);
        form["key"] = json!("ignored-test-key");
        form["reasoningEffort"] = json!("invalid");
        a.update("enableCoach", &form)?;
        a.persist(root)?;
        assert_eq!(fs::read(&file)?, before);
        let saved = Profiles::load(root)?;
        assert!(saved.current().enabled);
        assert_eq!(saved.public()["profileId"], 2);
        assert_eq!(saved.public()["reasoningEffort"], "high");
        assert_eq!(protect(&saved.current().token, false)?, b"second-test-key");
        Ok(())
    }

    #[test]
    fn enable_rejects_invalid_saved_endpoints_without_using_the_form() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = &temp.path().join("data");
        let file = settings(root);
        fs::create_dir_all(file.parent().unwrap())?;
        for (base, model) in [
            ("http://example.org/v1", "model"),
            ("https://example.org/v1", "  "),
            ("https://example.org/v1", "invalid\nmodel"),
        ] {
            let bytes = serde_json::to_vec(&json!({"base":base,"model":model,"enabled":false}))?;
            fs::write(&file, &bytes)?;
            let mut profiles = Profiles::load(root)?;
            let form = json!({"profileId":1,"base":"http://localhost/v1","model":"valid"});
            assert!(profiles.update("enableCoach", &form).is_err());
            assert!(!profiles.current().enabled);
            assert_eq!(fs::read(&file)?, bytes);
        }
        Ok(())
    }

    #[test]
    fn migrate_switch_and_remove_without_sharing_tokens() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = &temp.path().join("data");
        let file = settings(root);
        fs::create_dir_all(file.parent().unwrap())?;
        let base = "http://127.0.0.1:61000/v1";
        let encrypted = protect(b"first-test-key", true)?;
        let legacy = serde_json::to_vec(
            &json!({"base":base,"model":"first","enabled":true,"seconds":8,"token":encrypted}),
        )?;
        fs::write(&file, &legacy)?;
        let mut a = Profiles::load(root)?;
        assert_eq!(fs::read(&file)?, legacy);
        assert!(a.current().enabled);
        assert_eq!(a.current().token, encrypted);
        assert_eq!(a.public()["profileId"], 1);
        let mut new = json!({"profileId":1,"newProfile":true,"name":"备用","base":base,"model":"second","seconds":30,"enabled":true});
        assert!(a.form(&new)?.token.is_empty());
        assert_eq!(a.public()["reasoningEffort"], "auto");
        new["key"] = json!("second-test-key");
        new["reasoningEffort"] = json!("high");
        new["reasoningMode"] = json!("effort");
        new["reasoningWire"] = json!("nested");
        new["reasoningOptions"] = json!(["low", "high"]);
        a.update("saveCoach", &new)?;
        a.persist(root)?;
        let mut a = Profiles::load(root)?;
        assert_eq!(a.active, 2);
        assert!(a.public().get("seconds").is_none());
        assert!(!fs::read_to_string(&file)?.contains("seconds"));
        assert_eq!(protect(&a.current().token, false)?, b"second-test-key");
        assert!(a.form(&new).is_err());
        assert!(a.update("saveCoach", &new).is_err());
        assert!(a
            .update("selectCoach", &json!({"profileId":2,"nextId":99}))
            .is_err());
        let view = a.public();
        assert_eq!(view["profiles"].as_array().unwrap().len(), 2);
        assert_eq!(view["name"], "备用");
        assert_eq!(view["reasoningEffort"], "high");
        assert_eq!(view["reasoningOptions"], json!(["low", "high"]));
        assert_eq!(view["reasoningMode"], "effort");
        assert_eq!(view["reasoningWire"], "nested");
        assert!(!view.to_string().contains("token"));
        assert!(!view.to_string().contains("test-key"));
        assert!(!fs::read_to_string(&file)?.contains("test-key"));
        a.update("selectCoach", &json!({"profileId":2,"nextId":1}))?;
        a.persist(root)?;
        let mut a = Profiles::load(root)?;
        assert!(a.current().enabled);
        assert_eq!(a.current().model, "first");
        assert_eq!(a.public()["reasoningEffort"], "auto");
        assert_eq!(a.public()["reasoningOptions"], json!([]));
        let mut edit =
            json!({"profileId":1,"base":base,"model":"first-new","name":"本机","enabled":true});
        a.update("saveCoach", &edit)?;
        assert_eq!(a.current().token, encrypted);
        edit["base"] = json!("http://127.0.0.1:61001/v1");
        assert!(a.form(&edit)?.token.is_empty());
        a.update("resetCoach", &json!({"profileId":1}))?;
        a.persist(root)?;
        let mut a = Profiles::load(root)?;
        assert!(!a.current().enabled);
        assert_eq!(a.active, 2);
        assert_eq!(protect(&a.current().token, false)?, b"second-test-key");
        a.update("resetCoach", &json!({"profileId":2}))?;
        a.persist(root)?;
        assert!(!file.exists());
        assert_eq!(Profiles::load(root)?.active, 0);
        Ok(())
    }

    #[test]
    fn unreadable_profiles_never_fall_back_to_another_endpoint() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = &temp.path().join("data");
        let file = settings(root);
        fs::create_dir_all(file.parent().unwrap())?;
        for invalid in [
            "{",
            "{}",
            r#"{"profiles":[],"active":1,"enabled":true,"next_id":2}"#,
        ] {
            fs::write(&file, invalid)?;
            assert!(Profiles::load(root).is_err());
            assert_eq!(fs::read_to_string(&file)?, invalid);
        }
        Ok(())
    }
}
