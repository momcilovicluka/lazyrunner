//! `, A z`: the diagnostics zip, ready to attach to a public bug report: lazyrunner's and the tools' versions, what
//! lazyrunner was doing (its update, its screen, the other lazyrunners open), the apps' kinds and states, and
//! lazyrunner's log. Nothing of the project: its names, paths, queries and addresses are taken out ([`super::scrub`]),
//! the settings and the profile keep only their shape, and the apps' output and the picture of the screen stay out.
//! Written in the background (the tools take a moment to say their versions) into the project's state folder; the log
//! says where. The startup checklist's report (`c`) is here too, and the screen as a picture, for the snapshot.

use std::io::Write as _;
use std::path::Path;

use lazyrunner_core::changelog::VERSION;
use lazyrunner_core::config::Toggle;
use lazyrunner_core::output::Hue;
use lazyrunner_core::profile::{AppKind, services};
use lazyrunner_core::run::checks::Status;
use lazyrunner_core::run::secrets::mask_text;
use lazyrunner_core::run::{Controller, checks, instances};
use lazyrunner_core::{apptypes, links};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use serde_json::Value;

use super::Ui;
use super::checklist::Checklist;
use super::diagnostics_files::{self, FOLDER, PREFIX};
use super::scrub::{self, Scrub};
use crate::svg;

/// The log's line for a zip written: these around its path.
pub const WRITTEN: &str = "Diagnostics zip: ";
/// The extension of a zip that isn't whole yet.
const PART: &str = "zip.part";
pub const SHARE: &str = " - look over its log before you share it";
/// What isn't in it, said in it: whoever reads it knows to ask.
const LEFT_OUT: &str = "Left out: the project's names, paths, queries and addresses, the apps' output and the picture of \
                        the screen. If the problem shows only there, add the few lines that show it by hand.";
/// The screen's size when the terminal doesn't say.
const SCREEN: (u16, u16) = (160, 45);

fn pretty(value: &Value) -> Vec<u8> {
    serde_json::to_vec_pretty(value).unwrap_or_default()
}

/// lazyrunner, the project and its apps, the terminal; the tools' versions come after.
pub(super) fn about(ui: &Ui, controller: &Controller, size: (u16, u16)) -> String {
    let mut lines = vec![
        format!("lazyrunner {VERSION} ({} {})", std::env::consts::OS, std::env::consts::ARCH),
        format!("project: {}  ·  branch: {}", controller.project.name, controller.branch),
        format!("database: {}", mask_text(controller.db_label.as_deref().unwrap_or("none"))),
        format!("terminal: {}x{}  ·  theme: {}  ·  nerd icons: {}", size.0, size.1, ui.theme.id, ui.nerd),
        String::new(),
        "apps:".to_string(),
    ];
    for (app, state) in controller.apps.iter().zip(&controller.states) {
        let kind = app.traits().name;
        let language = apptypes::language(app).map_or(String::new(), |language| format!(", {language}"));
        let up = if state.is_up() { ", up" } else { "" };
        lines.push(format!(
            "  {} ({kind}{language}): {}{up}, {} errors, {} warnings",
            app.name,
            state.status.name(),
            state.errors,
            state.warnings
        ));
    }
    lines.join("\n")
}

/// What lazyrunner was doing, for the zip: nothing in it names the project.
fn doing(ui: &Ui, controller: &Controller, size: (u16, u16)) -> String {
    let on = |on: bool| if on { "on" } else { "off" };
    let screen = match (&ui.overlay, &ui.behind, &ui.picker) {
        (_, _, Some(_)) => "database".to_string(),
        (Some(open), Some(behind), _) => format!("{}, over {}", open.kind(), behind.kind()),
        (Some(open), None, _) | (None, Some(open), _) => open.kind().to_string(),
        (None, None, None) => "the columns".to_string(),
    };
    let own = std::process::id();
    let others: Vec<String> = instances::read(&controller.paths().state_dir)
        .into_iter()
        .filter(|other| other.pid != own)
        .map(|other| format!("v{}{}", other.version, if other.headless { " (headless)" } else { "" }))
        .collect();
    let mut lines = vec![
        format!("lazyrunner {VERSION} ({} {})", std::env::consts::OS, std::env::consts::ARCH),
        format!("open for: {} s", ui.now.saturating_duration_since(ui.started).as_secs()),
        format!("terminal: {}x{}  ·  theme: {}  ·  nerd icons: {}", size.0, size.1, ui.theme.id, ui.nerd),
        format!("auto-update: {}", on(controller.setting(Toggle::AutoUpdate))),
        format!("update: {}", crate::project_run::update_state(ui, controller)),
        format!("screen: {screen}  ·  following an agent: {}", on(ui.follow.on)),
        format!("other lazyrunners open: {}", if others.is_empty() { "none".into() } else { others.join(", ") }),
        format!("database: {}", if controller.db_label.is_some() { "one in use" } else { "none" }),
        String::new(),
        "apps:".to_string(),
    ];
    for (index, (app, state)) in controller.apps.iter().zip(&controller.states).enumerate() {
        let language = apptypes::language(app).map_or(String::new(), |language| format!(", {language}"));
        lines.push(format!(
            "  app {} ({}{language}): {}{}, {} errors, {} warnings, {} lines",
            index + 1,
            app.traits().name,
            state.status.name(),
            if state.is_up() { ", up" } else { "" },
            state.errors,
            state.warnings,
            state.output.len()
        ));
    }
    lines.join("\n")
}

/// The screen as it is now, drawn once more as a picture.
pub(crate) fn screen(ui: &mut Ui, controller: &Controller, size: (u16, u16)) -> String {
    let Ok(mut terminal) = Terminal::new(TestBackend::new(size.0, size.1));
    if terminal.draw(|frame| super::draw(frame, ui, controller)).is_err() {
        return String::new();
    }
    let (fg, bg) = ui.theme.terminal.clone().unwrap_or((None, None));
    let title = format!("lazyrunner — {}", controller.project.name);
    let (fg, bg) = (fg.unwrap_or_else(|| svg::DEFAULT_FG.into()), bg.unwrap_or_else(|| svg::DEFAULT_BG.into()));
    svg::render(terminal.backend().buffer(), &title, &fg, &bg)
}

/// The startup checklist as Markdown for an issue (`c`): lazyrunner, the project and its apps, each check's result
/// and how long it took, the apps' ports and where they are, and what fixes the problems - secrets masked.
pub fn checklist_report(ui: &Ui, controller: &Controller, list: &Checklist) -> String {
    let size = crossterm::terminal::size().unwrap_or(SCREEN);
    let mut lines = vec![
        "## lazyrunner startup checklist".to_string(),
        String::new(),
        "```".into(),
        about(ui, controller, size),
        "```".into(),
        String::new(),
        "| Group | Check | Result | Detail | Took |".into(),
        "|---|---|---|---|---|".into(),
    ];
    for (item, row) in list.items.iter().zip(&list.rows) {
        let took = row.took.map_or(String::new(), |took| format!("{:.1} s", took.as_secs_f64()));
        let result = match item.status {
            Status::Ok => "ok",
            Status::Warn => "warning",
            Status::Fail => "failed",
            Status::Skip => "skipped",
            Status::Pending | Status::Running => "not done",
        };
        let (group, detail) = (row.kind.group().name(), cell(&mask_text(&item.detail)));
        lines.push(format!("| {group} | {} | {result} | {detail} | {took} |", cell(&item.name)));
    }
    lines.extend([String::new(), "| App | Port | Where |".into(), "|---|---|---|".into()]);
    for app in &controller.apps {
        let port = controller.port(&app.key).map_or(String::new(), |port| port.to_string());
        let place = match &app.kind {
            AppKind::Dotnet { project, .. } => project,
            AppKind::Npm { dir, .. } => dir,
            AppKind::Command(_) if services::is_theirs(app) => "lazyrunner's state folder",
            AppKind::Command(_) if services::is_installed(app) => "its Windows service",
            AppKind::Command(command) => &command.cwd,
        };
        lines.push(format!("| {} | {port} | {} |", cell(&app.name), cell(place)));
    }
    let fixes: Vec<String> = (0..list.items.len())
        .filter_map(|index| Some(format!("- {}: {}", list.items[index].name, list.fix_of(index)?.advice())))
        .collect();
    if !fixes.is_empty() {
        lines.extend([String::new(), "What fixes them:".into()]);
        lines.extend(fixes);
    }
    lines.join("\n") + "\n"
}

/// Text for a Markdown table's cell: its pipes escaped.
fn cell(text: &str) -> String {
    text.replace('|', "\\|")
}

/// `g` in the diagnostics box: gathers the report, then writes it in the background, unless one is being written; the
/// log says where it went, and only the last few stay.
pub fn write(ui: &mut Ui, controller: &mut Controller) {
    if ui.zip_writing.is_some() {
        return;
    }
    let size = crossterm::terminal::size().unwrap_or(SCREEN);
    let profile = lazyrunner_core::json::read(&controller.project.path).unwrap_or(Value::Null);
    let mut files: Vec<(String, Vec<u8>)> = vec![
        ("settings.json".into(), pretty(&scrub::settings(&controller.config))),
        ("profile.json".into(), pretty(&scrub::profile(&profile))),
        ("lazyrunner.log".into(), Scrub::new(controller).log(controller).into_bytes()),
    ];
    // What was on screen before the diagnostics box: the box itself tells nothing.
    let own_box = ui.overlay.take();
    let behind = ui.behind.take();
    ui.overlay = behind;
    let about = doing(ui, controller, size);
    ui.behind = std::mem::replace(&mut ui.overlay, own_box);
    let stamp = jiff::ZonedDateTime::now().strftime(lazyrunner_core::time::STAMP);
    let path = controller.state_folder().join(FOLDER).join(format!("{PREFIX}{stamp}.zip"));
    let (send, receive) = std::sync::mpsc::channel();
    ui.replays.push(receive);
    let (tell, writing) = std::sync::mpsc::channel();
    ui.zip_writing = Some(writing);
    let state = controller.state_folder().to_path_buf();
    controller.add_log("Writing the diagnostics zip…", Hue::DarkGray);
    std::thread::spawn(move || {
        let tools: Vec<String> = checks::tool_versions()
            .into_iter()
            .map(|(tool, version)| format!("  {tool}: {}", version.unwrap_or_else(|| "not found".into())))
            .collect();
        files.insert(
            0,
            ("about.txt".into(), format!("{about}\n\ntools:\n{}\n\n{LEFT_OUT}\n", tools.join("\n")).into_bytes()),
        );
        let said = match zip(&path, &files) {
            Ok(()) => {
                diagnostics_files::prune(&state);
                let _ = tell.send(Some(path.clone()));
                (Hue::Green, format!("{WRITTEN}{}{SHARE}", path.display()))
            }
            Err(error) => {
                let _ = tell.send(None);
                (Hue::Red, format!("✗ Couldn't write the diagnostics zip: {error}"))
            }
        };
        let _ = send.send(said);
    });
}

/// The zip a line of the log says was written.
pub fn written(text: &str) -> Option<&str> {
    text.strip_prefix(WRITTEN)?.strip_suffix(SHARE)
}

/// A click on the zip's path in the log (`link` in `Ui::links`): the zip in the file manager.
pub fn reveal(ui: &Ui, controller: &mut Controller, link: usize) {
    let Some(links::Target::File { path, .. }) = ui.links.get(link) else { return };
    let zip = std::path::PathBuf::from(path);
    show(ui, controller, &zip);
}

/// The zip in the file manager; the log says so.
pub fn show(ui: &Ui, controller: &mut Controller, zip: &Path) {
    let name = zip.file_name().map_or(String::new(), |name| name.to_string_lossy().into_owned());
    if !zip.exists() {
        controller.add_log(format!("{name} isn't there any more"), Hue::Yellow);
    } else if (ui.revealer)(zip) {
        controller.add_log(format!("Showing {name} in its folder"), Hue::DarkGray);
    } else {
        controller.add_log(format!("✗ Couldn't show {name} in its folder"), Hue::Red);
    }
}

/// Writes the zip beside its place and moves it there once it's whole: a failed one leaves nothing behind.
fn zip(path: &Path, files: &[(String, Vec<u8>)]) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let part = path.with_extension(PART);
    let written = fill(&part, files).and_then(|()| std::fs::rename(&part, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    written
}

fn fill(path: &Path, files: &[(String, Vec<u8>)]) -> std::io::Result<()> {
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path)?);
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, bytes) in files {
        zip.start_file(name.as_str(), options).map_err(std::io::Error::other)?;
        zip.write_all(bytes)?;
    }
    zip.finish().map_err(std::io::Error::other)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zip_that_cant_be_written_leaves_nothing_behind() {
        let temp = lazyrunner_core::testing::TempDir::new("bundle-failed");
        let taken = temp.path().join("taken.zip");
        std::fs::create_dir_all(taken.join("full")).expect("made");
        let files = [("about.txt".to_string(), b"lazyrunner".to_vec())];
        assert!(zip(&taken, &files).is_err());
        zip(&temp.path().join("fine.zip"), &files).expect("written");
        let mut left: Vec<_> =
            std::fs::read_dir(temp.path()).expect("read").flatten().map(|entry| entry.file_name()).collect();
        left.sort();
        assert_eq!(left, ["fine.zip", "taken.zip"]);
    }

    #[test]
    fn secrets_are_masked_in_lines() {
        let line =
            "Server=sql;Database=Shop;User Id=sa;Password=hunter2;  https://bob:pa55@feed.example/  Bearer abc.def";
        assert_eq!(
            mask_text(line),
            "Server=sql;Database=Shop;User Id=sa;Password=***;  https://bob:***@feed.example/  Bearer ***"
        );
    }
}
