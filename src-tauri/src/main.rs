#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::sync::Arc;

use laminar_core::agents::{self, Agent, AgentsView, Homes};
use laminar_core::config::{Config, Preset};
use laminar_core::control::{self, Control};
use laminar_core::diff::DiffOptions;
use laminar_core::edit::{EditOutcome, EditRequest, PromptsView};
use laminar_core::engine::{Comparison, DryRun, ExportPart, SaveOutcome, Snapshot};
use laminar_core::presets;
use laminar_core::types::{Detail, Flags, FlagsChange, LogLevel, Part, ProxyStatus};
use laminar_core::{Engine, EngineOptions, Event, EventSink};
use tauri::menu::{MenuItem, MenuItemKind};
use tauri::plugin::{self, TauriPlugin};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, Url, Wry};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_window_state::StateFlags;

struct TauriSink(AppHandle);

impl EventSink for TauriSink {
    fn emit(&self, event: Event) {
        let _ = self.0.emit("laminar:event", &event);
    }
}

type Eng<'a> = State<'a, Arc<Engine>>;

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| format!("internal error: {e}"))
}

#[tauri::command]
async fn get_snapshot(engine: Eng<'_>) -> Result<Snapshot, String> {
    let e = engine.inner().clone();
    blocking(move || e.snapshot()).await
}

#[tauri::command]
async fn set_flags(engine: Eng<'_>, change: FlagsChange) -> Result<Flags, String> {
    let e = engine.inner().clone();
    blocking(move || e.set_flags(change)).await
}

#[tauri::command]
async fn get_detail(engine: Eng<'_>, id: u64) -> Result<Option<Detail>, String> {
    let e = engine.inner().clone();
    blocking(move || e.detail(id)).await
}

#[tauri::command]
async fn get_prompts(engine: Eng<'_>, id: u64) -> Result<PromptsView, String> {
    let e = engine.inner().clone();
    blocking(move || e.prompts(id)).await?
}

#[tauri::command]
async fn edit_prompt(engine: Eng<'_>, edit: EditRequest) -> Result<EditOutcome, String> {
    let e = engine.inner().clone();
    blocking(move || e.edit_prompt(&edit)).await?
}

#[tauri::command]
async fn clear_records(engine: Eng<'_>) -> Result<(), String> {
    let e = engine.inner().clone();
    blocking(move || e.clear()).await
}

#[tauri::command]
async fn save_config(engine: Eng<'_>, base: u64, config: Config) -> Result<SaveOutcome, String> {
    let e = engine.inner().clone();
    blocking(move || e.save_config(base, config, None)).await
}

#[tauri::command]
async fn apply_proxy(
    engine: Eng<'_>,
    listen: String,
    upstream: String,
) -> Result<ProxyStatus, String> {
    engine.inner().clone().reconfigure(&listen, &upstream).await
}

#[tauri::command]
async fn compare(
    engine: Eng<'_>,
    a: (u64, Part),
    b: (u64, Part),
    options: DiffOptions,
) -> Result<Comparison, String> {
    let e = engine.inner().clone();
    blocking(move || e.compare(a, b, options)).await?
}

#[tauri::command]
async fn dry_run(
    engine: Eng<'_>,
    id: u64,
    preset: Option<u64>,
    ultracode: bool,
    options: DiffOptions,
) -> Result<DryRun, String> {
    let e = engine.inner().clone();
    blocking(move || e.dry_run(id, preset, ultracode, options)).await?
}

#[tauri::command]
async fn dismiss_notices(engine: Eng<'_>) -> Result<(), String> {
    engine.dismiss_notices();
    Ok(())
}

fn save_dialog(app: &AppHandle, name: String) -> Result<Option<PathBuf>, String> {
    let mut dialog = app
        .dialog()
        .file()
        .add_filter("JSON", &["json"])
        .set_file_name(name);
    if let Some(w) = app.get_webview_window("main") {
        dialog = dialog.set_parent(&w);
    }
    let picked = dialog.blocking_save_file().map(|p| p.into_path());
    picked.transpose().map_err(|e| e.to_string())
}

#[tauri::command]
async fn export(
    app: AppHandle,
    engine: Eng<'_>,
    id: u64,
    part: ExportPart,
) -> Result<Option<String>, String> {
    let e = engine.inner().clone();
    blocking(move || {
        let suffix = match part {
            ExportPart::Request => "request",
            ExportPart::Forwarded => "forwarded",
            ExportPart::Response => "response",
            ExportPart::Bundle => "exchange",
        };
        let Some(path) = save_dialog(&app, format!("laminar-{id}-{suffix}.json"))? else {
            return Ok(None);
        };
        e.export(id, part, &path)?;
        Ok(Some(path.display().to_string()))
    })
    .await?
}

#[tauri::command]
async fn export_preset(app: AppHandle, preset: Preset) -> Result<Option<String>, String> {
    blocking(move || {
        let Some(path) = save_dialog(&app, presets::file_name(&preset))? else {
            return Ok(None);
        };
        presets::save(&preset, &path)?;
        Ok(Some(path.display().to_string()))
    })
    .await?
}

#[tauri::command]
async fn personal_in(preset: Preset) -> Result<Vec<String>, String> {
    blocking(move || presets::personal_in(&preset)).await
}

#[tauri::command]
async fn read_presets(text: String) -> Result<Vec<Preset>, String> {
    blocking(move || presets::read(&text)).await?
}

#[tauri::command]
async fn read_preset_file(path: PathBuf) -> Result<Vec<Preset>, String> {
    blocking(move || presets::open(&path)).await?
}

#[tauri::command]
async fn reveal_config(engine: Eng<'_>) -> Result<(), String> {
    let e = engine.inner().clone();
    blocking(move || {
        let path = e.config_file()?;
        tauri_plugin_opener::reveal_item_in_dir(path).map_err(|err| err.to_string())
    })
    .await?
}

fn agents_here() -> Result<(Homes, PathBuf), String> {
    Ok((Homes::of_user()?, agents::cli_path()?))
}

#[tauri::command]
async fn get_agents() -> Result<AgentsView, String> {
    blocking(|| {
        let (homes, cli) = agents_here()?;
        Ok(agents::overview(&homes, &cli))
    })
    .await?
}

#[tauri::command]
async fn set_skill(agent: Agent, installed: bool) -> Result<AgentsView, String> {
    blocking(move || {
        let (homes, cli) = agents_here()?;
        if installed {
            agents::install(&homes, agent, &cli)?;
        } else {
            agents::remove(&homes, agent)?;
        }
        Ok(agents::overview(&homes, &cli))
    })
    .await?
}

#[tauri::command]
fn set_edits_name(engine: Eng<'_>, name: String) {
    engine.set_edits_name(&name);
}

async fn welcome_agents(app: AppHandle, engine: Arc<Engine>) {
    match control::open(engine.clone()).await {
        Ok(door) => {
            app.manage(door);
        }
        Err(e) => engine.log(
            LogLevel::Warn,
            format!("laminar-cli cannot reach this window: {e}"),
        ),
    }
    let _ = blocking(|| {
        if let Ok((homes, cli)) = agents_here() {
            agents::refresh(&homes, &cli);
        }
    })
    .await;
}

fn is_own_page(url: &Url, dev: Option<&Url>) -> bool {
    url.scheme() == "tauri"
        || url.host_str() == Some("tauri.localhost")
        || dev.is_some_and(|dev| dev.origin() == url.origin())
}

fn own_pages_only() -> TauriPlugin<Wry> {
    plugin::Builder::new("own-pages-only")
        .on_navigation(|webview, url| {
            let dev = webview.config().build.dev_url.as_ref();
            is_own_page(url, dev.filter(|_| tauri::is_dev()))
        })
        .build()
}

const QUIT: &str = "quit";

fn quit_like_the_close_button(app: &AppHandle) -> tauri::Result<()> {
    let Some(menu) = app.menu() else {
        return Ok(());
    };
    if let Some(MenuItemKind::Submenu(own)) = menu.items()?.first()
        && let Some(quit) = own.items()?.last()
    {
        own.remove(quit)?;
        let name = format!("Quit {}", app.package_info().name);
        own.append(&MenuItem::with_id(app, QUIT, name, true, Some("Cmd+Q"))?)?;
    }
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        .plugin(
            tauri_plugin_window_state::Builder::new()
                .with_state_flags(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED)
                .build(),
        )
        .plugin(own_pages_only())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .on_menu_event(|app, event| {
            if event.id() == QUIT {
                app.exit(0);
            }
        })
        .setup(|app| {
            quit_like_the_close_button(app.handle())?;
            let opts = EngineOptions::from_env(app.package_info().version.to_string());
            let engine = Engine::new(opts, Arc::new(TauriSink(app.handle().clone())))?;
            app.manage(engine.clone());
            tauri::async_runtime::spawn(welcome_agents(app.handle().clone(), engine.clone()));
            tauri::async_runtime::spawn(async move {
                engine.start().await;
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            set_flags,
            get_detail,
            get_prompts,
            edit_prompt,
            clear_records,
            save_config,
            apply_proxy,
            compare,
            dry_run,
            dismiss_notices,
            export,
            export_preset,
            personal_in,
            read_presets,
            read_preset_file,
            reveal_config,
            get_agents,
            set_skill,
            set_edits_name,
        ])
        .build(tauri::generate_context!())
        .expect("error while starting laminar")
        .run(|app, event| {
            if let RunEvent::Exit = event
                && let Some(door) = app.try_state::<Control>()
            {
                door.close();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_opens_only_its_own_pages() {
        let url = |s: &str| Url::parse(s).unwrap();
        let dev = url("http://localhost:5173");
        for own in ["tauri://localhost", "http://tauri.localhost/index.html"] {
            assert!(is_own_page(&url(own), None), "{own}");
        }
        assert!(is_own_page(&url("http://localhost:5173/"), Some(&dev)));
        assert!(!is_own_page(&url("http://localhost:5173/"), None));
        for other in [
            "file:///home/jo/preset.json",
            "https://example.com/tauri.localhost",
            "http://localhost:8080/",
        ] {
            assert!(!is_own_page(&url(other), Some(&dev)), "{other}");
        }
    }
}
