//! 会话族谱：同一棵消息树在不同会话文件里的副本与分叉。
//!
//! Claude Code 的每行消息带 `uuid` / `parentUuid`；续聊或分叉时会把旧历史原样抄进新文件，
//! 压缩边界另用 `logicalParentUuid` 指回压缩前的最后一条。这里只认这两种明确证据：
//!
//! - 同一个根 UUID，或经压缩边界指回彼此的会话，归为一个家族（并查集）。
//! - 家族里一份会话的消息链是另一份的纯前缀：它是副本，折叠进较长的那份，目录不再单列。
//! - 其余成员与更早的成员共享一段历史后分开：它是分支（`branch`），挂到共享历史最深的那份。
//!
//! 链上只存 UUID 的 64 位指纹，不存正文。结果写进 `conversation_sessions.folded_into` 与
//! `branch_parent` 两列，每轮目录刷新按库里的链整份重算，所以未变化的文件也会参与。

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use rusqlite::{params, params_from_iter, Connection};
use serde::{Deserialize, Serialize};

use crate::domain::Source;

use super::merge::fnv1a64;
use super::normalize::compare_timestamps;

#[cfg(test)]
#[path = "lineage_test.rs"]
mod tests;

/// 一场会话的主线消息链（按文件顺序）与指向链外的压缩逻辑父节点。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SessionLineage {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) chain: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) links: Vec<String>,
    /// 与 `chain` 对齐的消息时间（Unix 秒，0 为未知）。分叉时共享段原样带着旧时间，
    /// 谁先分出去只能看各自第一条独有消息的时间。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) times: Vec<i64>,
}

pub(crate) fn node_key(uuid: &str) -> String {
    format!("{:016x}", fnv1a64(uuid.as_bytes()))
}

impl SessionLineage {
    pub(crate) fn is_empty(&self) -> bool {
        self.chain.is_empty() && self.links.is_empty()
    }

    pub(crate) fn root(&self) -> String {
        self.chain.first().cloned().unwrap_or_default()
    }

    pub(crate) fn push_node(&mut self, uuid: &str, timestamp: &str) {
        if uuid.is_empty() {
            return;
        }
        let key = node_key(uuid);
        self.links.retain(|link| link != &key);
        if !self.chain.contains(&key) {
            self.times.resize(self.chain.len(), 0);
            self.chain.push(key);
            self.times.push(
                chrono::DateTime::parse_from_rfc3339(timestamp)
                    .map(|time| time.timestamp())
                    .unwrap_or(0),
            );
        }
    }

    pub(crate) fn push_link(&mut self, uuid: &str) {
        if uuid.is_empty() {
            return;
        }
        let key = node_key(uuid);
        if !self.chain.contains(&key) && !self.links.contains(&key) {
            self.links.push(key);
        }
    }

    /// 追加另一段（后缀增量或同会话的另一个文件），保留首次出现的顺序。
    pub(crate) fn extend(&mut self, other: &SessionLineage) {
        let mut seen = self.chain.iter().cloned().collect::<HashSet<_>>();
        self.times.resize(self.chain.len(), 0);
        for (index, key) in other.chain.iter().enumerate() {
            if seen.insert(key.clone()) {
                self.chain.push(key.clone());
                self.times
                    .push(other.times.get(index).copied().unwrap_or_default());
            }
        }
        for key in &other.links {
            if !self.links.contains(key) {
                self.links.push(key.clone());
            }
        }
        self.links.retain(|link| !seen.contains(link));
    }

    /// 同一场会话分在多个文件里时，按各段第一条已知时间排好再接，不依赖文件的读取顺序。
    pub(crate) fn merge_parts<'a>(parts: impl IntoIterator<Item = &'a SessionLineage>) -> Self {
        let mut parts = parts.into_iter().collect::<Vec<_>>();
        parts.sort_by_key(|part| {
            part.times
                .iter()
                .copied()
                .find(|time| *time > 0)
                .unwrap_or(i64::MAX)
        });
        let mut merged = Self::default();
        for part in parts {
            merged.extend(part);
        }
        merged
    }

    pub(crate) fn to_json(&self) -> String {
        if self.is_empty() {
            return String::new();
        }
        serde_json::to_string(self).unwrap_or_default()
    }

    pub(crate) fn from_json(json: &str) -> Self {
        if json.is_empty() {
            return Self::default();
        }
        serde_json::from_str(json).unwrap_or_default()
    }
}

#[derive(Debug, Clone)]
pub(crate) struct FamilyMember {
    pub(crate) session_id: String,
    pub(crate) started_at: String,
    pub(crate) ended_at: String,
    pub(crate) lineage: SessionLineage,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct FamilyLinks {
    /// 纯前缀副本 → 保留下来的那份。
    pub(crate) folded_into: BTreeMap<String, String>,
    /// 分支 → 与它共享历史最深的更早会话。
    pub(crate) branch_parent: BTreeMap<String, String>,
}

pub(crate) fn resolve_family_links(members: &[FamilyMember]) -> FamilyLinks {
    let mut positions = HashMap::<&str, Vec<(usize, usize)>>::new();
    for (index, member) in members.iter().enumerate() {
        for (position, key) in member.lineage.chain.iter().enumerate() {
            positions
                .entry(key.as_str())
                .or_default()
                .push((index, position));
        }
    }
    let mut families = UnionFind::new(members.len());
    for (index, member) in members.iter().enumerate() {
        if let Some(root) = member.lineage.chain.first() {
            for (other, _) in positions.get(root.as_str()).into_iter().flatten() {
                families.union(index, *other);
            }
        }
        for link in &member.lineage.links {
            for (other, _) in positions.get(link.as_str()).into_iter().flatten() {
                families.union(index, *other);
            }
        }
    }
    let mut groups = BTreeMap::<usize, Vec<usize>>::new();
    for (index, member) in members.iter().enumerate() {
        if !member.lineage.chain.is_empty() {
            groups.entry(families.find(index)).or_default().push(index);
        }
    }

    let mut links = FamilyLinks::default();
    for group in groups.into_values().filter(|group| group.len() > 1) {
        resolve_group(members, &group, &mut links);
    }
    links
}

fn resolve_group(members: &[FamilyMember], group: &[usize], links: &mut FamilyLinks) {
    let is_older = |left: usize, right: usize| is_older(&members[left], &members[right]);
    let mut by_length = group.to_vec();
    by_length.sort_by(|&left, &right| {
        let (left, right) = (&members[left], &members[right]);
        right
            .lineage
            .chain
            .len()
            .cmp(&left.lineage.chain.len())
            .then_with(|| compare_timestamps(&right.ended_at, &left.ended_at))
            .then_with(|| left.session_id.cmp(&right.session_id))
    });
    let mut folded = BTreeSet::new();
    for (rank, &candidate) in by_length.iter().enumerate() {
        let chain = &members[candidate].lineage.chain;
        let keeper = by_length[..rank].iter().copied().find(|&keeper| {
            !folded.contains(&keeper) && members[keeper].lineage.chain.starts_with(chain)
        });
        if let Some(keeper) = keeper {
            folded.insert(candidate);
            links.folded_into.insert(
                members[candidate].session_id.clone(),
                members[keeper].session_id.clone(),
            );
        }
    }

    let kept = group
        .iter()
        .copied()
        .filter(|index| !folded.contains(index))
        .collect::<Vec<_>>();
    for &child in &kept {
        let parent = kept
            .iter()
            .copied()
            .filter(|&parent| parent != child && is_older(parent, child))
            .filter(|&parent| !continues_after_compaction(&members[child], &members[parent]))
            .map(|parent| (shared_depth(&members[child], &members[parent]), parent))
            .filter(|(depth, _)| *depth > 0)
            .max_by(|(left_depth, left), (right_depth, right)| {
                left_depth
                    .cmp(right_depth)
                    .then_with(|| is_older(*left, *right).cmp(&false))
            });
        if let Some((_, parent)) = parent {
            links.branch_parent.insert(
                members[child].session_id.clone(),
                members[parent].session_id.clone(),
            );
        }
    }
}

/// 共享历史的深度：链的公共前缀，或压缩边界指到对方链上的位置。
fn shared_depth(child: &FamilyMember, parent: &FamilyMember) -> usize {
    let prefix = child
        .lineage
        .chain
        .iter()
        .zip(&parent.lineage.chain)
        .take_while(|(left, right)| left == right)
        .count();
    let logical = child
        .lineage
        .links
        .iter()
        .filter_map(|link| parent.lineage.chain.iter().position(|key| key == link))
        .map(|position| position + 1)
        .max()
        .unwrap_or(0);
    prefix.max(logical)
}

/// 压缩后另起一份接着写：链上不共享任何前缀，只靠逻辑父节点指回对方链尾，
/// 对方在那之后也没再往下写。这是同一条线的延续，不是分叉。
fn continues_after_compaction(child: &FamilyMember, parent: &FamilyMember) -> bool {
    let chain = &parent.lineage.chain;
    let Some(tail) = chain.last() else {
        return false;
    };
    child.lineage.chain.first() != chain.first()
        && child.lineage.links.contains(tail)
        && !child
            .lineage
            .links
            .iter()
            .any(|link| chain[..chain.len() - 1].contains(link))
}

/// 两两比较，只看这一对自己的证据，不随家族里别的成员出现或消失而翻转：
/// 先比开始时间；分叉副本连开始时间都抄了旧的，再比两边在分叉点之后第一条消息的时间，最后比 id。
fn is_older(left: &FamilyMember, right: &FamilyMember) -> bool {
    let fork = left
        .lineage
        .chain
        .iter()
        .zip(&right.lineage.chain)
        .take_while(|(left, right)| left == right)
        .count();
    let fork_time = |member: &FamilyMember| {
        member
            .lineage
            .times
            .get(fork)
            .copied()
            .filter(|time| *time > 0)
    };
    let diverged = match (fork_time(left), fork_time(right)) {
        (Some(left), Some(right)) => left.cmp(&right),
        _ => std::cmp::Ordering::Equal,
    };
    let started = match (left.started_at.is_empty(), right.started_at.is_empty()) {
        (false, true) => std::cmp::Ordering::Less,
        (true, false) => std::cmp::Ordering::Greater,
        _ => compare_timestamps(&left.started_at, &right.started_at),
    };
    started
        .then(diverged)
        .then_with(|| left.session_id.cmp(&right.session_id))
        .is_lt()
}

struct UnionFind {
    parents: Vec<usize>,
}

impl UnionFind {
    fn new(size: usize) -> Self {
        Self {
            parents: (0..size).collect(),
        }
    }

    fn find(&mut self, index: usize) -> usize {
        let mut root = index;
        while self.parents[root] != root {
            root = self.parents[root];
        }
        let mut current = index;
        while self.parents[current] != root {
            let next = self.parents[current];
            self.parents[current] = root;
            current = next;
        }
        root
    }

    fn union(&mut self, left: usize, right: usize) {
        let (left, right) = (self.find(left), self.find(right));
        if left != right {
            self.parents[left.max(right)] = left.min(right);
        }
    }
}

/// 一个来源的族谱整份重算并写回。只看顶层、源文件仍在、带消息链的会话。
/// 清空与重写在一个保存点里完成，别的连接不会读到折叠副本短暂回到目录的中间态。
pub(crate) fn refresh_family_links(conn: &Connection, source: Source) -> Result<(), String> {
    conn.execute_batch("SAVEPOINT family_links")
        .map_err(|error| error.to_string())?;
    match write_family_links(conn, source) {
        Ok(()) => conn
            .execute_batch("RELEASE family_links")
            .map_err(|error| error.to_string()),
        Err(error) => {
            let _ = conn.execute_batch("ROLLBACK TO family_links; RELEASE family_links");
            Err(error)
        }
    }
}

/// 族谱的输入面：能参与成家的会话有几场。会话行重写时调用方已知有变化，
/// 这里只用来察觉源文件消失（标不可用）这类不经重写的变化。
pub(crate) fn family_member_count(conn: &Connection, source: Source) -> Result<i64, String> {
    conn.query_row(
        &format!("SELECT COUNT(*) FROM conversation_sessions WHERE {MEMBER_FILTER}"),
        params![source.as_str()],
        |row| row.get(0),
    )
    .map_err(|error| error.to_string())
}

/// 折叠副本 → 它折进去的那场会话。副本上自报的子会话、用量都要算到后者头上。
pub(crate) fn folded_copies(
    conn: &Connection,
    source: &str,
) -> Result<BTreeMap<String, String>, String> {
    let mut statement = conn
        .prepare(
            "SELECT session_id, folded_into FROM conversation_sessions
             WHERE source = ?1 AND folded_into != ''",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(params![source], |row| Ok((row.get(0)?, row.get(1)?)))
        .map_err(|error| error.to_string())?
        .collect::<Result<BTreeMap<_, _>, _>>()
        .map_err(|error| error.to_string());
    rows
}

fn write_family_links(conn: &Connection, source: Source) -> Result<(), String> {
    conn.execute(
        "UPDATE conversation_sessions SET folded_into = '', branch_parent = ''
         WHERE source = ?1 AND (folded_into != '' OR branch_parent != '')",
        params![source.as_str()],
    )
    .map_err(|error| error.to_string())?;
    let roots = candidate_roots(conn, source)?;
    if roots.is_empty() {
        return Ok(());
    }
    let members = load_members(conn, source, &roots)?;
    let links = resolve_family_links(&members);
    let mut fold = conn
        .prepare(
            "UPDATE conversation_sessions SET folded_into = ?3
             WHERE source = ?1 AND session_id = ?2",
        )
        .map_err(|error| error.to_string())?;
    for (session_id, target) in &links.folded_into {
        fold.execute(params![source.as_str(), session_id, target])
            .map_err(|error| error.to_string())?;
    }
    let mut branch = conn
        .prepare(
            "UPDATE conversation_sessions SET branch_parent = ?3
             WHERE source = ?1 AND session_id = ?2",
        )
        .map_err(|error| error.to_string())?;
    for (session_id, parent) in &links.branch_parent {
        branch
            .execute(params![source.as_str(), session_id, parent])
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

const MEMBER_FILTER: &str =
    "source = ?1 AND is_top_level = 1 AND file_available = 1 AND lineage_root != ''";

/// 只有可能成家的根才需要读链：根重复的，以及经压缩边界指出去或被指到的会话的根。
/// 被指到的那一侧一次查完：所有逻辑父节点合成一个集合，与各会话的链做一次连接。
fn candidate_roots(conn: &Connection, source: Source) -> Result<BTreeSet<String>, String> {
    let mut roots = query_strings(
        conn,
        &format!(
            "SELECT lineage_root FROM conversation_sessions WHERE {MEMBER_FILTER}
             GROUP BY lineage_root HAVING COUNT(*) > 1"
        ),
        &[source.as_str().to_string()],
    )?
    .into_iter()
    .collect::<BTreeSet<_>>();
    let mut statement = conn
        .prepare(&format!(
            "SELECT lineage_root, lineage_json FROM conversation_sessions
             WHERE {MEMBER_FILTER} AND instr(lineage_json, '\"links\"') > 0"
        ))
        .map_err(|error| error.to_string())?;
    let linked = statement
        .query_map(params![source.as_str()], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    let mut targets = BTreeSet::new();
    for (root, json) in linked {
        roots.insert(root);
        targets.extend(SessionLineage::from_json(&json).links);
    }
    if !targets.is_empty() {
        let targets = serde_json::to_string(&targets).map_err(|error| error.to_string())?;
        roots.extend(query_strings(
            conn,
            &format!(
                "SELECT DISTINCT lineage_root FROM conversation_sessions,
                        json_each(CASE WHEN json_valid(lineage_json) THEN lineage_json ELSE '{{}}' END,
                                  '$.chain') AS node
                 WHERE {MEMBER_FILTER}
                   AND node.value IN (SELECT value FROM json_each(?2))"
            ),
            &[source.as_str().to_string(), targets],
        )?);
    }
    Ok(roots)
}

fn load_members(
    conn: &Connection,
    source: Source,
    roots: &BTreeSet<String>,
) -> Result<Vec<FamilyMember>, String> {
    let roots = roots.iter().cloned().collect::<Vec<_>>();
    let mut members = Vec::new();
    for chunk in roots.chunks(400) {
        let placeholders = (0..chunk.len())
            .map(|index| format!("?{}", index + 2))
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "SELECT session_id, started_at, ended_at, lineage_json FROM conversation_sessions
             WHERE {MEMBER_FILTER} AND lineage_root IN ({placeholders})
             ORDER BY session_id"
        );
        let mut values = vec![source.as_str().to_string()];
        values.extend(chunk.iter().cloned());
        let mut statement = conn.prepare(&sql).map_err(|error| error.to_string())?;
        let rows = statement
            .query_map(params_from_iter(values.iter()), |row| {
                Ok(FamilyMember {
                    session_id: row.get(0)?,
                    started_at: row.get(1)?,
                    ended_at: row.get(2)?,
                    lineage: SessionLineage::from_json(&row.get::<_, String>(3)?),
                })
            })
            .map_err(|error| error.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())?;
        members.extend(rows);
    }
    Ok(members)
}

fn query_strings(conn: &Connection, sql: &str, values: &[String]) -> Result<Vec<String>, String> {
    let mut statement = conn.prepare(sql).map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(params_from_iter(values.iter()), |row| {
            row.get::<_, String>(0)
        })
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string());
    rows
}

/// 目录提交时整份写入一场会话的链（空链也写，旧值随之清掉）。
pub(crate) fn store_session_lineage(
    conn: &Connection,
    source: Source,
    session_id: &str,
    lineage: &SessionLineage,
) -> Result<(), String> {
    conn.execute(
        "UPDATE conversation_sessions SET lineage_root = ?3, lineage_json = ?4
         WHERE source = ?1 AND session_id = ?2",
        params![
            source.as_str(),
            session_id,
            lineage.root(),
            lineage.to_json()
        ],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

/// 增量追加后把新后缀的链接到库里已有的链上。
pub(crate) fn append_session_lineage(
    conn: &Connection,
    source: Source,
    session_id: &str,
    suffix: &SessionLineage,
) -> Result<(), String> {
    if suffix.is_empty() {
        return Ok(());
    }
    let stored = conn
        .query_row(
            "SELECT lineage_json FROM conversation_sessions WHERE source = ?1 AND session_id = ?2",
            params![source.as_str(), session_id],
            |row| row.get::<_, String>(0),
        )
        .map_err(|error| error.to_string())?;
    let mut lineage = SessionLineage::from_json(&stored);
    lineage.extend(suffix);
    store_session_lineage(conn, source, session_id, &lineage)
}
