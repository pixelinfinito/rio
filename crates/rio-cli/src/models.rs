//! Provider model catalog discovery, caching, and interactive CLI search.
//!
//! Fetches searchable model lists from supported providers (OpenRouter's public
//! `/api/v1/models`, OpenAI `/v1/models`, Anthropic `/v1/models`, and optional
//! custom OpenAI-compatible `/models`), caches normalized metadata locally for
//! 24 hours without persisting any credentials, and falls back cleanly to a
//! curated offline catalog when unauthenticated or offline.

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    io::{self, Write},
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const CACHE_TTL_SECS: u64 = 24 * 60 * 60;
const FETCH_TIMEOUT: Duration = Duration::from_secs(4);
const CACHE_FILE: &str = "model-catalog-v1.json";

/// A normalized model entry suitable for Rio profile `models:` routing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CatalogModel {
    /// Full Rio route id, e.g. `openrouter/anthropic/claude-sonnet-4`.
    pub id: String,
    /// Human-readable display name.
    pub display_name: String,
    /// Provider key (`openrouter`, `openai`, `anthropic`, or `custom-<slug>`).
    pub provider: String,
    /// Context window length in tokens, if reported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_length: Option<u64>,
    /// Input price in USD per 1M tokens, if reported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_per_million: Option<f64>,
    /// Output price in USD per 1M tokens, if reported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_per_million: Option<f64>,
    /// Whether this model is highlighted as a recommended Rio default.
    #[serde(default)]
    pub recommended: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogSource {
    Live,
    Cached,
    CuratedFallback,
}

#[derive(Debug, Clone)]
pub struct CatalogLoadResult {
    pub models: Vec<CatalogModel>,
    pub source: CatalogSource,
    pub note: Option<String>,
}

/// Target provider to discover models for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatalogProvider {
    OpenRouter,
    OpenAi,
    Anthropic,
    Custom {
        slug: String,
        base_url: String,
        protocol: String,
    },
}

impl CatalogProvider {
    pub fn cache_key(&self) -> String {
        match self {
            Self::OpenRouter => "openrouter".into(),
            Self::OpenAi => "openai".into(),
            Self::Anthropic => "anthropic".into(),
            Self::Custom { slug, .. } => format!("custom-{slug}"),
        }
    }

    pub fn from_name(name: &str) -> Self {
        match name.trim().to_ascii_lowercase().as_str() {
            "openrouter" => Self::OpenRouter,
            "openai" => Self::OpenAi,
            "anthropic" => Self::Anthropic,
            other => Self::Custom {
                slug: other.trim_start_matches("custom-").to_owned(),
                base_url: String::new(),
                protocol: "openai".into(),
            },
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct CatalogCacheFile {
    #[serde(default)]
    providers: BTreeMap<String, CachedProviderCatalog>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedProviderCatalog {
    fetched_at_unix: u64,
    models: Vec<CatalogModel>,
}

/// Curated offline fallback catalog for built-in providers.
pub fn curated_models(provider: &CatalogProvider) -> Vec<CatalogModel> {
    match provider {
        CatalogProvider::OpenRouter => vec![
            curated(
                "openrouter/anthropic/claude-sonnet-4",
                "Claude Sonnet 4",
                "openrouter",
                Some(200_000),
                Some(3.0),
                Some(15.0),
                true,
            ),
            curated(
                "openrouter/anthropic/claude-opus-4",
                "Claude Opus 4",
                "openrouter",
                Some(200_000),
                Some(15.0),
                Some(75.0),
                true,
            ),
            curated(
                "openrouter/openai/gpt-4.1",
                "GPT-4.1",
                "openrouter",
                Some(1_047_576),
                Some(2.0),
                Some(8.0),
                true,
            ),
            curated(
                "openrouter/openai/gpt-4.1-mini",
                "GPT-4.1 Mini",
                "openrouter",
                Some(1_047_576),
                Some(0.4),
                Some(1.6),
                true,
            ),
            curated(
                "openrouter/openai/o3",
                "OpenAI o3",
                "openrouter",
                Some(200_000),
                Some(2.0),
                Some(8.0),
                false,
            ),
            curated(
                "openrouter/openai/o4-mini",
                "OpenAI o4-mini",
                "openrouter",
                Some(200_000),
                Some(1.1),
                Some(4.4),
                false,
            ),
            curated(
                "openrouter/google/gemini-2.5-pro",
                "Gemini 2.5 Pro",
                "openrouter",
                Some(1_048_576),
                Some(1.25),
                Some(10.0),
                true,
            ),
            curated(
                "openrouter/google/gemini-2.5-flash",
                "Gemini 2.5 Flash",
                "openrouter",
                Some(1_048_576),
                Some(0.15),
                Some(0.6),
                false,
            ),
            curated(
                "openrouter/deepseek/deepseek-r1",
                "DeepSeek R1",
                "openrouter",
                Some(163_840),
                Some(0.55),
                Some(2.19),
                false,
            ),
            curated(
                "openrouter/deepseek/deepseek-chat-v3-0324",
                "DeepSeek V3",
                "openrouter",
                Some(163_840),
                Some(0.27),
                Some(1.1),
                false,
            ),
        ],
        CatalogProvider::OpenAi => vec![
            curated(
                "openai/gpt-4.1",
                "GPT-4.1",
                "openai",
                Some(1_047_576),
                Some(2.0),
                Some(8.0),
                true,
            ),
            curated(
                "openai/gpt-4.1-mini",
                "GPT-4.1 Mini",
                "openai",
                Some(1_047_576),
                Some(0.4),
                Some(1.6),
                true,
            ),
            curated(
                "openai/o3",
                "OpenAI o3",
                "openai",
                Some(200_000),
                Some(2.0),
                Some(8.0),
                true,
            ),
            curated(
                "openai/o4-mini",
                "OpenAI o4-mini",
                "openai",
                Some(200_000),
                Some(1.1),
                Some(4.4),
                false,
            ),
            curated(
                "openai/gpt-4o",
                "GPT-4o",
                "openai",
                Some(128_000),
                Some(2.5),
                Some(10.0),
                false,
            ),
            curated(
                "openai/gpt-4o-mini",
                "GPT-4o Mini",
                "openai",
                Some(128_000),
                Some(0.15),
                Some(0.6),
                false,
            ),
        ],
        CatalogProvider::Anthropic => vec![
            curated(
                "anthropic/claude-sonnet-4-20250514",
                "Claude Sonnet 4",
                "anthropic",
                Some(200_000),
                Some(3.0),
                Some(15.0),
                true,
            ),
            curated(
                "anthropic/claude-opus-4-20250514",
                "Claude Opus 4",
                "anthropic",
                Some(200_000),
                Some(15.0),
                Some(75.0),
                true,
            ),
            curated(
                "anthropic/claude-3-7-sonnet-20250219",
                "Claude 3.7 Sonnet",
                "anthropic",
                Some(200_000),
                Some(3.0),
                Some(15.0),
                false,
            ),
            curated(
                "anthropic/claude-3-5-haiku-20241022",
                "Claude 3.5 Haiku",
                "anthropic",
                Some(200_000),
                Some(0.8),
                Some(4.0),
                true,
            ),
        ],
        CatalogProvider::Custom { .. } => Vec::new(),
    }
}

/// Combined curated list across all built-in providers (for profile-level pickers
/// where the user has not restricted to a single provider).
pub fn all_curated_models() -> Vec<CatalogModel> {
    let mut all = curated_models(&CatalogProvider::OpenRouter);
    all.extend(curated_models(&CatalogProvider::OpenAi));
    all.extend(curated_models(&CatalogProvider::Anthropic));
    all
}

fn curated(
    id: &str,
    display_name: &str,
    provider: &str,
    context_length: Option<u64>,
    input_per_million: Option<f64>,
    output_per_million: Option<f64>,
    recommended: bool,
) -> CatalogModel {
    CatalogModel {
        id: id.into(),
        display_name: display_name.into(),
        provider: provider.into(),
        context_length,
        input_per_million,
        output_per_million,
        recommended,
    }
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Model catalog fetcher with 24h local file caching and offline fallback.
pub struct ModelCatalogService {
    cache_path: PathBuf,
    client: reqwest::Client,
    openrouter_base: String,
    openai_base: String,
    anthropic_base: String,
}

impl ModelCatalogService {
    pub fn new(config_dir: &Path) -> Self {
        let client = reqwest::Client::builder()
            .timeout(FETCH_TIMEOUT)
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            cache_path: config_dir.join("cache").join(CACHE_FILE),
            client,
            openrouter_base: "https://openrouter.ai".into(),
            openai_base: "https://api.openai.com".into(),
            anthropic_base: "https://api.anthropic.com".into(),
        }
    }

    #[cfg(test)]
    pub fn with_bases(
        config_dir: &Path,
        openrouter_base: impl Into<String>,
        openai_base: impl Into<String>,
        anthropic_base: impl Into<String>,
    ) -> Self {
        let mut s = Self::new(config_dir);
        s.openrouter_base = openrouter_base.into();
        s.openai_base = openai_base.into();
        s.anthropic_base = anthropic_base.into();
        s
    }

    /// Synchronous read of fresh/stale local cache, falling back to curated models.
    pub fn load_cached_or_curated(&self, provider: &CatalogProvider) -> Vec<CatalogModel> {
        let key = provider.cache_key();
        let cache = self.read_cache();
        if let Some(entry) = cache.providers.get(&key)
            && !entry.models.is_empty()
        {
            return entry.models.clone();
        }
        curated_models(provider)
    }

    /// Load models for `provider`, returning fresh cached entries (<24h), else
    /// attempting a live fetch, else falling back to stale cache or curated list.
    pub async fn load(
        &self,
        provider: &CatalogProvider,
        api_key: Option<&str>,
        force_refresh: bool,
    ) -> CatalogLoadResult {
        let key = provider.cache_key();
        let cache = self.read_cache();
        let now = now_unix();

        if !force_refresh
            && let Some(entry) = cache.providers.get(&key)
            && now.saturating_sub(entry.fetched_at_unix) < CACHE_TTL_SECS
            && !entry.models.is_empty()
        {
            return CatalogLoadResult {
                models: entry.models.clone(),
                source: CatalogSource::Cached,
                note: Some("cached catalog".into()),
            };
        }

        match self.fetch_live(provider, api_key).await {
            Ok(models) if !models.is_empty() => {
                let mut updated = cache;
                updated.providers.insert(
                    key,
                    CachedProviderCatalog {
                        fetched_at_unix: now,
                        models: models.clone(),
                    },
                );
                let _ = self.write_cache(&updated);
                CatalogLoadResult {
                    models,
                    source: CatalogSource::Live,
                    note: None,
                }
            }
            Ok(_) | Err(_) => {
                if let Some(entry) = cache.providers.get(&key)
                    && !entry.models.is_empty()
                {
                    return CatalogLoadResult {
                        models: entry.models.clone(),
                        source: CatalogSource::Cached,
                        note: Some("offline · using cached catalog".into()),
                    };
                }
                let fallback = curated_models(provider);
                CatalogLoadResult {
                    models: fallback,
                    source: CatalogSource::CuratedFallback,
                    note: Some("offline/curated fallback · type any provider/model ID".into()),
                }
            }
        }
    }

    async fn fetch_live(
        &self,
        provider: &CatalogProvider,
        api_key: Option<&str>,
    ) -> Result<Vec<CatalogModel>> {
        match provider {
            CatalogProvider::OpenRouter => self.fetch_openrouter().await,
            CatalogProvider::OpenAi => {
                let key = api_key
                    .map(str::trim)
                    .filter(|k| !k.is_empty())
                    .ok_or_else(|| anyhow::anyhow!("OpenAI key not available for live fetch"))?;
                self.fetch_openai(&self.openai_base, key, "openai").await
            }
            CatalogProvider::Anthropic => {
                let key = api_key
                    .map(str::trim)
                    .filter(|k| !k.is_empty())
                    .ok_or_else(|| anyhow::anyhow!("Anthropic key not available for live fetch"))?;
                self.fetch_anthropic(key).await
            }
            CatalogProvider::Custom {
                slug,
                base_url,
                protocol,
            } => {
                ensure!(!base_url.is_empty(), "custom provider base_url missing");
                let prefix = format!("custom-{slug}");
                if protocol == "anthropic" {
                    let url = format!("{}/models", base_url.trim_end_matches('/'));
                    let mut req = self
                        .client
                        .get(&url)
                        .header("anthropic-version", "2023-06-01");
                    if let Some(k) = api_key.map(str::trim).filter(|k| !k.is_empty()) {
                        req = req.header("x-api-key", k);
                    }
                    let body: serde_json::Value =
                        req.send().await?.error_for_status()?.json().await?;
                    Ok(parse_anthropic_models(&body, &prefix))
                } else {
                    let url = format!("{}/models", base_url.trim_end_matches('/'));
                    let mut req = self.client.get(&url);
                    if let Some(k) = api_key.map(str::trim).filter(|k| !k.is_empty()) {
                        req = req.bearer_auth(k);
                    }
                    let body: serde_json::Value =
                        req.send().await?.error_for_status()?.json().await?;
                    Ok(parse_openai_models(&body, &prefix, false))
                }
            }
        }
    }

    async fn fetch_openrouter(&self) -> Result<Vec<CatalogModel>> {
        let url = format!(
            "{}/api/v1/models",
            self.openrouter_base.trim_end_matches('/')
        );
        let body: serde_json::Value = self
            .client
            .get(&url)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let recommended_ids: &[&str] = &[
            "openrouter/anthropic/claude-sonnet-4",
            "openrouter/anthropic/claude-opus-4",
            "openrouter/openai/gpt-4.1",
            "openrouter/openai/gpt-4.1-mini",
            "openrouter/google/gemini-2.5-pro",
        ];
        let mut models = Vec::new();
        if let Some(items) = body.get("data").and_then(serde_json::Value::as_array) {
            for item in items {
                let Some(raw_id) = item.get("id").and_then(serde_json::Value::as_str) else {
                    continue;
                };
                if raw_id.is_empty() || raw_id.chars().any(char::is_whitespace) {
                    continue;
                }
                let id = format!("openrouter/{raw_id}");
                let display_name = item
                    .get("name")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or(raw_id)
                    .to_owned();
                let context_length = item
                    .get("context_length")
                    .and_then(serde_json::Value::as_u64);
                let pricing = item.get("pricing");
                let input_per_million = pricing
                    .and_then(|p| p.get("prompt"))
                    .and_then(parse_per_token_to_million);
                let output_per_million = pricing
                    .and_then(|p| p.get("completion"))
                    .and_then(parse_per_token_to_million);
                let recommended = recommended_ids.contains(&id.as_str());
                models.push(CatalogModel {
                    id,
                    display_name,
                    provider: "openrouter".into(),
                    context_length,
                    input_per_million,
                    output_per_million,
                    recommended,
                });
            }
        }
        models.sort_by(|a, b| {
            b.recommended
                .cmp(&a.recommended)
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(models)
    }

    async fn fetch_openai(
        &self,
        base: &str,
        api_key: &str,
        prefix: &str,
    ) -> Result<Vec<CatalogModel>> {
        let url = format!("{}/v1/models", base.trim_end_matches('/'));
        let body: serde_json::Value = self
            .client
            .get(&url)
            .bearer_auth(api_key)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok(parse_openai_models(&body, prefix, true))
    }

    async fn fetch_anthropic(&self, api_key: &str) -> Result<Vec<CatalogModel>> {
        let url = format!("{}/v1/models", self.anthropic_base.trim_end_matches('/'));
        let body: serde_json::Value = self
            .client
            .get(&url)
            .header("x-api-key", api_key)
            .header("anthropic-version", "2023-06-01")
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok(parse_anthropic_models(&body, "anthropic"))
    }

    fn read_cache(&self) -> CatalogCacheFile {
        std::fs::read_to_string(&self.cache_path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    fn write_cache(&self, cache: &CatalogCacheFile) -> Result<()> {
        if let Some(parent) = self.cache_path.parent() {
            rio_git::private_directory(parent)?;
        }
        let bytes = serde_json::to_vec_pretty(cache)?;
        rio_engine::atomic_write(&self.cache_path, &bytes)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ =
                std::fs::set_permissions(&self.cache_path, std::fs::Permissions::from_mode(0o600));
        }
        Ok(())
    }
}

fn parse_per_token_to_million(v: &serde_json::Value) -> Option<f64> {
    let per_token = match v {
        serde_json::Value::String(s) => s.parse::<f64>().ok()?,
        serde_json::Value::Number(n) => n.as_f64()?,
        _ => return None,
    };
    if !per_token.is_finite() || per_token < 0.0 {
        return None;
    }
    Some((per_token * 1_000_000.0 * 100.0).round() / 100.0)
}

fn parse_openai_models(
    body: &serde_json::Value,
    prefix: &str,
    filter_chat_families: bool,
) -> Vec<CatalogModel> {
    let curated_meta = curated_models(&CatalogProvider::OpenAi);
    let mut models = Vec::new();
    if let Some(items) = body.get("data").and_then(serde_json::Value::as_array) {
        for item in items {
            let Some(raw_id) = item.get("id").and_then(serde_json::Value::as_str) else {
                continue;
            };
            if raw_id.is_empty() || raw_id.chars().any(char::is_whitespace) {
                continue;
            }
            if filter_chat_families {
                let lower = raw_id.to_ascii_lowercase();
                let is_chat = lower.starts_with("gpt-")
                    || lower.starts_with("o1")
                    || lower.starts_with("o3")
                    || lower.starts_with("o4")
                    || lower.starts_with("chatgpt-");
                let is_non_text = lower.contains("realtime")
                    || lower.contains("audio")
                    || lower.contains("transcribe")
                    || lower.contains("tts")
                    || lower.contains("image")
                    || lower.contains("search");
                if !is_chat || is_non_text {
                    continue;
                }
            }
            let id = format!("{prefix}/{raw_id}");
            let known = curated_meta.iter().find(|m| m.id == id);
            models.push(CatalogModel {
                id,
                display_name: known
                    .map(|m| m.display_name.clone())
                    .unwrap_or_else(|| raw_id.to_owned()),
                provider: prefix.to_owned(),
                context_length: known.and_then(|m| m.context_length),
                input_per_million: known.and_then(|m| m.input_per_million),
                output_per_million: known.and_then(|m| m.output_per_million),
                recommended: known.is_some_and(|m| m.recommended),
            });
        }
    }
    models.sort_by(|a, b| {
        b.recommended
            .cmp(&a.recommended)
            .then_with(|| a.id.cmp(&b.id))
    });
    models
}

fn parse_anthropic_models(body: &serde_json::Value, prefix: &str) -> Vec<CatalogModel> {
    let curated_meta = curated_models(&CatalogProvider::Anthropic);
    let mut models = Vec::new();
    if let Some(items) = body.get("data").and_then(serde_json::Value::as_array) {
        for item in items {
            let Some(raw_id) = item.get("id").and_then(serde_json::Value::as_str) else {
                continue;
            };
            if raw_id.is_empty() || raw_id.chars().any(char::is_whitespace) {
                continue;
            }
            let id = format!("{prefix}/{raw_id}");
            let known = curated_meta.iter().find(|m| m.id == id);
            let display_name = item
                .get("display_name")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
                .or_else(|| known.map(|m| m.display_name.clone()))
                .unwrap_or_else(|| raw_id.to_owned());
            models.push(CatalogModel {
                id,
                display_name,
                provider: prefix.to_owned(),
                context_length: known.and_then(|m| m.context_length),
                input_per_million: known.and_then(|m| m.input_per_million),
                output_per_million: known.and_then(|m| m.output_per_million),
                recommended: known.is_some_and(|m| m.recommended),
            });
        }
    }
    models.sort_by(|a, b| {
        b.recommended
            .cmp(&a.recommended)
            .then_with(|| a.id.cmp(&b.id))
    });
    models
}

/// Simple token/subsequence filter for interactive CLI model search (`--no-tui`).
pub fn filter_models<'a>(catalog: &'a [CatalogModel], query: &str) -> Vec<&'a CatalogModel> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return catalog.iter().collect();
    }
    let tokens: Vec<&str> = q.split_whitespace().collect();
    let mut scored: Vec<(i32, &'a CatalogModel)> = catalog
        .iter()
        .filter_map(|m| {
            let id_l = m.id.to_ascii_lowercase();
            let name_l = m.display_name.to_ascii_lowercase();
            if !tokens
                .iter()
                .all(|t| id_l.contains(t) || name_l.contains(t))
            {
                return None;
            }
            let mut score = if m.recommended { 20 } else { 0 };
            if id_l == q {
                score += 100;
            } else if id_l.contains(&q) {
                score += 40;
            }
            Some((score, m))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.id.cmp(&b.1.id)));
    scored.into_iter().map(|(_, m)| m).collect()
}

/// Interactive searchable prompt for non-TUI terminal sessions (`--no-tui`).
///
/// Users can press Enter to keep `default`, type a number to pick from shown
/// models, type a search term (without `/`) to filter the list, or enter an
/// explicit `provider/model` route directly.
pub fn prompt_model_searchable_with<R: io::BufRead, W: Write>(
    label: &str,
    default: &str,
    catalog: &[CatalogModel],
    other_model: Option<&str>,
    reader: &mut R,
    writer: &mut W,
) -> Result<String> {
    let mut query = String::new();
    loop {
        let matches = filter_models(catalog, &query);
        let shown: Vec<&CatalogModel> = matches.into_iter().take(10).collect();
        if !shown.is_empty() {
            if query.is_empty() {
                writeln!(
                    writer,
                    "{label} — available models (type text to search, number to pick, or provider/model):"
                )?;
            } else {
                writeln!(writer, "{label} — matches for \"{query}\":")?;
            }
            for (idx, m) in shown.iter().enumerate() {
                let rec = if m.recommended { " *" } else { "" };
                let ctx = m
                    .context_length
                    .map(|c| format!(" {}k", c / 1000))
                    .unwrap_or_default();
                let price = match (m.input_per_million, m.output_per_million) {
                    (Some(i), Some(o)) => format!(" ${i:.2}/${o:.2}"),
                    _ => String::new(),
                };
                writeln!(writer, "  {:>2}. {}{rec}{ctx}{price}", idx + 1, m.id)?;
            }
        } else if !query.is_empty() {
            writeln!(
                writer,
                "  No catalog matches for \"{query}\". Enter a provider/model ID or press Enter for default."
            )?;
        }
        write!(writer, "{label} [{default}]: ")?;
        writer.flush()?;
        let mut line = String::new();
        let read = reader.read_line(&mut line)?;
        let answer = line.trim();
        if read == 0 || answer.is_empty() {
            return Ok(default.to_owned());
        }
        if let Ok(num) = answer.parse::<usize>()
            && num >= 1
            && num <= shown.len()
        {
            let picked = shown[num - 1].id.clone();
            if other_model == Some(picked.as_str()) {
                writeln!(
                    writer,
                    "  Note: verifier matches reviewer ({picked}); single-voter presets (--preset quick) require an independent verifier."
                )?;
            }
            return Ok(picked);
        }
        if answer.contains('/') {
            ensure!(
                !answer.chars().any(char::is_whitespace),
                "a model route has no spaces"
            );
            if other_model == Some(answer) {
                writeln!(
                    writer,
                    "  Note: verifier matches reviewer ({answer}); single-voter presets (--preset quick) require an independent verifier."
                )?;
            }
            return Ok(answer.to_owned());
        }
        // Treat plain word(s) without `/` as a search filter.
        query = answer.to_owned();
    }
}

pub fn prompt_model_searchable(
    label: &str,
    default: &str,
    catalog: &[CatalogModel],
    other_model: Option<&str>,
) -> Result<String> {
    let stdin = io::stdin();
    let mut lock = stdin.lock();
    let mut stderr = io::stderr();
    prompt_model_searchable_with(label, default, catalog, other_model, &mut lock, &mut stderr)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    async fn spawn_mock_json(response_body: &'static str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            if let Ok((mut stream, _)) = listener.accept().await {
                let mut buf = [0u8; 2048];
                let _ = stream.read(&mut buf).await;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    response_body.len(),
                    response_body
                );
                let _ = stream.write_all(resp.as_bytes()).await;
            }
        });
        format!("http://{addr}")
    }

    #[tokio::test]
    async fn openrouter_live_fetch_normalizes_and_caches_without_secrets() {
        let dir = tempfile::tempdir().unwrap();
        let body = r#"{"data":[{"id":"anthropic/claude-sonnet-4","name":"Claude Sonnet 4","context_length":200000,"pricing":{"prompt":"0.000003","completion":"0.000015"}},{"id":"openai/gpt-4.1","name":"GPT-4.1","context_length":1047576,"pricing":{"prompt":"0.000002","completion":"0.000008"}}]}"#;
        let base = spawn_mock_json(body).await;
        let svc = ModelCatalogService::with_bases(
            dir.path(),
            &base,
            "http://127.0.0.1:1",
            "http://127.0.0.1:1",
        );

        let live = svc.load(&CatalogProvider::OpenRouter, None, false).await;
        assert_eq!(live.source, CatalogSource::Live);
        assert_eq!(live.models.len(), 2);
        assert!(
            live.models
                .iter()
                .any(|m| m.id == "openrouter/anthropic/claude-sonnet-4"
                    && m.input_per_million == Some(3.0))
        );

        // Second load hits cache without touching network.
        let cached = svc.load(&CatalogProvider::OpenRouter, None, false).await;
        assert_eq!(cached.source, CatalogSource::Cached);
        assert_eq!(cached.models.len(), 2);

        let cache_raw = std::fs::read_to_string(dir.path().join("cache").join(CACHE_FILE)).unwrap();
        assert!(!cache_raw.contains("Bearer"));
        assert!(!cache_raw.contains("sk-"));
    }

    #[tokio::test]
    async fn openai_and_anthropic_cache_never_stores_api_key() {
        let dir = tempfile::tempdir().unwrap();
        let openai_body = r#"{"data":[{"id":"gpt-4.1"},{"id":"gpt-4o-realtime-preview"}]}"#;
        let anthropic_body =
            r#"{"data":[{"id":"claude-sonnet-4-20250514","display_name":"Claude Sonnet 4"}]}"#;
        let openai_base = spawn_mock_json(openai_body).await;
        let anthropic_base = spawn_mock_json(anthropic_body).await;
        let svc = ModelCatalogService::with_bases(
            dir.path(),
            "http://127.0.0.1:1",
            &openai_base,
            &anthropic_base,
        );

        let oa = svc
            .load(
                &CatalogProvider::OpenAi,
                Some("sk-secret-openai-token"),
                false,
            )
            .await;
        assert_eq!(oa.source, CatalogSource::Live);
        assert_eq!(oa.models.len(), 1);
        assert_eq!(oa.models[0].id, "openai/gpt-4.1");

        let an = svc
            .load(
                &CatalogProvider::Anthropic,
                Some("sk-ant-secret-token"),
                false,
            )
            .await;
        assert_eq!(an.source, CatalogSource::Live);
        assert_eq!(an.models[0].id, "anthropic/claude-sonnet-4-20250514");

        let cache_raw = std::fs::read_to_string(dir.path().join("cache").join(CACHE_FILE)).unwrap();
        assert!(!cache_raw.contains("sk-secret-openai-token"));
        assert!(!cache_raw.contains("sk-ant-secret-token"));
    }

    #[tokio::test]
    async fn offline_or_failed_fetch_returns_curated_fallback() {
        let dir = tempfile::tempdir().unwrap();
        let svc = ModelCatalogService::with_bases(
            dir.path(),
            "http://127.0.0.1:1",
            "http://127.0.0.1:1",
            "http://127.0.0.1:1",
        );
        let res = svc.load(&CatalogProvider::OpenRouter, None, true).await;
        assert_eq!(res.source, CatalogSource::CuratedFallback);
        assert!(!res.models.is_empty());
        assert!(res.note.as_deref().unwrap_or("").contains("fallback"));
    }

    #[test]
    fn searchable_cli_prompt_filters_and_selects_by_number() {
        let catalog = curated_models(&CatalogProvider::OpenRouter);
        let input = b"gemini\n1\n";
        let mut reader = io::Cursor::new(&input[..]);
        let mut out = Vec::new();
        let picked = prompt_model_searchable_with(
            "Reviewer model",
            "openrouter/anthropic/claude-sonnet-4",
            &catalog,
            None,
            &mut reader,
            &mut out,
        )
        .unwrap();
        assert_eq!(picked, "openrouter/google/gemini-2.5-pro");
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("matches for \"gemini\""));
    }
}
