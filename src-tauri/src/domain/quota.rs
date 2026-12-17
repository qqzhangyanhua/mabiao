use serde::{Deserialize, Serialize};

use super::brand::Brand;

/// 用户配置的预算（美元）。存储和比较始终是美元；展示币种只影响界面。
/// 旧文件只有 `monthly_usd`，其余字段缺省。
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct BudgetConfig {
    pub monthly_usd: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub daily_usd: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weekly_usd: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sub_budgets: Vec<SubBudget>,
    /// 空表示 50 / 80 / 100。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alert_percents: Vec<u32>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub warn_month_end_overrun: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_symbol: Option<String>,
    /// 大于 0 时，界面把美元乘上它。不参与阈值比较。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_fx: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BudgetScope {
    Source,
    Project,
}

/// 某一来源或某一个项目自己的上限。没填的周期不参与那一档。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SubBudget {
    pub scope: BudgetScope,
    pub key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub daily_usd: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weekly_usd: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub monthly_usd: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OfficialQuotaProvider {
    Claude,
    Codex,
    Cursor,
    Grok,
    Droid,
    Antigravity,
    OpenCode,
    Copilot,
    Devin,
}

impl OfficialQuotaProvider {
    pub const ALL: [Self; 9] = [
        Self::Claude,
        Self::Codex,
        Self::Cursor,
        Self::Grok,
        Self::Droid,
        Self::Antigravity,
        Self::OpenCode,
        Self::Copilot,
        Self::Devin,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Cursor => "cursor",
            Self::Grok => "grok",
            Self::Droid => "droid",
            Self::Antigravity => "antigravity",
            Self::OpenCode => "opencode",
            Self::Copilot => "copilot",
            Self::Devin => "devin",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Claude => "Claude",
            Self::Codex => "Codex",
            Self::Cursor => "Cursor",
            Self::Grok => "Grok",
            Self::Droid => "Droid",
            Self::Antigravity => "Antigravity",
            Self::OpenCode => "OpenCode",
            Self::Copilot => "Copilot",
            Self::Devin => "Devin",
        }
    }

    /// 这个额度提供方所属的品牌。droid 属于 factory，antigravity 属于 agy，devin 没有品牌。
    pub fn brand(self) -> Option<Brand> {
        match self {
            Self::Claude => Some(Brand::Claude),
            Self::Codex => Some(Brand::Codex),
            Self::Cursor => Some(Brand::Cursor),
            Self::Grok => Some(Brand::Grok),
            Self::Droid => Some(Brand::Factory),
            Self::Antigravity => Some(Brand::Agy),
            Self::OpenCode => Some(Brand::Opencode),
            Self::Copilot => Some(Brand::Copilot),
            Self::Devin => None,
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "claude" => Some(Self::Claude),
            "codex" => Some(Self::Codex),
            "cursor" => Some(Self::Cursor),
            "grok" => Some(Self::Grok),
            "droid" => Some(Self::Droid),
            "antigravity" => Some(Self::Antigravity),
            "opencode" => Some(Self::OpenCode),
            "copilot" => Some(Self::Copilot),
            "devin" => Some(Self::Devin),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OfficialQuotaFreshness {
    Official,
    Stale,
    Unavailable,
}

/// 按连续两次官方快照估计何时打满。不是官方给出的时间。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuotaExhaustKind {
    /// 按当前速度会在 `at` 打满。
    Hits,
    /// 有速率，但打满时刻晚于本窗重置。
    WillNotHit,
    /// 快照已经 ≥ 100%。
    Exhausted,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuotaExhaustDto {
    pub kind: QuotaExhaustKind,
    /// 预计打满时刻（RFC3339）。`hits` 才有。
    pub at: Option<String>,
}

/// 固定窗口本机整窗估值的周期归属：本窗现算，或刚重置新窗口满足条件前沿用的上期有效估值。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuotaLocalEstimatePeriod {
    Current,
    Previous,
}

/// 官方额度固定周期窗口的本机整窗吞吐与等效 API 标价派生估值（仅作参考，不写回消耗记录）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuotaLocalEstimateDto {
    pub period: QuotaLocalEstimatePeriod,
    /// 按当前窗口本机同品牌消耗 ÷ (used_percent / 100) 推算的整窗吞吐（tokens）。
    pub estimated_window_tokens: u64,
    /// 按当前窗口本机同品牌已定价消耗 ÷ (used_percent / 100) 推算的等效 API 标价（美元）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estimated_api_usd: Option<f64>,
    /// 窗口内存在未定价记录，等效 API 标价仅覆盖已定价部分。
    #[serde(default, skip_serializing_if = "is_false")]
    pub partial_pricing: bool,
    /// 估值对应的固定窗口起止时刻（RFC3339 UTC）。
    pub window_start: String,
    pub window_end: String,
    /// 推算该估值时的本机同品牌消耗与官方已用百分比。
    pub local_tokens: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_api_usd: Option<f64>,
    pub used_percent: f64,
}

/// 「官方额度」里的一条窗口。
///
/// 约定：所有构造点以 `..Default::default()` 收尾，这样 #81 新增金额口径字段时
/// 改动收敛到这里，不必同时改散在各 provider 解析器里的二十多处字面量。
///
/// `non_exhaustive` 只是让 clippy 的 `needless_update` 接受「字段已列全仍带
/// `..Default::default()`」这种写法，并对外声明本结构体会长字段。它**不**强制
/// 上面那条约定——构造点全在本 crate 内，crate 内该属性无效力，约定靠 review 守。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct OfficialQuotaWindow {
    pub kind: String,
    pub label: String,
    pub used_percent: Option<f64>,
    pub resets_at: Option<String>,
    /// 已知固定窗口的长度（秒）。缺字段的旧缓存按窗口种类补；没有重置时间则留空。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_seconds: Option<u64>,
    /// 金额口径。充值制的自定义提供商给的是钱不是百分比，两种口径要能并存：
    /// 拿得到上限就同时有百分比和金额，拿不到上限就只有金额。
    ///
    /// 三个字段全是 `Option`，serde 对缺失的 `Option` 按 `None` 处理，
    /// 因此 sqlite 里旧格式的窗口 JSON 不需要迁移（有测试盯着这条）。
    #[serde(default)]
    pub used_amount: Option<f64>,
    #[serde(default)]
    pub limit_amount: Option<f64>,
    /// ISO 4217 代码，例如 `USD`。取不到时留空，界面只显示数字。
    #[serde(default)]
    pub currency: Option<String>,
    /// 纯余额口径的剩余金额。不拿它冒充已用，否则进度条会画反。
    /// 缺字段的旧窗口 JSON 仍能解析；没有剩余时不写回。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remaining_amount: Option<f64>,
    /// 自定义提供商的低余额阈值。只在读出行之后盖到内存窗口上，不写入 sqlite。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub low_balance_threshold: Option<f64>,
    /// 按最近两次官方快照估计的撞线。读 DTO 时现算，不作为官方快照的一部分写入。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exhaust: Option<QuotaExhaustDto>,
    /// 基于本机同品牌消耗反推的固定窗口整窗吞吐与等效 API 标价参考。
    /// 独立派生字段，不写回消耗记录，不进本机 KPI、报告或托盘；旧缓存缺字段时为 `None`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_estimate: Option<QuotaLocalEstimateDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OfficialQuotaRow {
    pub provider: String,
    pub application: String,
    pub windows: Vec<OfficialQuotaWindow>,
    pub freshness: OfficialQuotaFreshness,
    pub captured_at: Option<String>,
    pub error: Option<String>,
    /// 待办提示，不是取数失败。恢复备份后缺密钥走这里。
    #[serde(default)]
    pub todo: Option<String>,
    /// 账号套餐展示名。Cursor / Grok 能拿到；其余账号和自定义提供商留空。
    #[serde(default)]
    pub plan: Option<String>,
    /// 额度账号归属的内置提供方 slug。内置单行和自定义提供商留空。
    /// 缺字段的旧 JSON 仍能解析；默认空值不写回，避免零配置输出多出键。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_provider: Option<String>,
    /// 额度账号的展示标签。没有时标题仍是提供方显示名。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_label: Option<String>,
    /// 这条行是当前本机正在使用的登录态。缺省为 false，不写进 JSON。
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_active_local: bool,
    /// 该额度账号是否绑定了隔离配置目录（供概览页展示 IDE 隔离启动入口）。缺省为 false，不写进 JSON。
    #[serde(default, skip_serializing_if = "is_false")]
    pub has_profile_dir: bool,
    /// 最近一次切换到该账号的时刻（RFC3339）。缺省为空，不写进 JSON。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_switched_at: Option<String>,
    /// Antigravity / Google One AI 可用积分余额。缺省为空，不写进 JSON。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub available_credits: Option<f64>,
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// 进度条数字口径。缺字段的旧 `official_quota.json` 按已用百分比。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum OfficialQuotaDisplayMode {
    #[default]
    Used,
    Remaining,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OfficialQuotaConfig {
    #[serde(default = "default_alerts_enabled")]
    pub alerts_enabled: bool,
    /// `used` 显示已用百分比；`remaining` 显示剩余。缺字段视为已用。
    #[serde(default)]
    pub display_mode: OfficialQuotaDisplayMode,
    /// 主窗口「配置显示」里关掉的账号（provider id）。托盘额度区块复用这份配置，
    /// 一处关掉两边都不再展示；不影响告警和本机采集。
    #[serde(default)]
    pub hidden_providers: Vec<String>,
    /// 百分比告警档位。缺省 / 非法时回落到 80、100，旧配置文件不用迁移。
    #[serde(default = "default_alert_thresholds")]
    pub alert_thresholds: Vec<u32>,
    /// 重置前多少小时内、且已用低于 `reset_reminder_max_used_percent` 时提醒一次。
    /// `0` 表示关掉这条提醒。默认 12 小时。
    #[serde(default = "default_reset_reminder_hours")]
    pub reset_reminder_hours: u32,
    /// 「还剩很多」：已用百分比低于此值才提醒。默认 50。
    #[serde(default = "default_reset_reminder_max_used_percent")]
    pub reset_reminder_max_used_percent: u32,
}

/// 官方额度配置的局部更新。`None` 表示保留配置文件里当前的值。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfficialQuotaConfigPatch {
    #[serde(default)]
    pub alerts_enabled: Option<bool>,
    #[serde(default)]
    pub hidden_providers: Option<Vec<String>>,
    #[serde(default)]
    pub alert_thresholds: Option<Vec<u32>>,
    #[serde(default)]
    pub reset_reminder_hours: Option<u32>,
    #[serde(default)]
    pub reset_reminder_max_used_percent: Option<u32>,
    /// `None` 表示不改当前显示口径。
    #[serde(default)]
    pub display_mode: Option<OfficialQuotaDisplayMode>,
}

fn default_alerts_enabled() -> bool {
    true
}

pub fn default_alert_thresholds() -> Vec<u32> {
    vec![80, 100]
}

fn default_reset_reminder_hours() -> u32 {
    12
}

fn default_reset_reminder_max_used_percent() -> u32 {
    50
}

impl Default for OfficialQuotaConfig {
    fn default() -> Self {
        Self {
            alerts_enabled: true,
            hidden_providers: Vec::new(),
            alert_thresholds: default_alert_thresholds(),
            reset_reminder_hours: default_reset_reminder_hours(),
            reset_reminder_max_used_percent: default_reset_reminder_max_used_percent(),
            display_mode: OfficialQuotaDisplayMode::Used,
        }
    }
}

/// 告警档位：1–100、去重、升序。空或全非法则回落默认 80/100。
pub fn normalize_alert_thresholds(raw: &[u32]) -> Vec<u32> {
    let mut values: Vec<u32> = raw
        .iter()
        .copied()
        .filter(|value| (1..=100).contains(value))
        .collect();
    values.sort_unstable();
    values.dedup();
    if values.is_empty() {
        default_alert_thresholds()
    } else {
        values
    }
}

/// 账号级官方额度快照：不进消耗记录，不与本机 5 小时/7 天估计窗混条。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OfficialQuotaDto {
    pub rows: Vec<OfficialQuotaRow>,
    pub alerts_enabled: bool,
    pub stale_after_minutes: i64,
    /// 本机没检测到登录态、因而没出现在 `rows` 里的账号（provider id）。
    /// 隐藏可以少一堆红字，但不能让用户不知道我们支持它。
    pub undetected: Vec<String>,
    /// 与 `OfficialQuotaConfig::hidden_providers` 原样对照，前端用它跟本地
    /// 「配置显示」状态对齐，不参与 `rows` 的过滤（各家状态仍要能在设置页看到）。
    #[serde(default)]
    pub hidden_providers: Vec<String>,
    /// 与配置文件的显示口径一致。缺字段的旧快照按已用百分比。
    #[serde(default)]
    pub display_mode: OfficialQuotaDisplayMode,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OfficialQuotaHookDto {
    pub modified_at: Option<String>,
    pub settings_path: String,
    pub command: String,
    pub snippet: String,
    pub already_configured: bool,
    pub conflict: bool,
    pub conflict_command: Option<String>,
}
