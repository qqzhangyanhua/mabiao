//! 2% 对数分箱出字速度直方图。
//!
//! 桶宽 `step = 1.02`，几何中心相对桶内任意值的误差不超过 `sqrt(1.02) - 1`（约 0.995%）。
//! 稀疏 `(bin, count)` 按桶号有序，两份直方图按桶号线性合并。
//! 只有一个样本时中位数是原值，不取桶心。偶数个样本取两个中心次序统计量估计的平均。

use serde::{Deserialize, Serialize};

pub const SPEED_HIST_STEP: f64 = 1.02;

/// 出字速度留空的原因。声明顺序就是优先级：越靠前越优先；次数并列时也取更靠前的。
///
/// 1. `failed_or_cancelled` 请求失败或取消
/// 2. `source_without_first_token_anchor` 来源没有首字锚点（不估算整轮下限速度）
/// 3. `missing_stream_anchors` 来源能计时，但这条调用没有正的流式窗口
/// 4. `decode_below_min` 流式时长不足 200ms
/// 5. `reasoning_only` 出字窗口只计可见正文，而这条只有推理 token
/// 6. `output_below_min` 计入速度的生成量不足 100 token
/// 7. `above_speed_cap` 结果超过 10000 tok/s 防失真上限
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpeedAbsentReason {
    FailedOrCancelled,
    SourceWithoutFirstTokenAnchor,
    MissingStreamAnchors,
    DecodeBelowMin,
    ReasoningOnly,
    OutputBelowMin,
    AboveSpeedCap,
}

impl SpeedAbsentReason {
    pub(crate) const COUNT: usize = 7;

    pub(crate) fn index(self) -> usize {
        match self {
            SpeedAbsentReason::FailedOrCancelled => 0,
            SpeedAbsentReason::SourceWithoutFirstTokenAnchor => 1,
            SpeedAbsentReason::MissingStreamAnchors => 2,
            SpeedAbsentReason::DecodeBelowMin => 3,
            SpeedAbsentReason::ReasoningOnly => 4,
            SpeedAbsentReason::OutputBelowMin => 5,
            SpeedAbsentReason::AboveSpeedCap => 6,
        }
    }

    pub(crate) fn from_index(index: usize) -> Option<Self> {
        match index {
            0 => Some(SpeedAbsentReason::FailedOrCancelled),
            1 => Some(SpeedAbsentReason::SourceWithoutFirstTokenAnchor),
            2 => Some(SpeedAbsentReason::MissingStreamAnchors),
            3 => Some(SpeedAbsentReason::DecodeBelowMin),
            4 => Some(SpeedAbsentReason::ReasoningOnly),
            5 => Some(SpeedAbsentReason::OutputBelowMin),
            6 => Some(SpeedAbsentReason::AboveSpeedCap),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpeedHistBin {
    pub bin: i32,
    pub count: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct SpeedHist {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bins: Vec<SpeedHistBin>,
    /// 仅 `count == 1` 时保留原速度，中位数不做分箱。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exact: Option<f64>,
    #[serde(default)]
    pub count: u64,
}

impl SpeedHist {
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub fn insert(&mut self, speed: f64) {
        let Some(bin) = bin_index(speed) else {
            return;
        };
        match self.count {
            0 => {
                self.exact = Some(speed);
                self.count = 1;
            }
            1 => {
                if let Some(previous) = self.exact.take().and_then(bin_index) {
                    self.add_bin(previous);
                }
                self.exact = None;
                self.add_bin(bin);
                self.count = 2;
            }
            _ => {
                self.add_bin(bin);
                self.count += 1;
            }
        }
    }

    /// 把另一份有序直方图并进来。空直方图是单位元。单样本先换成一个桶，再双指针合并。
    pub fn merge_with(&mut self, other: &SpeedHist) {
        if other.count == 0 {
            return;
        }
        if self.count == 0 {
            *self = other.clone();
            return;
        }
        let left = match self.single_bin() {
            Some(bin) => vec![bin],
            None => std::mem::take(&mut self.bins),
        };
        let right_single = other.single_bin();
        let right: &[SpeedHistBin] = match &right_single {
            Some(bin) => std::slice::from_ref(bin),
            None => &other.bins,
        };
        self.bins = merge_ordered_bins(&left, right);
        self.count += other.count;
        self.exact = None;
    }

    pub fn merged<'a>(items: impl IntoIterator<Item = &'a SpeedHist>) -> SpeedHist {
        let mut total = SpeedHist::default();
        for item in items {
            total.merge_with(item);
        }
        total
    }

    /// 奇数个样本取中心次序统计量所在桶的几何中心。
    /// 偶数个样本取两个中心次序统计量估计的算术平均。
    /// 单样本返回原值；空样本返回 `None`。
    pub fn median(&self) -> Option<f64> {
        match self.count {
            0 => None,
            1 => self.exact.filter(|speed| speed.is_finite() && *speed > 0.0),
            count => {
                let lower = (count - 1) / 2;
                let upper = count / 2;
                let low = self.order_statistic(lower)?;
                if lower == upper {
                    Some(low)
                } else {
                    Some((low + self.order_statistic(upper)?) / 2.0)
                }
            }
        }
    }

    fn order_statistic(&self, target: u64) -> Option<f64> {
        let mut seen = 0u64;
        for slot in &self.bins {
            let next = seen + slot.count;
            if target < next {
                return Some(bin_center(slot.bin));
            }
            seen = next;
        }
        None
    }

    fn single_bin(&self) -> Option<SpeedHistBin> {
        if self.count != 1 {
            return None;
        }
        Some(SpeedHistBin {
            bin: self.exact.and_then(bin_index)?,
            count: 1,
        })
    }

    fn add_bin(&mut self, bin: i32) {
        if let Some(slot) = self.bins.iter_mut().find(|slot| slot.bin == bin) {
            slot.count += 1;
            return;
        }
        self.bins.push(SpeedHistBin { bin, count: 1 });
        self.bins.sort_by_key(|slot| slot.bin);
    }
}

fn merge_ordered_bins(left: &[SpeedHistBin], right: &[SpeedHistBin]) -> Vec<SpeedHistBin> {
    let mut merged = Vec::with_capacity(left.len() + right.len());
    let mut i = 0;
    let mut j = 0;
    while i < left.len() && j < right.len() {
        match left[i].bin.cmp(&right[j].bin) {
            std::cmp::Ordering::Less => {
                merged.push(left[i]);
                i += 1;
            }
            std::cmp::Ordering::Greater => {
                merged.push(right[j]);
                j += 1;
            }
            std::cmp::Ordering::Equal => {
                merged.push(SpeedHistBin {
                    bin: left[i].bin,
                    count: left[i].count + right[j].count,
                });
                i += 1;
                j += 1;
            }
        }
    }
    merged.extend_from_slice(&left[i..]);
    merged.extend_from_slice(&right[j..]);
    merged
}

fn bin_index(speed: f64) -> Option<i32> {
    if !speed.is_finite() || speed <= 0.0 {
        return None;
    }
    let index = (speed.ln() / SPEED_HIST_STEP.ln()).floor();
    if !index.is_finite() || index < i32::MIN as f64 || index > i32::MAX as f64 {
        return None;
    }
    Some(index as i32)
}

fn bin_center(bin: i32) -> f64 {
    SPEED_HIST_STEP.powf(f64::from(bin) + 0.5)
}

/// 无速度原因的出现次数。并列时取优先级更高（枚举序更靠前）的原因。
#[derive(Clone, Debug, Default)]
pub(crate) struct SpeedReasonTally {
    counts: [u32; SpeedAbsentReason::COUNT],
}

impl SpeedReasonTally {
    pub(crate) fn add(&mut self, reason: SpeedAbsentReason) {
        self.counts[reason.index()] += 1;
    }

    pub(crate) fn merge_with(&mut self, other: &SpeedReasonTally) {
        for (index, count) in other.counts.iter().copied().enumerate() {
            self.counts[index] += count;
        }
    }

    pub(crate) fn dominant(&self) -> Option<SpeedAbsentReason> {
        let mut best: Option<(u32, usize)> = None;
        for (index, count) in self.counts.iter().copied().enumerate() {
            if count == 0 {
                continue;
            }
            let replace = match best {
                None => true,
                Some((best_count, best_index)) => {
                    count > best_count || (count == best_count && index < best_index)
                }
            };
            if replace {
                best = Some((count, index));
            }
        }
        best.and_then(|(_, index)| SpeedAbsentReason::from_index(index))
    }
}

/// 一组调用的可合并出字速度。有样本时中位数来自直方图；没有样本时给出主导原因。
#[derive(Clone, Debug, Default)]
pub(crate) struct SpeedGroup {
    pub hist: SpeedHist,
    reasons: SpeedReasonTally,
}

impl SpeedGroup {
    pub(crate) fn observe_speed(&mut self, speed: Option<f64>, reason: Option<SpeedAbsentReason>) {
        if let Some(speed) = speed {
            self.hist.insert(speed);
        } else if let Some(reason) = reason {
            self.reasons.add(reason);
        }
    }

    pub(crate) fn merge_with(&mut self, other: &SpeedGroup) {
        self.hist.merge_with(&other.hist);
        self.reasons.merge_with(&other.reasons);
    }

    pub(crate) fn merged<'a>(items: impl IntoIterator<Item = &'a SpeedGroup>) -> SpeedGroup {
        let mut total = SpeedGroup::default();
        for item in items {
            total.merge_with(item);
        }
        total
    }

    pub(crate) fn median(&self) -> Option<f64> {
        self.hist.median()
    }

    pub(crate) fn absent_reason(&self) -> Option<SpeedAbsentReason> {
        if self.hist.count == 0 {
            self.reasons.dominant()
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hist_of(samples: &[f64]) -> SpeedHist {
        let mut hist = SpeedHist::default();
        for speed in samples {
            hist.insert(*speed);
        }
        hist
    }

    fn standard_median(samples: &[f64]) -> f64 {
        let mut ordered = samples.to_vec();
        ordered.sort_by(|left, right| left.total_cmp(right));
        let mid = ordered.len() / 2;
        if ordered.len() % 2 == 1 {
            ordered[mid]
        } else {
            (ordered[mid - 1] + ordered[mid]) / 2.0
        }
    }

    #[test]
    fn empty_histogram_median_is_none_and_merge_is_identity() {
        let empty = SpeedHist::default();
        assert_eq!(empty.median(), None);
        let mut merged = empty.clone();
        merged.merge_with(&empty);
        assert_eq!(merged, empty);

        let single = hist_of(&[125.0]);
        let mut with_empty = single.clone();
        with_empty.merge_with(&empty);
        assert_eq!(with_empty.median(), Some(125.0));
    }

    #[test]
    fn single_sample_median_is_the_original_speed() {
        let speed = 1.02_f64;
        let hist = hist_of(&[speed]);
        assert_eq!(hist.count, 1);
        assert!(hist.bins.is_empty());
        assert_eq!(hist.median(), Some(speed));
        let center = bin_center(bin_index(speed).unwrap());
        assert_ne!(hist.median(), Some(center));
    }

    #[test]
    fn merged_bins_match_one_histogram_and_stay_within_one_percent() {
        let samples = [1.0, 1.02, 10.0, 50.0, 100.0, 101.0, 250.0, 1000.0, 9999.0];
        let whole = hist_of(&samples);
        let left = hist_of(&samples[..4]);
        let right = hist_of(&samples[4..]);
        let mut merged = left;
        merged.merge_with(&right);
        assert_eq!(merged.median(), whole.median());
        assert_eq!(merged.count, samples.len() as u64);

        let median = merged.median().unwrap();
        let truth = standard_median(&samples);
        assert!(
            (median - truth).abs() / truth <= 0.01,
            "median {median} vs standard median {truth}"
        );
    }

    #[test]
    fn even_sample_median_stays_within_one_percent_of_the_average() {
        let samples = [10.0, 100.0];
        let median = hist_of(&samples).median().unwrap();
        let truth = standard_median(&samples);
        assert!((truth - 55.0).abs() < 1e-9);
        assert!(
            (median - truth).abs() / truth <= 0.01,
            "median {median} vs {truth}"
        );

        let repeated = hist_of(&[80.0, 80.0]);
        let repeated_median = repeated.median().unwrap();
        assert!((repeated_median - 80.0).abs() / 80.0 <= 0.01);
    }

    #[test]
    fn linear_merge_sums_shared_bins_and_turns_one_exact_value_into_a_bin() {
        let mut single = hist_of(&[10.0]);
        assert!(single.bins.is_empty());
        assert_eq!(single.exact, Some(10.0));
        single.merge_with(&hist_of(&[10.0, 100.0]));
        assert!(single.exact.is_none());
        assert_eq!(single.count, 3);
        let low = bin_index(10.0).unwrap();
        let shared = single.bins.iter().find(|slot| slot.bin == low).unwrap();
        assert_eq!(shared.count, 2);
        assert!(single.bins.windows(2).all(|pair| pair[0].bin < pair[1].bin));

        let mut left = hist_of(&[10.0, 100.0]);
        left.merge_with(&hist_of(&[50.0, 100.0]));
        assert_eq!(left.count, 4);
        assert_eq!(left.bins.len(), 3);
        let shared_bin = bin_index(100.0).unwrap();
        assert_eq!(
            left.bins
                .iter()
                .find(|slot| slot.bin == shared_bin)
                .unwrap()
                .count,
            2
        );
        assert!(left.bins.windows(2).all(|pair| pair[0].bin < pair[1].bin));
        assert_eq!(left.median(), hist_of(&[10.0, 50.0, 100.0, 100.0]).median());
    }

    #[test]
    fn bin_center_stays_within_one_percent_of_every_positive_speed() {
        let mut speed = 0.5_f64;
        while speed <= 10_000.0 {
            let center = bin_center(bin_index(speed).unwrap());
            let error = (center - speed).abs() / speed;
            assert!(error <= 0.01, "speed {speed} center {center} error {error}");
            speed *= 1.001;
        }
    }

    #[test]
    fn tied_reasons_keep_the_higher_priority() {
        let mut tally = SpeedReasonTally::default();
        tally.add(SpeedAbsentReason::OutputBelowMin);
        tally.add(SpeedAbsentReason::OutputBelowMin);
        tally.add(SpeedAbsentReason::MissingStreamAnchors);
        tally.add(SpeedAbsentReason::MissingStreamAnchors);
        assert_eq!(
            tally.dominant(),
            Some(SpeedAbsentReason::MissingStreamAnchors)
        );

        let mut more_output = SpeedReasonTally::default();
        more_output.add(SpeedAbsentReason::OutputBelowMin);
        more_output.add(SpeedAbsentReason::OutputBelowMin);
        more_output.add(SpeedAbsentReason::OutputBelowMin);
        more_output.add(SpeedAbsentReason::MissingStreamAnchors);
        assert_eq!(
            more_output.dominant(),
            Some(SpeedAbsentReason::OutputBelowMin)
        );
    }
}
