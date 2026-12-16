use serde::{Deserialize, Serialize};

use super::brand::Brand;
use super::speed_hist::{SpeedAbsentReason, SpeedGroup, SpeedHist};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Codex,
    Claude,
    Pi,
    Omp,
    Opencode,
    Kimi,
    Dsh,
    Gemini,
    Grok,
    Qwen,
    Factory,
    CursorAgent,
    Copilot,
    Hermes,
    Agy,
    Qoder,
    QoderCn,
    Cline,
    WorkBuddy,
    Zcode,
    Alma,
    CodeBuddy,
    CodeBuddyIde,
    Trae,
    Goose,
    Roo,
    Kilo,
    Amp,
    Zed,
    Cherry,
    OpenClaw,
    Crush,
    Aider,
    Warp,
    Windsurf,
    ClineIde,
    ContinueDev,
    CopilotChat,
    Kiro,
}

impl Source {
    pub const ALL: [Source; 39] = [
        Source::Codex,
        Source::Claude,
        Source::Pi,
        Source::Omp,
        Source::Opencode,
        Source::Kimi,
        Source::Dsh,
        Source::Gemini,
        Source::Grok,
        Source::Qwen,
        Source::Factory,
        Source::CursorAgent,
        Source::Copilot,
        Source::Hermes,
        Source::Agy,
        Source::Qoder,
        Source::QoderCn,
        Source::Cline,
        Source::WorkBuddy,
        Source::Zcode,
        Source::Alma,
        Source::CodeBuddy,
        Source::CodeBuddyIde,
        Source::Trae,
        Source::Goose,
        Source::Roo,
        Source::Kilo,
        Source::Amp,
        Source::Zed,
        Source::Cherry,
        Source::OpenClaw,
        Source::Crush,
        Source::Aider,
        Source::Warp,
        Source::Windsurf,
        Source::ClineIde,
        Source::ContinueDev,
        Source::CopilotChat,
        Source::Kiro,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Source::Codex => "codex",
            Source::Claude => "claude",
            Source::Pi => "pi",
            Source::Omp => "omp",
            Source::Opencode => "opencode",
            Source::Kimi => "kimi",
            Source::Dsh => "dsh",
            Source::Gemini => "gemini",
            Source::Grok => "grok",
            Source::Qwen => "qwen",
            Source::Factory => "factory",
            Source::CursorAgent => "cursor_agent",
            Source::Copilot => "copilot",
            Source::Hermes => "hermes",
            Source::Agy => "agy",
            Source::Qoder => "qoder",
            Source::QoderCn => "qoder_cn",
            Source::Cline => "cline",
            Source::WorkBuddy => "workbuddy",
            Source::Zcode => "zcode",
            Source::Alma => "alma",
            Source::CodeBuddy => "codebuddy",
            Source::CodeBuddyIde => "codebuddy_ide",
            Source::Trae => "trae",
            Source::Goose => "goose",
            Source::Roo => "roo",
            Source::Kilo => "kilo",
            Source::Amp => "amp",
            Source::Zed => "zed",
            Source::Cherry => "cherry",
            Source::OpenClaw => "openclaw",
            Source::Crush => "crush",
            Source::Aider => "aider",
            Source::Warp => "warp",
            Source::Windsurf => "windsurf",
            Source::ClineIde => "cline_ide",
            Source::ContinueDev => "continue_dev",
            Source::CopilotChat => "copilot_chat",
            Source::Kiro => "kiro",
        }
    }

    pub fn application_name(self) -> &'static str {
        match self {
            Source::Codex => "Codex",
            Source::Claude => "Claude Code",
            Source::Pi => "Pi",
            Source::Omp => "OMP",
            Source::Opencode => "OpenCode",
            Source::Kimi => "Kimi CLI",
            Source::Dsh => "DeepSeek Harness",
            Source::Gemini => "Gemini CLI",
            Source::Grok => "Grok CLI",
            Source::Qwen => "Qwen Code",
            Source::Factory => "Droid",
            Source::CursorAgent => "Cursor Agent",
            Source::Copilot => "GitHub Copilot CLI",
            Source::Hermes => "Hermes",
            Source::Agy => "Antigravity",
            Source::Qoder => "Qoder",
            Source::QoderCn => "Qoder CN",
            Source::Cline => "Cline",
            Source::WorkBuddy => "WorkBuddy",
            Source::Zcode => "ZCode",
            Source::Alma => "Alma",
            Source::CodeBuddy => "CodeBuddy",
            Source::CodeBuddyIde => "CodeBuddy IDE",
            Source::Trae => "Trae CLI",
            Source::Goose => "Goose",
            Source::Roo => "Roo Code",
            Source::Kilo => "Kilo Code",
            Source::Amp => "Amp",
            Source::Zed => "Zed",
            Source::Cherry => "Cherry Studio",
            Source::OpenClaw => "OpenClaw",
            Source::Crush => "Crush",
            Source::Aider => "Aider",
            Source::Warp => "Warp",
            Source::Windsurf => "Windsurf",
            Source::ClineIde => "Cline IDE",
            Source::ContinueDev => "Continue",
            Source::CopilotChat => "GitHub Copilot Chat",
            Source::Kiro => "Kiro",
        }
    }

    /// 这个来源所属的品牌。`qoder_cn` 属于 Qoder，`cursor_agent` 属于 Cursor。
    pub fn brand(self) -> Brand {
        match self {
            Source::Codex => Brand::Codex,
            Source::Claude => Brand::Claude,
            Source::Pi => Brand::Pi,
            Source::Omp => Brand::Omp,
            Source::Opencode => Brand::Opencode,
            Source::Kimi => Brand::Kimi,
            Source::Dsh => Brand::Dsh,
            Source::Gemini => Brand::Gemini,
            Source::Grok => Brand::Grok,
            Source::Qwen => Brand::Qwen,
            Source::Factory => Brand::Factory,
            Source::CursorAgent => Brand::Cursor,
            Source::Copilot => Brand::Copilot,
            Source::Hermes => Brand::Hermes,
            Source::Agy => Brand::Agy,
            Source::Qoder => Brand::Qoder,
            Source::QoderCn => Brand::Qoder,
            Source::Cline => Brand::Cline,
            Source::WorkBuddy => Brand::WorkBuddy,
            Source::Zcode => Brand::Zcode,
            Source::Alma => Brand::Alma,
            Source::CodeBuddy => Brand::CodeBuddy,
            Source::CodeBuddyIde => Brand::CodeBuddy,
            Source::Trae => Brand::Trae,
            Source::Goose => Brand::Goose,
            Source::Roo => Brand::Roo,
            Source::Kilo => Brand::Kilo,
            Source::Amp => Brand::Amp,
            Source::Zed => Brand::Zed,
            Source::Cherry => Brand::Cherry,
            Source::OpenClaw => Brand::OpenClaw,
            Source::Crush => Brand::Crush,
            Source::Aider => Brand::Aider,
            Source::Warp => Brand::Warp,
            Source::Windsurf => Brand::Windsurf,
            Source::ClineIde => Brand::Cline,
            Source::ContinueDev => Brand::Continue,
            Source::CopilotChat => Brand::Copilot,
            Source::Kiro => Brand::Kiro,
        }
    }

    /// 这个来源的 CLI 恢复命令模板，`{id}` 占位会话 ID；没有公开恢复命令时为 `None`。
    pub fn resume_template(self) -> Option<&'static str> {
        match self {
            Source::Codex => Some("codex resume {id}"),
            Source::Claude => Some("claude --resume {id}"),
            Source::Pi => Some("pi --session {id}"),
            Source::Omp => Some("omp --session {id}"),
            Source::Opencode => Some("opencode --session {id}"),
            Source::Kimi => Some("kimi --session {id}"),
            Source::Dsh => None,
            Source::Gemini => Some("gemini --resume {id}"),
            Source::Grok => Some("grok --resume {id}"),
            Source::Qwen => Some("qwen --resume {id}"),
            Source::Factory => Some("droid --resume {id}"),
            Source::CursorAgent => Some("cursor-agent --resume {id}"),
            Source::Copilot => Some("copilot --resume={id}"),
            Source::Hermes => None,
            Source::Agy => Some("agy --conversation {id}"),
            Source::Qoder => Some("qodercli --resume {id}"),
            Source::QoderCn => Some("qoderclicn --resume {id}"),
            Source::Cline => Some("cline --id {id}"),
            Source::WorkBuddy => None,
            Source::Zcode => None,
            Source::Alma => None,
            Source::CodeBuddy => Some("codebuddy --resume {id}"),
            Source::CodeBuddyIde => None,
            Source::Trae => Some("traex resume {id}"),
            Source::Goose => Some("goose session --resume --session-id {id}"),
            Source::Roo => None,
            Source::Kilo => None,
            Source::Amp => Some("amp threads continue {id}"),
            Source::Zed => None,
            Source::Cherry => None,
            Source::OpenClaw => None,
            Source::Crush => None,
            Source::Aider => None,
            Source::Warp => None,
            Source::Windsurf => None,
            Source::ClineIde => None,
            Source::ContinueDev => None,
            Source::CopilotChat => None,
            Source::Kiro => None,
        }
    }

    /// 输出速度只按 `output_tokens` 算，不补推理 token：agy 的 thinking 已含在 output
    /// 里；Codex 系（codex、trae）的出字窗口只覆盖可见输出，推理在首字之前就生成完了。
    pub fn speed_uses_output_tokens_only(self) -> bool {
        matches!(self, Source::Agy | Source::Codex | Source::Trae)
    }

    /// 来源是否有真实首字锚点。没有锚点的来源不拿整轮时长冒充出字速度（ADR 0031）。
    pub fn has_first_token_anchor(self) -> bool {
        match self {
            Source::Codex
            | Source::Claude
            | Source::Opencode
            | Source::Dsh
            | Source::Grok
            | Source::Agy
            | Source::Qoder
            | Source::QoderCn
            | Source::Trae => true,
            Source::Pi
            | Source::Omp
            | Source::Kimi
            | Source::Gemini
            | Source::Qwen
            | Source::Factory
            | Source::CursorAgent
            | Source::Copilot
            | Source::Hermes
            | Source::Cline
            | Source::WorkBuddy
            | Source::Zcode
            | Source::Alma
            | Source::CodeBuddy
            | Source::CodeBuddyIde
            | Source::Goose
            | Source::Roo
            | Source::Kilo
            | Source::Amp
            | Source::Zed
            | Source::Cherry
            | Source::OpenClaw
            | Source::Crush
            | Source::Aider
            | Source::Warp
            | Source::Windsurf
            | Source::ClineIde
            | Source::ContinueDev
            | Source::CopilotChat
            | Source::Kiro => false,
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "codex" => Some(Source::Codex),
            "claude" => Some(Source::Claude),
            "pi" => Some(Source::Pi),
            "omp" => Some(Source::Omp),
            "opencode" => Some(Source::Opencode),
            "kimi" => Some(Source::Kimi),
            "dsh" => Some(Source::Dsh),
            "gemini" => Some(Source::Gemini),
            "grok" => Some(Source::Grok),
            "qwen" => Some(Source::Qwen),
            "factory" => Some(Source::Factory),
            "cursor_agent" => Some(Source::CursorAgent),
            "copilot" => Some(Source::Copilot),
            "hermes" => Some(Source::Hermes),
            "agy" => Some(Source::Agy),
            "qoder" => Some(Source::Qoder),
            "qoder_cn" => Some(Source::QoderCn),
            "cline" => Some(Source::Cline),
            "workbuddy" => Some(Source::WorkBuddy),
            "zcode" => Some(Source::Zcode),
            "alma" => Some(Source::Alma),
            "codebuddy" => Some(Source::CodeBuddy),
            "codebuddy_ide" => Some(Source::CodeBuddyIde),
            "trae" => Some(Source::Trae),
            "goose" => Some(Source::Goose),
            "roo" => Some(Source::Roo),
            "kilo" => Some(Source::Kilo),
            "amp" => Some(Source::Amp),
            "zed" => Some(Source::Zed),
            "cherry" => Some(Source::Cherry),
            "openclaw" => Some(Source::OpenClaw),
            "crush" => Some(Source::Crush),
            "aider" => Some(Source::Aider),
            "warp" => Some(Source::Warp),
            "windsurf" => Some(Source::Windsurf),
            "cline_ide" => Some(Source::ClineIde),
            "continue_dev" => Some(Source::ContinueDev),
            "copilot_chat" => Some(Source::CopilotChat),
            "kiro" => Some(Source::Kiro),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UsageRecord {
    pub occurred_at: String,
    pub source: Source,
    pub model: String,
    pub provider: String,
    pub project: String,
    pub session_id: String,
    pub source_file: String,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cache_read_tokens: i64,
    pub cache_creation_tokens: i64,
    /// 1h 缓存创建，已含在 `cache_creation_tokens` 里（KPI 仍是 5m+1h）。
    #[serde(default)]
    pub cache_creation_1h_tokens: i64,
    pub reasoning_tokens: i64,
    pub total_tokens: i64,
    pub native_cost: Option<f64>,
    /// 本机流式事件估算的首字等待耗时（毫秒，请求触发点 t0 → 首块到达点 t1）。
    #[serde(default)]
    pub ttft_ms: Option<i64>,
    /// 本机流式事件估算的解码生成耗时（毫秒，首块到达点 t1 → 响应完成点 t2）。
    #[serde(default)]
    pub decode_ms: Option<i64>,
    /// 规范化加速档位：空串是标准档，否则为 `priority` / `fast` / `ultrafast` / `flex`。
    #[serde(default)]
    pub service_tier: String,
}

/// 只保留规范档位。未知值、标准档和空串都记成 `""`。
pub(crate) fn normalize_service_tier(raw: &str) -> String {
    pricing::canonical_service_tier(raw).to_string()
}

/// 首字等待耗时护栏上限（10 分钟），过滤休眠/挂起导致的失真差值。
pub const MAX_VALID_TTFT_MS: i64 = 600_000;
/// 派生输出速率的最小解码时长（毫秒）。
pub const MIN_VALID_DECODE_MS: i64 = 200;
/// 派生输出速率的最小生成总量（出字窗口内的 token，见 `Source::speed_uses_output_tokens_only`）。
pub const MIN_VALID_DECODE_TOKENS: i64 = 100;
/// 派生输出速率护栏上限（tok/s），过滤缓存整包伪流式极值。
pub const MAX_VALID_TOKENS_PER_SECOND: f64 = 10_000.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CallLatencyMetrics {
    pub ttft_ms: Option<i64>,
    pub tokens_per_second: Option<f64>,
    pub speed_absent_reason: Option<SpeedAbsentReason>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct SessionLatencyMetrics {
    pub ttft_ms: Option<f64>,
    pub tokens_per_second: Option<f64>,
    /// 出字速度留空时的主导原因。有速度样本时为 `None`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed_absent_reason: Option<SpeedAbsentReason>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct LatencyQuantiles {
    pub sample_count: u32,
    pub mean: Option<f64>,
    pub median: Option<f64>,
    pub p95: Option<f64>,
}

pub fn summarize_latency_quantiles(mut samples: Vec<f64>) -> LatencyQuantiles {
    samples.retain(|value| value.is_finite());
    if samples.is_empty() {
        return LatencyQuantiles::default();
    }
    samples.sort_by(|a, b| a.total_cmp(b));
    let n = samples.len();
    let mean = samples.iter().sum::<f64>() / n as f64;
    let quantile = |q: f64| -> f64 {
        let pos = q * (n - 1) as f64;
        let lo = pos.floor() as usize;
        let hi = pos.ceil() as usize;
        let frac = pos - lo as f64;
        samples[lo] + (samples[hi] - samples[lo]) * frac
    };
    LatencyQuantiles {
        sample_count: u32::try_from(n).unwrap_or(u32::MAX),
        mean: Some(mean),
        median: Some(quantile(0.5)),
        p95: Some(quantile(0.95)),
    }
}

pub(crate) struct FinishedModelLatency {
    pub ttft_ms: LatencyQuantiles,
    pub tokens_per_second: LatencyQuantiles,
    pub speed_hist: SpeedHist,
    pub speed_absent_reason: Option<SpeedAbsentReason>,
}

#[derive(Default)]
pub(crate) struct ModelLatencyAccumulator {
    ttft: Vec<f64>,
    speed_samples: Vec<f64>,
    speed: SpeedGroup,
}

impl ModelLatencyAccumulator {
    pub(crate) fn add(&mut self, call: CallLatencyMetrics) {
        if let Some(ms) = call.ttft_ms {
            self.ttft.push(ms as f64);
        }
        if let Some(tps) = call.tokens_per_second {
            self.speed_samples.push(tps);
        }
        self.speed
            .observe_speed(call.tokens_per_second, call.speed_absent_reason);
    }

    pub(crate) fn finish(self) -> FinishedModelLatency {
        let mut tokens_per_second = summarize_latency_quantiles(self.speed_samples);
        tokens_per_second.median = self.speed.median();
        let speed_absent_reason = self.speed.absent_reason();
        FinishedModelLatency {
            ttft_ms: summarize_latency_quantiles(self.ttft),
            tokens_per_second,
            speed_hist: self.speed.hist,
            speed_absent_reason,
        }
    }
}

#[derive(Default)]
pub(crate) struct SessionLatencyAccumulator {
    // 两项独立记样本数，有首字估算的调用可能没有有效速度，反过来也一样。
    ttft: (f64, u64),
    speed: (f64, u64),
    speed_reasons: super::speed_hist::SpeedReasonTally,
}

impl SessionLatencyAccumulator {
    pub(crate) fn add(&mut self, call: CallLatencyMetrics) {
        if let Some(ms) = call.ttft_ms {
            self.ttft.0 += ms as f64;
            self.ttft.1 += 1;
        }
        if let Some(speed) = call.tokens_per_second {
            self.speed.0 += speed;
            self.speed.1 += 1;
        } else if let Some(reason) = call.speed_absent_reason {
            self.speed_reasons.add(reason);
        }
    }

    pub(crate) fn finish(self) -> SessionLatencyMetrics {
        let average = |(sum, count): (f64, u64)| (count > 0).then(|| sum / count as f64);
        let tokens_per_second = average(self.speed);
        SessionLatencyMetrics {
            ttft_ms: average(self.ttft),
            tokens_per_second,
            speed_absent_reason: tokens_per_second
                .is_none()
                .then(|| self.speed_reasons.dominant())
                .flatten(),
        }
    }
}

/// 归一化与查询共用的首字耗时护栏：仅保留 `0 < ms <= 600_000`。
pub fn sanitize_ttft_ms(ttft_ms: Option<i64>) -> Option<i64> {
    ttft_ms.filter(|&ms| ms > 0 && ms <= MAX_VALID_TTFT_MS)
}

/// 归一化入口的解码耗时清洗：仅保留正值，避免非正异常值落库。
pub fn sanitize_decode_ms(decode_ms: Option<i64>) -> Option<i64> {
    decode_ms.filter(|&ms| ms > 0)
}

/// 「明细调用」与会话「用量明细」单一权威的响应耗时估算与防失真护栏计算。
pub fn call_latency_metrics(
    source: Option<Source>,
    ttft_ms: Option<i64>,
    decode_ms: Option<i64>,
    output_tokens: i64,
    reasoning_tokens: i64,
) -> CallLatencyMetrics {
    let (tokens_per_second, speed_absent_reason) =
        output_speed(source, decode_ms, output_tokens, reasoning_tokens, false);
    CallLatencyMetrics {
        ttft_ms: sanitize_ttft_ms(ttft_ms),
        tokens_per_second,
        speed_absent_reason,
    }
}

/// 出字速度与缺值原因。`failed_or_cancelled` 为真时不给出速度。
/// 没有首字锚点的来源即使带了整轮时长也返回空速度。
pub fn output_speed(
    source: Option<Source>,
    decode_ms: Option<i64>,
    output_tokens: i64,
    reasoning_tokens: i64,
    failed_or_cancelled: bool,
) -> (Option<f64>, Option<SpeedAbsentReason>) {
    if failed_or_cancelled {
        return (None, Some(SpeedAbsentReason::FailedOrCancelled));
    }
    let Some(source) = source.filter(|source| source.has_first_token_anchor()) else {
        return (None, Some(SpeedAbsentReason::SourceWithoutFirstTokenAnchor));
    };
    let Some(ms) = decode_ms.filter(|ms| *ms > 0) else {
        return (None, Some(SpeedAbsentReason::MissingStreamAnchors));
    };
    if ms < MIN_VALID_DECODE_MS {
        return (None, Some(SpeedAbsentReason::DecodeBelowMin));
    }
    if source.speed_uses_output_tokens_only() && output_tokens <= 0 && reasoning_tokens > 0 {
        return (None, Some(SpeedAbsentReason::ReasoningOnly));
    }
    let generated_tokens = if source.speed_uses_output_tokens_only() {
        output_tokens
    } else {
        output_tokens.saturating_add(reasoning_tokens)
    };
    if generated_tokens < MIN_VALID_DECODE_TOKENS {
        return (None, Some(SpeedAbsentReason::OutputBelowMin));
    }
    let tps = (generated_tokens as f64 * 1000.0) / (ms as f64);
    if tps.is_finite() && tps <= MAX_VALID_TOKENS_PER_SECOND {
        (Some(tps), None)
    } else {
        (None, Some(SpeedAbsentReason::AboveSpeedCap))
    }
}

impl UsageRecord {
    pub fn with_total(mut self) -> Self {
        if self.total_tokens <= 0 {
            self.total_tokens = self.input_tokens
                + self.output_tokens
                + self.cache_read_tokens
                + self.cache_creation_tokens
                + self.reasoning_tokens;
        }
        self
    }
}

#[cfg(test)]
mod output_speed_tests {
    use super::*;

    #[test]
    fn missing_speed_reason_follows_priority_and_keeps_anchor_boundary() {
        let blocked = output_speed(Some(Source::Gemini), Some(1_000), 400, 0, true);
        assert_eq!(blocked, (None, Some(SpeedAbsentReason::FailedOrCancelled)));

        let whole_turn = output_speed(Some(Source::Gemini), Some(1_000), 400, 0, false);
        assert_eq!(whole_turn.0, None);
        assert_eq!(
            whole_turn.1,
            Some(SpeedAbsentReason::SourceWithoutFirstTokenAnchor)
        );
        assert_eq!(
            output_speed(None, Some(1_000), 400, 0, false).1,
            Some(SpeedAbsentReason::SourceWithoutFirstTokenAnchor)
        );

        assert_eq!(
            output_speed(Some(Source::Dsh), None, 400, 0, false).1,
            Some(SpeedAbsentReason::MissingStreamAnchors)
        );
        assert_eq!(
            output_speed(Some(Source::Dsh), Some(0), 400, 0, false).1,
            Some(SpeedAbsentReason::MissingStreamAnchors)
        );
        assert_eq!(
            output_speed(Some(Source::Codex), Some(100), 0, 400, false).1,
            Some(SpeedAbsentReason::DecodeBelowMin)
        );
        assert_eq!(
            output_speed(Some(Source::Codex), Some(1_000), 0, 400, false).1,
            Some(SpeedAbsentReason::ReasoningOnly)
        );

        let claude = output_speed(Some(Source::Claude), Some(1_000), 0, 400, false);
        assert_eq!(claude.1, None);
        assert!((claude.0.expect("reasoning counts") - 400.0).abs() < 1e-9);

        assert_eq!(
            output_speed(Some(Source::Dsh), Some(1_000), 50, 0, false).1,
            Some(SpeedAbsentReason::OutputBelowMin)
        );
        assert_eq!(
            output_speed(Some(Source::Dsh), Some(10), 200, 0, false).1,
            Some(SpeedAbsentReason::DecodeBelowMin)
        );
        assert_eq!(
            output_speed(Some(Source::Dsh), Some(1_000), 200_000, 0, false).1,
            Some(SpeedAbsentReason::AboveSpeedCap)
        );

        let valid = output_speed(Some(Source::Dsh), Some(1_000), 200, 0, false);
        assert_eq!(valid.1, None);
        assert!((valid.0.expect("speed") - 200.0).abs() < 1e-9);
    }
}
