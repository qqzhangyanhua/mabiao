use std::collections::BTreeMap;

use serde_json::Value;

use crate::adapters::{parse_jsonl_values, parse_rfc3339_ms};

pub(super) struct TurnTiming {
    first_token_ms: i64,
    ended_ms: i64,
    model_waits: u64,
    total_wait_ms: Option<i64>,
}

struct ModelWait {
    started_ms: i64,
    first_token_ms: Option<i64>,
}

struct TurnEvents {
    last_ms: i64,
    waits: Vec<ModelWait>,
}

impl TurnEvents {
    fn record(&mut self, kind: &str, ms: i64) -> Option<()> {
        if ms < self.last_ms {
            return None;
        }
        self.last_ms = ms;
        if kind == "first_token" {
            let wait = self.waits.last_mut()?;
            if wait.first_token_ms.is_some() || ms <= wait.started_ms {
                return None;
            }
            wait.first_token_ms = Some(ms);
        } else {
            self.waits.push(ModelWait {
                started_ms: ms,
                first_token_ms: None,
            });
        }
        Some(())
    }

    fn finish(self, ended_ms: i64) -> Option<(i64, TurnTiming)> {
        let first = self.waits.first()?;
        let first_token_ms = first.first_token_ms?;
        if ended_ms < self.last_ms || ended_ms <= first_token_ms {
            return None;
        }
        let total_wait_ms = self.waits.iter().try_fold(0_i64, |total, wait| {
            total.checked_add(wait.first_token_ms? - wait.started_ms)
        });
        Some((
            first.started_ms,
            TurnTiming {
                first_token_ms,
                ended_ms,
                model_waits: self.waits.len() as u64,
                total_wait_ms,
            },
        ))
    }
}

/// `events.jsonl` 没有 prompt id。用每轮第一次等待的时间索引，后续用 ACP 的首个流式块关联。
pub(super) fn turn_timings(events: &str) -> BTreeMap<i64, TurnTiming> {
    let mut timings = BTreeMap::new();
    let mut turn: Option<TurnEvents> = None;
    for event in parse_jsonl_values(events) {
        let timestamp = || event["ts"].as_str().and_then(parse_rfc3339_ms);
        match event["type"].as_str() {
            Some("turn_started") => {
                turn = timestamp().map(|last_ms| TurnEvents {
                    last_ms,
                    waits: Vec::new(),
                });
            }
            Some("turn_ended") => {
                let closed = turn.take();
                if event["outcome"] == "completed" {
                    if let Some((wait, timing)) = closed.and_then(|turn| turn.finish(timestamp()?))
                    {
                        timings.insert(wait, timing);
                    }
                }
            }
            Some(kind)
                if kind == "first_token"
                    || (kind == "phase_changed" && event["phase"] == "waiting_for_model") =>
            {
                if turn
                    .as_mut()
                    .and_then(|turn| turn.record(kind, timestamp()?))
                    .is_none()
                {
                    turn = None;
                }
            }
            _ => {}
        }
    }
    timings
}

pub(super) struct ModelStream {
    started_ms: i64,
    chunk_ms: i64,
}

impl ModelStream {
    pub(super) fn response_timing(
        &self,
        timings: &BTreeMap<i64, TurnTiming>,
        completion_meta: &Value,
        usage: &Value,
    ) -> (Option<i64>, Option<i64>) {
        let Some((&waiting_ms, timing)) = timings.range(..=self.started_ms).next_back() else {
            return (None, None);
        };
        let model_calls = usage["modelCalls"].as_u64().unwrap_or(0);
        if model_calls < timing.model_waits
            || usage["usageIsIncomplete"].as_bool() == Some(true)
            || self.started_ms > timing.first_token_ms
            || self.chunk_ms < timing.first_token_ms
            || self.chunk_ms > timing.ended_ms
            || completion_meta["agentTimestampMs"]
                .as_i64()
                .is_none_or(|ms| ms < timing.ended_ms)
        {
            return (None, None);
        }
        let ttft_ms = timing.first_token_ms - waiting_ms;
        // 模型总耗时含每次首 token 等待，工具耗时不在模型总耗时内。
        let account_for_every_call = model_calls == timing.model_waits
            && usage["numTurns"]
                .as_u64()
                .is_none_or(|rounds| rounds == model_calls);
        let decode_ms = if account_for_every_call {
            usage["apiDurationMs"]
                .as_i64()
                .filter(|&duration| duration <= timing.ended_ms - waiting_ms)
                .and_then(|duration| duration.checked_sub(timing.total_wait_ms?))
        } else {
            None
        };
        (Some(ttft_ms), decode_ms)
    }
}

pub(super) fn model_stream<'a>(update: &Value, meta: &'a Value) -> Option<(&'a str, ModelStream)> {
    if !matches!(
        update["sessionUpdate"].as_str(),
        Some("agent_message_chunk" | "agent_thought_chunk")
    ) || meta["isReplay"].as_bool() == Some(true)
    {
        return None;
    }
    let prompt_id = meta["promptId"].as_str().filter(|id| !id.is_empty())?;
    Some((
        prompt_id,
        ModelStream {
            started_ms: meta["streamStartMs"].as_i64()?,
            chunk_ms: meta["agentTimestampMs"].as_i64()?,
        },
    ))
}
