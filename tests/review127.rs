//! AI-agent extension packaging: MCP tool annotations, scaffold
//! agent files (AGENTS.md + .mcp.json), and the in-repo agent pack
//! (skill copies, plugin manifests, MCP configs, VS Code manifest)
//! staying consistent with the canonical version.

use std::path::PathBuf;

use pmd::mcp::handle_message;
use pmd::scaffold::{scaffold_files, Template};
use pmd::{parse_json, JsonValue};

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(repo().join(rel)).unwrap_or_else(|e| panic!("read {rel}: {e}"))
}

fn tools() -> Vec<JsonValue> {
    let msg = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}"#;
    let resp = parse_json(&handle_message(msg).unwrap()).unwrap();
    match resp.get("result").and_then(|r| r.get("tools")) {
        Some(JsonValue::Arr(items)) => items.clone(),
        other => panic!("tools/list shape: {other:?}"),
    }
}

fn annotations(tool: &JsonValue) -> (bool, bool, bool, bool) {
    let a = tool.get("annotations").unwrap_or_else(|| {
        panic!(
            "tool {} has no annotations",
            tool.get("name").unwrap().as_str().unwrap_or("?")
        )
    });
    let flag = |key: &str| match a.get(key) {
        Some(JsonValue::Bool(b)) => *b,
        other => panic!("annotation {key}: {other:?}"),
    };
    (
        flag("readOnlyHint"),
        flag("destructiveHint"),
        flag("idempotentHint"),
        flag("openWorldHint"),
    )
}

#[test]
fn mcp_tools_carry_annotations() {
    let tools = tools();
    assert_eq!(tools.len(), 22);
    for tool in &tools {
        let _ = annotations(tool); // every tool, all four hints
    }
}

#[test]
fn mcp_annotations_split_analysis_from_execution() {
    let tools = tools();
    let by_name = |name: &str| {
        tools
            .iter()
            .find(|t| t.get("name").and_then(|n| n.as_str()) == Some(name))
            .unwrap_or_else(|| panic!("tool {name} missing"))
    };
    // Analysis tools: read-only, idempotent, closed-world.
    for name in [
        "check",
        "inspect",
        "fmt",
        "decompile",
        "explain",
        "repair",
        "audit",
        "diff",
        "budget",
        "certify",
        "verify_cert",
        "ownership",
        "formal",
        "columnar",
        "replay",
    ] {
        assert_eq!(
            annotations(by_name(name)),
            (true, false, true, false),
            "{name} must be read-only analysis"
        );
    }
    // Execution tools: destructive + open-world, not idempotent.
    for name in ["run", "benchmark", "record", "telemetry"] {
        assert_eq!(
            annotations(by_name(name)),
            (false, true, false, true),
            "{name} executes the program"
        );
    }
    // Writers that are not destructive/open-world.
    for name in ["new", "autotune"] {
        assert_eq!(
            annotations(by_name(name)),
            (false, false, false, false),
            "{name} writes files/cache"
        );
    }
    // difftest executes only generated stdio programs.
    assert_eq!(
        annotations(by_name("difftest")),
        (false, false, true, false)
    );
}

#[test]
fn scaffold_templates_include_agent_files() {
    for template in [Template::Hello, Template::Web, Template::Lambda] {
        let files = scaffold_files(template, "demo");
        let agents = files
            .iter()
            .find(|f| f.path == "AGENTS.md")
            .unwrap_or_else(|| panic!("{template:?} scaffold lacks AGENTS.md"));
        assert!(agents.content.contains("pmd check"), "{}", agents.content);
        assert!(
            agents.content.contains("never adds a capability"),
            "{}",
            agents.content
        );
        let mcp = files
            .iter()
            .find(|f| f.path == ".mcp.json")
            .unwrap_or_else(|| panic!("{template:?} scaffold lacks .mcp.json"));
        let parsed = parse_json(&mcp.content).unwrap();
        let server = parsed
            .get("mcpServers")
            .and_then(|s| s.get("pmd"))
            .expect("mcpServers.pmd");
        assert_eq!(server.get("command").and_then(|v| v.as_str()), Some("pmd"));
        assert_eq!(
            server.get("args"),
            Some(&JsonValue::Arr(vec![JsonValue::Str("mcp".to_string())]))
        );
    }
}

#[test]
fn skill_copies_are_identical() {
    for rel in [
        "SKILL.md",
        "references/workflow.md",
        "references/mcp-tools.md",
        "examples/hello.pds",
    ] {
        let canonical = read(&format!("skills/pmd/{rel}"));
        assert_eq!(
            canonical,
            read(&format!(".claude/skills/pmd/{rel}")),
            "{rel}"
        );
        assert_eq!(
            canonical,
            read(&format!(".agents/skills/pmd/{rel}")),
            "{rel}"
        );
    }
    let skill = read("skills/pmd/SKILL.md");
    assert!(
        skill.starts_with("---\nname: pmd\ndescription: "),
        "{skill:.80}"
    );
}

#[test]
fn agent_pack_configs_use_split_command_args() {
    for rel in [
        ".mcp.json",
        ".cursor/mcp.json",
        "agents/configs/claude-code.mcp.json",
        "agents/configs/cursor.mcp.json",
        "agents/configs/gemini.settings.json",
        "agents/configs/cline_mcp_settings.json",
        "gemini-extension.json",
    ] {
        let doc = parse_json(&read(rel)).unwrap();
        let server = doc
            .get("mcpServers")
            .and_then(|s| s.get("pmd"))
            .unwrap_or_else(|| panic!("{rel}: mcpServers.pmd missing"));
        assert_eq!(
            server.get("command").and_then(|v| v.as_str()),
            Some("pmd"),
            "{rel}"
        );
        assert_eq!(
            server.get("args"),
            Some(&JsonValue::Arr(vec![JsonValue::Str("mcp".to_string())])),
            "{rel}"
        );
    }
    for rel in [".vscode/mcp.json", "agents/configs/vscode.mcp.json"] {
        let doc = parse_json(&read(rel)).unwrap();
        let server = doc
            .get("servers")
            .and_then(|s| s.get("pmd"))
            .unwrap_or_else(|| panic!("{rel}: servers.pmd missing"));
        assert_eq!(server.get("command").and_then(|v| v.as_str()), Some("pmd"));
    }
    let toml = read("agents/configs/codex.config.toml");
    assert!(toml.contains("[mcp_servers.pmd]"), "{toml}");
    assert!(toml.contains("command = \"pmd\""), "{toml}");
    assert!(toml.contains("args = [\"mcp\"]"), "{toml}");
    // The broken form must not appear in any shipped config.
    for rel in [".mcp.json", ".cursor/mcp.json", ".vscode/mcp.json"] {
        assert!(!read(rel).contains("\"pmd mcp\""), "{rel}");
    }
}

#[test]
fn plugin_and_extension_versions_match_crate() {
    let canon = env!("CARGO_PKG_VERSION");
    for rel in [
        ".claude-plugin/plugin.json",
        ".codex-plugin/plugin.json",
        "gemini-extension.json",
        "editors/vscode/package.json",
    ] {
        let doc = parse_json(&read(rel)).unwrap();
        assert_eq!(
            doc.get("version").and_then(|v| v.as_str()),
            Some(canon),
            "{rel}"
        );
        assert_eq!(
            doc.get("name").and_then(|v| v.as_str()),
            Some("pmd"),
            "{rel}"
        );
    }
    let market = parse_json(&read(".claude-plugin/marketplace.json")).unwrap();
    let plugins = match market.get("plugins") {
        Some(JsonValue::Arr(items)) => items.clone(),
        other => panic!("marketplace plugins: {other:?}"),
    };
    assert_eq!(plugins.len(), 1);
    assert_eq!(
        plugins[0].get("source").and_then(|v| v.as_str()),
        Some("./")
    );
    assert_eq!(
        plugins[0].get("version").and_then(|v| v.as_str()),
        Some(canon)
    );
}

#[test]
fn vscode_extension_manifest_wiring() {
    let pkg = parse_json(&read("editors/vscode/package.json")).unwrap();
    let contrib = pkg.get("contributes").expect("contributes");
    let langs = match contrib.get("languages") {
        Some(JsonValue::Arr(items)) => items.clone(),
        other => panic!("languages: {other:?}"),
    };
    let exts = match langs[0].get("extensions") {
        Some(JsonValue::Arr(items)) => items.clone(),
        other => panic!("extensions: {other:?}"),
    };
    assert!(exts.contains(&JsonValue::Str(".pds".to_string())));
    assert!(exts.contains(&JsonValue::Str(".pd".to_string())));
    let providers = match contrib.get("mcpServerDefinitionProviders") {
        Some(JsonValue::Arr(items)) => items.clone(),
        other => panic!("mcpServerDefinitionProviders: {other:?}"),
    };
    assert_eq!(providers[0].get("id").and_then(|v| v.as_str()), Some("pmd"));
    for rel in [
        "editors/vscode/extension.js",
        "editors/vscode/syntaxes/pmd.tmLanguage.json",
        "editors/vscode/snippets/pmd.json",
        "editors/vscode/language-configuration.json",
        "editors/vscode/icon.png",
        "editors/vscode/README.md",
    ] {
        assert!(repo().join(rel).exists(), "{rel} missing");
    }
    let js = read("editors/vscode/extension.js");
    assert!(
        js.contains("registerMcpServerDefinitionProvider"),
        "{js:.80}"
    );
    assert!(js.contains("\"lsp\""), "extension must spawn pmd lsp");
}

#[test]
fn cursor_rule_and_cline_rules_exist() {
    let rule = read(".cursor/rules/pmd.mdc");
    assert!(rule.starts_with("---"), "{rule:.40}");
    assert!(rule.contains("**/*.pds"), "{rule:.200}");
    assert!(rule.contains("pmd check"));
    let cline = read(".muserules/pmd.md");
    assert!(cline.contains("pmd check"));
    assert!(
        cline.contains("never adds a capability")
            || cline.contains("never\nadds a capability")
            || cline.contains("adds a capability by default")
    );
}
