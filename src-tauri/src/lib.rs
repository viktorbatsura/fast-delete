mod commands;
pub mod drives;
pub mod elevation;
pub mod engine;
pub mod fs_ops;
pub mod known_folders;
pub mod nav;
pub mod queue;

#[cfg(test)]
mod test_support;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            app.handle().plugin(tauri_plugin_updater::Builder::new().build())?;
            commands::init(app);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::system_info,
            commands::list_drives,
            commands::list_dir,
            commands::suggest_paths,
            commands::queue_snapshot,
            commands::queue_add,
            commands::queue_remove,
            commands::queue_set_keep_root,
            commands::queue_clear_finished,
            commands::queue_start,
            commands::queue_cancel,
            commands::restart_as_admin,
            commands::known_folders,
            commands::rename_entry,
            commands::create_folder,
            commands::open_path,
            commands::reveal_path,
            commands::folder_size,
        ])
        .run(tauri::generate_context!())
        .expect("failed to start Fast Delete");
}
