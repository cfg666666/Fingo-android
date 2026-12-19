use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// 体验模式中转地址（Cloudflare Worker）。
/// 部署好 relay/ 后，把这里换成 Worker 的地址（带 /v1），见 README。
pub const RELAY_BASE_URL: &str = "https://fingo-relay.djl2006111.workers.dev/v1";
/// 体验模式对外模型名，要和 Worker 的 PUBLIC_MODEL 一致。
pub const RELAY_MODEL: &str = "fingo-default";
/// 每台设备免费体验条数（和 Worker 的 FREE_LIMIT 一致，仅用于 UI 提示）。
pub const FREE_LIMIT: i64 = 3;

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct Profile {
    pub base_url: String,
    pub api_key: String,
    pub model: String,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            base_url: RELAY_BASE_URL.into(),
            api_key: String::new(),
            model: RELAY_MODEL.into(),
        }
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct Message {
    pub role: String,
    pub content: String,
}

fn default_accent() -> String {
    "#ffffff".into()
}
fn default_theme() -> String {
    "dark".into()
}
fn default_true() -> bool {
    true
}

/// 生成设备 UUID（体验模式限流标识），无外部依赖。
pub fn new_device_id() -> String {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut parts = [0u64; 2];
    for (i, part) in parts.iter_mut().enumerate() {
        let mut h = DefaultHasher::new();
        nanos.hash(&mut h);
        std::process::id().hash(&mut h);
        i.hash(&mut h);
        // 栈地址再掺一点随机性
        (&h as *const _ as usize).hash(&mut h);
        *part = h.finish();
    }
    format!(
        "{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}",
        parts[0] as u32,
        (parts[0] >> 32) as u16,
        (parts[0] >> 48) as u16 & 0x0fff,
        0x8000 | ((parts[1] as u16) & 0x3fff),
        parts[1] >> 16,
    )
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Session {
    pub id: String,
    pub title: String,
    pub messages: Vec<Message>,
}

impl Session {
    pub fn new() -> Self {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        Self { id: format!("s{now}"), title: "新对话".into(), messages: Vec::new() }
    }
    pub fn refresh_title(&mut self) {
        if let Some(first) = self.messages.iter().find(|m| m.role == "user") {
            let t: String = first.content.trim().chars().take(24).collect();
            if !t.is_empty() {
                self.title = t;
            }
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Store {
    pub profile: Profile,
    /// 旧版单会话字段，仅用于迁移读取。
    #[serde(default, skip_serializing)]
    pub messages: Vec<Message>,
    #[serde(default)]
    pub sessions: Vec<Session>,
    #[serde(default)]
    pub active_id: String,
    /// 强调色（发送按钮/光标/小圆点），默认白色。
    #[serde(default = "default_accent")]
    pub accent: String,
    /// 外观模式：dark / light / system。
    #[serde(default = "default_theme")]
    pub theme: String,
    /// true = 体验模式（默认中转，免费 3 条）；false = 用自己的 API。
    #[serde(default = "default_true")]
    pub use_relay: bool,
    /// 设备标识，首次打开生成并持久化，体验模式请求带 X-Device-Id。
    #[serde(default)]
    pub device_id: String,
    /// 体验模式剩余免费条数（Worker 响应头 X-Free-Remaining），未知时 None。
    #[serde(default)]
    pub free_remaining: Option<i64>,
    /// 自有 API 模式下已拉取的模型列表（顶部模型选择器用），本地持久化。
    #[serde(default)]
    pub available_models: Vec<String>,
}

impl Default for Store {
    fn default() -> Self {
        let session = Session::new();
        Self {
            profile: Profile::default(),
            messages: Vec::new(),
            active_id: session.id.clone(),
            sessions: vec![session],
            accent: default_accent(),
            theme: default_theme(),
            use_relay: true,
            device_id: new_device_id(),
            free_remaining: None,
            available_models: Vec::new(),
        }
    }
}

fn data_path() -> PathBuf {
    if let Ok(dir) = std::env::var("FINGO_DATA_DIR") {
        return PathBuf::from(dir).join("fingo-data.json");
    }
    #[cfg(target_os = "android")]
    {
        return PathBuf::from("fingo-data.json");
    }
    #[cfg(not(target_os = "android"))]
    {
        let home = std::env::var("HOME")
            .or_else(|_| std::env::var("USERPROFILE"))
            .unwrap_or_else(|_| ".".into());
        PathBuf::from(home).join(".fingo-android").join("fingo-data.json")
    }
}

impl Store {
    pub fn load() -> Self {
        let raw = std::fs::read_to_string(data_path()).ok();
        let mut store: Self = raw
            .as_deref()
            .and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or_default();
        // 老版本数据没有 use_relay 字段：已填过自己的 Key/地址就不切回体验模式
        if let Some(text) = raw.as_deref() {
            let has_field = serde_json::from_str::<serde_json::Value>(text)
                .map(|v| v.get("use_relay").is_some())
                .unwrap_or(false);
            if !has_field
                && (!store.profile.api_key.trim().is_empty()
                    || (store.profile.base_url != RELAY_BASE_URL
                        && store.profile.base_url != "https://api.openai.com/v1"))
            {
                store.use_relay = false;
            }
        }
        if store.device_id.trim().is_empty() {
            store.device_id = new_device_id();
            store.save();
        }
        // 旧版单会话迁移
        if store.sessions.is_empty() && !store.messages.is_empty() {
            let mut session = Session::new();
            session.messages = std::mem::take(&mut store.messages);
            session.refresh_title();
            store.active_id = session.id.clone();
            store.sessions = vec![session];
        }
        if store.sessions.is_empty() {
            let session = Session::new();
            store.active_id = session.id.clone();
            store.sessions = vec![session];
        }
        if !store.sessions.iter().any(|s| s.id == store.active_id) {
            store.active_id = store.sessions[0].id.clone();
        }
        store
    }

    pub fn active(&self) -> &Session {
        self.sessions
            .iter()
            .find(|s| s.id == self.active_id)
            .unwrap_or(&self.sessions[0])
    }
    pub fn active_mut(&mut self) -> &mut Session {
        let idx = self
            .sessions
            .iter()
            .position(|s| s.id == self.active_id)
            .unwrap_or(0);
        &mut self.sessions[idx]
    }
    /// 新建会话（当前为空时不重复建），返回是否新建。
    pub fn new_session(&mut self) -> bool {
        if self.active().messages.is_empty() {
            return false;
        }
        let session = Session::new();
        self.active_id = session.id.clone();
        self.sessions.insert(0, session);
        true
    }
    pub fn switch_session(&mut self, id: &str) {
        if self.sessions.iter().any(|s| s.id == id) {
            self.active_id = id.to_string();
        }
    }
    pub fn delete_session(&mut self, id: &str) {
        self.sessions.retain(|s| s.id != id);
        if self.sessions.is_empty() {
            let session = Session::new();
            self.active_id = session.id.clone();
            self.sessions = vec![session];
        } else if !self.sessions.iter().any(|s| s.id == self.active_id) {
            self.active_id = self.sessions[0].id.clone();
        }
    }
    /// 实际发请求用的配置：体验模式走中转（无 Key），否则用用户填的。
    pub fn effective_profile(&self) -> Profile {
        if self.use_relay {
            Profile {
                base_url: RELAY_BASE_URL.into(),
                api_key: String::new(),
                model: RELAY_MODEL.into(),
            }
        } else {
            self.profile.clone()
        }
    }
    pub fn save(&self) {
        let path = data_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, json);
        }
    }
}

pub fn chat_url(base: &str) -> String {
    let b = base.trim().trim_end_matches('/');
    if b.ends_with("/chat/completions") {
        b.to_string()
    } else {
        format!("{b}/chat/completions")
    }
}

pub fn models_url(base: &str) -> String {
    let b = base.trim().trim_end_matches('/');
    let b = b.strip_suffix("/chat/completions").unwrap_or(b);
    format!("{}/models", b.trim_end_matches('/'))
}

/// 解析 OpenAI 兼容 GET /models 响应：{"data":[{"id":"..."}, ...]}
pub fn parse_models(text: &str) -> Result<Vec<String>, String> {
    let v: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("模型列表解析失败: {e}"))?;
    let data = v["data"]
        .as_array()
        .ok_or_else(|| "接口没返回模型列表（缺少 data 数组）".to_string())?;
    let mut ids: Vec<String> = data
        .iter()
        .filter_map(|m| m["id"].as_str().map(|s| s.trim().to_string()))
        .filter(|s| !s.is_empty())
        .collect();
    ids.sort();
    ids.dedup();
    if ids.is_empty() {
        return Err("接口返回了空的模型列表".to_string());
    }
    Ok(ids)
}

/// 用当前填的 Base URL / Key 拉模型列表，不用先保存。
pub async fn fetch_models(base_url: &str, api_key: &str) -> Result<Vec<String>, String> {
    if base_url.trim().is_empty() {
        return Err("先填 Base URL".to_string());
    }
    let client = reqwest::Client::new();
    let mut builder = client.get(models_url(base_url));
    if !api_key.trim().is_empty() {
        builder = builder.bearer_auth(api_key.trim());
    }
    let resp = builder.send().await.map_err(|e| format!("请求失败: {e}"))?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| format!("读取响应失败: {e}"))?;
    if !status.is_success() {
        let snippet: String = text.chars().take(300).collect();
        return Err(format!("获取模型失败 HTTP {status}: {snippet}"));
    }
    parse_models(&text)
}

pub fn parse_sse_delta(payload: &str) -> Option<String> {
    let payload = payload.trim();
    if payload.is_empty() || payload == "[DONE]" {
        return None;
    }
    let v: serde_json::Value = serde_json::from_str(payload).ok()?;
    let delta = &v["choices"][0]["delta"];
    for key in ["content", "reasoning_content"] {
        if let Some(s) = delta[key].as_str() {
            if !s.is_empty() {
                return Some(s.to_string());
            }
        }
    }
    None
}

/// 聊天请求错误：FreeExhausted 是体验模式免费次数用完（HTTP 429）。
#[derive(Debug)]
pub enum ChatError {
    FreeExhausted(String),
    Other(String),
}

impl std::fmt::Display for ChatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ChatError::FreeExhausted(m) | ChatError::Other(m) => write!(f, "{m}"),
        }
    }
}

/// 从错误响应 JSON 里取 error.message，取不到就截原文。
pub fn error_message(text: &str) -> String {
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(text) {
        if let Some(m) = v["error"]["message"].as_str() {
            return m.to_string();
        }
    }
    text.chars().take(500).collect()
}

/// 发起流式聊天。device_id 非空时带 X-Device-Id（体验模式限流）。
/// 成功返回 Worker 给的剩余免费次数（响应头 X-Free-Remaining），没有该头时 None。
pub async fn stream_chat<F: FnMut(&str)>(
    profile: &Profile,
    messages: &[Message],
    device_id: Option<&str>,
    mut on_chunk: F,
) -> Result<Option<i64>, ChatError> {
    let client = reqwest::Client::new();
    let body = serde_json::json!({ "model": profile.model, "messages": messages, "stream": true });
    let mut builder = client.post(chat_url(&profile.base_url)).json(&body);
    if !profile.api_key.trim().is_empty() {
        builder = builder.bearer_auth(profile.api_key.trim());
    }
    if let Some(id) = device_id {
        if !id.trim().is_empty() {
            builder = builder.header("x-device-id", id.trim());
        }
    }
    let resp = builder
        .send()
        .await
        .map_err(|e| ChatError::Other(format!("请求失败: {e}")))?;
    let remaining = resp
        .headers()
        .get("x-free-remaining")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim().parse::<i64>().ok());
    if resp.status().as_u16() == 429 {
        let text = resp.text().await.unwrap_or_default();
        return Err(ChatError::FreeExhausted(error_message(&text)));
    }
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(ChatError::Other(format!("HTTP {status}: {}", error_message(&text))));
    }
    let mut stream = resp.bytes_stream();
    let mut buf = String::new();
    while let Some(chunk) = stream.next().await {
        let bytes = chunk.map_err(|e| ChatError::Other(format!("读取流失败: {e}")))?;
        buf.push_str(&String::from_utf8_lossy(&bytes));
        while let Some(pos) = buf.find('\n') {
            let line: String = buf.drain(..=pos).collect();
            if let Some(data) = line.trim().strip_prefix("data:") {
                if data.trim() == "[DONE]" {
                    return Ok(remaining);
                }
                if let Some(text) = parse_sse_delta(data) {
                    on_chunk(&text);
                }
            }
        }
    }
    Ok(remaining)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn url_joining() {
        assert_eq!(chat_url("https://api.example.com/v1/"), "https://api.example.com/v1/chat/completions");
        assert_eq!(chat_url("https://api.example.com/v1/chat/completions"), "https://api.example.com/v1/chat/completions");
    }
    #[test]
    fn models_url_and_parsing() {
        assert_eq!(models_url("https://api.example.com/v1/"), "https://api.example.com/v1/models");
        assert_eq!(models_url("https://api.example.com/v1/chat/completions"), "https://api.example.com/v1/models");
        let ids = parse_models(r#"{"data":[{"id":"b-model"},{"id":"a-model"},{"id":"a-model"},{}]}"#).unwrap();
        assert_eq!(ids, vec!["a-model".to_string(), "b-model".to_string()]);
        assert!(parse_models(r#"{"data":[]}"#).is_err());
        assert!(parse_models("not json").is_err());
    }
    #[test]
    fn sessions_lifecycle() {
        let mut store = Store::default();
        assert!(!store.new_session()); // 空会话不重复建
        store.active_mut().messages.push(Message { role: "user".into(), content: "你好世界".into() });
        store.active_mut().refresh_title();
        assert_eq!(store.active().title, "你好世界");
        assert!(store.new_session());
        assert_eq!(store.sessions.len(), 2);
        assert!(store.active().messages.is_empty());
        let first_id = store.sessions[1].id.clone();
        store.switch_session(&first_id);
        assert_eq!(store.active().title, "你好世界");
        store.delete_session(&first_id);
        assert_eq!(store.sessions.len(), 1);
        let last_id = store.sessions[0].id.clone();
        store.delete_session(&last_id);
        assert_eq!(store.sessions.len(), 1); // 删光自动补一个空会话
        assert!(store.active().messages.is_empty());
    }
    #[test]
    fn relay_defaults_and_device_id() {
        let store = Store::default();
        assert!(store.use_relay); // 首次打开默认体验模式
        assert_eq!(store.effective_profile().base_url, RELAY_BASE_URL);
        assert_eq!(store.effective_profile().model, RELAY_MODEL);
        assert!(store.effective_profile().api_key.is_empty());
        assert!(!store.device_id.is_empty());
        assert_ne!(new_device_id(), new_device_id());
        let mut own = Store::default();
        own.use_relay = false;
        own.profile.base_url = "https://api.example.com/v1".into();
        assert_eq!(own.effective_profile().base_url, "https://api.example.com/v1");
    }
    #[test]
    fn error_message_parsing() {
        assert_eq!(
            error_message(r#"{"error":{"message":"免费体验已用完"}}"#),
            "免费体验已用完"
        );
        assert_eq!(error_message("plain text"), "plain text");
    }
    #[test]
    fn sse_parsing() {
        assert_eq!(parse_sse_delta("[DONE]"), None);
        assert_eq!(parse_sse_delta(r#"{"choices":[{"delta":{"content":"你好"}}]}"#), Some("你好".into()));
        assert_eq!(parse_sse_delta(r#"{"choices":[{"delta":{}}]}"#), None);
    }
}
