use std::collections::BTreeSet;

use crate::domain::{
    GlobalInstructionFile, GlobalInstructionSourceRow, InstructionCrossDiff, InstructionEntryKind,
    InstructionLoadStatus,
};

use super::terms;

const DIFF_CAP: usize = 12;

/// 已加载正文里的主题词：有的来源有、有的来源没有。没有正文的来源不参与，避免把「未创建」说成缺失。
pub fn collect(sources: &[GlobalInstructionSourceRow]) -> Vec<InstructionCrossDiff> {
    let parties: Vec<Party> = sources.iter().filter_map(party_of).collect();
    if parties.len() < 2 {
        return Vec::new();
    }
    let mut themes = BTreeSet::new();
    for party in &parties {
        themes.extend(party.keys.iter().cloned());
    }
    let mut diffs: Vec<InstructionCrossDiff> = themes
        .into_iter()
        .filter_map(|theme| gap(&theme, &parties))
        .collect();
    diffs.sort_by(|a, b| {
        b.theme
            .chars()
            .count()
            .cmp(&a.theme.chars().count())
            .then_with(|| a.theme.cmp(&b.theme))
    });
    diffs.truncate(DIFF_CAP);
    diffs.sort_by(|a, b| a.theme.cmp(&b.theme));
    diffs
}

struct Party {
    application: String,
    keys: BTreeSet<String>,
}

fn party_of(row: &GlobalInstructionSourceRow) -> Option<Party> {
    let mut keys = BTreeSet::new();
    for file in &row.files {
        if is_loaded_text(file) {
            keys.extend(terms::keywords(&file.content));
        }
    }
    if keys.is_empty() {
        return None;
    }
    Some(Party {
        application: row.application.clone(),
        keys,
    })
}

fn is_loaded_text(file: &GlobalInstructionFile) -> bool {
    file.kind == InstructionEntryKind::File
        && file.load_status == InstructionLoadStatus::Loaded
        && !file.content.is_empty()
}

fn gap(theme: &str, parties: &[Party]) -> Option<InstructionCrossDiff> {
    let mut present_in = Vec::new();
    let mut absent_in = Vec::new();
    for party in parties {
        if party.keys.contains(theme) {
            present_in.push(party.application.clone());
        } else {
            absent_in.push(party.application.clone());
        }
    }
    if present_in.is_empty() || absent_in.is_empty() {
        return None;
    }
    present_in.sort();
    absent_in.sort();
    Some(InstructionCrossDiff {
        theme: theme.to_string(),
        present_in,
        absent_in,
    })
}
