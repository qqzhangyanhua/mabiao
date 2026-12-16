use std::collections::{BTreeMap, BTreeSet};

use crate::domain::{
    ReportAnnualDialogue, ReportCatchphrase, ReportIntentCount, ReportPromptStyleProfile,
    ReportRecurringPhrase, ReportUserIntent,
};

fn intent_for_phrase(id: &str) -> Option<ReportUserIntent> {
    use ReportUserIntent::*;
    match id {
        "zh_plan_first" | "zh_dont_edit_yet" | "zh_look_first" | "en_plan_first" => Some(PlanFirst),
        "zh_minimal_change" | "zh_keep_unchanged" | "en_minimal_change" | "en_dont_break" => {
            Some(LimitScope)
        }
        "zh_run_tests" | "zh_add_tests" | "en_run_tests" => Some(Verify),
        "zh_debug" | "zh_why" | "en_why_does" => Some(Investigate),
        "zh_simpler_way" | "zh_refactor" | "en_clean_up" => Some(Simplify),
        "zh_help_look" | "zh_help_check" | "zh_confirm_again" | "en_double_check" => Some(Review),
        "zh_direct_edit" => Some(Implement),
        _ => None,
    }
}

#[derive(Default)]
pub(super) struct AnnualDialogue {
    sessions: u32,
    longest: u32,
    intents: BTreeMap<ReportUserIntent, u32>,
}

impl AnnualDialogue {
    // 一场会话允许多个意图。同类表达无论重复几轮、用了几种说法，都只计一场。
    pub(super) fn record(&mut self, phrases: &BTreeSet<&str>, turns: usize) {
        self.sessions += 1;
        self.longest = self.longest.max(turns as u32);
        let intents: BTreeSet<_> = phrases
            .iter()
            .filter_map(|id| intent_for_phrase(id))
            .collect();
        for intent in intents {
            *self.intents.entry(intent).or_default() += 1;
        }
    }

    pub(super) fn finish(
        self,
        style: &ReportPromptStyleProfile,
        catchphrases: &[ReportCatchphrase],
    ) -> ReportAnnualDialogue {
        let mut top_intents: Vec<_> = self
            .intents
            .into_iter()
            .filter(|(_, count)| *count >= 2)
            .map(|(intent, sessions)| ReportIntentCount { intent, sessions })
            .collect();
        top_intents.sort_by_key(|row| std::cmp::Reverse(row.sessions));
        top_intents.truncate(3);
        let recurring_phrase = catchphrases
            .iter()
            .filter(|phrase| phrase.session_count >= 2)
            .max_by_key(|phrase| (phrase.session_count, phrase.count))
            .map(|phrase| ReportRecurringPhrase {
                label: phrase.text.privacy.clone(),
                turns: phrase.count,
                sessions: phrase.session_count,
            });
        ReportAnnualDialogue {
            sessions: self.sessions,
            user_turns: style.kept_turn_count,
            question_pct: style.question_pct,
            polite_pct: style.polite_pct,
            avg_prompt_chars: style.avg_prompt_chars,
            longest_session_turns: self.longest,
            recurring_phrase,
            top_intents,
        }
    }
}
