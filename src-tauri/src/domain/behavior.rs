use serde::{Deserialize, Serialize};

/// 来源统计「行为画像与健康」：只读本机消耗记录。
///
/// 活跃时长按会话把间隔不超过 5 分钟的调用连成墙钟，再把重叠区间并成一份。
/// 星期和小时用本地日历，与工作时间线同一套日界，不用 UTC 切日。
/// Cursor 账号用量不在这张 DTO 里。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BehaviorPortraitDto {
    /// 合并重叠后的活跃时长，单位分钟。
    pub active_minutes: f64,
    /// 周一=0 … 周日=6，每行 24 小时，单位分钟。长度 168。
    pub heatmap_minutes: Vec<f64>,
    pub busiest_weekday: Option<u8>,
    pub busiest_hour: Option<u8>,
    pub busiest_minutes: f64,
    /// 本地日历日上，至少有一条计入记录的最长连续天数。
    pub streak_days: i64,
    pub session_count: i64,
    /// 每个 `(source, session_id)` 的 Token 合计，线性插值中位数。没有会话时为空。
    pub session_token_median: Option<f64>,
    /// 同上口径的 P90。
    pub session_token_p90: Option<f64>,
}

impl BehaviorPortraitDto {
    pub fn empty() -> Self {
        Self {
            active_minutes: 0.0,
            heatmap_minutes: vec![0.0; 168],
            busiest_weekday: None,
            busiest_hour: None,
            busiest_minutes: 0.0,
            streak_days: 0,
            session_count: 0,
            session_token_median: None,
            session_token_p90: None,
        }
    }
}
