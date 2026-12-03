use serde::{Deserialize, Serialize};

use super::Source;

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
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct SessionLatencyMetrics {
    pub ttft_ms: Option<f64>,
    pub tokens_per_second: Option<f64>,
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

#[derive(Default)]
pub(crate) struct ModelLatencyAccumulator {
    ttft: Vec<f64>,
    speed: Vec<f64>,
}

impl ModelLatencyAccumulator {
    pub(crate) fn add(&mut self, call: CallLatencyMetrics) {
        if let Some(ms) = call.ttft_ms {
            self.ttft.push(ms as f64);
        }
        if let Some(tps) = call.tokens_per_second {
            self.speed.push(tps);
        }
    }

    pub(crate) fn finish(self) -> (LatencyQuantiles, LatencyQuantiles) {
        (
            summarize_latency_quantiles(self.ttft),
            summarize_latency_quantiles(self.speed),
        )
    }
}

#[derive(Default)]
pub(crate) struct SessionLatencyAccumulator {
    // 两项独立记样本数，有首字估算的调用可能没有有效速度，反过来也一样。
    ttft: (f64, u64),
    speed: (f64, u64),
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
        }
    }

    pub(crate) fn finish(self) -> SessionLatencyMetrics {
        let average = |(sum, count): (f64, u64)| (count > 0).then(|| sum / count as f64);
        SessionLatencyMetrics {
            ttft_ms: average(self.ttft),
            tokens_per_second: average(self.speed),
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
    let ttft_ms = sanitize_ttft_ms(ttft_ms);
    let tokens_per_second = decode_ms.and_then(|ms| {
        if ms < MIN_VALID_DECODE_MS {
            return None;
        }
        let generated_tokens = if source.is_some_and(Source::speed_uses_output_tokens_only) {
            output_tokens
        } else {
            output_tokens.saturating_add(reasoning_tokens)
        };
        if generated_tokens < MIN_VALID_DECODE_TOKENS {
            return None;
        }
        let tps = (generated_tokens as f64 * 1000.0) / (ms as f64);
        if tps.is_finite() && tps <= MAX_VALID_TOKENS_PER_SECOND {
            Some(tps)
        } else {
            None
        }
    });
    CallLatencyMetrics {
        ttft_ms,
        tokens_per_second,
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
