use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, VecDeque, HashSet};
use std::sync::Mutex;
use once_cell::sync::Lazy;
use std::hash::{Hash, Hasher};
use crate::config::{get_proxy_config, get_effective_features};

pub static HTTP_CLIENT: Lazy<reqwest::Client> = Lazy::new(|| {
    let mut builder = reqwest::Client::builder()
        .tcp_nodelay(true)
        .tcp_keepalive(std::time::Duration::from_secs(15))
        .pool_max_idle_per_host(10)
        .pool_idle_timeout(std::time::Duration::from_secs(15));

    if std::env::var("SSL_NO_VERIFY").map(|v| v == "1" || v.eq_ignore_ascii_case("true")).unwrap_or(false)
        || std::env::var("DANGER_ACCEPT_INVALID_CERTS").map(|v| v == "1" || v.eq_ignore_ascii_case("true")).unwrap_or(false)
    {
        builder = builder.danger_accept_invalid_certs(true);
    }

    builder.build().unwrap_or_default()
});

pub fn generate_uuid_v4() -> String {
    use rand::Rng;
    let mut rng = rand::thread_rng();
    let bytes: [u8; 16] = rng.r#gen();
    let b6 = (bytes[6] & 0x0f) | 0x40;
    let b8 = (bytes[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3],
        bytes[4], bytes[5],
        b6, bytes[7],
        b8, bytes[9],
        bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15]
    )
}

pub fn generate_random_hex_8() -> String {
    use rand::Rng;
    let mut rng = rand::thread_rng();
    let val: u32 = rng.r#gen();
    format!("{:08x}", val)
}

pub fn current_time_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

pub fn current_time_secs() -> i64 {
    time::OffsetDateTime::now_utc().unix_timestamp()
}

pub fn current_iso_time() -> String {
    time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default()
}

pub fn format_millis_to_rfc3339(millis: i64) -> Option<String> {
    time::OffsetDateTime::from_unix_timestamp_nanos((millis as i128) * 1_000_000).ok()
        .and_then(|dt| dt.format(&time::format_description::well_known::Rfc3339).ok())
}

pub fn parse_rfc3339_to_millis(s: &str) -> Option<i64> {
    time::OffsetDateTime::parse(s, &time::format_description::well_known::Rfc3339).ok()
        .map(|dt| (dt.unix_timestamp_nanos() / 1_000_000) as i64)
        .or_else(|| {
            time::OffsetDateTime::parse(s, &time::format_description::well_known::iso8601::Iso8601::DEFAULT).ok()
                .map(|dt| (dt.unix_timestamp_nanos() / 1_000_000) as i64)
        })
}

// --- Cache Implementation ---

pub struct LruCache<K, V> {
    map: HashMap<K, V>,
    queue: VecDeque<K>,
    max_size: usize,
}

impl<K: Eq + Hash + Clone, V: Clone> LruCache<K, V> {
    pub fn new(max_size: usize) -> Self {
        LruCache {
            map: HashMap::new(),
            queue: VecDeque::new(),
            max_size,
        }
    }

    pub fn insert(&mut self, key: K, value: V) {
        if self.map.insert(key.clone(), value).is_none() {
            self.queue.push_back(key);
        }
        if self.map.len() > self.max_size {
            if let Some(oldest) = self.queue.pop_front() {
                self.map.remove(&oldest);
            }
        }
    }

    pub fn get(&mut self, key: &K) -> Option<V> {
        let val = self.map.get(key).cloned();
        if val.is_some() {
            if let Some(pos) = self.queue.iter().position(|x| x == key) {
                self.queue.remove(pos);
                self.queue.push_back(key.clone());
            }
        }
        val
    }

    pub fn get_and_remove(&mut self, key: &K) -> Option<V> {
        let val = self.map.remove(key);
        if val.is_some() {
            if let Some(pos) = self.queue.iter().position(|x| x == key) {
                self.queue.remove(pos);
            }
        }
        val
    }
}

static SIGNATURE_CACHE: Lazy<Mutex<LruCache<String, String>>> = Lazy::new(|| Mutex::new(LruCache::new(1000)));
static CALL_ID_SIGNATURE_CACHE: Lazy<Mutex<LruCache<String, String>>> = Lazy::new(|| Mutex::new(LruCache::new(1000)));

pub fn hash_string(text: &str) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

pub fn cache_signature(conversation_id: &str, thought: &str, signature: &str) {
    let hash = hash_string(thought.trim());
    let key = format!("{}:{}", conversation_id, hash);
    SIGNATURE_CACHE.lock().unwrap().insert(key, signature.to_string());
}

pub fn get_signature(conversation_id: &str, thought: &str) -> Option<String> {
    let hash = hash_string(thought.trim());
    let key = format!("{}:{}", conversation_id, hash);
    SIGNATURE_CACHE.lock().unwrap().get(&key)
}

pub fn cache_call_id_signature(call_id: &str, signature: &str) {
    CALL_ID_SIGNATURE_CACHE.lock().unwrap().insert(call_id.to_string(), signature.to_string());
}

pub fn get_call_id_signature(call_id: &str) -> Option<String> {
    CALL_ID_SIGNATURE_CACHE.lock().unwrap().get(&call_id.to_string())
}

// --- Schema Cleaner ---

static UNSUPPORTED_SCHEMA_FIELDS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    let mut s = HashSet::new();
    s.insert("additionalProperties");
    s.insert("$schema");
    s.insert("$id");
    s.insert("$comment");
    s.insert("$ref");
    s.insert("$defs");
    s.insert("definitions");
    s.insert("const");
    s.insert("contentMediaType");
    s.insert("contentEncoding");
    s.insert("if");
    s.insert("then");
    s.insert("else");
    s.insert("not");
    s.insert("patternProperties");
    s.insert("unevaluatedProperties");
    s.insert("unevaluatedItems");
    s.insert("dependentRequired");
    s.insert("dependentSchemas");
    s.insert("propertyNames");
    s.insert("minContains");
    s.insert("maxContains");
    s
});

pub fn clean_json_schema_for_antigravity(schema: Value, aggressive: bool) -> Value {
    match schema {
        Value::Bool(b) => {
            if b {
                serde_json::json!({ "type": "STRING" })
            } else {
                serde_json::json!({ "type": "NULL" })
            }
        }
        Value::Object(map) => {
            if let Some(any_of) = map.get("anyOf").or(map.get("oneOf")).and_then(|v| v.as_array()) {
                let best = any_of.iter()
                    .find(|v| v.get("type").and_then(|t| t.as_str()) == Some("object"))
                    .unwrap_or(&any_of[0])
                    .clone();
                return clean_json_schema_for_antigravity(best, aggressive);
            }

            let mut result = serde_json::Map::new();

            let mut property_names = HashSet::new();
            if let Some(properties) = map.get("properties").and_then(|v| v.as_object()) {
                for prop_name in properties.keys() {
                    property_names.insert(prop_name.clone());
                }
            }

            for (key, val) in map {
                if UNSUPPORTED_SCHEMA_FIELDS.contains(key.as_str()) {
                    continue;
                }

                if key == "type" {
                    if let Some(s) = val.as_str() {
                        result.insert(key, Value::String(s.to_uppercase()));
                    } else if let Some(arr) = val.as_array() {
                        if !arr.is_empty() {
                            if let Some(s) = arr[0].as_str() {
                                result.insert(key, Value::String(s.to_uppercase()));
                            }
                        }
                    }
                } else if key == "properties" {
                    if let Some(obj) = val.as_object() {
                        if !obj.is_empty() {
                            let mut props = serde_json::Map::new();
                            for (prop_name, prop_schema) in obj {
                                props.insert(prop_name.clone(), clean_json_schema_for_antigravity(prop_schema.clone(), aggressive));
                            }
                            result.insert(key, Value::Object(props));
                        } else {
                            result.insert(key, serde_json::json!({
                                "_placeholder": {
                                    "type": "BOOLEAN",
                                    "description": "Technical placeholder to ensure non-empty schema"
                                }
                            }));
                        }
                    }
                } else if key == "items" {
                    if let Some(arr) = val.as_array() {
                        if !arr.is_empty() {
                            result.insert(key, clean_json_schema_for_antigravity(arr[0].clone(), aggressive));
                        } else {
                            result.insert(key, serde_json::json!({ "type": "STRING" }));
                        }
                    } else {
                        result.insert(key, clean_json_schema_for_antigravity(val, aggressive));
                    }
                } else if key == "required" {
                    if let Some(arr) = val.as_array() {
                        if !property_names.is_empty() {
                            let valid: Vec<Value> = arr.iter()
                                .filter(|v| v.as_str().map(|s| property_names.contains(s)).unwrap_or(false))
                                .cloned()
                                .collect();
                            if !valid.is_empty() {
                                result.insert(key, Value::Array(valid));
                            }
                        } else if result.get("properties").and_then(|p| p.get("_placeholder")).is_some() {
                            result.insert(key, serde_json::json!(["_placeholder"]));
                        }
                    }
                } else if key == "description" {
                    if !aggressive {
                        result.insert(key, val);
                    }
                } else if key == "enum" || key == "format" || key == "default" || key == "examples" {
                    result.insert(key, val);
                }
            }

            if result.get("type").and_then(|t| t.as_str()) == Some("ARRAY") && result.get("items").is_none() {
                result.insert("items".to_string(), serde_json::json!({ "type": "STRING" }));
            }

            if result.get("type").is_none() && result.contains_key("properties") {
                result.insert("type".to_string(), Value::String("OBJECT".to_string()));
            }

            Value::Object(result)
        }
        _ => schema,
    }
}

// --- Error Parser ---

#[derive(Debug)]
pub struct ParsedGoogleError {
    pub reason: String,
    pub validation_url: Option<String>,
    pub is_quota_exhausted: bool,
    pub is_challenge_required: bool,
    pub is_model_unsupported: bool,
    pub status: u16,
    pub message: Option<String>,
}

pub fn parse_google_error(body: &str) -> ParsedGoogleError {
    let mut reason = "unknown_error".to_string();
    let mut validation_url = None;
    let mut is_quota_exhausted = false;
    let mut is_challenge_required = false;
    let mut is_model_unsupported = false;
    let mut status = 500u16;
    let mut message = None;

    if let Ok(json) = serde_json::from_str::<Value>(body) {
        let err_val = if json.is_array() {
            json.get(0).and_then(|v| v.get("error"))
        } else {
            json.get("error")
        };

        if let Some(err) = err_val {
            message = err.get("message").and_then(|v| v.as_str()).map(|s| s.to_string());
            let err_status = err.get("status").and_then(|v| v.as_str()).unwrap_or("");
            let msg_str = message.as_ref().map(|s| s.as_str()).unwrap_or("");

            if let Some(code) = err.get("code").and_then(|v| v.as_u64()) {
                status = code as u16;
            }

            if err_status == "INVALID_ARGUMENT" {
                reason = "invalid_argument".to_string();
                status = 400;
            }

            if err_status == "RESOURCE_EXHAUSTED" || msg_str.contains("quota") {
                is_quota_exhausted = true;
                reason = "quota_exhausted".to_string();
                status = 429;
            }

            if msg_str.contains("VALIDATION_REQUIRED") {
                is_challenge_required = true;
                reason = "validation_required".to_string();
                status = 403;
            }

            if msg_str.contains("Gemini Code Assist license") || msg_str.contains("SUBSCRIPTION_REQUIRED") {
                is_challenge_required = true;
                reason = "subscription_required".to_string();
                status = 403;
            }

            let msg_lower = msg_str.to_lowercase();
            if err_status == "NOT_FOUND" 
                || msg_lower.contains("model not found") 
                || msg_lower.contains("is not found") 
                || msg_lower.contains("publisher model") 
                || msg_lower.contains("does not exist")
                || msg_lower.contains("is not supported for this model") 
                || (msg_lower.contains("the requested model") && msg_lower.contains("not supported"))
            {
                is_model_unsupported = true;
                reason = "model_not_found".to_string();
                status = 404;
            }

            if let Some(details) = err.get("details").and_then(|v| v.as_array()) {
                for detail in details {
                    let r = detail.get("reason").and_then(|v| v.as_str())
                        .or_else(|| detail.get("errorInfo").and_then(|e| e.get("reason")).and_then(|v| v.as_str()))
                        .unwrap_or("");

                    if r == "VALIDATION_REQUIRED" {
                        is_challenge_required = true;
                        reason = "validation_required".to_string();
                        status = 403;
                        if let Some(url) = detail.get("validation_url").and_then(|v| v.as_str()) {
                            validation_url = Some(url.to_string());
                        }
                        if let Some(url) = detail.get("metadata").and_then(|m| m.get("validation_url")).and_then(|v| v.as_str()) {
                            validation_url = Some(url.to_string());
                        }
                    }

                    if r == "RATE_LIMIT_EXCEEDED" {
                        is_quota_exhausted = true;
                        reason = "quota_exhausted".to_string();
                        status = 429;
                    }
                }
            }
        }
    } else if body.contains("automated queries") {
        is_quota_exhausted = true;
        reason = "quota_exhausted".to_string();
        status = 429;
    }

    ParsedGoogleError {
        reason,
        validation_url,
        is_quota_exhausted,
        is_challenge_required,
        is_model_unsupported,
        status,
        message,
    }
}

// --- Remap Cache & Function Name sanitizing ---

static TOOL_NAME_REMAP_CACHE: Lazy<Mutex<HashMap<String, String>>> = Lazy::new(|| Mutex::new(HashMap::new()));

fn sanitize_function_name(name: &str) -> String {
    let is_valid = !name.is_empty() && {
        let mut chars = name.chars();
        let first = chars.next().unwrap();
        (first.is_ascii_alphabetic() || first == '_') && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    if is_valid {
        return name.to_string();
    }

    let mut cache = TOOL_NAME_REMAP_CACHE.lock().unwrap();
    if let Some(s) = cache.get(name) {
        return s.clone();
    }

    let mut sanitized = name.replace(|c: char| !c.is_ascii_alphanumeric() && c != '_', "_");
    if sanitized.starts_with(|c: char| c.is_ascii_digit()) {
        sanitized = format!("fn_{}", sanitized);
    }
    if sanitized.is_empty() {
        let rand_val: u32 = rand::random();
        sanitized = format!("fn_{:x}", rand_val);
    }

    cache.insert(name.to_string(), sanitized.clone());
    println!("[Sanitize] Renamed tool \"{}\" → \"{}\"", name, sanitized);
    sanitized
}

pub fn get_original_tool_name(sanitized_name: &str) -> Option<String> {
    let cache = TOOL_NAME_REMAP_CACHE.lock().unwrap();
    for (k, v) in cache.iter() {
        if v == sanitized_name {
            return Some(k.clone());
        }
    }
    None
}

// --- Model Resolving & Target Request Payload transform ---

static CLAUDE_MODEL_REGISTRY: &[&str] = &[
    "claude-sonnet-5-5-low",
    "claude-sonnet-5-5-medium",
    "claude-sonnet-5-5-high",
    "claude-opus-5-5-low",
    "claude-opus-5-5-medium",
    "claude-opus-5-5-high",
    "claude-3-7-sonnet-20250219",
    "claude-3-5-sonnet-20241022",
    "claude-3-5-sonnet-v2-20241022",
    "claude-3-5-sonnet-20240620",
    "claude-3-5-haiku-20241022",
    "claude-3-opus-20240229",
    "claude-opus-4-6-thinking",
    "claude-sonnet-4-6",
    "claude-sonnet-4-6-thinking",
    "claude-3-sonnet-20240229",
    "claude-3-haiku-20240307",
];

fn resolve_model_id(model_id: &str) -> String {
    let mut clean_id = model_id.to_lowercase()
        .replace("openai/", "")
        .replace("antigravity/", "")
        .replace("custom_openai/", "")
        .replace("litellm/", "")
        .replace("google/", "");
    
    clean_id = clean_id.replace("antigravity-", "");
    clean_id = clean_id.replace("gemini-claude-", "claude-");

    if clean_id.contains("claude") {
        if let Some(&exact) = CLAUDE_MODEL_REGISTRY.iter().find(|&&m| m == clean_id) {
            return exact.to_string();
        }

        let base_id = clean_id.replace("-thinking", "")
            .replace("-preview", "")
            .replace("-low", "")
            .replace("-medium", "")
            .replace("-high", "");

        let mut fuzzy: Vec<String> = CLAUDE_MODEL_REGISTRY.iter()
            .filter(|&&m| m.starts_with(&clean_id) || m.starts_with(&base_id) || clean_id.starts_with(m))
            .map(|&s| s.to_string())
            .collect();

        if !fuzzy.is_empty() {
            fuzzy.sort();
            fuzzy.reverse();
            return fuzzy[0].clone();
        }
    }

    clean_id
}

fn remove_base64_images(text: &str) -> String {
    let mut result = String::new();
    let mut current = text;
    while let Some(start_alt) = current.find("![") {
        result.push_str(&current[..start_alt]);
        let search = &current[start_alt..];
        if let Some(end_alt) = search.find("](") {
            let url_start = &search[end_alt + 2..];
            if url_start.starts_with("data:image/") {
                if let Some(end_url) = url_start.find(')') {
                    let url_content = &url_start[..end_url];
                    if url_content.contains(";base64,") {
                        result.push_str("[Image Removed]");
                        current = &url_start[end_url + 1..];
                        continue;
                    }
                }
            }
        }
        result.push_str("![");
        current = &search[2..];
    }
    result.push_str(current);
    result
}

fn parse_data_url(url: &str) -> Option<(String, String)> {
    if !url.starts_with("data:") {
        return None;
    }
    let url = &url["data:".len()..];
    let (metadata, data) = url.split_once(',')?;
    let mut parts = metadata.split(';');
    let mime_type = parts.next()?.to_string();
    Some((mime_type, data.to_string()))
}

pub fn transform_to_google_body(
    openai_body: &Value,
    project_id: &str,
    is_cli: bool,
    session_id: Option<&str>,
    aggressive: bool,
) -> Value {
    let _proxy_config = get_proxy_config();
    let features = get_effective_features();
    
    let raw_model = openai_body.get("model").and_then(|v| v.as_str()).unwrap_or("").to_lowercase();
    let resolved_model = resolve_model_id(&raw_model);
    let mut google_model = resolved_model.clone();

    // Check for thinking effort/tier suffix
    let tier_match = if raw_model.contains("gpt-oss-120b") { None }
        else if raw_model.ends_with("-none") { Some("none") }
        else if raw_model.ends_with("-low") { Some("low") }
        else if raw_model.ends_with("-medium") { Some("medium") }
        else if raw_model.ends_with("-high") { Some("high") }
        else if raw_model.ends_with("-xhigh") { Some("xhigh") }
        else if raw_model.ends_with("-max") { Some("max") }
        else if raw_model.ends_with("-tiered") { Some("tiered") }
        else { None };

    let extracted_tier = tier_match;
    let mut base_model = google_model.clone();
    if let Some(t) = tier_match {
        let suffix = format!("-{}", t);
        base_model = base_model.replace(&suffix, "");
        // also replace -thinking- suffix if present
        base_model = base_model.replace(&format!("-thinking-{}", t), "");
    }
    
    base_model = base_model.replace("-preview", "");

    if google_model.contains("claude") {
        // Live-verified 2026-10-04 (sandbox): claude 5-5 exists ONLY with a
        // -low/-medium/-high suffix; the bare id 404s. Preserve the full
        // resolved id instead of stripping to base.
        if google_model.contains("5-5") || google_model.contains("5.5") {
            google_model = resolved_model.clone();
        } else {
            google_model = base_model.clone();
        }
        if google_model == "claude-opus-4-6" {
            google_model = "claude-opus-4-6-thinking".to_string();
        }
        if google_model == "claude-sonnet-4-6-thinking" || google_model.contains("claude-3-7-sonnet") || google_model.contains("claude-3.7-sonnet") {
            google_model = "claude-sonnet-4-6".to_string();
        }
        if google_model == "claude-sonnet-4-5" {
            google_model = "claude-sonnet-4-5-thinking".to_string();
        }
    }

    let mut adaptive_tier = extracted_tier.map(|s| s.to_string());
    if let Some(eff) = openai_body.get("reasoning_effort").and_then(|v| v.as_str()) {
        adaptive_tier = Some(eff.to_lowercase());
    }

    // Gemini Live (Nov 2026, see docs/live-models-research.md): Live ids
    // (`gemini-3.8-live`, `-extended-thinking`, transcribe/translate, legacy
    // `3.1-flash-live-preview` / `2.5-flash-native-audio-preview-*`) are
    // WebSocket-only upstream with no tier-split variants: pass the exact id
    // through (never remap `gemini-3.8-live` to a flash variant, never strip
    // `-preview` from legacy ids). Bare `gemini-live` aliases stable.
    // Best-effort: Antigravity lists no Live ids today.
    let is_live_request = raw_model.contains("live") || raw_model.contains("native-audio");
    if is_live_request {
        if base_model == "gemini-live" {
            google_model = "gemini-3.8-live".to_string();
        } else if let Some(t) = extracted_tier {
            let suffix = format!("-{}", t);
            google_model = resolved_model
                .strip_suffix(&suffix)
                .unwrap_or(&resolved_model)
                .to_string();
        } else {
            google_model = resolved_model.clone();
        }
    } else if is_cli {
        if !google_model.contains("claude") {
            if google_model.contains("gpt") {
                if google_model.contains("thinking") {
                    google_model = "gemini-2.0-flash-thinking-exp".to_string();
                } else {
                    google_model = "gemini-2.0-pro-exp".to_string();
                }
            } else if google_model.contains("gemini-3") && google_model.contains("thinking") {
                google_model = "gemini-3-flash-preview".to_string();
            } else {
                google_model = base_model;
            }
        } else {
            // Preserve exact 5-5 variant id (see note above); bare 5-5 404s.
            if !(google_model.contains("5-5") || google_model.contains("5.5")) {
                google_model = base_model;
            }
            if google_model == "claude-sonnet-4-6-thinking" || google_model.contains("claude-3-7-sonnet") || google_model.contains("claude-3.7-sonnet") {
                google_model = "claude-sonnet-4-6".to_string();
            }
        }
    } else {
        if raw_model.contains("proactive-observer") || base_model.contains("proactive-observer") {
            google_model = "models/proactive-observer".to_string();
        } else if raw_model.contains("m50") || base_model.contains("m50") {
            google_model = "gemini-3.1-flash-lite".to_string();
        } else if raw_model.contains("gpt-oss-120b") || base_model.contains("gpt-oss-120b") {
            google_model = "gpt-oss-120b-medium".to_string();
        } else if base_model.contains("gemini-4-argon") {
            // Gemini 4 Argon (GA Oct 13 2026, stable id `gemini-4-argon`):
            // flagship reasoning model for coding/agents/science, unified
            // 1,048,576-token input+output window, sync output ceiling 65,536
            // (beyond that needs Interactions background long-decode, which
            // this v1internal proxy does not speak). No tier-split upstream
            // variants: -high/-medium/-low suffixes only select thinkingLevel,
            // upstream id stays `gemini-4-argon`. Google default level is
            // medium; thinking+answer share generation headroom
            // (headroom = 1,048,576 - input tokens).
            google_model = "gemini-4-argon".to_string();
            if adaptive_tier.is_none()
                || adaptive_tier.as_deref() == Some("tiered")
            {
                adaptive_tier = Some("medium".to_string());
            }
        } else if base_model.contains("gemini-4-hydrogen")
            || base_model.contains("gemini-4-neon")
            || base_model.contains("gemini-4-carbon")
        {
            // Gemini 4 family from the Antigravity 2.33 catalogue (2026-11-20):
            // Hydrogen Sonar (M578) is the only currently enabled member; the
            // bare Hydrogen/Neon/Carbon ids are plan-gated (Pro/Ultra) upstream.
            // Upstream accepts the bare id plus a thinkingLevel, so strip any
            // caller suffix and preserve the exact `-sonar` variant id.
            google_model = if base_model.contains("hydrogen-sonar") {
                "gemini-4-hydrogen-sonar".to_string()
            } else {
                base_model.clone()
            };
        } else if base_model.contains("gemini-3.8") {
            // Live-verified 2026-10-12 (sandbox, device UA): high=M318,
            // medium=M319, low=M320, tiered=M322 all 200; bare id 404s.
            // Default to tiered.
            let tier = adaptive_tier.as_deref().unwrap_or("tiered");
            if tier == "low" || tier == "none" || tier == "off" {
                google_model = "gemini-3.8-flash-low".to_string();
            } else if tier == "medium" {
                google_model = "gemini-3.8-flash-medium".to_string();
            } else if tier == "high" || tier == "xhigh" || tier == "max" {
                google_model = "gemini-3.8-flash-high".to_string();
            } else {
                google_model = "gemini-3.8-flash-tiered".to_string();
            }
        } else if base_model.contains("gemini-3.7") {
            // Live-verified 2026-10-12 (sandbox, device UA): high=M298,
            // medium=M299, low=M300, tiered=M301 all 200; bare id 404s.
            // Default to tiered, honor explicit -low/-medium/-high suffix.
            let tier = adaptive_tier.as_deref().unwrap_or("tiered");
            if tier == "low" || tier == "none" || tier == "off" {
                google_model = "gemini-3.7-flash-low".to_string();
            } else if tier == "medium" {
                google_model = "gemini-3.7-flash-medium".to_string();
            } else if tier == "high" || tier == "xhigh" || tier == "max" {
                google_model = "gemini-3.7-flash-high".to_string();
            } else {
                google_model = "gemini-3.7-flash-tiered".to_string();
            }
        } else if base_model.contains("gemini-3.6") {
            let tier = adaptive_tier.as_deref().unwrap_or("high");
            if tier == "low" {
                google_model = "gemini-3.6-flash-low".to_string();
            } else if tier == "medium" {
                google_model = "gemini-3.6-flash-medium".to_string();
            } else if tier == "tiered" {
                google_model = "gemini-3.6-flash-tiered".to_string();
            } else {
                // high, xhigh, max (and default): xhigh/max extend native
                // high via thinkingBudget, same top variant.
                google_model = "gemini-3.6-flash-high".to_string();
            }
        } else if base_model.contains("gemini-3.1-pro") {
            let tier = adaptive_tier.as_deref().unwrap_or("low");
            if tier == "xhigh" || tier == "high" || tier == "max" {
                google_model = "gemini-pro-agent".to_string();
            } else {
                google_model = "gemini-3.1-pro-low".to_string();
            }
        } else if base_model.contains("gemini-3-pro") {
            google_model = "gemini-3-pro".to_string();
        } else if base_model.contains("gemini-3.5-flash-lite") {
            // Live-verified 2026-09-05 (sandbox catalog): M277. Must precede
            // the general 3.5-flash branch or it gets remapped to -low.
            google_model = "gemini-3.5-flash-lite".to_string();
        } else if base_model.contains("gemini-3.5-flash") {
            let tier = adaptive_tier.as_deref().unwrap_or("low");
            if tier == "xhigh" || tier == "high" || tier == "max" {
                google_model = "gemini-3-flash-agent".to_string();
            } else if tier == "none" || tier == "extra-low" {
                google_model = "gemini-3.5-flash-extra-low".to_string();
            } else {
                google_model = "gemini-3.5-flash-low".to_string();
            }
        } else if base_model.contains("gemini-3-flash") {
            google_model = "gemini-3-flash".to_string();
        } else if resolved_model.contains("claude") && (resolved_model.contains("5-5") || resolved_model.contains("5.5")) {
            // Claude 5-5 (live-verified 2026-10-04): keep exact variant id.
            google_model = resolved_model.clone();
        } else {
            google_model = base_model.replace("-preview", "");
        }

        if google_model == "claude-opus-4-6" || google_model == "antigravity-claude-opus-4-6" {
            google_model = "claude-opus-4-6-thinking".to_string();
        }
        if google_model == "claude-sonnet-4-6" || google_model == "antigravity-claude-sonnet-4-6" || google_model == "claude-sonnet-4-6-thinking" || google_model.contains("claude-3-7-sonnet") {
            google_model = "claude-sonnet-4-6".to_string();
        }
    }

    let messages = openai_body.get("messages").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    
    let system_message = messages.iter().find(|m| m.get("role").and_then(|r| r.as_str()) == Some("system"));
    let other_messages: Vec<&Value> = messages.iter().filter(|m| m.get("role").and_then(|r| r.as_str()) != Some("system")).collect();

    let session_uuid = session_id.unwrap_or("");

    let mut contents = Vec::new();
    for msg in other_messages {
        let role = msg.get("role").and_then(|r| r.as_str()).unwrap_or("user");
        let mut parts = Vec::new();

        if role == "tool" {
            let content_val = msg.get("content").unwrap_or(&Value::Null);
            let mut response_obj = if let Some(s) = content_val.as_str() {
                serde_json::from_str::<Value>(s).unwrap_or_else(|_| content_val.clone())
            } else {
                content_val.clone()
            };

            if !response_obj.is_object() || response_obj.is_null() || response_obj.is_array() {
                response_obj = serde_json::json!({ "result": response_obj });
            }

            let mut tool_call_id = msg.get("tool_call_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
            if tool_call_id.starts_with("sig-") {
                let rest = &tool_call_id["sig-".len()..];
                if let Some(idx) = rest.rfind("-call_") {
                    tool_call_id = rest[idx + 1..].to_string();
                } else if let Some((_, id_part)) = rest.rsplit_once('-') {
                    tool_call_id = id_part.to_string();
                }
            }

            let mut func_resp = serde_json::json!({
                "name": msg.get("name").and_then(|v| v.as_str()).unwrap_or("function_result"),
                "response": response_obj
            });

            if google_model.contains("claude") {
                func_resp.as_object_mut().unwrap().insert("id".to_string(), Value::String(tool_call_id));
            } else if google_model.contains("gemini") || google_model.contains("flash_lite_preview") {
                let original_id = msg.get("tool_call_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                func_resp.as_object_mut().unwrap().insert("id".to_string(), Value::String(original_id));
            }

            parts.push(serde_json::json!({
                "functionResponse": func_resp
            }));
        } else {
            if role == "assistant" || role == "model" {
                let thought_text = msg.get("thought").and_then(|v| v.as_str())
                    .or_else(|| msg.get("reasoning_content").and_then(|v| v.as_str()));
                if let Some(thought) = thought_text {
                    if !thought.trim().is_empty() {
                        let mut thought_part = serde_json::json!({
                            "thought": true,
                            "text": thought
                        });
                        if !session_uuid.is_empty() {
                            if let Some(sig) = get_signature(session_uuid, thought) {
                                thought_part.as_object_mut().unwrap().insert("thoughtSignature".to_string(), Value::String(sig));
                            }
                        }
                        parts.push(thought_part);
                    }
                }
            }

            if let Some(content) = msg.get("content") {
                if let Some(arr) = content.as_array() {
                    for part in arr {
                        if part.get("type").and_then(|t| t.as_str()) == Some("text") {
                            if let Some(txt) = part.get("text").and_then(|t| t.as_str()) {
                                let text_content = remove_base64_images(txt);
                                if !text_content.trim().is_empty() {
                                    parts.push(serde_json::json!({ "text": text_content }));
                                }
                            }
                        } else if part.get("type").and_then(|t| t.as_str()) == Some("image_url") {
                            if let Some(url) = part.get("image_url").and_then(|iu| iu.get("url")).and_then(|u| u.as_str()) {
                                if url.starts_with("data:") {
                                    if let Some((mime, data)) = parse_data_url(url) {
                                        parts.push(serde_json::json!({
                                            "inlineData": {
                                                "mimeType": mime,
                                                "data": data
                                            }
                                        }));
                                    }
                                }
                            }
                        }
                    }
                } else if let Some(txt) = content.as_str() {
                    let text_content = remove_base64_images(txt);
                    if !text_content.trim().is_empty() {
                        parts.push(serde_json::json!({ "text": text_content }));
                    }
                }
            }

            if let Some(tool_calls) = msg.get("tool_calls").and_then(|t| t.as_array()) {
                for tc in tool_calls {
                    if let Some(func) = tc.get("function") {
                        let call_id = tc.get("id").and_then(|v| v.as_str()).unwrap_or("");
                        let mut sig = get_call_id_signature(call_id).unwrap_or_default();
                        let mut clean_id = call_id.to_string();

                        if sig.is_empty() && call_id.starts_with("sig-") {
                            let rest = &call_id["sig-".len()..];
                            if let Some(idx) = rest.rfind("-call_") {
                                sig = rest[..idx].to_string();
                                clean_id = rest[idx + 1..].to_string();
                            } else if let Some((sig_part, id_part)) = rest.rsplit_once('-') {
                                sig = sig_part.to_string();
                                clean_id = id_part.to_string();
                            }
                        }

                        if sig.is_empty() {
                            sig = get_call_id_signature(&clean_id).unwrap_or_default();
                        }

                        let func_args_val = func.get("arguments").unwrap_or(&Value::Null);
                        let args = if let Some(args_str) = func_args_val.as_str() {
                            serde_json::from_str::<Value>(args_str).unwrap_or_else(|_| func_args_val.clone())
                        } else {
                            func_args_val.clone()
                        };

                        let mut func_call = serde_json::json!({
                            "name": func.get("name").and_then(|v| v.as_str()).unwrap_or(""),
                            "args": args
                        });

                        if google_model.contains("claude") {
                            func_call.as_object_mut().unwrap().insert("id".to_string(), Value::String(clean_id));
                        }

                        let mut func_part = serde_json::json!({
                            "functionCall": func_call
                        });

                        let final_sig = if !sig.is_empty() {
                            sig
                        } else {
                            "skip_thought_signature_validator".to_string()
                        };

                        func_part.as_object_mut().unwrap().insert("thoughtSignature".to_string(), Value::String(final_sig));

                        parts.push(func_part);
                    }
                }
            }
        }

        if parts.is_empty() {
            parts.push(serde_json::json!({ "text": " " }));
        }

        contents.push(serde_json::json!({
            "role": if role == "assistant" || role == "model" { "model" } else { "user" },
            "parts": parts
        }));
    }

    let is_thinking_model = raw_model.contains("-thinking")
        || raw_model.ends_with("-high")
        || raw_model.ends_with("-xhigh")
        || raw_model.ends_with("-max")
        || openai_body.get("reasoning_effort").is_some();
    let has_explicit_budget = openai_body.get("thinking_budget").is_some() ||
        openai_body.get("thinking").and_then(|t| t.get("budget_tokens")).is_some() ||
        openai_body.get("providerOptions").and_then(|p| p.get("thinkingBudget")).is_some();

    let mut thinking_budget = openai_body.get("thinking_budget").and_then(|v| v.as_i64())
        .or_else(|| openai_body.get("thinking").and_then(|t| t.get("budget_tokens")).and_then(|v| v.as_i64()))
        .or_else(|| openai_body.get("providerOptions").and_then(|p| p.get("thinkingBudget")).and_then(|v| v.as_i64()));

    if thinking_budget.is_none() && is_thinking_model {
        // Live extended-thinking has no suffixed tiers; its default level is
        // medium (see thinkingConfig below), so default the budget there too.
        let default_tier = if google_model.contains("extended-thinking") {
            "medium"
        } else {
            "low"
        };
        let tier = adaptive_tier.as_deref().unwrap_or(default_tier);
        thinking_budget = Some(match tier {
            "low" => 8192,
            "medium" => 16000,
            "high" => 32768,
            // Live-verified server ceiling: thinking_budget range is [-1, 65535].
            // xhigh/max deliberately sit BELOW the ceiling (1.5x high): a live
            // A/B (2026-09-07, coding task) showed ceiling-budget xhigh losing
            // to high, consistent with overthinking drift at max budget.
            "xhigh" | "max" => 49152,
            _ => 16000,
        });
    }

    let mut system_instruction: Option<Value> = None;
    if let Some(sys_msg) = system_message {
        if let Some(content_str) = sys_msg.get("content").and_then(|v| v.as_str()) {
            let mut text = content_str.to_string();
            if features.sanitize_antigravity_prompts {
                let tags = vec![
                    "identity", "user_information", "web_application_development", 
                    "ephemeral_message", "subagents", "messaging", 
                    "conversation_transcript", "artifacts", "slash_commands", 
                    "guidelines", "communication_style"
                ];
                for tag in tags {
                    let start_tag = format!("<{}>", tag);
                    let end_tag = format!("</{}>", tag);
                    while let Some(start_idx) = text.find(&start_tag) {
                        if let Some(end_idx) = text[start_idx..].find(&end_tag) {
                            let end_pos = start_idx + end_idx + end_tag.len();
                            let mut tail_idx = end_pos;
                            while tail_idx < text.len() && text.as_bytes()[tail_idx] == b'\n' {
                                tail_idx += 1;
                            }
                            text.replace_range(start_idx..tail_idx, "");
                        } else {
                            break;
                        }
                    }
                }
            }

            system_instruction = Some(serde_json::json!({
                "parts": [{ "text": text }]
            }));
        }
    }

    if features.google_search_grounding {
        let search_instruction = "You have access to Google Search. Use it to find up-to-date information when necessary.";
        if let Some(sys) = &mut system_instruction {
            if let Some(parts) = sys.get_mut("parts").and_then(|p| p.as_array_mut()) {
                if !parts.is_empty() {
                    if let Some(txt) = parts[0].get_mut("text").and_then(|t| t.as_str()) {
                        let new_txt = format!("{}\n\n{}", txt, search_instruction);
                        parts[0] = serde_json::json!({ "text": new_txt });
                    }
                }
            }
        } else {
            system_instruction = Some(serde_json::json!({
                "parts": [{ "text": search_instruction }]
            }));
        }
    }

    // NOTE (2026-09-07/08): xhigh/max extend native high via thinkingBudget
    // AND a strong reasoning directive. Live A/B showed budget alone does
    // NOT induce more thinking (49k budget thought LESS than 32k on the same
    // task: budget is a cap, not a target) and thinkingLevel is already maxed
    // at "high", so the prompt is the only remaining lever. Live-measured on
    // lite (same 32k+high): none 1366 / minimal-nudge 1025 / this directive
    // 2701 thought chars on a reasoning prompt; coding task 17.0k -> 20.7k
    // thoughts with 8/8 hidden tests passing under every variant. The
    // "keep deliberation internal + obey output format" lines are load-bearing:
    // without them the deliberation leaks into the visible answer.
    let is_max_reasoning = adaptive_tier.as_deref() == Some("max") || adaptive_tier.as_deref() == Some("xhigh");
    if features.deep_reasoning_booster && is_max_reasoning {
        let reasoning_directive = "[REASONING DEPTH: MAXIMUM] Do not answer right away. Do all of the following deliberation internally, in your thinking — keep it out of your visible response. First restate the problem in your own words and pinpoint the hardest parts. Then develop at least two distinct approaches, working through each one step by step. Compare their trade-offs, stress-test the most promising approach against edge cases and counterexamples, and re-verify every intermediate result. Only after this deliberation, write your final answer, strictly obeying any requested output format. Thoroughness matters far more than speed.";
        if let Some(sys) = &mut system_instruction {
            if let Some(parts) = sys.get_mut("parts").and_then(|p| p.as_array_mut()) {
                if !parts.is_empty() {
                    if let Some(txt) = parts[0].get_mut("text").and_then(|t| t.as_str()) {
                        let new_txt = format!("{}\n\n{}", txt, reasoning_directive);
                        parts[0] = serde_json::json!({ "text": new_txt });
                    }
                }
            }
        } else {
            system_instruction = Some(serde_json::json!({
                "parts": [{ "text": reasoning_directive }]
            }));
        }
    }

    let mut final_contents = contents;

    if true || features.safeguard_empty_content {
        for c in &mut final_contents {
            let mut has_content = false;
            if let Some(parts) = c.get("parts").and_then(|p| p.as_array()) {
                for p in parts {
                    let txt = p.get("text").and_then(|t| t.as_str()).unwrap_or("");
                    if !txt.trim().is_empty() || p.get("functionCall").is_some() || p.get("functionResponse").is_some() || p.get("inlineData").is_some() {
                        has_content = true;
                        break;
                    }
                }
            }
            if !has_content {
                if let Some(parts) = c.get_mut("parts").and_then(|p| p.as_array_mut()) {
                    parts.push(serde_json::json!({ "text": "[Empty Message Safeguard]" }));
                }
            }
        }
    }

    if features.safeguard_context {
        let max_total_chars = 500000usize;
        let mut total_chars = 0;
        let mut truncate_index = None;
        let len = final_contents.len();
        
        for i in (0..len).rev() {
            let c = &final_contents[i];
            let mut c_chars = 0;
            if let Some(parts) = c.get("parts").and_then(|p| p.as_array()) {
                for p in parts {
                    if let Some(txt) = p.get("text").and_then(|t| t.as_str()) {
                        c_chars += txt.chars().count();
                    }
                }
            }
            if total_chars + c_chars > max_total_chars {
                if i == len - 1 {
                    // Truncate last message
                    if let Some(parts) = final_contents[i].get_mut("parts").and_then(|p| p.as_array_mut()) {
                        for p in parts {
                            if let Some(txt) = p.get("text").and_then(|t| t.as_str()) {
                                let char_count = txt.chars().count();
                                if char_count > (max_total_chars - total_chars) {
                                    let allowed = max_total_chars - total_chars;
                                    let trunc_str: String = txt.chars().take(allowed).collect();
                                    let trunc = format!("{}\n\n[TRUNCATED BY SAFEGUARD]", trunc_str);
                                    *p = serde_json::json!({ "text": trunc });
                                }
                            }
                        }
                    }
                } else {
                    truncate_index = Some(i);
                    break;
                }
            }
            total_chars += c_chars;
        }
        if let Some(idx) = truncate_index {
            final_contents.drain(0..=idx);
        }
    }

    if true || features.safeguard_roles {
        let mut merged: Vec<Value> = Vec::new();
        for c in final_contents {
            let role = c.get("role").and_then(|r| r.as_str()).unwrap_or("user");
            if !merged.is_empty() {
                let last_idx = merged.len() - 1;
                let last_role = merged[last_idx].get("role").and_then(|r| r.as_str()).unwrap_or("");
                if last_role == role {
                    let parts = c.get("parts").and_then(|p| p.as_array()).unwrap_or(&vec![]).clone();
                    merged[last_idx].get_mut("parts").unwrap().as_array_mut().unwrap().extend(parts);
                    continue;
                }
            }
            merged.push(c);
        }
        if !merged.is_empty() && merged[0].get("role").and_then(|r| r.as_str()) == Some("model") {
            merged.insert(0, serde_json::json!({
                "role": "user",
                "parts": [{ "text": "[System safeguard: Placeholder to ensure conversation starts with user message]" }]
            }));
        }
        if !merged.is_empty() && merged.last().and_then(|m| m.get("role")).and_then(|r| r.as_str()) == Some("model") {
            merged.push(serde_json::json!({
                "role": "user",
                "parts": [{ "text": "Continue" }]
            }));
        }
        if merged.is_empty() {
            merged.push(serde_json::json!({
                "role": "user",
                "parts": [{ "text": "Hello" }]
            }));
        }
        final_contents = merged;
    }

    let is_tab_model = google_model.contains("tab_flash") || google_model.contains("tab_jump");
    if is_tab_model {
        let tab_instruction = "maintain cohesion";
        if let Some(sys) = &mut system_instruction {
            if let Some(parts) = sys.get_mut("parts").and_then(|p| p.as_array_mut()) {
                if !parts.is_empty() {
                    if let Some(txt) = parts[0].get_mut("text").and_then(|t| t.as_str()) {
                        let new_txt = format!("{}\n\n{}", txt, tab_instruction);
                        parts[0] = serde_json::json!({ "text": new_txt });
                    }
                }
            }
        } else {
            system_instruction = Some(serde_json::json!({
                "parts": [{ "text": tab_instruction }]
            }));
        }
    }

    let user_max_tokens = openai_body
        .get("max_tokens")
        .or_else(|| openai_body.get("max_completion_tokens"))
        .and_then(|v| v.as_u64());

    let max_output_tokens = if google_model.contains("flash_lite_preview") {
        4096
    } else {
        let ceiling = if google_model.contains("claude") {
            64000
        } else if google_model.contains("gpt-oss-120b") {
            32768
        } else if google_model.contains("lite") || google_model == "m50" {
            65535
        } else {
            65536
        };

        if is_thinking_model || has_explicit_budget {
            let mt = user_max_tokens.unwrap_or(ceiling);
            std::cmp::min(std::cmp::max(mt, 64000.min(ceiling)), ceiling)
        } else if let Some(mt) = user_max_tokens {
            std::cmp::min(mt, ceiling)
        } else {
            4096.min(ceiling)
        }
    };

    let safety_threshold = std::env::var("SAFETY_THRESHOLD").unwrap_or_else(|_| "BLOCK_NONE".to_string());

    let mut generation_config = serde_json::json!({
        "temperature": openai_body.get("temperature").and_then(|v| v.as_f64()).unwrap_or(0.7),
        "topP": openai_body.get("top_p").and_then(|v| v.as_f64()).unwrap_or(0.95),
        "maxOutputTokens": max_output_tokens,
        "candidateCount": 1
    });

    if !is_tab_model {
        if let Some(fp) = openai_body.get("frequency_penalty").and_then(|v| v.as_f64()) {
            generation_config.as_object_mut().unwrap().insert("frequencyPenalty".to_string(), Value::from(fp));
        }
        if let Some(pp) = openai_body.get("presence_penalty").and_then(|v| v.as_f64()) {
            generation_config.as_object_mut().unwrap().insert("presencePenalty".to_string(), Value::from(pp));
        }
    } else {
        generation_config.as_object_mut().unwrap().insert("topK".to_string(), Value::from(40));
    }

    if let Some(stop) = openai_body.get("stop") {
        if let Some(arr) = stop.as_array() {
            generation_config.as_object_mut().unwrap().insert("stopSequences".to_string(), Value::from(arr.clone()));
        } else if let Some(s) = stop.as_str() {
            generation_config.as_object_mut().unwrap().insert("stopSequences".to_string(), serde_json::json!([s]));
        }
    }

    let fallback_session = generate_uuid_v4();
    let mut google_request = serde_json::json!({
        "contents": final_contents,
        "generationConfig": generation_config,
        "safetySettings": [
            { "category": "HARM_CATEGORY_HARASSMENT", "threshold": safety_threshold },
            { "category": "HARM_CATEGORY_HATE_SPEECH", "threshold": safety_threshold },
            { "category": "HARM_CATEGORY_SEXUALLY_EXPLICIT", "threshold": safety_threshold },
            { "category": "HARM_CATEGORY_DANGEROUS_CONTENT", "threshold": safety_threshold }
        ],
        "sessionId": session_id.unwrap_or(&fallback_session).to_string()
    });

    if let Some(sys) = system_instruction {
        google_request.as_object_mut().unwrap().insert("systemInstruction".to_string(), sys);
    }

    let is_none_reasoning = adaptive_tier.as_deref() == Some("none") ||
        adaptive_tier.as_deref() == Some("off") ||
        adaptive_tier.as_deref() == Some("disabled") ||
        thinking_budget == Some(0) ||
        openai_body.get("thinking").and_then(|t| t.get("type")).and_then(|v| v.as_str()) == Some("disabled");

    let is_thinking_eligible = is_thinking_model || google_model.contains("gemini") || google_model.contains("agent") || google_model.contains("thinking");

    // Live thinking rules (official per-model docs, see
    // docs/live-models-research.md): base `gemini-3.8-live` forbids
    // thinkingLevel (fixed interleaved reasoning) and transcribe/translate
    // are non-reasoning, so default live requests omit thinkingConfig; only
    // the extended-thinking variant takes a level, and any other live id
    // stays budget-only even when the caller asked for thinking.
    let is_live_model = google_model.contains("live") || google_model.contains("native-audio");
    let is_live_extended_thinking = is_live_model && google_model.contains("extended-thinking");
    let live_thinking_requested = is_thinking_model || has_explicit_budget;

    // Live-verified 2026-09-07 on gemini-3.5-flash-lite (M277, sandbox):
    // bare thinkingBudget 0 -> 400 INVALID_ARGUMENT, but budget 0 WITH a
    // thinkingLevel returns 200 with FULL thought traces (level wins, the 0
    // is ignored). Omitting thinkingConfig entirely returns 200 with ZERO
    // thought traces (reproduced 2/2, totalTokenCount 20 vs 23 with traces),
    // so omit is the true reasoning-off for lite. Never send bare 0.
    let lite_no_disable = google_model == "gemini-3.5-flash-lite" && is_none_reasoning;

    if is_none_reasoning
        && !lite_no_disable
        && !is_live_model
        && (google_model.contains("gemini") || google_model.contains("thinking"))
    {
        // Explicitly force thinkingBudget: 0 to disable server-side reasoning for ultra-low latency
        let thinking_config = serde_json::json!({
            "thinkingBudget": 0
        });
        google_request.get_mut("generationConfig").unwrap().as_object_mut().unwrap()
            .insert("thinkingConfig".to_string(), thinking_config);
    } else if is_thinking_eligible
        && !is_none_reasoning
        && (!is_live_model || is_live_extended_thinking || live_thinking_requested)
    {
        let raw_budget = thinking_budget.unwrap_or(16000);
        let budget = if raw_budget > 65535 { 65535 } else { raw_budget };
        let mut thinking_config = serde_json::json!({
            "thinkingBudget": budget,
            "includeThoughts": true
        });
        if (google_model.contains("gemini-3") || google_model.contains("gemini-4"))
            && !google_model.contains("pro-agent")
            && (!is_live_model || is_live_extended_thinking)
        {
            let raw_level = adaptive_tier.or(extracted_tier.map(|s| s.to_string()));
            let level = match raw_level.as_deref() {
                Some("high") | Some("xhigh") | Some("max") => "high",
                Some("medium") => "medium",
                Some("low") => "low",
                // Gemini 4 Argon/Neon/Hydrogen/Carbon default to medium per the
                // Antigravity 2.33 catalogue; Hydrogen Sonar defaults to low.
                _ if google_model.contains("gemini-4-argon")
                    || google_model.contains("gemini-4-neon")
                    || google_model.contains("gemini-4-carbon")
                    || (google_model.contains("gemini-4-hydrogen") && !google_model.contains("sonar")) => "medium",
                _ if is_live_extended_thinking => "medium",
                _ => "low",
            };
            thinking_config.as_object_mut().unwrap().insert("thinkingLevel".to_string(), Value::String(level.to_string()));
        }
        google_request.get_mut("generationConfig").unwrap().as_object_mut().unwrap()
            .insert("thinkingConfig".to_string(), thinking_config);
    }

    // Tools & Function calling transform
    if let Some(tools) = openai_body.get("tools").and_then(|t| t.as_array()) {
        let sanitize = features.sanitize_tool_names;
        let mut function_declarations = Vec::new();
        let mut other_tools = Vec::new();

        for t in tools {
            let is_fn = t.get("type").and_then(|s| s.as_str()) == Some("function") || t.get("function").is_some();
            if is_fn {
                let func = if t.get("function").is_some() { t.get("function").unwrap() } else { t };
                let mut func_name = func.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                if sanitize {
                    func_name = sanitize_function_name(&func_name);
                }

                let params = func.get("parameters").cloned().unwrap_or_else(|| serde_json::json!({ "type": "object", "properties": {} }));
                let clean_params = clean_json_schema_for_antigravity(params, features.safeguard_schemas || aggressive);

                let mut description = func.get("description").and_then(|v| v.as_str()).unwrap_or("").to_string();
                if let Some(props) = clean_params.get("properties").and_then(|p| p.as_object()) {
                    let keys: Vec<&str> = props.keys().filter(|&k| k != "_placeholder").map(|s| s.as_str()).collect();
                    if !keys.is_empty() {
                        description = format!("{} [Parameters: {}]", description, keys.join(", "));
                    }
                }

                function_declarations.push(serde_json::json!({
                    "name": func_name,
                    "description": description,
                    "parameters": clean_params
                }));
            } else {
                let is_builtin = t.get("googleSearch").is_some() ||
                    t.get("googleSearchRetrieval").is_some() ||
                    t.get("codeExecution").is_some() ||
                    t.get("google_search").is_some() ||
                    t.get("url_context").is_some() ||
                    t.get("urlContext").is_some();
                if is_builtin {
                    other_tools.push(t.clone());
                } else if let Some(t_type) = t.get("type").and_then(|s| s.as_str()) {
                    if t_type == "googleSearch" || t_type == "googleSearchRetrieval" || t_type == "codeExecution" || t_type == "urlContext" {
                        other_tools.push(serde_json::json!({ t_type: {} }));
                    } else if t_type == "google_search" {
                        other_tools.push(serde_json::json!({ "googleSearch": {} }));
                    } else if t_type == "url_context" {
                        other_tools.push(serde_json::json!({ "urlContext": {} }));
                    }
                }
            }
        }

        let mut google_tools = Vec::new();
        if !function_declarations.is_empty() {
            google_tools.push(serde_json::json!({ "functionDeclarations": function_declarations }));
        }
        if !other_tools.is_empty() {
            google_tools.extend(other_tools);
        }

        if !google_tools.is_empty() {
            google_request.as_object_mut().unwrap().insert("tools".to_string(), Value::Array(google_tools));
            
            if google_model.contains("claude") {
                google_request.as_object_mut().unwrap().insert("toolConfig".to_string(), serde_json::json!({
                    "functionCallingConfig": { "mode": "VALIDATED" }
                }));
            }
        }
    }

    if (features.google_search_grounding || features.code_execution || features.url_context) && !is_tab_model && !google_model.contains("claude") {
        let tools_opt = google_request.get_mut("tools");
        if tools_opt.is_none() {
            google_request.as_object_mut().unwrap().insert("tools".to_string(), serde_json::json!([]));
        }
        let tools_arr = google_request.get_mut("tools").unwrap().as_array_mut().unwrap();
        if features.google_search_grounding && !tools_arr.iter().any(|t| t.get("googleSearch").is_some() || t.get("google_search").is_some()) {
            tools_arr.push(serde_json::json!({ "googleSearch": {} }));
        }
        if features.code_execution && !tools_arr.iter().any(|t| t.get("codeExecution").is_some() || t.get("code_execution").is_some()) {
            tools_arr.push(serde_json::json!({ "codeExecution": {} }));
        }
        if features.url_context && !tools_arr.iter().any(|t| t.get("urlContext").is_some() || t.get("url_context").is_some()) {
            tools_arr.push(serde_json::json!({ "urlContext": {} }));
        }
    }

    let safety_threshold = match features.safety_level.to_lowercase().as_str() {
        "block_none" | "off" | "none" => Some("BLOCK_NONE"),
        "block_only_high" | "high" => Some("BLOCK_ONLY_HIGH"),
        "block_medium_and_above" | "medium" => Some("BLOCK_MEDIUM_AND_ABOVE"),
        "block_low_and_above" | "low" => Some("BLOCK_LOW_AND_ABOVE"),
        "default" => None,
        _ => Some("BLOCK_NONE"),
    };

    if let Some(threshold) = safety_threshold {
        if !google_model.contains("claude") && google_request.get("safetySettings").is_none() && google_request.get("safety_settings").is_none() {
            let safety_settings = serde_json::json!([
                { "category": "HARM_CATEGORY_HARASSMENT", "threshold": threshold },
                { "category": "HARM_CATEGORY_HATE_SPEECH", "threshold": threshold },
                { "category": "HARM_CATEGORY_SEXUALLY_EXPLICIT", "threshold": threshold },
                { "category": "HARM_CATEGORY_DANGEROUS_CONTENT", "threshold": threshold },
                { "category": "HARM_CATEGORY_CIVIC_INTEGRITY", "threshold": threshold }
            ]);
            google_request.as_object_mut().unwrap().insert("safetySettings".to_string(), safety_settings);
        }
    }

    // Handle toolConfig constraints (combining built-in search grounding with custom tools)
    if let Some(tools) = google_request.get("tools").and_then(|t| t.as_array()) {
        let has_functions = tools.iter().any(|t| t.get("functionDeclarations").is_some());
        let has_builtin = tools.iter().any(|t| {
            t.get("googleSearch").is_some() ||
            t.get("googleSearchRetrieval").is_some() ||
            t.get("codeExecution").is_some() ||
            t.get("urlContext").is_some()
        });

        if has_functions && has_builtin {
            let is_gemini3 = google_model.contains("gemini-3") || google_model.contains("gemini-4-argon") || google_model.contains("gemini-4") || google_model.contains("gemini-pro-agent") || google_model.contains("flash_lite_preview");
            if is_gemini3 {
                let tools_mut = google_request.get_mut("tools").unwrap().as_array_mut().unwrap();
                if features.prioritize_search_over_tools {
                    tools_mut.retain(|t| t.get("functionDeclarations").is_none());
                } else {
                    tools_mut.retain(|t| t.get("functionDeclarations").is_some());
                }
            } else {
                let mut tool_config = google_request.get("toolConfig").cloned().unwrap_or_else(|| serde_json::json!({}));
                tool_config.as_object_mut().unwrap().insert("includeServerSideToolInvocations".to_string(), Value::Bool(true));

                let existing_mode = tool_config.get("functionCallingConfig").and_then(|f| f.get("mode")).and_then(|v| v.as_str()).unwrap_or("AUTO").to_string();
                tool_config.as_object_mut().unwrap().insert("functionCallingConfig".to_string(), serde_json::json!({ "mode": existing_mode }));

                google_request.as_object_mut().unwrap().insert("toolConfig".to_string(), tool_config);
            }
        }
    }

    if let Some(tools) = google_request.get("tools").and_then(|t| t.as_array()) {
        if tools.is_empty() {
            google_request.as_object_mut().unwrap().remove("tools");
        }
    }

    serde_json::json!({
        "project": project_id,
        "model": google_model,
        "userAgent": "antigravity",
        "requestId": format!("agent-{}", generate_uuid_v4()),
        "requestType": "agent",
        "request": google_request
    })
}

// State for chunk streaming
pub struct StreamState {
    pub images_appended: HashSet<String>,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct OpenAICompletionChunk {
    pub id: String,
    pub object: String, // "chat.completion.chunk"
    pub created: u64,
    pub model: String,
    pub choices: Vec<OpenAIChoice>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usage: Option<Value>,
    #[serde(skip)]
    pub _signature: Option<String>,
    #[serde(skip)]
    pub _thought: Option<String>,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct OpenAIChoice {
    pub index: usize,
    pub delta: OpenAIDelta,
    #[serde(rename = "finish_reason")]
    pub finish_reason: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Default, Clone)]
pub struct OpenAIDelta {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reasoning_content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Vec<Value>>,
}

pub fn transform_google_event_to_openai(
    google_event: &Value,
    model: &str,
    request_id: &str,
    has_prior_tool_calls: bool,
    state: &mut StreamState,
) -> Option<OpenAICompletionChunk> {
    let response = google_event.get("response").unwrap_or(google_event);
    let request_id_actual = if request_id.is_empty() {
        format!("chatcmpl-{}", generate_random_hex_8())
    } else {
        request_id.to_string()
    };

    let usage = response.get("usageMetadata").map(|u| {
        let prompt_tokens = u.get("promptTokenCount").or_else(|| u.get("prompt_token_count")).and_then(|v| v.as_u64()).unwrap_or(0);
        let completion_tokens = u.get("candidatesTokenCount").or_else(|| u.get("candidates_token_count")).and_then(|v| v.as_u64()).unwrap_or(0);
        let total_tokens = u.get("totalTokenCount").or_else(|| u.get("total_token_count")).and_then(|v| v.as_u64()).unwrap_or(prompt_tokens + completion_tokens);
        let cached_tokens = u.get("cachedContentTokenCount").or_else(|| u.get("cached_content_token_count")).and_then(|v| v.as_u64()).unwrap_or(0);

        serde_json::json!({
            "prompt_tokens": prompt_tokens,
            "completion_tokens": completion_tokens,
            "total_tokens": total_tokens,
            "prompt_tokens_details": {
                "cached_tokens": cached_tokens
            }
        })
    });

    let candidates = match response.get("candidates").and_then(|v| v.as_array()) {
        Some(c) => c,
        None => {
            if let Some(u) = usage {
                return Some(OpenAICompletionChunk {
                    id: request_id_actual,
                    object: "chat.completion.chunk".to_string(),
                    created: current_time_secs() as u64,
                    model: model.to_string(),
                    choices: vec![OpenAIChoice {
                        index: 0,
                        delta: OpenAIDelta::default(),
                        finish_reason: None,
                    }],
                    usage: Some(u),
                    _signature: None,
                    _thought: None,
                });
            }
            return None;
        }
    };

    if candidates.is_empty() {
        return None;
    }

    let candidate = &candidates[0];
    let parts = candidate.get("content").and_then(|c| c.get("parts")).and_then(|p| p.as_array());
    let finish_reason = candidate.get("finishReason").and_then(|v| v.as_str());

    if parts.is_none() && finish_reason.is_none() && usage.is_none() && candidate.get("groundingMetadata").is_none() {
        return None;
    }

    let mut delta = OpenAIDelta::default();
    let mut tool_calls = Vec::new();
    let mut extracted_signature = None;
    let mut extracted_thought = None;

    if let Some(parts_arr) = parts {
        for part in parts_arr {
            let is_thought = part.get("thought").and_then(|v| v.as_bool()).unwrap_or(false) ||
                part.get("thought").and_then(|v| v.as_str()).map(|s| !s.is_empty()).unwrap_or(false) ||
                part.get("thoughtText").map(|v| v.as_bool().unwrap_or(true)).unwrap_or(false) ||
                part.get("thought_text").map(|v| v.as_bool().unwrap_or(true)).unwrap_or(false) ||
                part.get("type").and_then(|t| t.as_str()).map(|t| t == "thinking" || t == "thought").unwrap_or(false);

            if let Some(txt) = part.get("text").and_then(|v| v.as_str()) {
                let mut clean_text = txt.to_string();
                if clean_text.contains("thoughtSignature:") || clean_text.contains("thought_signature:") {
                    while let Some(start_idx) = clean_text.find("thoughtSignature:").or_else(|| clean_text.find("thought_signature:")) {
                        let prefix_len = if clean_text[start_idx..].starts_with("thoughtSignature:") { "thoughtSignature:".len() } else { "thought_signature:".len() };
                        let mut end_idx = start_idx + prefix_len;
                        let bytes = clean_text.as_bytes();
                        while end_idx < bytes.len() {
                            let c = bytes[end_idx];
                            if c.is_ascii_alphanumeric() || c == b'-' || c == b'_' {
                                end_idx += 1;
                            } else {
                                break;
                            }
                        }
                        clean_text.replace_range(start_idx..end_idx, "");
                    }
                    clean_text = clean_text.trim().to_string();
                }

                if !clean_text.is_empty() {
                    if is_thought {
                        delta.reasoning_content = Some(format!("{}{}", delta.reasoning_content.unwrap_or_default(), clean_text));
                        extracted_thought = Some(format!("{}{}", extracted_thought.unwrap_or_default(), clean_text));
                    } else {
                        delta.content = Some(format!("{}{}", delta.content.unwrap_or_default(), clean_text));
                    }
                }
            }

            if let Some(exec) = part.get("executableCode") {
                let lang = exec.get("language").and_then(|l| l.as_str()).unwrap_or("python").to_lowercase();
                let code = exec.get("code").and_then(|c| c.as_str()).unwrap_or("");
                let code_text = format!("\n```{}\n{}\n```\n", lang, code);
                delta.reasoning_content = Some(format!("{}{}", delta.reasoning_content.unwrap_or_default(), code_text));
            }

            if let Some(res) = part.get("codeExecutionResult") {
                let output = res.get("output").and_then(|o| o.as_str()).unwrap_or("");
                let result_text = format!("\n```output\n{}\n```\n", output);
                delta.reasoning_content = Some(format!("{}{}", delta.reasoning_content.unwrap_or_default(), result_text));
            }

            if is_thought && part.is_string() {
                if let Some(s) = part.as_str() {
                    delta.reasoning_content = Some(format!("{}{}", delta.reasoning_content.unwrap_or_default(), s));
                    extracted_thought = Some(format!("{}{}", extracted_thought.unwrap_or_default(), s));
                }
            }

            if let Some(sig) = part.get("thoughtSignature").or(part.get("thought_signature")).or(part.get("signature")).and_then(|v| v.as_str()) {
                extracted_signature = Some(sig.to_string());
            }

            // Function Call mapping back to tool call
            if let Some(call) = part.get("functionCall").or(part.get("function_call")) {
                let sig = part.get("thoughtSignature").or(part.get("thought_signature")).and_then(|v| v.as_str())
                    .or(extracted_signature.as_deref())
                    .unwrap_or("");

                let raw_id = call.get("id").or(call.get("callId")).or(call.get("call_id")).and_then(|v| v.as_str())
                    .unwrap_or("");

                let mut call_id = if raw_id.is_empty() {
                    format!("call_{}", generate_random_hex_8())
                } else {
                    raw_id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect::<String>()
                };

                if call_id.len() > 64 {
                    call_id = call_id[0..64].to_string();
                }

                if !sig.is_empty() {
                    cache_call_id_signature(&call_id, sig);
                }

                let name = call.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let original_name = get_original_tool_name(name).unwrap_or_else(|| name.to_string());

                let args_val = call.get("args").unwrap_or(&Value::Null);
                let arguments_str = if args_val.is_string() {
                    args_val.as_str().unwrap().to_string()
                } else {
                    serde_json::to_string(args_val).unwrap_or_else(|_| "{}".to_string())
                };

                let display_id = if !sig.is_empty() {
                    format!("sig-{}-{}", sig, call_id)
                } else {
                    call_id.clone()
                };

                tool_calls.push(serde_json::json!({
                    "index": tool_calls.len(),
                    "id": display_id,
                    "type": "function",
                    "function": {
                        "name": original_name,
                        "arguments": arguments_str
                    }
                }));

                if !sig.is_empty() {
                    extracted_signature = Some(sig.to_string());
                }
            }

            // Image generation mappings back to markdown
            if let Some(inline) = part.get("inlineData") {
                if let (Some(mime), Some(b64)) = (inline.get("mimeType").and_then(|v| v.as_str()), inline.get("data").and_then(|v| v.as_str())) {
                    let mut hasher = std::collections::hash_map::DefaultHasher::new();
                    b64[0..std::cmp::min(100, b64.len())].hash(&mut hasher);
                    let data_hash = format!("{:x}", hasher.finish());

                    if !state.images_appended.contains(&data_hash) {
                        let img_markdown = format!("\n![Generated Image](data:{};base64,{})\n", mime, b64);
                        delta.content = Some(format!("{}{}", delta.content.unwrap_or_default(), img_markdown));
                        state.images_appended.insert(data_hash);
                    }
                }
            }
        }
    }

    if !tool_calls.is_empty() {
        delta.tool_calls = Some(tool_calls);
    }

    // Google Search Grounding Metadata mapping back to markdown sources
    if let Some(grounding) = response.get("groundingMetadata") {
        if let Some(chunks) = grounding.get("groundingChunks").and_then(|v| v.as_array()) {
            if !chunks.is_empty() {
                let mut grounding_text = "\n\n---\n**Sources:**\n".to_string();
                let mut added_sources = 0;
                for chunk in chunks {
                    if let Some(web) = chunk.get("web") {
                        if let (Some(uri), Some(title)) = (web.get("uri").and_then(|v| v.as_str()), web.get("title").and_then(|v| v.as_str())) {
                            added_sources += 1;
                            grounding_text.push_str(&format!("{}. [{}]({})\n", added_sources, title, uri));
                        }
                    }
                }
                if added_sources > 0 {
                    delta.content = Some(format!("{}{}", delta.content.unwrap_or_default(), grounding_text));
                }
            }
        }
    }

    let mut openai_finish_reason = None;
    if let Some(fr) = finish_reason {
        openai_finish_reason = Some(match fr {
            "STOP" => "stop".to_string(),
            "MAX_TOKENS" => "length".to_string(),
            "SAFETY" => "content_filter".to_string(),
            "MALFORMED_FUNCTION_CALL" => "tool_calls".to_string(),
            _ => {
                if delta.tool_calls.is_some() || has_prior_tool_calls {
                    "tool_calls".to_string()
                } else {
                    "stop".to_string()
                }
            }
        });
    }

    Some(OpenAICompletionChunk {
        id: request_id_actual,
        object: "chat.completion.chunk".to_string(),
        created: current_time_secs() as u64,
        model: model.to_string(),
        choices: vec![OpenAIChoice {
            index: 0,
            delta,
            finish_reason: openai_finish_reason,
        }],
        usage,
        _signature: extracted_signature,
        _thought: extracted_thought,
    })
}

// --- Loop Detector ---

pub fn detect_loop(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    let len = chars.len();
    if len < 50 {
        return false;
    }

    let check_repeat = |chars_slice: &[char], pattern_size: usize, min_repeats: usize| -> bool {
        let required_len = pattern_size * min_repeats;
        if chars_slice.len() < required_len {
            return false;
        }
        let suffix = &chars_slice[chars_slice.len() - required_len..];
        let pattern = &suffix[suffix.len() - pattern_size..];
        for i in 0..min_repeats {
            let start = i * pattern_size;
            let end = start + pattern_size;
            let chunk = &suffix[start..end];
            if chunk != pattern {
                return false;
            }
        }
        true
    };

    if check_repeat(&chars, 1, 25) || check_repeat(&chars, 2, 25) || check_repeat(&chars, 3, 25) || check_repeat(&chars, 4, 25) {
        return true;
    }
    for p in 5..=15 {
        if check_repeat(&chars, p, 10) {
            return true;
        }
    }
    for p in 16..=50 {
        if check_repeat(&chars, p, 5) {
            return true;
        }
    }
    for p in 51..=200 {
        if check_repeat(&chars, p, 3) {
            return true;
        }
    }
    false
}

// --- Anthropic API Translation Helpers ---

pub fn normalize_model_name(model: &str) -> String {
    let lower = model.to_lowercase();
    if lower.contains("claude-3") || lower.contains("claude-3-5") || lower.contains("claude-3-7") {
        "claude-sonnet-4-6".to_string()
    } else {
        model.to_string()
    }
}

pub fn convert_anthropic_body_to_openai(anth_body: Value) -> Value {
    let mut openai_messages: Vec<Value> = Vec::new();

    if let Some(system_val) = anth_body.get("system") {
        let system_text = if let Some(s) = system_val.as_str() {
            s.to_string()
        } else if let Some(arr) = system_val.as_array() {
            arr.iter()
                .filter_map(|b| {
                    if b.get("type").and_then(|t| t.as_str()) == Some("text") {
                        b.get("text").and_then(|t| t.as_str())
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
                .join("\n")
        } else {
            "".to_string()
        };

        if !system_text.is_empty() {
            openai_messages.push(serde_json::json!({
                "role": "system",
                "content": system_text
            }));
        }
    }

    if let Some(messages_arr) = anth_body.get("messages").and_then(|m| m.as_array()) {
        for msg in messages_arr {
            let role = msg.get("role").and_then(|r| r.as_str()).unwrap_or("user");
            let content = msg.get("content");

            if let Some(content_str) = content.and_then(|c| c.as_str()) {
                openai_messages.push(serde_json::json!({
                    "role": role,
                    "content": content_str
                }));
            } else if let Some(blocks) = content.and_then(|c| c.as_array()) {
                let mut text_parts: Vec<String> = Vec::new();
                let mut tool_calls: Vec<Value> = Vec::new();
                let mut tool_results: Vec<Value> = Vec::new();

                for block in blocks {
                    let b_type = block.get("type").and_then(|t| t.as_str()).unwrap_or("");
                    match b_type {
                        "text" => {
                            if let Some(txt) = block.get("text").and_then(|t| t.as_str()) {
                                text_parts.push(txt.to_string());
                            }
                        }
                        "tool_use" => {
                            let id = block.get("id").and_then(|i| i.as_str()).unwrap_or("");
                            let name = block.get("name").and_then(|n| n.as_str()).unwrap_or("");
                            let input = block.get("input").cloned().unwrap_or(serde_json::json!({}));
                            tool_calls.push(serde_json::json!({
                                "id": id,
                                "type": "function",
                                "function": {
                                    "name": name,
                                    "arguments": input.to_string()
                                }
                            }));
                        }
                        "tool_result" => {
                            let tool_use_id = block.get("tool_use_id").and_then(|i| i.as_str()).unwrap_or("");
                            let res_content = if let Some(c_str) = block.get("content").and_then(|c| c.as_str()) {
                                c_str.to_string()
                            } else if let Some(c_arr) = block.get("content").and_then(|c| c.as_array()) {
                                c_arr.iter()
                                    .filter_map(|b| b.get("text").and_then(|t| t.as_str()))
                                    .collect::<Vec<_>>()
                                    .join("\n")
                            } else {
                                block.get("content").map(|c| c.to_string()).unwrap_or_default()
                            };
                            tool_results.push(serde_json::json!({
                                "role": "tool",
                                "tool_call_id": tool_use_id,
                                "content": res_content
                            }));
                        }
                        _ => {}
                    }
                }

                if !tool_results.is_empty() {
                    for tr in tool_results {
                        openai_messages.push(tr);
                    }
                } else if !tool_calls.is_empty() {
                    let text_content = if text_parts.is_empty() { Value::Null } else { Value::String(text_parts.join("\n")) };
                    openai_messages.push(serde_json::json!({
                        "role": role,
                        "content": text_content,
                        "tool_calls": tool_calls
                    }));
                } else if !text_parts.is_empty() {
                    openai_messages.push(serde_json::json!({
                        "role": role,
                        "content": text_parts.join("\n")
                    }));
                }
            }
        }
    }

    let mut openai_tools: Vec<Value> = Vec::new();
    if let Some(tools_arr) = anth_body.get("tools").and_then(|t| t.as_array()) {
        for tool in tools_arr {
            let name = tool.get("name").and_then(|n| n.as_str()).unwrap_or("");
            let description = tool.get("description").and_then(|d| d.as_str()).unwrap_or("");
            let input_schema = tool.get("input_schema").cloned().unwrap_or(serde_json::json!({ "type": "object" }));

            openai_tools.push(serde_json::json!({
                "type": "function",
                "function": {
                    "name": name,
                    "description": description,
                    "parameters": input_schema
                }
            }));
        }
    }

    let model = anth_body.get("model").and_then(|m| m.as_str()).unwrap_or("antigravity-auto").to_string();
    let stream = anth_body.get("stream").and_then(|s| s.as_bool()).unwrap_or(false);

    let mut openai_body = serde_json::json!({
        "model": model,
        "messages": openai_messages,
        "stream": stream
    });

    if !openai_tools.is_empty() {
        openai_body.as_object_mut().unwrap().insert("tools".to_string(), Value::Array(openai_tools));
    }
    if let Some(max_t) = anth_body.get("max_tokens") {
        openai_body.as_object_mut().unwrap().insert("max_tokens".to_string(), max_t.clone());
    }
    if let Some(temp) = anth_body.get("temperature") {
        openai_body.as_object_mut().unwrap().insert("temperature".to_string(), temp.clone());
    }

    openai_body
}

pub fn convert_openai_response_to_anthropic(openai_res: Value, model_name: &str) -> Value {
    let msg_id = format!("msg_{}", generate_random_hex_8());
    let mut content_blocks: Vec<Value> = Vec::new();
    let mut stop_reason = "end_turn";

    if let Some(choice) = openai_res.get("choices").and_then(|c| c.get(0)) {
        if let Some(reason) = choice.get("finish_reason").and_then(|r| r.as_str()) {
            if reason == "tool_calls" {
                stop_reason = "tool_use";
            }
        }

        if let Some(msg) = choice.get("message") {
            if let Some(txt) = msg.get("content").and_then(|c| c.as_str()) {
                if !txt.is_empty() {
                    content_blocks.push(serde_json::json!({
                        "type": "text",
                        "text": txt
                    }));
                }
            }

            if let Some(tool_calls) = msg.get("tool_calls").and_then(|t| t.as_array()) {
                for tc in tool_calls {
                    let id = tc.get("id").and_then(|i| i.as_str()).unwrap_or("");
                    let name = tc.get("function").and_then(|f| f.get("name")).and_then(|n| n.as_str()).unwrap_or("");
                    let args_str = tc.get("function").and_then(|f| f.get("arguments")).and_then(|a| a.as_str()).unwrap_or("{}");
                    let input_val: Value = serde_json::from_str(args_str).unwrap_or(serde_json::json!({}));

                    content_blocks.push(serde_json::json!({
                        "type": "tool_use",
                        "id": id,
                        "name": name,
                        "input": input_val
                    }));
                }
            }
        }
    }

    if content_blocks.is_empty() {
        content_blocks.push(serde_json::json!({
            "type": "text",
            "text": ""
        }));
    }

    let usage_val = openai_res.get("usage");
    let prompt_tokens = usage_val.and_then(|u| u.get("prompt_tokens")).and_then(|v| v.as_u64()).unwrap_or(0);
    let output_tokens = usage_val.and_then(|u| u.get("completion_tokens")).and_then(|v| v.as_u64()).unwrap_or(0);
    let cached_tokens = usage_val.and_then(|u| u.get("prompt_tokens_details")).and_then(|d| d.get("cached_tokens")).and_then(|v| v.as_u64()).unwrap_or(0);
    let input_tokens = prompt_tokens.saturating_sub(cached_tokens);

    serde_json::json!({
        "id": msg_id,
        "type": "message",
        "role": "assistant",
        "model": model_name,
        "content": content_blocks,
        "stop_reason": stop_reason,
        "stop_sequence": null,
        "usage": {
            "input_tokens": input_tokens,
            "output_tokens": output_tokens,
            "cache_creation_input_tokens": 0,
            "cache_read_input_tokens": cached_tokens
        }
    })
}

pub fn append_dataset_record(_model: &str, input_messages: &[Value], assistant_content: &str, assistant_thought: &str) {
    let mut messages: Vec<Value> = input_messages.to_vec();
    
    let final_assistant_content = if !assistant_thought.is_empty() {
        if !assistant_content.is_empty() {
            format!("<thought>\n{}\n</thought>\n\n{}", assistant_thought.trim(), assistant_content)
        } else {
            format!("<thought>\n{}\n</thought>", assistant_thought.trim())
        }
    } else {
        assistant_content.to_string()
    };

    let mut assistant_msg = serde_json::Map::new();
    assistant_msg.insert("role".to_string(), Value::String("assistant".to_string()));
    assistant_msg.insert("content".to_string(), Value::String(final_assistant_content));
    messages.push(Value::Object(assistant_msg));

    let record = serde_json::json!({
        "messages": messages
    });

    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open("captured_dataset.jsonl") {
        use std::io::Write;
        let _ = serde_json::to_writer(&mut file, &record);
        let _ = writeln!(file);
    }
}


