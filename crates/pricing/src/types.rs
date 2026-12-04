use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PriceOrigin {
    #[default]
    User,
    Snapshot,
}

impl PriceOrigin {
    pub fn is_user(&self) -> bool {
        matches!(self, PriceOrigin::User)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            PriceOrigin::User => "user",
            PriceOrigin::Snapshot => "snapshot",
        }
    }
}

/// 单条消耗记录的费用来源，给界面展示用。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CostSource {
    Native,
    User,
    Snapshot,
    #[default]
    None,
}

impl CostSource {
    pub fn as_str(self) -> &'static str {
        match self {
            CostSource::Native => "native",
            CostSource::User => "user",
            CostSource::Snapshot => "snapshot",
            CostSource::None => "none",
        }
    }

    pub fn from_sql(value: &str) -> Self {
        match value {
            "native" => CostSource::Native,
            "user" => CostSource::User,
            "snapshot" => CostSource::Snapshot,
            _ => CostSource::None,
        }
    }

    pub fn note(self) -> &'static str {
        match self {
            CostSource::Native => "来源自带",
            CostSource::User => "用户单价",
            CostSource::Snapshot => "LiteLLM 快照",
            CostSource::None => "单价未配置",
        }
    }
}

/// 一个服务档位的单价。0 表示该口径没有单独标价。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ServiceTierRate {
    #[serde(default)]
    pub input: f64,
    #[serde(default)]
    pub output: f64,
    #[serde(default)]
    pub cache_read: f64,
    #[serde(default)]
    pub cache_creation: f64,
    #[serde(default)]
    pub cache_creation_1h: f64,
    #[serde(default)]
    pub input_above_200k: f64,
    #[serde(default)]
    pub output_above_200k: f64,
    #[serde(default)]
    pub cache_read_above_200k: f64,
    #[serde(default)]
    pub cache_creation_above_200k: f64,
    #[serde(default)]
    pub cache_creation_1h_above_200k: f64,
}

impl ServiceTierRate {
    pub(crate) fn rates(&self) -> [f64; 10] {
        [
            self.input,
            self.output,
            self.cache_read,
            self.cache_creation,
            self.cache_creation_1h,
            self.input_above_200k,
            self.output_above_200k,
            self.cache_read_above_200k,
            self.cache_creation_above_200k,
            self.cache_creation_1h_above_200k,
        ]
    }

    pub fn is_empty(&self) -> bool {
        self.rates().iter().all(|rate| *rate == 0.0)
    }
}

/// 可选的加速/弹性档单价。某一档缺省表示没有独立费率。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ServiceTiers {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<ServiceTierRate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fast: Option<ServiceTierRate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ultrafast: Option<ServiceTierRate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flex: Option<ServiceTierRate>,
}

impl ServiceTiers {
    pub fn is_empty(&self) -> bool {
        self.priority.is_none()
            && self.fast.is_none()
            && self.ultrafast.is_none()
            && self.flex.is_none()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PriceEntry {
    pub model: String,
    pub provider: Option<String>,
    pub input: f64,
    pub output: f64,
    pub cache_read: f64,
    pub cache_creation: f64,
    /// 1h 缓存创建单价。0 表示未配置，计价时回落到 `2 × input`（对齐 ccusage）。
    #[serde(default)]
    pub cache_creation_1h: f64,
    #[serde(default)]
    pub input_above_200k: f64,
    #[serde(default)]
    pub output_above_200k: f64,
    #[serde(default)]
    pub cache_read_above_200k: f64,
    #[serde(default)]
    pub cache_creation_above_200k: f64,
    #[serde(default)]
    pub cache_creation_1h_above_200k: f64,
    /// 加速/弹性档独立单价。旧 JSON 没有这一块时为无。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service_tiers: Option<ServiceTiers>,
    /// 只读输入上下文上限。不从 `max_tokens` 推断；缺字段即为空。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_input_tokens: Option<u64>,
    /// 映射到的标准模型。有值时与手工单价互斥，保存时清空数字字段。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alias_of: Option<String>,
    /// 旧文件没有该字段时视为用户单价。
    #[serde(default, skip_serializing_if = "PriceOrigin::is_user")]
    pub origin: PriceOrigin,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PriceTable {
    pub prices: Vec<PriceEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DerivedCost {
    pub amount: Option<f64>,
    pub unpriced: bool,
    pub source_native: bool,
    pub cost_source: CostSource,
    #[serde(default)]
    pub cache_savings_usd: Option<f64>,
    /// 非自带费用、命中档位单价、且档位总价高于标准价时的差额。弹性档更低时为 0。
    #[serde(default)]
    pub speed_premium_usd: f64,
    /// 记录带规范档位，但价目没有该档（`fast` 也没有 `priority` 可回退）。
    #[serde(default)]
    pub speed_tier_unmet: bool,
}

impl DerivedCost {
    pub fn cost_note(&self) -> String {
        self.cost_source.note().to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::PriceEntry;

    #[test]
    fn old_price_entry_json_without_tiers_or_input_window_decodes() {
        let raw = r#"{"model":"gpt-4o","provider":null,"input":2.5e-6,"output":1e-5,"cache_read":1.25e-6,"cache_creation":0.0}"#;
        let entry: PriceEntry = serde_json::from_str(raw).unwrap();
        assert_eq!(entry.model, "gpt-4o");
        assert_eq!(entry.provider, None);
        assert_eq!(entry.input, 2.5e-6);
        assert_eq!(entry.output, 1e-5);
        assert_eq!(entry.cache_read, 1.25e-6);
        assert_eq!(entry.cache_creation, 0.0);
        assert_eq!(entry.service_tiers, None);
        assert_eq!(entry.max_input_tokens, None);
        assert_eq!(entry.alias_of, None);

        let value = serde_json::to_value(&entry).unwrap();
        assert!(value.get("service_tiers").is_none());
        assert!(value.get("max_input_tokens").is_none());
        assert!(value.get("alias_of").is_none());
    }

    #[test]
    fn service_tiers_and_input_window_round_trip() {
        let raw = r#"{
            "model": "gpt-5.4",
            "input": 2.5e-6,
            "output": 1.5e-5,
            "cache_read": 0.0,
            "cache_creation": 0.0,
            "max_input_tokens": 1050000,
            "service_tiers": {
                "priority": {"input": 5e-6, "output": 3e-5},
                "fast": {"input": 5e-6, "output": 3e-5, "cache_read": 5e-7},
                "flex": {"input": 1.25e-6, "output": 7.5e-6}
            }
        }"#;
        let entry: PriceEntry = serde_json::from_str(raw).unwrap();
        assert_eq!(entry.max_input_tokens, Some(1_050_000));
        let tiers = entry.service_tiers.as_ref().expect("tiers");
        assert_eq!(tiers.priority.as_ref().unwrap().input, 5e-6);
        assert_eq!(tiers.priority.as_ref().unwrap().output, 3e-5);
        assert_eq!(tiers.priority.as_ref().unwrap().cache_read, 0.0);
        assert_eq!(tiers.fast.as_ref().unwrap().cache_read, 5e-7);
        assert!(tiers.ultrafast.is_none());
        assert_eq!(tiers.flex.as_ref().unwrap().output, 7.5e-6);

        let value = serde_json::to_value(&entry).unwrap();
        assert_eq!(value["max_input_tokens"], 1_050_000);
        assert!(value["service_tiers"].get("ultrafast").is_none());
        assert_eq!(value["service_tiers"]["fast"]["cache_read"], 5e-7);
    }
}
