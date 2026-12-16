//! Stage 3 报告叙事增强固定 3-Call 的 JSON Schema 定义（复用本机 CLI 结构化输出约束，ADR 0039）。

pub(super) const THEMES_SCHEMA_FILE: &str = "report_narrative_themes.schema.json";
pub(super) const HIGHLIGHTS_SCHEMA_FILE: &str = "report_narrative_highlights.schema.json";
pub(super) const PERSONA_SCHEMA_FILE: &str = "report_narrative_persona.schema.json";

pub(super) const THEMES_SCHEMA: &str = r#"{
  "type": "object",
  "properties": {
    "section_title": { "type": "string" },
    "evolution_summary": { "type": "string" },
    "themes": {
      "type": "array",
      "items": {
        "type": "object",
        "properties": {
          "id": { "type": "string" },
          "title": { "type": "string" },
          "summary": { "type": "string" }
        },
        "required": ["id", "title", "summary"],
        "additionalProperties": false
      }
    }
  },
  "required": ["section_title", "evolution_summary", "themes"],
  "additionalProperties": false
}"#;

pub(super) const HIGHLIGHTS_SCHEMA: &str = r#"{
  "type": "object",
  "properties": {
    "debug_story": {
      "type": ["object", "null"],
      "properties": {
        "title": { "type": "string" },
        "subtitle": { "type": "string" },
        "verdict_title": { "type": "string" },
        "verdict_summary": { "type": "string" },
        "acts": {
          "type": "array",
          "items": {
            "type": "object",
            "properties": {
              "kind": { "type": "string", "enum": ["setup", "twist", "resolution"] },
              "title": { "type": "string" },
              "narration": { "type": "string" }
            },
            "required": ["kind", "title", "narration"],
            "additionalProperties": false
          }
        }
      },
      "required": ["title", "subtitle", "verdict_title", "verdict_summary", "acts"],
      "additionalProperties": false
    },
    "human_moments_title": { "type": ["string", "null"] },
    "human_moments_subtitle": { "type": ["string", "null"] },
    "human_moments": {
      "type": "array",
      "items": {
        "type": "object",
        "properties": {
          "id": { "type": "string" },
          "badge": { "type": "string" },
          "note": { "type": "string" }
        },
        "required": ["id", "badge", "note"],
        "additionalProperties": false
      }
    }
  },
  "required": ["debug_story", "human_moments_title", "human_moments_subtitle", "human_moments"],
  "additionalProperties": false
}"#;

pub(super) const PERSONA_SCHEMA: &str = r#"{
  "type": "object",
  "properties": {
    "title": { "type": "string" },
    "description": { "type": "string" },
    "language_habits": { "type": ["string", "null"] },
    "traits": {
      "type": "array",
      "items": { "type": "string" }
    },
    "closing_quote": { "type": "string" }
  },
  "required": ["title", "description", "language_habits", "traits", "closing_quote"],
  "additionalProperties": false
}"#;
