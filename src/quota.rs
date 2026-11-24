use serde_json::Value;
use std::collections::{HashSet, HashMap};
use std::sync::RwLock;
use once_cell::sync::Lazy;
use crate::config::get_proxy_config;
use crate::auth::{
    AntigravityAccount, QuotaEntry, get_accounts,
    refresh_access_token, get_impersonation_headers_builder, ensure_fingerprint
};

pub static SUPPORTED_MODELS_CACHE: Lazy<RwLock<HashSet<String>>> = Lazy::new(|| RwLock::new(HashSet::new()));

pub async fn fetch_quota(account: &AntigravityAccount, retry_enabled: bool) -> Result<Option<Vec<QuotaEntry>>, String> {
    let project_id = match &account.project_id {
        Some(p) => p,
        None => return Ok(None),
    };

    let config = get_proxy_config();
    let sandbox_endpoints = config.endpoints.sandbox;

    let mut sandbox_base_urls = Vec::new();
    for ep in &sandbox_endpoints {
        let fixed_ep = ep.replace("daily-cloudcode-pa.googleapis.com", "daily-cloudcode-pa.sandbox.googleapis.com");
        if let Ok(parsed) = reqwest::Url::parse(&fixed_ep) {
            if let Some(host) = parsed.host_str() {
                let scheme = parsed.scheme();
                let port = parsed.port().map(|p| format!(":{}", p)).unwrap_or_default();
                let base = format!("{}://{}{}", scheme, host, port);
                if !sandbox_base_urls.contains(&base) {
                    sandbox_base_urls.push(base);
                }
            }
        }
    }
    if !sandbox_base_urls.contains(&"https://daily-cloudcode-pa.sandbox.googleapis.com".to_string()) {
        sandbox_base_urls.push("https://daily-cloudcode-pa.sandbox.googleapis.com".to_string());
    }

    // Live-verified 2026-10-16: the production host advertises the full catalogue
    // (31 models, incl. gemini-3.6-* and gemini-3.1-pro-high/low); the sandbox host
    // returns only a 22-model subset. Prefer production and fall back to sandbox.
    let mut candidate_base_urls = Vec::new();
    candidate_base_urls.push("https://cloudcode-pa.googleapis.com".to_string());
    for base in sandbox_base_urls {
        if !candidate_base_urls.contains(&base) {
            candidate_base_urls.push(base);
        }
    }

    let fp = match &account.fingerprint {
        Some(f) => f.clone(),
        None => {
            let mut acc_mut = account.clone();
            ensure_fingerprint(&mut acc_mut);
            acc_mut.fingerprint.unwrap()
        }
    };

    let client = &crate::utils::HTTP_CLIENT;
    let mut current_access_token = account.access_token.clone().unwrap_or_default();
    let mut current_refresh_token = account.refresh_token.clone();
    
    let max_attempts = if retry_enabled { 2 } else { 1 };
    let mut attempts = 0;
    
    while attempts < max_attempts {
        attempts += 1;
        let mut refreshed_in_loop = false;
        let mut last_err = None;

        for base_url in &candidate_base_urls {
            let fetch_url = format!("{}/v1internal:fetchAvailableModels", base_url);
            let headers = get_impersonation_headers_builder(&current_access_token, &fp, None, Some(project_id.as_str()));
            let payload = serde_json::json!({
                "project": project_id
            });

            // Live-verified 2026-10-12: Google gates canary/tier-split models on the
            // User-Agent. Bare "antigravity" hides 6 models (3.7/3.8 high/medium/low);
            // the fingerprinted device UA ("antigravity/<version> <platform>") reveals them.
            let device_ua = fp.user_agent.clone();
            let res = match client.post(&fetch_url)
                .headers(headers.clone())
                .header("User-Agent", device_ua.clone())
                .json(&payload)
                .send()
                .await
            {
                Ok(r) => r,
                Err(e) => {
                    last_err = Some(e.to_string());
                    continue;
                }
            };

            if res.status().as_u16() == 401 && attempts < max_attempts && !current_refresh_token.is_empty() {
                println!("Quota fetch 401 for {}, refreshing token...", account.email);
                match refresh_access_token(&current_refresh_token).await {
                    Ok(tokens) => {
                        let now = crate::utils::current_time_millis();
                        if let Some(rt) = tokens.refresh_token.clone() {
                            current_refresh_token = rt;
                        }
                        current_access_token = tokens.access_token.clone();
                        
                        // Update in storage
                        let accounts = get_accounts();
                        if let Some(acc_idx) = accounts.iter().position(|a| a.email == account.email) {
                            let mut acc_copy = accounts[acc_idx].clone();
                            if let Some(rt) = tokens.refresh_token {
                                acc_copy.refresh_token = rt;
                            }
                            acc_copy.access_token = Some(tokens.access_token);
                            acc_copy.expires_at = Some(now + (tokens.expires_in * 1000));
                            add_account_updated(acc_copy).await;
                        }
                        refreshed_in_loop = true;
                        break; // Break inner candidate_base_urls loop to retry with new access token
                    }
                    Err(e) => {
                        return Err(format!("Token refresh failed during quota fetch retry: {}", e));
                    }
                }
            }

            // Fallback for 403 (SERVICE_DISABLED on project) to empty payload {} and no x-goog-user-project header
            if res.status().as_u16() == 403 {
                let mut headers_fallback = headers.clone();
                headers_fallback.remove("x-goog-user-project");
                if let Ok(res_empty) = client.post(&fetch_url)
                    .headers(headers_fallback)
                    .header("User-Agent", device_ua.clone())
                    .json(&serde_json::json!({}))
                    .send()
                    .await
                {
                    if res_empty.status().is_success() {
                        if let Ok(data) = res_empty.json::<Value>().await {
                            return Ok(parse_quota_response(&data));
                        }
                    }
                }
            }

            if !res.status().is_success() {
                last_err = Some(format!("Quota fetch failed for {}: {}", account.email, res.status()));
                continue;
            }

            let data = match res.json::<Value>().await {
                Ok(d) => d,
                Err(e) => {
                    last_err = Some(e.to_string());
                    continue;
                }
            };

            return Ok(parse_quota_response(&data));
        }

        if refreshed_in_loop {
            continue;
        }

        if let Some(e) = last_err {
            return Err(e);
        }
    }
    
    Err("Exhausted quota fetch attempts".to_string())
}

// Helper to avoid circular dependency issues when updating manager from quota module
async fn add_account_updated(account: AntigravityAccount) {
    crate::auth::add_account(account).await;
}

fn is_pacific_dst(dt: time::OffsetDateTime) -> bool {
    let year = dt.year();
    let month = dt.month() as u8;
    if month < 3 || month > 11 {
        return false;
    }
    if month > 3 && month < 11 {
        return true;
    }
    if month == 3 {
        let march_1 = time::Date::from_calendar_date(year, time::Month::March, 1).unwrap();
        let first_sunday = (7 - march_1.weekday().number_days_from_sunday() % 7) % 7 + 1;
        let second_sunday = first_sunday + 7;
        let day = dt.day();
        if day < second_sunday {
            false
        } else if day > second_sunday {
            true
        } else {
            dt.hour() >= 10
        }
    } else {
        let nov_1 = time::Date::from_calendar_date(year, time::Month::November, 1).unwrap();
        let first_sunday = (7 - nov_1.weekday().number_days_from_sunday() % 7) % 7 + 1;
        let day = dt.day();
        if day < first_sunday {
            true
        } else if day > first_sunday {
            false
        } else {
            dt.hour() < 9
        }
    }
}

fn get_next_midnight_pt() -> String {
    let now_utc = time::OffsetDateTime::now_utc();
    let is_dst = is_pacific_dst(now_utc);
    let offset_hours = if is_dst { -7 } else { -8 };
    let pt_offset = time::UtcOffset::from_hms(offset_hours, 0, 0).unwrap();
    let now_pt = now_utc.to_offset(pt_offset);

    let tomorrow_date = now_pt.date() + time::Duration::days(1);
    let midnight_pt = tomorrow_date.with_hms(0, 0, 0).unwrap().assume_offset(pt_offset);
    let midnight_utc = midnight_pt.to_offset(time::UtcOffset::UTC);
    midnight_utc.format(&time::format_description::well_known::Rfc3339).unwrap_or_default()
}

fn parse_quota_response(data: &Value) -> Option<Vec<QuotaEntry>> {
    let raw_models = data.get("availableModels")
        .or_else(|| data.get("models"))
        .unwrap_or(&Value::Null);

    let mut entries = Vec::new();
    if let Some(arr) = raw_models.as_array() {
        for m in arr {
            let name = m.get("model").and_then(|model| model.get("name"))
                .or_else(|| m.get("displayName"))
                .or_else(|| m.get("displayMetadata").and_then(|dm| dm.get("label")))
                .and_then(|v| v.as_str())
                .unwrap_or("Unknown");
            
            entries.push((name.to_string(), m.clone()));
        }
    } else if let Some(obj) = raw_models.as_object() {
        for (key, val) in obj {
            entries.push((key.clone(), val.clone()));
        }
    }

    let mut groups: HashMap<String, QuotaGroupTemp> = HashMap::new();
    let allowed_patterns = vec!["Claude", "Anthropic", "GPT", "Gemini", "chat", "tab_flash", "MODEL_PLACEHOLDER"];

    for (key, m) in entries {
        let quota_info = match m.get("quotaInfo") {
            Some(q) => q,
            None => continue,
        };

        let label = m.get("displayMetadata").and_then(|dm| dm.get("label"))
            .or_else(|| m.get("displayName"))
            .or_else(|| m.get("model").and_then(|model| model.get("name")))
            .or_else(|| m.get("model"))
            .and_then(|v| v.as_str())
            .unwrap_or_else(|| if !key.is_empty() { key.as_str() } else { "Unknown" });

        let lower_label = label.to_lowercase();
        if label == "Unknown" || lower_label == "unknown" {
            continue;
        }

        // Cache model ID
        let model_id = key.replace("models/", "");
        if !model_id.is_empty() && model_id != "Unknown" && !model_id.contains(' ') {
            SUPPORTED_MODELS_CACHE.write().unwrap().insert(model_id);
        } else if label != "Unknown" {
            SUPPORTED_MODELS_CACHE.write().unwrap().insert(label.to_string());
        }

        let is_allowed = allowed_patterns.iter().any(|pattern| label.contains(pattern));
        if !is_allowed {
            continue;
        }

        let remaining_fraction = quota_info.get("remainingFraction").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let limit_name = quota_info.get("limitName").and_then(|v| v.as_str()).unwrap_or(label).to_string();

        if let Some(group) = groups.get_mut(&limit_name) {
            if !group.labels.contains(&label.to_string()) {
                group.labels.push(label.to_string());
                group.labels.sort();
                group.group_name = group.labels.join(" / ");
            }
        } else {
            let reset_time = quota_info.get("quotaResetTime")
                .or_else(|| m.get("quotaResetTime"))
                .or_else(|| quota_info.get("resetTime"))
                .or_else(|| m.get("resetTime"))
                .or_else(|| quota_info.get("nextResetTime"))
                .or_else(|| m.get("nextResetTime"))
                .or_else(|| quota_info.get("quota_reset_time"))
                .or_else(|| m.get("quota_reset_time"))
                .cloned();

            let mut reset_time_str = None;

            if let Some(rt) = &reset_time {
                if let Some(n) = rt.as_i64() {
                    let mut millis = n;
                    if millis < 10000000000 {
                        millis *= 1000;
                    }
                    if let Some(s) = crate::utils::format_millis_to_rfc3339(millis) {
                        reset_time_str = Some(s);
                    }
                } else if let Some(s) = rt.as_str() {
                    if s.ends_with('s') && s.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) {
                        let sec_str = &s[0..s.len() - 1];
                        if let Ok(sec) = sec_str.parse::<i64>() {
                            let target_millis = (crate::utils::current_time_millis() as i64) + sec * 1000;
                            if let Some(formatted) = crate::utils::format_millis_to_rfc3339(target_millis) {
                                reset_time_str = Some(formatted);
                            }
                        }
                    } else {
                        // try to parse ISO format or fallback
                        if let Some(millis) = crate::utils::parse_rfc3339_to_millis(s) {
                            if let Some(formatted) = crate::utils::format_millis_to_rfc3339(millis) {
                                reset_time_str = Some(formatted);
                            }
                        }
                    }
                }
            }

            if reset_time_str.is_none() {
                reset_time_str = Some(get_next_midnight_pt());
            }

            let r_str = reset_time_str.unwrap();
            let mut diff_ms = 0i64;
            if let Some(parsed_millis) = crate::utils::parse_rfc3339_to_millis(&r_str) {
                diff_ms = std::cmp::max(0, parsed_millis - (crate::utils::current_time_millis() as i64));
            }
            let hours = diff_ms / (1000 * 60 * 60);
            let minutes = (diff_ms % (1000 * 60 * 60)) / (1000 * 60);
            let reset_in = format!("{}h {}m", hours, minutes);

            let pct = (remaining_fraction * 100.0).round() as i32;
            let quota_left = format!("{}%", pct);

            groups.insert(limit_name.clone(), QuotaGroupTemp {
                group_name: label.to_string(),
                labels: vec![label.to_string()],
                limit: quota_info.get("quotaLimit").and_then(|v| v.as_str()).unwrap_or("Unknown").to_string(),
                usage: quota_info.get("quotaUsage").and_then(|v| v.as_str()).unwrap_or("Unknown").to_string(),
                limit_name,
                remaining_fraction,
                reset_time: Some(r_str),
                quota_left,
                reset_in
            });
        }
    }

    let mut results: Vec<QuotaEntry> = groups.into_values().map(|g| QuotaEntry {
        group_name: g.group_name,
        limit: g.limit,
        usage: g.usage,
        limit_name: g.limit_name,
        remaining_fraction: g.remaining_fraction,
        quota_left: g.quota_left,
        reset_in: g.reset_in,
        reset_time: g.reset_time,
    }).collect();

    results.sort_by(|a, b| a.group_name.cmp(&b.group_name));

    if results.is_empty() { None } else { Some(results) }
}

struct QuotaGroupTemp {
    group_name: String,
    labels: Vec<String>,
    limit: String,
    usage: String,
    limit_name: String,
    remaining_fraction: f64,
    reset_time: Option<String>,
    quota_left: String,
    reset_in: String,
}

pub async fn refresh_all_quotas() {
    let accounts = get_accounts();
    for acc in accounts {
        if acc.project_id.is_some() {
            match fetch_quota(&acc, true).await {
                Ok(Some(quota)) => {
                    // Update account with new quota
                    let accounts_current = get_accounts();
                    if let Some(acc_idx) = accounts_current.iter().position(|a| a.email == acc.email) {
                        let mut acc_copy = accounts_current[acc_idx].clone();
                        acc_copy.quota = Some(quota);
                        let _ = add_account_updated(acc_copy).await;
                    }
                }
                Ok(None) => {}
                Err(e) => {
                    eprintln!("Error refreshing quota for {}: {}", acc.email, e);
                }
            }
        }
    }
}

pub async fn scan_available_models(probe_candidates: bool) -> Vec<String> {
    // 1. Refresh quotas across all accounts to populate models from fetchAvailableModels
    refresh_all_quotas().await;

    // 2. If probe_candidates is enabled, check candidate models against active accounts
    if probe_candidates {
        let accounts = get_accounts();
        let usable: Vec<AntigravityAccount> = accounts.into_iter().filter(|a| !a.refresh_token.is_empty()).collect();
        if let Some(acc) = usable.first() {
            let candidates = vec![
                "gemini-4-argon",
                "gemini-4-argon-high",
                "gemini-4-argon-medium",
                "gemini-4-argon-low",
                "gemini-4-carbon",
                "gemini-4-hydrogen",
                "gemini-4-hydrogen-sonar",
                "gemini-4-neon",
                "gemini-live",
                "gemini-3.8-live",
                "gemini-3.8-live-extended-thinking",
                "gemini-3.5-transcribe-live",
                "gemini-3.5-live-translate-preview",
                "gemini-4-flash",
                "gemini-4-pro",
                "gemini-4.0-flash",
                "gemini-4.0-pro",
                "gemini-4.5-flash",
                "gemini-4.5-pro",
                "gemini-3.9-flash",
                "gemini-3.9-pro",
                "gemini-3.5-pro",
                "gemini-4-flash-tiered",
                "claude-sonnet-4-7",
                "claude-opus-4-7",
            ];

            let config = get_proxy_config();
            let ep = config.endpoints.sandbox.first().cloned()
                .unwrap_or_else(|| "https://daily-cloudcode-pa.sandbox.googleapis.com/v1internal:streamGenerateContent".to_string());
            let project_id = acc.project_id.clone().unwrap_or_default();
            let mut acc_copy = acc.clone();
            let _ = crate::auth::ensure_fingerprint(&mut acc_copy);
            let fp = acc_copy.fingerprint.clone().unwrap_or_default();

            for candidate in candidates {
                if SUPPORTED_MODELS_CACHE.read().unwrap().contains(candidate) {
                    continue;
                }

                let dummy_req = serde_json::json!({
                    "model": candidate,
                    "messages": [{ "role": "user", "content": "ping" }]
                });
                let google_body = crate::utils::transform_to_google_body(&dummy_req, &project_id, false, None, false);
                let target_model = google_body.get("model").and_then(|v| v.as_str()).unwrap_or(candidate);
                let headers = crate::auth::get_impersonation_headers_builder(acc.access_token.as_deref().unwrap_or(""), &fp, Some(target_model), None);

                let res = crate::utils::HTTP_CLIENT.post(&ep)
                    .headers(headers)
                    .json(&google_body)
                    .timeout(std::time::Duration::from_secs(3))
                    .send()
                    .await;

                if let Ok(resp) = res {
                    let status = resp.status().as_u16();
                    if status == 200 || status == 429 {
                        println!("[ModelScanner] Discovered live candidate model: {}", candidate);
                        SUPPORTED_MODELS_CACHE.write().unwrap().insert(candidate.to_string());
                    } else if status == 400 || status == 403 {
                        if let Ok(text) = resp.text().await {
                            let text_lower = text.to_lowercase();
                            if !text_lower.contains("not found") && !text_lower.contains("does not exist") && !text_lower.contains("unsupported") {
                                println!("[ModelScanner] Candidate model recognized: {}", candidate);
                                SUPPORTED_MODELS_CACHE.write().unwrap().insert(candidate.to_string());
                            }
                        }
                    }
                }
            }
        }
    }

    let mut models: Vec<String> = SUPPORTED_MODELS_CACHE.read().unwrap().iter().cloned().collect();
    models.sort();
    models
}
