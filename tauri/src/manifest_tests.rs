// SPDX-License-Identifier: GPL-3.0-or-later
// VickiHub — new in this fork; a fork of Mandyhub by Zettrox. See NOTICE.

//! A project's own recipe: reading it, and filling in what it asks for.
//!
//! Not every project in this scene is a cargo workspace with a `victory` binary
//! at the root. One keeps its runtime under `runtime\victory` and needs two
//! `/EXPORT` link arguments or the Agility SDK never loads. A launcher that
//! assumes a single shape can only run the projects that happen to fit it, so a
//! repo can describe itself instead — `vickihub.json` in its root — and the
//! launcher follows. These tests are about reading that description honestly.

use super::{expand, BuildSpec, Manifest, RuntimeSpec};

const SCARLETTPORT: &str = include_str!("../recipes/scarlettport.json");

#[test]
fn the_built_in_recipe_parses() {
    let m: Manifest = serde_json::from_str(SCARLETTPORT).expect("the shipped recipe is valid json");
    assert_eq!(
        m.runtime.exe.as_deref(),
        Some(r"runtime\victory\target\release\victory.exe")
    );
    assert_eq!(m.build.steps.len(), 1);
    assert!(m.build.steps[0].run.contains("setup-victory.ps1"));
    assert_eq!(
        m.runtime.env.get("VICTORY_NO_WATCHDOG").map(String::as_str),
        Some("1"),
        "the title's watchdog ends slow first runs without this"
    );
    assert_eq!(m.runtime.args.first().map(String::as_str), Some("run"));
}

#[test]
fn a_repo_can_declare_its_own_recipe() {
    let json = r#"{
      "name": "Some Fork",
      "build": {
        "steps": [
          { "name": "Build", "run": "cargo build --release", "cwd": "runtime", "skipIf": "out.exe" }
        ]
      },
      "runtime": {
        "exe": "out.exe",
        "args": ["run", "${GAME_EXE}"],
        "env": { "VICTORY_X": "y" }
      }
    }"#;
    let m: Manifest = serde_json::from_str(json).unwrap();
    assert_eq!(m.name.as_deref(), Some("Some Fork"));
    assert_eq!(m.build.steps[0].skip_if.as_deref(), Some("out.exe"), "skipIf is accepted");
    assert_eq!(m.build.steps[0].cwd.as_deref(), Some("runtime"));
    assert_eq!(m.runtime.env["VICTORY_X"], "y");
}

#[test]
fn an_empty_manifest_leaves_the_default_shape_alone() {
    let m: Manifest = serde_json::from_str("{}").unwrap();
    assert!(m.build.steps.is_empty());
    assert!(m.runtime.exe.is_none());
    assert!(m.runtime.args.is_empty());
}

#[test]
fn placeholders_are_filled_in() {
    let vars = vec![
        ("GAME_EXE", r"C:\dump\game_scarlett_master.exe".to_string()),
        ("GAME_DIR", r"C:\dump".to_string()),
    ];
    assert_eq!(
        expand(r#"run "${GAME_EXE}" --execute"#, &vars),
        r#"run "C:\dump\game_scarlett_master.exe" --execute"#
    );
    assert_eq!(expand("${GAME_DIR}", &vars), r"C:\dump");
    assert_eq!(expand("nothing to do", &vars), "nothing to do");
}

#[test]
fn an_unknown_placeholder_is_left_alone_rather_than_emptied() {
    // A recipe from a future version may use a variable this one does not know;
    // deleting it would quietly change the command line.
    let vars = vec![("GAME_DIR", "D".to_string())];
    assert_eq!(expand("--cache ${CACHE_DIR}", &vars), "--cache ${CACHE_DIR}");
}

#[test]
fn a_default_manifest_is_the_empty_one() {
    let m = Manifest { name: None, build: BuildSpec::default(), runtime: RuntimeSpec::default() };
    assert!(m.build.steps.is_empty());
    assert!(m.runtime.setup.is_empty());
    assert!(m.runtime.env.is_empty());
}
