//! Profile scaffolding and comment-preserving model updates.
//!
//! Produces valid `version: 1` YAML profiles and updates `models.default` /
//! `models.verifier` in existing profile files without disturbing comments,
//! suppressions, policy rules, or step definitions.

use std::fmt::Write as _;

/// Options for scaffolding a new `version: 1` review profile.
#[derive(Debug, Clone)]
pub struct ProfileScaffoldOptions<'a> {
    pub name: &'a str,
    pub extends: &'a str,
    pub default_model: &'a str,
    pub verifier_model: &'a str,
    pub posture: Option<&'a str>,
}

const VALID_POSTURES: &[&str] = &["critical-only", "balanced", "thorough"];

fn validate_model_route<'a>(label: &str, value: &'a str) -> Result<&'a str, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(format!("{label} model must not be empty"));
    }
    if trimmed.chars().any(char::is_whitespace) {
        return Err(format!("{label} model route must not contain whitespace: {trimmed:?}"));
    }
    Ok(trimmed)
}

fn yaml_scalar(value: &str) -> String {
    let needs_quotes = value.is_empty()
        || value.starts_with([' ', '-', '?', ':', ',', '[', ']', '{', '}', '#', '&', '*', '!', '|', '>', '\'', '"', '%', '@', '`'])
        || value.contains(": ")
        || value.contains(" #")
        || value.ends_with([':', ' '])
        || matches!(
            value.to_ascii_lowercase().as_str(),
            "true" | "false" | "null" | "~" | "yes" | "no"
        );
    if needs_quotes {
        format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        value.to_owned()
    }
}

/// Render a clean, valid `version: 1` profile YAML document.
///
/// When `extends` is `rio/base`, includes the standard hosted agent & verify
/// pipeline (matching `rio/openrouter` budgets and steps) so AI review runs
/// immediately out of the box. When `default_model == verifier_model`,
/// `risk_voters` is set to `3` so single-voter independence validation passes.
pub fn render_default_profile(opts: &ProfileScaffoldOptions<'_>) -> Result<String, String> {
    let name = opts.name.trim();
    if name.is_empty() {
        return Err("profile name must not be empty".into());
    }
    let extends = opts.extends.trim();
    if extends.is_empty() {
        return Err("extends profile must not be empty".into());
    }
    let default_model = validate_model_route("default", opts.default_model)?;
    let verifier_model = validate_model_route("verifier", opts.verifier_model)?;
    if let Some(posture) = opts.posture {
        if !VALID_POSTURES.contains(&posture) {
            return Err(format!(
                "invalid posture {posture:?}; expected one of: {}",
                VALID_POSTURES.join(", ")
            ));
        }
    }

    let mut out = String::new();
    let _ = writeln!(out, "version: 1");
    let _ = writeln!(out, "name: {}", yaml_scalar(name));
    let _ = writeln!(out, "extends: {}", yaml_scalar(extends));
    if let Some(posture) = opts.posture {
        let _ = writeln!(out, "posture: {posture}");
    }
    let _ = writeln!(out, "models:");
    let _ = writeln!(out, "  default: {}", yaml_scalar(default_model));
    let _ = writeln!(out, "  verifier: {}", yaml_scalar(verifier_model));

    let risk_voters = if default_model == verifier_model { 3 } else { 1 };
    if extends == "rio/base" {
        let _ = writeln!(out, "budget:");
        let _ = writeln!(
            out,
            "  fast: {{ tokens: 12000000, agents_max: 1, wall_time: 40m, verify_tokens: 500000 }}"
        );
        let _ = writeln!(
            out,
            "  deep: {{ tokens: 12000000, agents_max: 2, wall_time: 40m, verify_tokens: 400000 }}"
        );
        let _ = writeln!(
            out,
            "verify: {{ voters: 3, quorum: 2, risk_voters: {risk_voters} }}"
        );
        out.push_str(
            r#"steps:
  - id: prepare
    uses: rio/prepare@0.1.0
    with: { exclude: [] }
  - id: checks
    uses: rio/checks@0.1.0
    needs: [prepare]
    parallel: true
    with:
      typecheck: true
      lint: true
      secrets: true
      coverage: true
      dependencies: true
      baseline: true
      trust_installed_dependencies: false
  - id: graph
    uses: rio/graph@0.1.0
    needs: [prepare]
    parallel: true
    with: { hops: 2, max_nodes: 2000 }
  - id: triage
    uses: rio/triage@0.1.0
    needs: [checks, graph]
    rules: []
  - id: agents
    uses: rio/agents@0.1.0
    needs: [triage]
    with: { parts: 8 }
    agents:
      - correctness: { model: default }
  - id: security
    uses: rio/security@0.2.0
    needs: [triage]
    with: { enabled: false }
  - id: verify
    uses: rio/verify@0.1.0
    needs: [agents, security]
  - id: report
    uses: rio/report@0.1.0
    needs: [checks, graph, verify]
"#,
        );
    } else if default_model == verifier_model {
        let _ = writeln!(out, "verify: {{ voters: 3, quorum: 2, risk_voters: 3 }}");
    }

    Ok(out)
}

/// Read `models.default` and `models.verifier` from a raw YAML profile file.
pub fn extract_profile_models(yaml_source: &str) -> Result<(Option<String>, Option<String>), String> {
    let value: serde_yaml::Value =
        serde_yaml::from_str(yaml_source).map_err(|e| format!("invalid YAML: {e}"))?;
    let models = value.get("models").and_then(serde_yaml::Value::as_mapping);
    let default = models
        .and_then(|m| m.get(serde_yaml::Value::String("default".into())))
        .and_then(serde_yaml::Value::as_str)
        .map(str::to_owned);
    let verifier = models
        .and_then(|m| m.get(serde_yaml::Value::String("verifier".into())))
        .and_then(serde_yaml::Value::as_str)
        .map(str::to_owned);
    Ok((default, verifier))
}

/// Update `models.default` and/or `models.verifier` in an existing YAML profile
/// while preserving comments, formatting, and all unrelated keys (`suppress`,
/// `fail_on`, `steps`, `budget`, `always_human`, etc.).
pub fn update_profile_models(
    yaml_source: &str,
    default_model: Option<&str>,
    verifier_model: Option<&str>,
) -> Result<String, String> {
    let default_model = match default_model {
        Some(m) => Some(validate_model_route("default", m)?),
        None => None,
    };
    let verifier_model = match verifier_model {
        Some(m) => Some(validate_model_route("verifier", m)?),
        None => None,
    };
    if default_model.is_none() && verifier_model.is_none() {
        return Ok(yaml_source.to_owned());
    }

    // Parse first to verify the input is valid YAML and inspect existing models.
    let (existing_default, existing_verifier) = extract_profile_models(yaml_source)?;
    let final_default = default_model
        .map(str::to_owned)
        .or(existing_default);
    let final_verifier = verifier_model
        .map(str::to_owned)
        .or(existing_verifier);

    let trailing_newline = yaml_source.ends_with('\n');
    let mut lines: Vec<String> = yaml_source.lines().map(str::to_owned).collect();

    // Locate top-level `models:` line (column 0).
    let models_idx = lines.iter().position(|line| {
        let trimmed = line.trim_end();
        line.starts_with("models:")
            && (trimmed == "models:"
                || line.as_bytes().get(7).is_some_and(|b| b.is_ascii_whitespace()))
    });

    match models_idx {
        Some(idx) => {
            let header = lines[idx].clone();
            let after_colon = header["models:".len()..].trim();
            if after_colon.starts_with('{') {
                // Flow mapping like `models: {}` or `models: { default: a, verifier: b }`.
                // Parse existing flow keys so any extra aliases (e.g. `council`) survive.
                let value: serde_yaml::Value =
                    serde_yaml::from_str(yaml_source).map_err(|e| format!("invalid YAML: {e}"))?;
                let mut entries: Vec<(String, String)> = Vec::new();
                if let Some(map) = value.get("models").and_then(serde_yaml::Value::as_mapping) {
                    for (k, v) in map {
                        if let (Some(ks), Some(vs)) = (k.as_str(), v.as_str()) {
                            entries.push((ks.to_owned(), vs.to_owned()));
                        }
                    }
                }
                upsert_entry(&mut entries, "default", default_model);
                upsert_entry(&mut entries, "verifier", verifier_model);

                let mut replacement = vec!["models:".to_owned()];
                for (k, v) in entries {
                    replacement.push(format!("  {k}: {}", yaml_scalar(&v)));
                }
                lines.splice(idx..=idx, replacement);
            } else {
                // Block mapping: find end of indented block under `models:`.
                let mut end = idx + 1;
                while end < lines.len() {
                    let l = &lines[end];
                    let trimmed = l.trim();
                    if trimmed.is_empty() || trimmed.starts_with('#') {
                        end += 1;
                        continue;
                    }
                    if l.starts_with(' ') || l.starts_with('\t') {
                        end += 1;
                    } else {
                        break;
                    }
                }
                // Trim trailing blank lines from the block range so new entries stay inside `models:`.
                let mut insert_at = end;
                while insert_at > idx + 1 && lines[insert_at - 1].trim().is_empty() {
                    insert_at -= 1;
                }

                // Determine indentation used in this block (default 2 spaces).
                let indent = lines[idx + 1..insert_at]
                    .iter()
                    .find_map(|l| {
                        let t = l.trim_start();
                        if t.is_empty() || t.starts_with('#') {
                            None
                        } else {
                            Some(&l[..l.len() - t.len()])
                        }
                    })
                    .unwrap_or("  ")
                    .to_owned();

                let mut updated_default = default_model.is_none();
                let mut updated_verifier = verifier_model.is_none();

                for line in &mut lines[idx + 1..insert_at] {
                    let trimmed = line.trim_start();
                    if let Some(rest) = trimmed.strip_prefix("default:") {
                        if let Some(m) = default_model {
                            let comment = inline_comment(rest);
                            *line = format!("{indent}default: {}{comment}", yaml_scalar(m));
                            updated_default = true;
                        }
                    } else if let Some(rest) = trimmed.strip_prefix("verifier:") {
                        if let Some(m) = verifier_model {
                            let comment = inline_comment(rest);
                            *line = format!("{indent}verifier: {}{comment}", yaml_scalar(m));
                            updated_verifier = true;
                        }
                    }
                }

                let mut to_insert = Vec::new();
                if !updated_default {
                    if let Some(m) = default_model {
                        to_insert.push(format!("{indent}default: {}", yaml_scalar(m)));
                    }
                }
                if !updated_verifier {
                    if let Some(m) = verifier_model {
                        to_insert.push(format!("{indent}verifier: {}", yaml_scalar(m)));
                    }
                }
                if !to_insert.is_empty() {
                    lines.splice(insert_at..insert_at, to_insert);
                }
            }
        }
        None => {
            // Insert `models:` right after `extends:` / `name:` / `version:` header lines.
            let mut insert_at = 0;
            for (i, line) in lines.iter().enumerate() {
                if line.starts_with("version:")
                    || line.starts_with("name:")
                    || line.starts_with("extends:")
                    || line.starts_with("posture:")
                {
                    insert_at = i + 1;
                }
            }
            let mut block = vec!["models:".to_owned()];
            if let Some(m) = default_model {
                block.push(format!("  default: {}", yaml_scalar(m)));
            }
            if let Some(m) = verifier_model {
                block.push(format!("  verifier: {}", yaml_scalar(m)));
            }
            lines.splice(insert_at..insert_at, block);
        }
    }

    // If default == verifier and `risk_voters: 1` is explicitly present in a flow verify line,
    // adjust to `risk_voters: 3` so single-voter independence validation continues to pass.
    if let (Some(d), Some(v)) = (&final_default, &final_verifier) {
        if d == v {
            for line in &mut lines {
                if line.contains("risk_voters: 1") {
                    *line = line.replace("risk_voters: 1", "risk_voters: 3");
                }
            }
        }
    }

    let mut result = lines.join("\n");
    if trailing_newline || !result.ends_with('\n') {
        result.push('\n');
    }

    // Final sanity check: output must parse as valid YAML.
    serde_yaml::from_str::<serde_yaml::Value>(&result)
        .map_err(|e| format!("updated YAML is invalid: {e}"))?;
    Ok(result)
}

fn upsert_entry(entries: &mut Vec<(String, String)>, key: &str, value: Option<&str>) {
    let Some(value) = value else {
        return;
    };
    if let Some((_, existing)) = entries.iter_mut().find(|(k, _)| k == key) {
        *existing = value.to_owned();
    } else {
        entries.push((key.to_owned(), value.to_owned()));
    }
}

fn inline_comment(rest: &str) -> String {
    let mut in_single = false;
    let mut in_double = false;
    let bytes = rest.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'\'' if !in_double => in_single = !in_single,
            b'"' if !in_single => in_double = !in_double,
            b'#' if !in_single && !in_double && (i == 0 || bytes[i - 1].is_ascii_whitespace()) => {
                let prefix_start = rest[..i].trim_end().len();
                return rest[prefix_start..].to_owned();
            }
            _ => {}
        }
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ProfileLoader;

    #[test]
    fn render_default_profile_validates_against_loader() {
        let dir = tempfile::tempdir().unwrap();
        let yaml = render_default_profile(&ProfileScaffoldOptions {
            name: "default",
            extends: "rio/base",
            default_model: "openrouter/anthropic/claude-sonnet-4",
            verifier_model: "openrouter/openai/gpt-4.1",
            posture: Some("balanced"),
        })
        .unwrap();
        let profile_path = dir.path().join(".rio/profiles/default.yaml");
        std::fs::create_dir_all(profile_path.parent().unwrap()).unwrap();
        std::fs::write(&profile_path, &yaml).unwrap();

        let loader = ProfileLoader::new(
            Some(dir.path().to_owned()),
            dir.path().join("cfg"),
            dir.path().to_owned(),
        );
        let resolved = loader.load(None).expect("generated profile must validate");
        assert_eq!(resolved.profile.name, "default");
        assert_eq!(
            resolved.profile.models.get("default").map(String::as_str),
            Some("openrouter/anthropic/claude-sonnet-4")
        );
        assert_eq!(
            resolved.profile.models.get("verifier").map(String::as_str),
            Some("openrouter/openai/gpt-4.1")
        );
    }

    #[test]
    fn render_same_model_sets_risk_voters_three_and_validates() {
        let dir = tempfile::tempdir().unwrap();
        let yaml = render_default_profile(&ProfileScaffoldOptions {
            name: "default",
            extends: "rio/base",
            default_model: "openai/gpt-4.1",
            verifier_model: "openai/gpt-4.1",
            posture: None,
        })
        .unwrap();
        assert!(yaml.contains("risk_voters: 3"));
        let profile_path = dir.path().join(".rio/profiles/default.yaml");
        std::fs::create_dir_all(profile_path.parent().unwrap()).unwrap();
        std::fs::write(&profile_path, &yaml).unwrap();

        let loader = ProfileLoader::new(
            Some(dir.path().to_owned()),
            dir.path().join("cfg"),
            dir.path().to_owned(),
        );
        loader.load(None).expect("same-model profile must validate");
    }

    #[test]
    fn update_profile_models_preserves_comments_suppressions_policy_and_steps() {
        let original = r#"# Team default review profile
version: 1
name: default
extends: rio/base
models:
  default: openrouter/anthropic/claude-opus-5.5 # primary reviewer
  verifier: openrouter/openai/gpt-6.1-sol
  council_skeptic: anthropic/claude-sonnet-4
# Keep custom budget
budget:
  fast: { wall_time: 15m }
verify: { voters: 3, quorum: 2, risk_voters: 1 }
suppress:
  - rule: lint/no-console
fail_on:
  evidence: reproduced
  categories: [defect]
  states: [new]
  rules: []
  incomplete: false
  required_checks: []
"#;
        let updated = update_profile_models(
            original,
            Some("openai/gpt-4.1"),
            Some("anthropic/claude-sonnet-4"),
        )
        .unwrap();
        assert!(updated.contains("# Team default review profile"));
        assert!(updated.contains("default: openai/gpt-4.1 # primary reviewer"));
        assert!(updated.contains("verifier: anthropic/claude-sonnet-4"));
        assert!(updated.contains("council_skeptic: anthropic/claude-sonnet-4"));
        assert!(updated.contains("# Keep custom budget"));
        assert!(updated.contains("lint/no-console"));
        assert!(updated.contains("evidence: reproduced"));

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".rio/profiles/default.yaml");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &updated).unwrap();
        let loader = ProfileLoader::new(
            Some(dir.path().to_owned()),
            dir.path().join("cfg"),
            dir.path().to_owned(),
        );
        let resolved = loader.load(None).expect("updated profile must validate");
        assert_eq!(
            resolved.profile.models.get("default").map(String::as_str),
            Some("openai/gpt-4.1")
        );
        assert_eq!(
            resolved.profile.models.get("verifier").map(String::as_str),
            Some("anthropic/claude-sonnet-4")
        );
        assert_eq!(resolved.profile.suppress.len(), 1);
    }

    #[test]
    fn update_profile_models_inserts_models_when_absent_or_flow() {
        let no_models = "version: 1\nname: team\nextends: rio/openrouter\n";
        let updated = update_profile_models(no_models, Some("openai/gpt-4.1"), None).unwrap();
        assert!(updated.contains("models:\n  default: openai/gpt-4.1\n"));

        let flow = "version: 1\nname: team\nextends: rio/base\nmodels: {}\n";
        let updated_flow =
            update_profile_models(flow, Some("openai/gpt-4.1"), Some("anthropic/claude-sonnet-4"))
                .unwrap();
        assert!(updated_flow.contains("default: openai/gpt-4.1"));
        assert!(updated_flow.contains("verifier: anthropic/claude-sonnet-4"));
    }
}
