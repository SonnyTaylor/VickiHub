// SPDX-License-Identifier: GPL-3.0-or-later
// VickiHub — new in this fork; a fork of Mandyhub by Zettrox. See NOTICE.

//! A project's own recipe: reading it, and filling in what it asks for.
//!
//! Not every project in this scene is a cargo workspace with a `victory` binary
//! at the root. One keeps its runtime under `runtime\victory` and needs two
//! `/EXPORT` link arguments or the Agility SDK never loads; another wants DLSS
//! switched on through three variables. A launcher that assumes a single shape
//! can only run the projects that happen to fit it, so a repo can describe
//! itself instead — `vickihub.json` in its root — and the launcher follows.
//! These tests are about reading that description honestly.

use super::{backtick_pair, classify_exit, expand, BuildSpec, Manifest, RuntimeSpec, Session};

const SCARLETTPORT: &str = include_str!("../recipes/scarlettport.json");
const NVIDIA: &str = include_str!("../recipes/victory-nvidia.json");

#[test]
fn the_built_in_recipes_parse() {
    let m: Manifest = serde_json::from_str(SCARLETTPORT).expect("the shipped recipe is valid json");
    assert!(m.runtime.exe.is_some());
    assert_eq!(m.build.steps.len(), 1);
    assert!(m.build.steps[0].run.contains("setup-victory.ps1"));
    assert_eq!(
        m.runtime.env.get("VICTORY_NO_WATCHDOG").map(String::as_str),
        Some("1"),
        "the title's watchdog ends slow first runs without this"
    );
    assert_eq!(m.runtime.args.first().map(String::as_str), Some("run"));

    let n: Manifest = serde_json::from_str(NVIDIA).expect("the shipped recipe is valid json");
    assert_eq!(n.build.steps.len(), 2);
    assert!(n.build.steps.iter().any(|s| s.skip_if.is_some()));
}

#[test]
fn a_recipe_can_carry_windows_paths_without_them_rotting() {
    // Escaped backslashes in JSON are where these recipes have broken before:
    // `\r`, `\t` and `\v` turn a path into control characters, silently.
    for json in [SCARLETTPORT, NVIDIA] {
        let m: Manifest = serde_json::from_str(json).unwrap();
        let mut paths: Vec<&str> = vec![m.runtime.exe.as_deref().unwrap_or_default()];
        paths.extend(m.runtime.env.values().map(String::as_str));
        for p in paths {
            assert!(
                !p.contains('\r') && !p.contains('\n') && !p.contains('\u{0b}') && !p.contains('\t'),
                "a path holds control characters: {p:?}"
            );
        }
    }
}

#[test]
fn the_nvidia_recipe_keeps_its_headline_switch() {
    let m: Manifest = serde_json::from_str(NVIDIA).unwrap();
    // DLSS is the whole reason that fork exists; a launcher that drops it starts
    // a worse build than the one the user installed.
    assert_eq!(m.runtime.env.get("VICTORY_DLSS").map(String::as_str), Some("1"));
    assert!(m.runtime.env["VICTORY_STREAMLINE_DIR"].contains("Streamline"));
    // The console profile comes from the launcher's own switch, not a literal.
    assert!(m.runtime.args.iter().any(|a| a == "${CONSOLE}"));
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
        ("GAME_EXE", "C:\\dump\\game_scarlett_master.exe".to_string()),
        ("GAME_DIR", "C:\\dump".to_string()),
        ("CONSOLE", "series-s".to_string()),
    ];
    assert_eq!(
        expand(r#"run "${GAME_EXE}" --execute"#, &vars),
        r#"run "C:\dump\game_scarlett_master.exe" --execute"#
    );
    assert_eq!(expand("${GAME_DIR}", &vars), "C:\\dump");
    assert_eq!(expand("--console ${CONSOLE}", &vars), "--console series-s");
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

// ---------------------------------------------------------------- crashes

#[test]
fn exit_codes_are_said_in_words() {
    assert!(classify_exit(0xC000_0005u32 as i32).contains("access violation"));
    assert!(classify_exit(0xC000_041Du32 as i32).contains("out of memory"));
    assert_eq!(classify_exit(0), "finished");
    assert!(classify_exit(42).contains("42"));
}

#[test]
fn the_titles_memory_report_is_readable() {
    // The crash handler logs pairs like this before it writes the dump.
    let line = "INFO title: BacktraceBreakpad:...:parameter `memory.load_percent`, value: `88`";
    assert_eq!(backtick_pair(line), Some(("memory.load_percent".to_string(), "88".to_string())));
    assert_eq!(backtick_pair("no ticks here"), None);
}

#[test]
fn a_session_keeps_the_memory_the_title_reported() {
    let mut s = Session::default();
    s.watch("... parameter `system.memory.free`, value: `1882616`");
    s.watch("... parameter `memory.load_percent`, value: `88`");
    let (load, free) = s.memory.expect("memory reported");
    assert_eq!(load, 88.0);
    assert!((free - 1838.5).abs() < 1.0, "1882616 KB is about 1838 MB, got {free}");
}

// ---------------------------------------------------------------- the card

#[test]
fn gpu_is_detected_and_is_not_a_virtual_adapter() {
    let g = super::detect_gpu();
    println!("detected: name={:?} vendor={:?} vram={}GB", g.name, g.vendor, g.vram_gb);
    if g.name.is_empty() {
        // A machine with no display adapter in the class key is not a failure;
        // the launcher simply has nothing to match against.
        return;
    }
    let lower = g.name.to_lowercase();
    for virtual_card in ["basic display", "parsec", "sudomaker", "remote", "virtual"] {
        assert!(!lower.contains(virtual_card), "picked a virtual adapter: {}", g.name);
    }
    assert!(
        ["nvidia", "amd", "intel", ""].contains(&g.vendor.as_str()),
        "unexpected vendor {:?} for {:?}",
        g.vendor,
        g.name
    );
}

// ---------------------------------------------------------------- the freeze

use super::{memory_critical, Memory};

const GB: u64 = 1024 * 1024 * 1024;

fn mem(avail_commit: u64, avail_phys: u64) -> Memory {
    Memory {
        total_commit: 38 * GB,
        avail_commit,
        total_phys: 16 * GB,
        avail_phys,
    }
}

#[test]
fn a_healthy_machine_is_left_alone() {
    assert!(memory_critical(mem(26 * GB, 5 * GB)).is_none());
    assert!(memory_critical(mem(8 * GB, 1 * GB)).is_none());
}

#[test]
fn nearly_no_commit_is_the_red_line() {
    // This is the state that froze the desktop on a 16 GB machine with a 23 GB
    // pagefile: the commit limit was reached and Windows stopped responding.
    let why = memory_critical(mem(900 * 1024 * 1024, 300 * 1024 * 1024)).expect("should stop the title");
    assert!(why.contains("commit"), "{why}");
}

#[test]
fn no_ram_and_little_commit_also_stops_it() {
    let why = memory_critical(mem(2 * GB, 100 * 1024 * 1024)).expect("should stop the title");
    assert!(why.contains("physical"), "{why}");
}

#[test]
fn no_ram_but_plenty_of_commit_is_left_to_the_pagefile() {
    // Swapping is slow, not fatal; killing a run for it would be a lie.
    assert!(memory_critical(mem(20 * GB, 100 * 1024 * 1024)).is_none());
}

#[test]
fn a_failed_reading_never_kills_a_game() {
    assert!(memory_critical(Memory::default()).is_none());
}

// ---------------------------------------------------------------- other hosts

use super::{parse_repo, url_for};

#[test]
fn github_stays_bare_and_other_hosts_carry_their_own() {
    // What PortWatch and every mirror in this file use.
    assert_eq!(parse_repo("codec-d/cool_fox").as_deref(), Some("codec-d/cool_fox"));
    assert_eq!(url_for("codec-d/cool_fox"), "https://github.com/codec-d/cool_fox.git");
    // A link to anywhere else keeps its host, and the URL comes back intact.
    let repo = parse_repo("https://codefloe.com/TrustNo1/Darner").unwrap();
    assert_eq!(repo, "codefloe.com/TrustNo1/Darner");
    assert_eq!(url_for(&repo), "https://codefloe.com/TrustNo1/Darner.git");
    // Trailing slash and .git are tolerated, as people paste them.
    assert_eq!(
        parse_repo("https://codefloe.com/TrustNo1/Darner.git/").as_deref(),
        Some("codefloe.com/TrustNo1/Darner")
    );
}

#[test]
fn nonsense_is_refused_rather_than_cloned() {
    assert!(parse_repo("not a link").is_none());
    assert!(parse_repo("").is_none());
    assert!(parse_repo("https://github.com/").is_none());
}

#[test]
fn the_darner_recipe_renames_what_the_victory_recipe_assumed() {
    let m: Manifest = serde_json::from_str(include_str!("../recipes/darner.json")).unwrap();
    let exe = m.runtime.exe.as_deref().unwrap_or_default();
    assert!(exe.ends_with("darner.exe"), "exe is {exe:?}");
    assert!(m.build.steps.iter().any(|s| s.run.contains("-p darner")));
    // Darner prefixes its switches DARNER_, and it reads its own data dir - the
    // launcher's shared saves only work if it is told, so a recipe that forgot
    // this would silently strand a player's progress in another folder.
    assert_eq!(m.runtime.env.get("DARNER_DATA_DIR").map(String::as_str), Some("${DATA_DIR}"));
    assert_eq!(m.runtime.env.get("DARNER_CACHE_DIR").map(String::as_str), Some("${CACHE_DIR}"));
    assert_eq!(m.runtime.env.get("DARNER_DLSS").map(String::as_str), Some("1"));
    assert!(m.runtime.args.iter().any(|a| a == "${CONSOLE}"));
}
