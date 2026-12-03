use crate::domain::{work_notes_language, WORK_NOTES_LANG_EN};

pub struct SessionSummary {
    pub project: String,
    pub title: String,
    pub summary: String,
}

pub fn map_prompt(compressed: &str, language: &str) -> String {
    if work_notes_language(language) == WORK_NOTES_LANG_EN {
        return format!(
            "Summarize the session below in one English sentence. Output JSON only: {{\"summary\":\"...\"}}. No other text.\n\n{compressed}"
        );
    }
    format!(
        "请用一句中文概括下面这个会话做了什么。只输出 JSON：{{\"summary\":\"...\"}}，不要其它文字。\n\n{compressed}"
    )
}

pub fn reduce_prompt(summaries: &[SessionSummary], extra: &str, language: &str) -> String {
    let english = work_notes_language(language) == WORK_NOTES_LANG_EN;
    let mut body = if english {
        String::from(
            "Below are one-sentence summaries of sessions over a period. Write an English work summary. Output JSON only, no other text.\n\
Use 3 to 6 entries, decided by how much happened. Do not pad.\n\
Shape: {\"headline\":\"one sentence on the main thread\",\"entries\":[{\"title\":\"short title\",\"detail\":\"one sentence\",\"project\":\"directory name\"}],\"closing\":\"one closing sentence\"}\n\n\
Summaries:\n",
        )
    } else {
        String::from(
            "下面是一段时间内各会话的一句话摘要。请汇总成中文工作纪要，只输出 JSON，不要其它文字。\n\
条目数量 3 到 6，按内容多少自己决定，不要硬凑。\n\
结构：{\"headline\":\"一句话概括这段时间的主线\",\"entries\":[{\"title\":\"小标题\",\"detail\":\"一句话说明\",\"project\":\"目录名\"}],\"closing\":\"一句收尾\"}\n\n\
摘要：\n",
        )
    };
    for (index, item) in summaries.iter().enumerate() {
        if english {
            body.push_str(&format!(
                "{}. [{}] {}: {}\n",
                index + 1,
                item.project,
                item.title,
                item.summary
            ));
        } else {
            body.push_str(&format!(
                "{}. [{}] {}：{}\n",
                index + 1,
                item.project,
                item.title,
                item.summary
            ));
        }
    }
    let extra = extra.trim();
    if !extra.is_empty() {
        if english {
            body.push_str("\nSupplementary instructions:\n");
        } else {
            body.push_str("\n补充指令：\n");
        }
        body.push_str(extra);
        body.push('\n');
    }
    body
}
