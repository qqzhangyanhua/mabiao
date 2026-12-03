-- 会话检索、工具行为预聚合、上下文噪音、预算与群机器人（#485）。
-- 只新增。已有会话在本迁移里回填 search_text 与 session_tool_stats。

ALTER TABLE sessions ADD COLUMN search_text TEXT NOT NULL DEFAULT '';

UPDATE sessions AS s
SET search_text = left(
    s.title || ' ' || COALESCE((
        SELECT string_agg(trim(COALESCE(e->>'text', '') || ' ' || COALESCE(e->>'name', '')), ' ')
        FROM jsonb_array_elements(s.events) AS e
    ), ''),
    200000
);

CREATE INDEX sessions_search_fts_idx ON sessions USING GIN (to_tsvector('simple', search_text));

CREATE TABLE session_tool_stats (
    session_pk    BIGINT PRIMARY KEY REFERENCES sessions (id) ON DELETE CASCADE,
    tool_calls    BIGINT NOT NULL,
    tool_failures BIGINT NOT NULL,
    other_errors  BIGINT NOT NULL,
    tools         JSONB  NOT NULL
);

INSERT INTO session_tool_stats (session_pk, tool_calls, tool_failures, other_errors, tools)
SELECT s.id,
       (SELECT count(*) FROM jsonb_array_elements(s.events) AS e WHERE e->>'kind' = 'tool_call'),
       (SELECT count(*) FROM jsonb_array_elements(s.events) AS e
         WHERE e->>'kind' = 'error' AND e->>'actor' = 'tool'),
       (SELECT count(*) FROM jsonb_array_elements(s.events) AS e
         WHERE e->>'kind' = 'error' AND e->>'actor' IS DISTINCT FROM 'tool'),
       COALESCE((
           SELECT jsonb_agg(
               jsonb_build_object('name', name, 'calls', calls, 'failures', failures)
               ORDER BY calls DESC, failures DESC, name
           )
           FROM (
               SELECT COALESCE(NULLIF(e->>'name', ''), '未命名') AS name,
                      count(*) FILTER (WHERE e->>'kind' = 'tool_call') AS calls,
                      count(*) FILTER (WHERE e->>'kind' = 'error' AND e->>'actor' = 'tool') AS failures
               FROM jsonb_array_elements(s.events) AS e
               WHERE e->>'kind' = 'tool_call'
                  OR (e->>'kind' = 'error' AND e->>'actor' = 'tool')
               GROUP BY 1
           ) AS grouped
       ), '[]'::jsonb)
FROM sessions AS s;

CREATE TABLE session_context_items (
    session_pk BIGINT NOT NULL REFERENCES sessions (id) ON DELETE CASCADE,
    class      TEXT   NOT NULL CHECK (class IN ('unused_injected', 'on_disk_unused')),
    kind       TEXT   NOT NULL,
    item_id    TEXT   NOT NULL,
    label      TEXT   NOT NULL,
    PRIMARY KEY (session_pk, class, kind, item_id)
);

INSERT INTO session_context_items (session_pk, class, kind, item_id, label)
SELECT s.id, 'unused_injected', item->>'kind', item->>'id', COALESCE(item->>'label', item->>'id')
FROM sessions AS s
CROSS JOIN LATERAL jsonb_array_elements(COALESCE(s.context_manifest->'items', '[]'::jsonb)) AS item
WHERE item->>'layer' = 'injected'
  AND item->>'kind' IN ('mcp_server', 'skill')
  AND NOT EXISTS (
      SELECT 1 FROM jsonb_array_elements(s.events) AS e
      WHERE e->>'kind' = 'tool_call'
        AND e->>'name' IN (item->>'label', item->>'id')
  );

INSERT INTO session_context_items (session_pk, class, kind, item_id, label)
SELECT s.id, 'on_disk_unused', item->>'kind', item->>'id', COALESCE(item->>'label', item->>'id')
FROM sessions AS s
CROSS JOIN LATERAL jsonb_array_elements(COALESCE(s.context_manifest->'items', '[]'::jsonb)) AS item
WHERE item->>'layer' = 'on_disk_possible'
  AND item->>'kind' IN ('mcp_server', 'skill')
  AND (
      COALESCE(item->>'is_unused_install', 'false') = 'true'
      OR NOT EXISTS (
          SELECT 1
          FROM jsonb_array_elements(COALESCE(s.context_manifest->'items', '[]'::jsonb)) AS injected
          WHERE injected->>'layer' = 'injected' AND injected->>'id' = item->>'id'
      )
  );

-- project_id 为空表示团队总计。部分唯一索引让「团队一行」和「每项目一行」都能成立。
CREATE TABLE team_budgets (
    id          BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    project_id  BIGINT REFERENCES projects (id),
    monthly_usd DOUBLE PRECISION NOT NULL CHECK (monthly_usd > 0),
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX team_budgets_project_idx ON team_budgets (project_id) WHERE project_id IS NOT NULL;
CREATE UNIQUE INDEX team_budgets_team_idx ON team_budgets ((project_id IS NULL)) WHERE project_id IS NULL;

CREATE TABLE alert_webhooks (
    id         BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    provider   TEXT NOT NULL CHECK (provider IN ('feishu', 'wecom', 'dingtalk', 'slack')),
    url        TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (provider, url)
);
