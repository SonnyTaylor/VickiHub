// SPDX-License-Identifier: GPL-3.0-or-later
// VickiHub — new in this fork; a fork of Mandyhub by Zettrox. See NOTICE.

//! VickiHub, the Tauri window: the commands the React page in `ui/` calls, and
//! the tool modules it shares with the egui build in `../src` (unchanged there).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[path = "../../src/tools.rs"]
mod tools;

#[path = "../../src/fullscreen.rs"]
mod fullscreen;

mod backend;

use backend::*;

/// Runs a child process with no console window of its own (tools.rs asks for
/// this too, so it lives here at the crate root).
pub(crate) fn hide_window(c: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = c;
}

fn main() {
    tauri::Builder::default()
        .manage(Hub::load())
        .invoke_handler(tauri::generate_handler![
            bootstrap,
            fetch_projects,
            add_custom,
            remove_custom,
            add_local_exe,
            pick_exe,
            scan_builds,
            open_project_folder,
            builds,
            rollback,
            set_dump,
            add_dump,
            remove_dump,
            add_mod,
            mod_info,
            mod_readme,
            remove_mod,
            run_mod_step,
            saves_info_cmd,
            set_save_profile,
            set_saves_isolated,
            backup_saves_cmd,
            restore_backup,
            delete_backup,
            adopt_saves,
            open_saves,
            save_log,
            probe,
            check_files,
            pick_folder,
            find_game,
            save_settings,
            detect_tools,
            startup_dialog,
            startup_do,
            exit_after_job,
            send_press,
            quit,
            set_mirror,
            backgrounds,
            open_path,
            install,
            play,
            uninstall,
            defer_update,
            update_notes,
            install_tools,
        ])
        .run(tauri::generate_context!())
        .expect("VickiHub could not start");
}
