//! 价目查找：精确匹配（model+provider，再 model 且 provider 为空），然后对本机记录做
//! 确定性归一（去掉厂商前缀与末尾日期，版本 token `4-5` → `4.5`），可选签名模糊匹配
//! （仅 Cursor 账号用量）。

use std::collections::{BTreeSet, HashMap};

use crate::alias::{resolve_alias, AliasResolution};
use crate::{PriceEntry, PriceOrigin, PriceTable};

/// 按小写模型名索引的价目表，供批量预解多个模型（如 SQL `install_prices`）复用，
/// 语义与 [`find_price`] 逐条一致，避免在 SQL 层复制归一或匹配规则。
pub struct PriceIndex<'a> {
    table: &'a PriceTable,
    by_model: HashMap<String, Vec<&'a PriceEntry>>,
}

impl<'a> PriceIndex<'a> {
    pub fn new(prices: &'a PriceTable) -> Self {
        let mut by_model: HashMap<String, Vec<&'a PriceEntry>> =
            HashMap::with_capacity(prices.prices.len());
        for entry in &prices.prices {
            by_model
                .entry(entry.model.to_ascii_lowercase())
                .or_default()
                .push(entry);
        }
        Self {
            table: prices,
            by_model,
        }
    }

    /// 预解某个模型对应的兜底条目（`provider = None`）以及所有可能命中的 `(provider_lower, entry)`。
    ///
    /// 对任意 `(model, provider)`：
    /// - 若 `lower(provider)` 在返回的 exact 列表里，取对应条目；
    /// - 否则取兜底条目。
    ///
    /// 结果与 [`find_price`] 逐条等价。
    pub fn resolve_model_rows(
        &self,
        model: &str,
    ) -> (Option<&'a PriceEntry>, Vec<(String, &'a PriceEntry)>) {
        let keys: Vec<String> = model_lookup_keys(model)
            .into_iter()
            .map(|key| key.to_ascii_lowercase())
            .collect();
        let fallback = self.find_with_keys(&keys, None);

        let mut providers = BTreeSet::new();
        for key in &keys {
            if let Some(entries) = self.by_model.get(key) {
                for entry in entries {
                    if let Some(provider) = entry.provider.as_deref() {
                        providers.insert(provider.to_ascii_lowercase());
                    }
                }
            }
        }

        let mut exact = Vec::with_capacity(providers.len());
        for provider in providers {
            if let Some(entry) = self.find_with_keys(&keys, Some(provider.as_str())) {
                exact.push((provider, entry));
            }
        }
        (fallback, exact)
    }

    fn find_with_keys(&self, keys: &[String], provider: Option<&str>) -> Option<&'a PriceEntry> {
        for key in keys {
            match self.lookup_key(key, provider) {
                Lookup::Hit { rates, .. } => return Some(rates),
                // 这一跳已经命中别名但展不开。不能再试更短的键，否则会套上别的价。
                Lookup::Unresolved => return None,
                Lookup::Miss => continue,
            }
        }
        None
    }

    /// 按 `(model, provider)` 查找生效价目条目（不开签名模糊匹配，语义与 [`find_price`] 一致）。
    pub fn lookup(&self, model: &str, provider: &str) -> Option<&'a PriceEntry> {
        match self.resolve_price_hit(model, provider) {
            Lookup::Hit { rates, .. } => Some(rates),
            Lookup::Unresolved | Lookup::Miss => None,
        }
    }

    fn resolve_price_hit(&self, model: &str, provider: &str) -> Lookup<'a> {
        let provider = (!provider.is_empty()).then_some(provider);
        for key in model_lookup_keys(model) {
            let key_lower = key.to_ascii_lowercase();
            match self.lookup_key(&key_lower, provider) {
                Lookup::Miss => continue,
                other => return other,
            }
        }
        Lookup::Miss
    }

    fn lookup_key(&self, key_lower: &str, provider: Option<&str>) -> Lookup<'a> {
        let Some(entries) = self.by_model.get(key_lower) else {
            return Lookup::Miss;
        };
        if let Some(provider) = provider {
            if let Some(found) = entries.iter().copied().find(|entry| {
                entry
                    .provider
                    .as_deref()
                    .is_some_and(|prov| provider_matches(prov, provider))
            }) {
                return hit_or_unresolved(found, self.table, true);
            }
        }
        match entries
            .iter()
            .copied()
            .find(|entry| entry.provider.is_none())
        {
            Some(found) => hit_or_unresolved(found, self.table, false),
            None => Lookup::Miss,
        }
    }
}

/// 批量计价时的价目查找缓存。
///
/// 底层惰性建立按小写模型名索引的 [`PriceIndex`]（O(1) 哈希查找替代线性扫描）与
/// 按模型族分桶的签名索引，配合借用键结果缓存，把单次查找从 O(价表长度) 压到 O(1)。
pub struct PriceCache<'p, 'r> {
    prices: &'p PriceTable,
    index: Option<PriceIndex<'p>>,
    signatures_by_family: Option<HashMap<String, Vec<(ModelSignature, &'p PriceEntry)>>>,
    /// `allow_signature` 会改变查找结果，必须进键，否则宽松与严格两条路径会互相污染。
    entries: HashMap<(&'r str, &'r str, bool), Option<PriceHit<'p>>>,
}

impl<'p, 'r> PriceCache<'p, 'r> {
    pub fn new(prices: &'p PriceTable) -> Self {
        Self {
            prices,
            index: None,
            signatures_by_family: None,
            entries: HashMap::new(),
        }
    }

    pub fn resolve(
        &mut self,
        model: &'r str,
        provider: &'r str,
        allow_signature_match: bool,
    ) -> Option<&'p PriceEntry> {
        self.resolve_hit(model, provider, allow_signature_match)
            .map(|hit| hit.rates)
    }

    pub(crate) fn resolve_hit(
        &mut self,
        model: &'r str,
        provider: &'r str,
        allow_signature_match: bool,
    ) -> Option<PriceHit<'p>> {
        if let Some(&hit) = self.entries.get(&(model, provider, allow_signature_match)) {
            return hit;
        }
        let prices = self.prices;
        let index = self.index.get_or_insert_with(|| PriceIndex::new(prices));
        let hit = match index.resolve_price_hit(model, provider) {
            Lookup::Hit { rates, exact } => Some(PriceHit { rates, exact }),
            Lookup::Unresolved => None,
            Lookup::Miss if !allow_signature_match => None,
            Lookup::Miss => {
                let by_family = self
                    .signatures_by_family
                    .get_or_insert_with(|| build_signature_index(prices));
                find_price_by_signature_indexed(model, by_family).and_then(|entry| {
                    match resolve_alias(entry, prices) {
                        AliasResolution::Rates(rates) => Some(PriceHit {
                            rates,
                            exact: false,
                        }),
                        AliasResolution::Unpriced => None,
                    }
                })
            }
        };
        self.entries
            .insert((model, provider, allow_signature_match), hit);
        hit
    }
}

fn build_signature_index<'a>(
    prices: &'a PriceTable,
) -> HashMap<String, Vec<(ModelSignature, &'a PriceEntry)>> {
    let mut map: HashMap<String, Vec<(ModelSignature, &'a PriceEntry)>> = HashMap::new();
    for entry in &prices.prices {
        if entry.provider.is_some() || entry.alias_of.is_some() {
            continue;
        }
        if let Some(sig) = model_signature(&entry.model) {
            map.entry(sig.family.clone())
                .or_default()
                .push((sig, entry));
        }
    }
    map
}

fn find_price_by_signature_indexed<'a>(
    model: &str,
    by_family: &HashMap<String, Vec<(ModelSignature, &'a PriceEntry)>>,
) -> Option<&'a PriceEntry> {
    let want = model_signature(model)?;
    let candidates = by_family.get(&want.family)?;
    let mut best: Option<(MatchScore, &'a PriceEntry)> = None;
    for (got, entry) in candidates {
        if !signatures_compatible(&want, got) {
            continue;
        }
        let score = match_score(&want, got, entry);
        if best.as_ref().is_none_or(|(current, _)| score > *current) {
            best = Some((score, *entry));
        }
    }
    best.map(|(_, entry)| entry)
}

/// 命中的价目。`exact` 看的是别名行自己的 provider，不是目标行。
#[derive(Clone, Copy)]
pub(crate) struct PriceHit<'a> {
    pub rates: &'a PriceEntry,
    pub exact: bool,
}

enum Lookup<'a> {
    Hit {
        rates: &'a PriceEntry,
        exact: bool,
    },
    /// 命中了别名，但目标缺失、成环或超过 8 跳。不要再改走签名匹配。
    Unresolved,
    Miss,
}

fn hit_or_unresolved<'a>(
    matched: &'a PriceEntry,
    prices: &'a PriceTable,
    exact: bool,
) -> Lookup<'a> {
    match resolve_alias(matched, prices) {
        AliasResolution::Rates(rates) => Lookup::Hit { rates, exact },
        AliasResolution::Unpriced => Lookup::Unresolved,
    }
}

/// 查出该模型适用的价目条目；与 `derive_priced` 的取价顺序一致。
pub fn resolve_entry<'p>(
    model: &str,
    provider: &str,
    prices: &'p PriceTable,
    allow_signature_match: bool,
) -> Option<&'p PriceEntry> {
    resolve_price_hit(model, provider, prices, allow_signature_match).map(|hit| hit.rates)
}

pub(crate) fn resolve_price_hit<'p>(
    model: &str,
    provider: &str,
    prices: &'p PriceTable,
    allow_signature_match: bool,
) -> Option<PriceHit<'p>> {
    match lookup_across_keys(model, provider, prices) {
        Lookup::Hit { rates, exact } => return Some(PriceHit { rates, exact }),
        Lookup::Unresolved => return None,
        Lookup::Miss => {}
    }
    if !allow_signature_match {
        return None;
    }
    let entry = find_price_by_signature(model, prices)?;
    match resolve_alias(entry, prices) {
        AliasResolution::Rates(rates) => Some(PriceHit {
            rates,
            exact: false,
        }),
        AliasResolution::Unpriced => None,
    }
}

fn lookup_across_keys<'a>(model: &str, provider: &str, prices: &'a PriceTable) -> Lookup<'a> {
    for key in model_lookup_keys(model) {
        match lookup_one_key(&key, provider, prices) {
            Lookup::Miss => continue,
            other => return other,
        }
    }
    Lookup::Miss
}

/// 一次 [`find_price`] 按优先级尝试的确定性模型查找键：原名、去厂商前后缀、去末尾日期、版本收点分。
pub fn model_lookup_keys(model: &str) -> Vec<String> {
    let mut keys = Vec::with_capacity(4);
    keys.push(model.to_string());
    let stripped = strip_vendor_affixes(model);
    if stripped != model {
        keys.push(stripped.clone());
    }
    let canonical = strip_trailing_date_suffix(&stripped);
    if canonical != model && canonical != stripped {
        keys.push(canonical.clone());
    }
    let versioned = normalize_version_hyphens(&canonical);
    if versioned != model && versioned != stripped && versioned != canonical {
        keys.push(versioned);
    }
    keys
}

pub fn find_price<'a>(
    model: &str,
    provider: &str,
    prices: &'a PriceTable,
) -> Option<&'a PriceEntry> {
    resolve_price_hit(model, provider, prices, false).map(|hit| hit.rates)
}

fn lookup_one_key<'a>(model: &str, provider: &str, prices: &'a PriceTable) -> Lookup<'a> {
    if let Some(matched) = prices.prices.iter().find(|entry| {
        model_matches(&entry.model, model)
            && entry
                .provider
                .as_deref()
                .is_some_and(|prov| provider_matches(prov, provider))
    }) {
        return hit_or_unresolved(matched, prices, true);
    }
    if let Some(matched) = prices
        .prices
        .iter()
        .find(|entry| model_matches(&entry.model, model) && entry.provider.is_none())
    {
        return hit_or_unresolved(matched, prices, false);
    }
    Lookup::Miss
}

/// 精确匹配优先；大小写不一致（如来源上报 `"GPT-4o"`、用户价目表填 `"gpt-4o"`）时仍按同一模型兜底。
fn model_matches(entry_model: &str, record_model: &str) -> bool {
    entry_model == record_model || entry_model.eq_ignore_ascii_case(record_model)
}

fn provider_matches(entry_provider: &str, record_provider: &str) -> bool {
    entry_provider == record_provider || entry_provider.eq_ignore_ascii_case(record_provider)
}

/// Cursor 仪表盘模型名常与 LiteLLM 键不一致（`claude-4.6-sonnet` ↔ `claude-sonnet-4-6`，
/// 或带 `-thinking` / `-high` 后缀）。在精确匹配失败后，用家族 + 版本 + 档位签名对齐。
/// `fast` 是独立模型名，不是噪音后缀。
pub fn find_price_by_signature<'a>(model: &str, prices: &'a PriceTable) -> Option<&'a PriceEntry> {
    let want = model_signature(model)?;
    let mut best: Option<(MatchScore, &'a PriceEntry)> = None;
    for entry in &prices.prices {
        if entry.provider.is_some() || entry.alias_of.is_some() {
            continue;
        }
        let Some(got) = model_signature(&entry.model) else {
            continue;
        };
        if !signatures_compatible(&want, &got) {
            continue;
        }
        let score = match_score(&want, &got, entry);
        if best.as_ref().is_none_or(|(current, _)| score > *current) {
            best = Some((score, entry));
        }
    }
    best.map(|(_, entry)| entry)
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ModelSignature {
    family: String,
    version: String,
    flavor: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct MatchScore {
    flavor_equal: bool,
    user_origin: bool,
    canonical: bool,
    name_shortness: i32,
}

fn signatures_compatible(want: &ModelSignature, got: &ModelSignature) -> bool {
    want.family == got.family
        && want.version == got.version
        && !want.family.is_empty()
        && !want.version.is_empty()
        && got.flavor.iter().all(|token| want.flavor.contains(token))
        && has_fast(&want.flavor) == has_fast(&got.flavor)
}

fn has_fast(flavor: &[String]) -> bool {
    flavor.iter().any(|token| token == "fast")
}

fn match_score(want: &ModelSignature, got: &ModelSignature, entry: &PriceEntry) -> MatchScore {
    MatchScore {
        flavor_equal: want.flavor == got.flavor,
        user_origin: matches!(entry.origin, PriceOrigin::User),
        canonical: is_canonical_price_name(&entry.model),
        name_shortness: -(entry.model.len() as i32),
    }
}

fn is_canonical_price_name(model: &str) -> bool {
    !model.contains('/')
        && !model.contains('@')
        && !model.contains(':')
        && !has_date_token(model)
        && !model.contains("anthropic")
        && !model.contains("databricks")
}

fn has_date_token(model: &str) -> bool {
    model
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|token| {
            token.len() == 8
                && token.chars().all(|c| c.is_ascii_digit())
                && (token.starts_with("19") || token.starts_with("20"))
        })
}

fn model_signature(model: &str) -> Option<ModelSignature> {
    let tokens = signature_tokens(model);
    if tokens.is_empty() {
        return None;
    }
    let family = tokens
        .iter()
        .find(|token| is_family_token(token))
        .cloned()
        .or_else(|| tokens.first().cloned())?;
    let version = tokens
        .iter()
        .find(|token| is_version_token(token) && token.as_str() != family)
        .cloned()
        .unwrap_or_default();
    if family.is_empty() || version.is_empty() {
        return None;
    }
    let mut flavor: Vec<String> = tokens
        .into_iter()
        .filter(|token| token != &family && token != &version && !is_noise_token(token))
        .collect();
    flavor.sort();
    flavor.dedup();
    Some(ModelSignature {
        family,
        version,
        flavor,
    })
}

fn signature_tokens(model: &str) -> Vec<String> {
    let normalized = normalize_model_separators(model);
    let stripped = strip_date_suffixes(&normalized);
    let raw: Vec<String> = stripped
        .split('-')
        .filter(|token| !token.is_empty() && !is_noise_token(token))
        .map(ToOwned::to_owned)
        .collect();
    let without_affix = strip_known_affixes(raw);
    merge_version_tokens(without_affix)
}

fn normalize_model_separators(model: &str) -> String {
    let chars: Vec<char> = model.chars().collect();
    let mut out = String::with_capacity(chars.len());
    for (index, ch) in chars.iter().copied().enumerate() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            continue;
        }
        let keep_dot = ch == '.'
            && index > 0
            && chars[index - 1].is_ascii_digit()
            && index + 1 < chars.len()
            && chars[index + 1].is_ascii_digit();
        if keep_dot {
            out.push('.');
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

fn strip_date_suffixes(model: &str) -> String {
    let mut tokens: Vec<&str> = model.split('-').filter(|token| !token.is_empty()).collect();
    tokens.retain(|token| !is_date_like(token));
    tokens.join("-")
}

fn is_date_like(token: &str) -> bool {
    if token.starts_with('v') && token.len() > 1 && token[1..].chars().all(|c| c.is_ascii_digit()) {
        return true;
    }
    let digits = token.chars().all(|c| c.is_ascii_digit());
    if !digits {
        return false;
    }
    matches!(token.len(), 8) && (token.starts_with("19") || token.starts_with("20"))
        || matches!(token.len(), 4) && (token.starts_with("19") || token.starts_with("20"))
}

const VENDOR_PREFIXES: &[&str] = &[
    "anthropic",
    "openai",
    "google",
    "bedrock",
    "vertex",
    "vertexai",
    "databricks",
    "azure",
    "aws",
    "together",
    "fireworks",
    "groq",
    "openrouter",
    "apac",
    "eu",
    "us",
    "au",
    "jp",
    "global",
    "gov",
];

/// 确定性归一：去掉代理/厂商前缀（`anthropic/`、`openrouter/`）和 `@vendor` 后缀。
/// 不重排家族/版本，避免把不同价位的模型配到一起。
fn strip_vendor_affixes(model: &str) -> String {
    let trimmed = model.trim();
    let without_at = trimmed
        .split_once('@')
        .map(|(head, _)| head)
        .unwrap_or(trimmed);
    let mut parts: Vec<&str> = without_at
        .split('/')
        .filter(|part| !part.is_empty())
        .collect();
    while parts.len() > 1 && VENDOR_PREFIXES.contains(&parts[0].to_ascii_lowercase().as_str()) {
        parts.remove(0);
    }
    let joined = parts.join("/");
    let mut tokens: Vec<String> = joined
        .split('-')
        .filter(|token| !token.is_empty())
        .map(ToOwned::to_owned)
        .collect();
    while tokens.len() > 1 && VENDOR_PREFIXES.contains(&tokens[0].to_ascii_lowercase().as_str()) {
        tokens.remove(0);
    }
    tokens.join("-")
}

/// 把相邻的短数字版本 token 收成点分形式：`claude-4-5-sonnet` → `claude-4.5-sonnet`。
/// 只改查找键，不改消耗记录里的模型名。`gpt-4-turbo` 不会被收成 `gpt.4.turbo`。
fn normalize_version_hyphens(model: &str) -> String {
    let tokens: Vec<String> = model
        .split('-')
        .filter(|token| !token.is_empty())
        .map(ToOwned::to_owned)
        .collect();
    merge_version_tokens(tokens).join("-")
}

/// 只剥末尾的 8 位日期（`claude-sonnet-4-6-20250929`）。不剥 `gpt-4o-2024-08-06` 里的 4 位年份。
fn strip_trailing_date_suffix(model: &str) -> String {
    let Some((head, last)) = model.rsplit_once('-') else {
        return model.to_string();
    };
    if is_yyyymmdd(last) {
        head.to_string()
    } else {
        model.to_string()
    }
}

fn is_yyyymmdd(token: &str) -> bool {
    token.len() == 8
        && token.chars().all(|c| c.is_ascii_digit())
        && (token.starts_with("19") || token.starts_with("20"))
}

fn strip_known_affixes(mut tokens: Vec<String>) -> Vec<String> {
    while tokens
        .first()
        .is_some_and(|token| VENDOR_PREFIXES.contains(&token.as_str()))
    {
        tokens.remove(0);
    }
    tokens
}

fn merge_version_tokens(tokens: Vec<String>) -> Vec<String> {
    let mut merged = Vec::with_capacity(tokens.len());
    let mut index = 0;
    while index < tokens.len() {
        let current = &tokens[index];
        if is_plain_version_part(current)
            && index + 1 < tokens.len()
            && is_plain_version_part(&tokens[index + 1])
            && tokens[index + 1].len() == 1
        {
            merged.push(format!("{current}.{}", tokens[index + 1]));
            index += 2;
            continue;
        }
        merged.push(current.clone());
        index += 1;
    }
    merged
}

fn is_plain_version_part(token: &str) -> bool {
    !token.is_empty() && token.len() <= 2 && token.chars().all(|c| c.is_ascii_digit())
}

fn is_family_token(token: &str) -> bool {
    const FAMILIES: &[&str] = &[
        "claude",
        "gpt",
        "gemini",
        "gemma",
        "grok",
        "kimi",
        "deepseek",
        "qwen",
        "llama",
        "mistral",
        "codestral",
        "composer",
        "glm",
        "command",
        "sonar",
        "dbrx",
    ];
    FAMILIES.contains(&token)
        || (token.len() == 2 && token.starts_with('o') && token.as_bytes()[1].is_ascii_digit())
}

fn is_version_token(token: &str) -> bool {
    if token.is_empty() {
        return false;
    }
    token.chars().all(|c| c.is_ascii_digit() || c == '.')
        && token.chars().any(|c| c.is_ascii_digit())
        && !token.starts_with('.')
        && !token.ends_with('.')
}

fn is_noise_token(token: &str) -> bool {
    const NOISE: &[&str] = &[
        "thinking",
        "high",
        "low",
        "medium",
        "preview",
        "latest",
        "default",
        "turbo",
        "instruct",
        "chat",
        "experimental",
        "1m",
        "200k",
        "hf",
    ];
    NOISE.contains(&token) || is_date_like(token)
}
