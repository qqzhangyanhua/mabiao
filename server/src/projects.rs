//! 项目归并：优先按 git remote，没有就按目录名兜底，同时保留各设备上的原始路径。

use sqlx::PgConnection;

use crate::error::AppError;

/// 归并键与展示名。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectKey {
    pub key: String,
    pub name: String,
    /// 归一后的 remote（`host/owner/repo`）；目录兜底时为空。
    pub git_remote: Option<String>,
}

/// 把 `git@github.com:Owner/Repo.git`、`https://user:token@github.com/owner/repo/`、
/// `ssh://git@github.com:22/owner/repo.git` 都归一成 `github.com/owner/repo`。
///
/// 凭证、协议、端口、大小写、`.git` 后缀都不进结果。本地路径形式的 remote
/// （`/srv/git/x.git`、`file://…`）在别人机器上没有意义，返回 `None` 交给目录兜底。
pub fn normalize_git_remote(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let (host, path) = if let Some((scheme, rest)) = raw.split_once("://") {
        if scheme.eq_ignore_ascii_case("file") {
            return None;
        }
        let (authority, path) = rest.split_once('/')?;
        let authority = decode_percent_at(authority);
        let host_port = authority
            .rsplit_once('@')
            .map_or(authority.as_str(), |(_, host)| host);
        let host = host_port.split(':').next()?.to_string();
        (host, path.to_string())
    } else {
        // scp 形式：[user@]host:path
        let (left, path) = raw.split_once(':')?;
        let host = left.rsplit_once('@').map_or(left, |(_, h)| h);
        if host.len() < 2 || host.contains(['/', '\\']) {
            return None;
        }
        (host.to_string(), path.trim_start_matches('/').to_string())
    };

    let path = path
        .trim_matches('/')
        .trim_end_matches(".git")
        .trim_matches('/');
    if host.is_empty() || path.is_empty() {
        return None;
    }
    Some(format!("{}/{}", host.to_lowercase(), path.to_lowercase()))
}

/// 只还原 authority 里的 `%40`。scp 形式不走这里。
fn decode_percent_at(authority: &str) -> String {
    let mut out = String::with_capacity(authority.len());
    let mut rest = authority;
    while let Some(index) = rest.find('%') {
        out.push_str(&rest[..index]);
        let encoded = &rest.as_bytes()[index..];
        if encoded.len() >= 3
            && encoded[1].eq_ignore_ascii_case(&b'4')
            && encoded[2].eq_ignore_ascii_case(&b'0')
        {
            out.push('@');
            rest = &rest[index + 3..];
        } else {
            out.push('%');
            rest = &rest[index + 1..];
        }
    }
    out.push_str(rest);
    out
}

fn base_name(path: &str) -> Option<&str> {
    path.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .filter(|name| !name.is_empty())
}

/// 推送载荷里的 remote 与目录路径 → 归并键。remote 优先，没有或不可用就用目录名。
pub fn project_key(project_path: &str, git_remote: Option<&str>) -> Option<ProjectKey> {
    if let Some(remote) = git_remote.and_then(normalize_git_remote) {
        let name = remote.rsplit('/').next().unwrap_or(&remote).to_owned();
        return Some(ProjectKey {
            key: format!("git:{remote}"),
            name,
            git_remote: Some(remote),
        });
    }
    base_name(project_path).map(|name| ProjectKey {
        key: format!("dir:{}", name.to_lowercase()),
        name: name.to_owned(),
        git_remote: None,
    })
}

/// 沿 `merged_into` 走到仍然有效的项目，并对沿途的项目行加共享锁直到事务结束。
///
/// 管理员合并时（`project_admin::merge`）对两行加排他锁：在途推送先提交、合并才动手；
/// 合并之后的推送在这里一定读到新的 `merged_into`，不会把数据写进已被合并的项目。
async fn settle(conn: &mut PgConnection, mut id: i64) -> Result<i64, AppError> {
    // 合并保证 merged_into 直指最终目标，正常只走一步；循环是防御，防止并发合并目标时漏跟。
    loop {
        let merged_into: Option<i64> =
            sqlx::query_scalar("SELECT merged_into FROM projects WHERE id = $1 FOR SHARE")
                .bind(id)
                .fetch_one(&mut *conn)
                .await?;
        match merged_into {
            None => return Ok(id),
            Some(target) => id = target,
        }
    }
}

async fn find_or_create(conn: &mut PgConnection, key: &ProjectKey) -> Result<i64, AppError> {
    // 读优先：项目已存在时走普通 SELECT + settle(FOR SHARE)，避免 ON CONFLICT DO UPDATE
    // 在 projects 行上加排他锁把整个团队往同一仓库的并发推送串行化并制造死元组。
    if let Some(id) = sqlx::query_scalar::<_, i64>("SELECT id FROM projects WHERE key = $1")
        .bind(&key.key)
        .fetch_optional(&mut *conn)
        .await?
    {
        return settle(conn, id).await;
    }
    let inserted: Option<i64> = sqlx::query_scalar(
        "INSERT INTO projects (key, name, git_remote) VALUES ($1, $2, $3)
         ON CONFLICT (key) DO NOTHING
         RETURNING id",
    )
    .bind(&key.key)
    .bind(&key.name)
    .bind(&key.git_remote)
    .fetch_optional(&mut *conn)
    .await?;
    let id = match inserted {
        Some(id) => id,
        None => {
            sqlx::query_scalar("SELECT id FROM projects WHERE key = $1")
                .bind(&key.key)
                .fetch_one(&mut *conn)
                .await?
        }
    };
    // 归并键可能属于一个已被管理员合并掉的项目：仍归到合并目标。
    settle(conn, id).await
}

/// 把该设备上的某个路径指向项目。路径原来只有目录兜底项目时，把挂在该路径下的会话与消耗记录一并改指过去：
/// 先推了消耗记录（只有目录兜底）、后推会话（带 remote）的顺序不该让历史记录留在错的项目里。
async fn point_path_at(
    conn: &mut PgConnection,
    device_pk: i64,
    path: &str,
    project_id: i64,
) -> Result<(), AppError> {
    // 读优先：映射已指向同一项目时直接返回，不在 project_paths 上拿 FOR UPDATE 排他锁。
    let current: Option<i64> = sqlx::query_scalar(
        "SELECT project_id FROM project_paths WHERE device_pk = $1 AND path = $2",
    )
    .bind(device_pk)
    .bind(path)
    .fetch_optional(&mut *conn)
    .await?;
    if current == Some(project_id) {
        return Ok(());
    }
    let previous: Option<(i64, Option<String>)> = sqlx::query_as(
        "SELECT pp.project_id, p.git_remote
         FROM project_paths pp JOIN projects p ON p.id = pp.project_id
         WHERE pp.device_pk = $1 AND pp.path = $2 FOR UPDATE OF pp",
    )
    .bind(device_pk)
    .bind(path)
    .fetch_optional(&mut *conn)
    .await?;
    if previous.as_ref().is_some_and(|(id, _)| *id == project_id) {
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO project_paths (device_pk, path, project_id) VALUES ($1, $2, $3)
         ON CONFLICT (device_pk, path) DO UPDATE SET project_id = EXCLUDED.project_id",
    )
    .bind(device_pk)
    .bind(path)
    .bind(project_id)
    .execute(&mut *conn)
    .await?;
    // 只改挂目录兜底项目下的历史。路径换了 remote（重新 clone、改了仓库地址）时，
    // 旧历史仍属于旧的 git 项目，不跟着漂。
    if let Some((previous, None)) = previous {
        for table in ["sessions", "usage_records"] {
            sqlx::query(&format!(
                "UPDATE {table} SET project_id = $1
                 WHERE device_pk = $2 AND project_path = $3 AND project_id = $4"
            ))
            .bind(project_id)
            .bind(device_pk)
            .bind(path)
            .bind(previous)
            .execute(&mut *conn)
            .await?;
        }
    }
    Ok(())
}

/// 给一次推送里的（路径, remote）找到或建出项目，并登记路径映射。
///
/// - 有可用 remote：归到 git 项目，路径改指它。
/// - 没有 remote：路径已有映射就沿用（不把已归到 git 项目的路径降级成目录兜底）；
///   没有映射才按目录名兜底并登记。
/// - 路径为空且没有 remote：没有可归并的线索，返回 `None`。
pub async fn resolve(
    conn: &mut PgConnection,
    device_pk: i64,
    project_path: &str,
    git_remote: Option<&str>,
) -> Result<Option<i64>, AppError> {
    let Some(key) = project_key(project_path, git_remote) else {
        return Ok(None);
    };
    if key.git_remote.is_some() {
        let id = find_or_create(conn, &key).await?;
        if !project_path.is_empty() {
            point_path_at(conn, device_pk, project_path, id).await?;
        }
        return Ok(Some(id));
    }
    let existing: Option<i64> = sqlx::query_scalar(
        "SELECT project_id FROM project_paths WHERE device_pk = $1 AND path = $2",
    )
    .bind(device_pk)
    .bind(project_path)
    .fetch_optional(&mut *conn)
    .await?;
    if let Some(id) = existing {
        return Ok(Some(settle(conn, id).await?));
    }
    let id = find_or_create(conn, &key).await?;
    point_path_at(conn, device_pk, project_path, id).await?;
    Ok(Some(id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_common_remote_spelling_normalizes_to_the_same_value() {
        for raw in [
            "git@github.com:Owner/Repo.git",
            "https://github.com/owner/repo.git",
            "https://github.com/owner/repo",
            "https://github.com/owner/repo/",
            "https://user:s3cret-token@github.com/owner/repo.git",
            "ssh://git@github.com:22/owner/repo.git",
            "git://GitHub.com/Owner/Repo.git",
            "  git@github.com:owner/repo.git\n",
        ] {
            assert_eq!(
                normalize_git_remote(raw).as_deref(),
                Some("github.com/owner/repo"),
                "{raw}"
            );
        }
    }

    #[test]
    fn credentials_never_survive_normalization() {
        let normalized =
            normalize_git_remote("https://oauth2:glpat-SECRET@gitlab.example.com/team/app.git")
                .unwrap();
        assert_eq!(normalized, "gitlab.example.com/team/app");
        assert!(!normalized.contains("SECRET"));
        assert_eq!(
            normalize_git_remote("https://TOPSECRET%40gitlab.example/team/app.git").as_deref(),
            Some("gitlab.example/team/app")
        );
        assert_eq!(
            normalize_git_remote("https://alice:TOPSECRET%40github.com/acme/app.git").as_deref(),
            Some("github.com/acme/app")
        );
        assert_eq!(
            normalize_git_remote("https://user:p%40ss@host/acme/app.git").as_deref(),
            Some("host/acme/app")
        );
        for raw in [
            "https://TOPSECRET%40gitlab.example/team/app.git",
            "https://alice:TOPSECRET%40github.com/acme/app.git",
        ] {
            let normalized = normalize_git_remote(raw).unwrap();
            assert!(!normalized.contains("TOPSECRET"), "{raw} → {normalized}");
        }
    }

    #[test]
    fn nested_group_paths_are_kept() {
        assert_eq!(
            normalize_git_remote("git@gitlab.com:group/sub/app.git").as_deref(),
            Some("gitlab.com/group/sub/app")
        );
    }

    #[test]
    fn unusable_remotes_are_none() {
        for raw in [
            "",
            "   ",
            "/srv/git/repo.git",
            "file:///srv/git/repo.git",
            "C:\\work\\repo",
            "not a url",
            "https://github.com",
            "https://github.com/",
        ] {
            assert_eq!(normalize_git_remote(raw), None, "{raw:?}");
        }
    }

    #[test]
    fn remote_wins_over_directory_name() {
        let key =
            project_key("/Users/alice/work/whatever", Some("git@github.com:o/r.git")).unwrap();
        assert_eq!(key.key, "git:github.com/o/r");
        assert_eq!(key.name, "r");
        assert_eq!(key.git_remote.as_deref(), Some("github.com/o/r"));
    }

    #[test]
    fn directory_name_is_the_fallback_on_either_path_style() {
        for path in [
            "/Users/alice/work/MaBiao",
            "C:\\work\\MaBiao\\",
            "/x/MaBiao/",
        ] {
            let key = project_key(path, None).unwrap();
            assert_eq!(key.key, "dir:mabiao", "{path}");
            assert_eq!(key.name, "MaBiao");
            assert_eq!(key.git_remote, None);
        }
        let unusable_remote = project_key("/a/app", Some("/srv/git/app.git")).unwrap();
        assert_eq!(unusable_remote.key, "dir:app");
    }

    #[test]
    fn no_path_and_no_remote_means_no_project() {
        assert_eq!(project_key("", None), None);
        assert_eq!(project_key("/", None), None);
    }
}
