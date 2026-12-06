use super::{node_key, resolve_family_links, FamilyMember, SessionLineage};

fn member(session_id: &str, started_at: &str, chain: &[&str], links: &[&str]) -> FamilyMember {
    FamilyMember {
        session_id: session_id.to_string(),
        started_at: started_at.to_string(),
        ended_at: started_at.to_string(),
        lineage: SessionLineage {
            chain: chain.iter().map(|uuid| node_key(uuid)).collect(),
            links: links.iter().map(|uuid| node_key(uuid)).collect(),
            times: Vec::new(),
        },
    }
}

#[test]
fn shorter_pure_prefix_copy_folds_into_the_longer_session() {
    let links = resolve_family_links(&[
        member("original", "2026-09-01T10:00:00Z", &["u1", "u2"], &[]),
        member(
            "resumed",
            "2026-09-01T11:00:00Z",
            &["u1", "u2", "u3", "u4"],
            &[],
        ),
    ]);

    assert_eq!(
        links.folded_into.get("original").map(String::as_str),
        Some("resumed")
    );
    assert!(!links.folded_into.contains_key("resumed"));
    assert!(links.branch_parent.is_empty());
}

#[test]
fn identical_copies_keep_exactly_one_entry() {
    let links = resolve_family_links(&[
        member("a", "2026-09-01T10:00:00Z", &["u1", "u2"], &[]),
        member("b", "2026-09-01T10:05:00Z", &["u1", "u2"], &[]),
    ]);

    assert_eq!(links.folded_into.len(), 1);
    let (folded, target) = links.folded_into.iter().next().unwrap();
    assert_ne!(folded, target);
}

#[test]
fn parent_uuid_fork_stays_visible_as_a_branch_of_the_older_session() {
    let links = resolve_family_links(&[
        member("main", "2026-09-01T10:00:00Z", &["u1", "u2", "u3"], &[]),
        member(
            "fork",
            "2026-09-01T12:00:00Z",
            &["u1", "u2", "x3", "x4"],
            &[],
        ),
    ]);

    assert!(links.folded_into.is_empty());
    assert_eq!(
        links.branch_parent.get("fork").map(String::as_str),
        Some("main")
    );
    assert!(!links.branch_parent.contains_key("main"));
}

#[test]
fn branch_picks_the_deepest_shared_history_among_older_sessions() {
    let links = resolve_family_links(&[
        member("main", "2026-09-01T10:00:00Z", &["u1", "u2", "u3"], &[]),
        member(
            "first-fork",
            "2026-09-01T11:00:00Z",
            &["u1", "u2", "f3", "f4"],
            &[],
        ),
        member(
            "nested",
            "2026-09-01T12:00:00Z",
            &["u1", "u2", "f3", "n4"],
            &[],
        ),
    ]);

    assert_eq!(
        links.branch_parent.get("first-fork").map(String::as_str),
        Some("main")
    );
    assert_eq!(
        links.branch_parent.get("nested").map(String::as_str),
        Some("first-fork")
    );
}

#[test]
fn compaction_logical_parent_joins_a_family_with_a_different_root() {
    let links = resolve_family_links(&[
        member("before", "2026-09-01T10:00:00Z", &["u1", "u2", "u3"], &[]),
        member("after", "2026-09-01T11:00:00Z", &["c1", "c2"], &["u2"]),
    ]);

    assert!(links.folded_into.is_empty());
    assert_eq!(
        links.branch_parent.get("after").map(String::as_str),
        Some("before")
    );
}

#[test]
fn compaction_continuation_from_the_old_tail_is_not_a_branch() {
    // 压缩后另起一份接着写，旧会话停在逻辑父节点那里没再往下：同一条线的延续，没有分叉。
    let links = resolve_family_links(&[
        member("before", "2026-09-01T10:00:00Z", &["u1", "u2", "u3"], &[]),
        member("after", "2026-09-01T11:00:00Z", &["c1", "c2"], &["u3"]),
    ]);

    assert!(links.folded_into.is_empty());
    assert!(links.branch_parent.is_empty());
}

#[test]
fn branch_parent_does_not_flip_when_another_member_joins_or_leaves() {
    let main = timed(
        "main",
        "2026-09-01T10:00:00Z",
        &[
            ("u1", "2026-09-01T10:00:00Z"),
            ("u2", "2026-09-01T10:01:00Z"),
            ("u3", "2026-09-01T10:02:00Z"),
        ],
    );
    let fork = timed(
        "fork",
        "2026-09-01T10:00:00Z",
        &[
            ("u1", "2026-09-01T10:00:00Z"),
            ("u2", "2026-09-01T10:01:00Z"),
            ("x3", "2026-09-01T10:30:00Z"),
        ],
    );
    // 第三份也带着 main 的 u3（但不是 main 的前缀副本），main 在全家里就没有独有消息了；
    // fork 与 main 谁先谁后不该因此改变。
    let sibling = timed(
        "sibling",
        "2026-09-01T10:00:00Z",
        &[
            ("u1", "2026-09-01T10:00:00Z"),
            ("s2", "2026-09-01T10:40:00Z"),
            ("u3", "2026-09-01T10:02:00Z"),
        ],
    );

    let pair = resolve_family_links(&[main.clone(), fork.clone()]);
    let trio = resolve_family_links(&[main, fork, sibling]);

    assert_eq!(
        pair.branch_parent.get("fork").map(String::as_str),
        Some("main")
    );
    assert_eq!(
        trio.branch_parent.get("fork").map(String::as_str),
        Some("main")
    );
}

#[test]
fn split_session_parts_merge_in_message_order_whatever_the_file_order() {
    let mut early = SessionLineage::default();
    early.push_node("u1", "2026-09-01T10:00:00Z");
    early.push_node("u2", "2026-09-01T10:01:00Z");
    let mut late = SessionLineage::default();
    late.push_node("u3", "2026-09-01T10:02:00Z");
    late.push_node("u4", "2026-09-01T10:03:00Z");

    let merged = SessionLineage::merge_parts([&late, &early]);

    assert_eq!(
        merged.chain,
        ["u1", "u2", "u3", "u4"].map(node_key).to_vec()
    );
    assert_eq!(merged, SessionLineage::merge_parts([&early, &late]));
}

#[test]
fn unrelated_sessions_get_no_links() {
    let links = resolve_family_links(&[
        member("a", "2026-09-01T10:00:00Z", &["a1", "a2"], &[]),
        member("b", "2026-09-01T11:00:00Z", &["b1"], &[]),
    ]);

    assert!(links.folded_into.is_empty());
    assert!(links.branch_parent.is_empty());
}

#[test]
fn a_branch_never_points_at_a_folded_copy() {
    let links = resolve_family_links(&[
        member("stub", "2026-09-01T09:00:00Z", &["u1"], &[]),
        member("main", "2026-09-01T10:00:00Z", &["u1", "u2", "u3"], &[]),
        member("fork", "2026-09-01T12:00:00Z", &["u1", "x2"], &[]),
    ]);

    assert_eq!(
        links.folded_into.get("stub").map(String::as_str),
        Some("main")
    );
    assert_eq!(
        links.branch_parent.get("fork").map(String::as_str),
        Some("main")
    );
}

#[test]
fn lineage_merge_keeps_first_occurrence_and_drops_links_into_own_chain() {
    let mut lineage = SessionLineage::default();
    lineage.push_node("u1", "");
    lineage.push_node("u2", "");
    let mut suffix = SessionLineage::default();
    suffix.push_node("u2", "");
    suffix.push_node("u3", "");
    suffix.push_link("u1");
    suffix.push_link("elsewhere");

    lineage.extend(&suffix);

    assert_eq!(
        lineage.chain,
        vec![node_key("u1"), node_key("u2"), node_key("u3")]
    );
    assert_eq!(lineage.links, vec![node_key("elsewhere")]);
    assert_eq!(lineage.root(), node_key("u1"));
}

fn timed(session_id: &str, started_at: &str, nodes: &[(&str, &str)]) -> FamilyMember {
    let mut lineage = SessionLineage::default();
    for (uuid, timestamp) in nodes {
        lineage.push_node(uuid, timestamp);
    }
    FamilyMember {
        session_id: session_id.to_string(),
        started_at: started_at.to_string(),
        ended_at: started_at.to_string(),
        lineage,
    }
}

#[test]
fn fork_with_copied_start_time_is_ordered_by_its_own_history() {
    // 分叉文件把共享历史连时间一起抄过来，开始时间相同；按 id 排 "a-fork" 还在前面。
    let links = resolve_family_links(&[
        timed(
            "z-main",
            "2026-09-01T10:00:00Z",
            &[
                ("u1", "2026-09-01T10:00:00Z"),
                ("u2", "2026-09-01T10:01:00Z"),
                ("u3", "2026-09-01T10:02:00Z"),
            ],
        ),
        timed(
            "a-fork",
            "2026-09-01T10:00:00Z",
            &[
                ("u1", "2026-09-01T10:00:00Z"),
                ("u2", "2026-09-01T10:01:00Z"),
                ("x3", "2026-09-01T10:30:00Z"),
            ],
        ),
    ]);

    assert_eq!(
        links.branch_parent.get("a-fork").map(String::as_str),
        Some("z-main")
    );
    assert!(!links.branch_parent.contains_key("z-main"));
}

#[test]
fn lineage_times_stay_aligned_with_the_chain_across_merges() {
    let mut lineage = SessionLineage::default();
    lineage.push_node("u1", "2026-09-01T10:00:00Z");
    lineage.push_node("u1", "2026-09-01T11:00:00Z");
    let mut suffix = SessionLineage::default();
    suffix.push_node("u2", "not a time");
    suffix.push_node("u3", "2026-09-01T10:00:02Z");
    lineage.extend(&suffix);

    let start = 1_788_256_800;
    assert_eq!(lineage.times, vec![start, 0, start + 2]);
    assert_eq!(lineage.chain.len(), lineage.times.len());
    assert_eq!(SessionLineage::from_json(&lineage.to_json()), lineage);
}
