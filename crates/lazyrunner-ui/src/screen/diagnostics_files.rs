//! The diagnostics box's files (#131): the zips written before, newest first, what is inside one, and what a clean-up
//! can take away – older zips, those from when they were called bug reports, and the logs from before the current ones.
//! Only these are ever deleted: never a log being written now, or anything else in the state folder.

use std::fs::File;
use std::io::{self, ErrorKind, Read as _};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use jiff::ZonedDateTime;
use jiff::civil::DateTime;
use lazyrunner_core::time::STAMP;

/// The project's folders in its state folder: the zips', those of when they were bug reports, its apps' logs.
pub const FOLDER: &str = "diagnostics";
const OLD_FOLDER: &str = "bug-reports";
const LOGS: &str = "logs";
pub const PREFIX: &str = "lazyrunner-diagnostics-";
const EXTENSION: &str = ".zip";
/// A log from before the current one: an app's, and lazyrunner's own, which every project writes to.
const PREVIOUS: &str = ".prev.log";
const OWN_PREVIOUS: &str = "lazyrunner.prev.log";
/// How many zips are kept as a new one is written.
pub const KEPT: usize = 5;
/// The cells a stamp takes at the end of a file's name.
const STAMP_CELLS: usize = 15;
const ABOUT: &str = "about.txt";
/// What `about.txt` starts with, before the version.
const ABOUT_START: &str = "lazyrunner ";
/// Where a zip from before 1.210.1 holds the apps' output, and the picture of the screen it had.
const OUTPUT: &str = "output/";
const PICTURE: &str = ".svg";
/// The most of a file that is read, of all of a zip's together, and the most files of one.
const READ_MOST: u64 = 2 * 1024 * 1024;
const READ_ALL: u64 = 4 * READ_MOST;
const MOST_PAGES: usize = 50;
const KB: u64 = 1024;
const MB: u64 = KB * KB;

/// A zip written before.
#[derive(Clone, Debug, PartialEq)]
pub struct Zip {
    pub path: PathBuf,
    /// When it was written: as its name says, else as the file system does.
    pub taken: DateTime,
    /// The lazyrunner that wrote it, when it can be read.
    pub version: Option<String>,
    pub bytes: u64,
    /// It holds the apps' output or a picture of the screen: not one for a public issue.
    pub tells_of_project: bool,
}

/// A file in a zip, as text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub name: String,
    pub text: String,
}

/// What a clean-up can take away in one go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Leftover {
    pub what: String,
    /// What to know before it goes.
    pub note: &'static str,
    pub files: Vec<PathBuf>,
    pub bytes: u64,
    pub picked: bool,
}

/// How a deletion went: how much it freed, and what couldn't go.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Freed {
    pub bytes: u64,
    pub failed: Vec<String>,
}

/// The files (never a folder or a link) right in `folder` whose names `is_wanted` takes, with their sizes.
fn files(folder: &Path, is_wanted: impl Fn(&str) -> bool) -> Vec<(PathBuf, u64)> {
    let Ok(entries) = std::fs::read_dir(folder) else { return Vec::new() };
    let mut found: Vec<(PathBuf, u64)> = entries
        .flatten()
        .filter(|entry| is_wanted(&entry.file_name().to_string_lossy()))
        .filter_map(|entry| Some((entry.path(), entry.metadata().ok().filter(std::fs::Metadata::is_file)?.len())))
        .collect();
    found.sort();
    found
}

fn is_ours(name: &str) -> bool {
    name.starts_with(PREFIX) && name.ends_with(EXTENSION)
}

/// When the file was written, by the stamp its name ends with, else by the file system.
fn taken(path: &Path) -> DateTime {
    let stem = path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    let stamp = stem.len().checked_sub(STAMP_CELLS).and_then(|from| stem.get(from..));
    stamp.and_then(|stamp| DateTime::strptime(STAMP, stamp).ok()).unwrap_or_else(|| {
        let modified = std::fs::metadata(path).and_then(|meta| meta.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
        ZonedDateTime::try_from(modified).map(|at| at.datetime()).unwrap_or_default()
    })
}

fn open(path: &Path) -> io::Result<zip::ZipArchive<File>> {
    zip::ZipArchive::new(File::open(path)?).map_err(io::Error::other)
}

/// The version `about.txt` starts with, and whether the zip holds what tells of the project.
fn look(path: &Path) -> io::Result<(Option<String>, bool)> {
    let mut zip = open(path)?;
    let tells = zip.file_names().flatten().any(|name| name.starts_with(OUTPUT) || name.ends_with(PICTURE));
    let mut start = Vec::new();
    if let Ok(about) = zip.by_name(ABOUT) {
        about.take(KB).read_to_end(&mut start)?;
    }
    let start = String::from_utf8_lossy(&start);
    let version = start.strip_prefix(ABOUT_START).and_then(|rest| rest.split_whitespace().next());
    Ok((version.map(String::from), tells))
}

/// The zips in the project's state folder, newest first.
pub fn zips(state: &Path) -> Vec<Zip> {
    let all = [FOLDER, OLD_FOLDER]
        .into_iter()
        .flat_map(|folder| files(&state.join(folder), |name| name.ends_with(EXTENSION)));
    let mut zips: Vec<Zip> = all
        .map(|(path, bytes)| {
            let (version, tells_of_project) = look(&path).unwrap_or_default();
            Zip { taken: taken(&path), version, bytes, tells_of_project, path }
        })
        .collect();
    zips.sort_by(|a, b| b.taken.cmp(&a.taken).then_with(|| b.path.cmp(&a.path)));
    zips
}

/// `text` with nothing in it a terminal would act on: tabs as spaces, any other control character as a dot.
fn plain(text: &str) -> String {
    let shown = |symbol: char| match symbol {
        '\t' => "    ".to_string(),
        '\n' => "\n".to_string(),
        control if control.is_control() => "·".to_string(),
        other => other.to_string(),
    };
    text.trim_start_matches('\u{feff}').replace("\r\n", "\n").chars().map(shown).collect()
}

/// What's inside a zip, in its order: its files as text, a picture only named, what's too long or too many cut and
/// saying so.
pub fn pages(path: &Path) -> io::Result<Vec<Page>> {
    let mut zip = open(path)?;
    let mut left = READ_ALL;
    let mut pages = Vec::new();
    for at in 0..zip.len().min(MOST_PAGES) {
        let file = zip.by_index(at).map_err(io::Error::other)?;
        let (name, size) = (file.name().map_err(io::Error::other)?.into_owned(), file.size());
        let text = if name.ends_with(PICTURE) {
            format!("A picture of the screen, {}: whoever opens it sees what was on it.", said(size))
        } else {
            text_of(file, size, &mut left)?
        };
        pages.push(Page { name, text });
    }
    if zip.len() > MOST_PAGES {
        let text = format!("The zip has {} files; only its first {MOST_PAGES} are shown.", zip.len());
        pages.push(Page { name: "…".into(), text });
    }
    Ok(pages)
}

/// A file's text, `size` long, of what's `left` to read.
fn text_of(file: impl io::Read, size: u64, left: &mut u64) -> io::Result<String> {
    let most = READ_MOST.min(*left);
    let mut bytes = Vec::new();
    file.take(most).read_to_end(&mut bytes)?;
    *left -= bytes.len() as u64;
    let text = plain(&String::from_utf8_lossy(&bytes));
    Ok(if size > most {
        format!("{text}\n… only its first {} are shown: it has {}.", said(most), said(size))
    } else {
        text
    })
}

/// Keeps the newest [`KEPT`] zips as a new one was written. Those of when they were bug reports stay for a clean-up.
pub fn prune(state: &Path) {
    let mut kept = files(&state.join(FOLDER), is_ours);
    kept.sort_by_key(|(path, _)| std::cmp::Reverse(taken(path)));
    for (old, _) in kept.iter().skip(KEPT) {
        let _ = std::fs::remove_file(old);
    }
}

fn leftover(what: String, note: &'static str, found: Vec<(PathBuf, u64)>) -> Option<Leftover> {
    let bytes = found.iter().map(|(_, bytes)| bytes).sum();
    let files: Vec<PathBuf> = found.into_iter().map(|(path, _)| path).collect();
    (!files.is_empty()).then_some(Leftover { what, note, files, bytes, picked: true })
}

fn counted(count: usize, what: &str) -> String {
    format!("{count} {what}{}", if count == 1 { "" } else { "s" })
}

/// What a clean-up can take: every zip but the newest, the old bug reports, each app's log from before its current
/// one (`named` says an app's name by its key), and lazyrunner's own in `shared`, not picked as it isn't only this
/// project's.
pub fn leftovers(state: &Path, shared: &Path, named: impl Fn(&str) -> String) -> Vec<Leftover> {
    let mut zips = files(&state.join(FOLDER), is_ours);
    zips.sort_by_key(|(path, _)| std::cmp::Reverse(taken(path)));
    let older = zips.split_off(zips.len().min(1));
    let reports = files(&state.join(OLD_FOLDER), |name| name.ends_with(EXTENSION));
    let logs = files(&state.join(LOGS), |name| name.ends_with(PREVIOUS)).into_iter().filter_map(|(path, bytes)| {
        let name = path.file_name()?.to_string_lossy().into_owned();
        let what = format!("previous log of {}", named(name.strip_suffix(PREVIOUS)?));
        leftover(what, "", vec![(path, bytes)])
    });
    let own = files(shared, |name| name == OWN_PREVIOUS);
    let zips = [
        leftover(counted(older.len(), "older diagnostics zip"), "the newest stays", older),
        leftover(counted(reports.len(), "old bug report zip"), "with the apps' output", reports),
    ];
    let own = leftover("previous log of lazyrunner itself".into(), "every project's", own)
        .map(|own| Leftover { picked: false, ..own });
    zips.into_iter().flatten().chain(logs).chain(own).collect()
}

/// Deletes `paths`; one already gone is no failure.
pub fn delete(paths: &[PathBuf]) -> Freed {
    paths.iter().fold(Freed::default(), |freed, path| {
        let bytes = std::fs::metadata(path).map_or(0, |meta| meta.len());
        match std::fs::remove_file(path) {
            Ok(()) => Freed { bytes: freed.bytes + bytes, ..freed },
            Err(error) if error.kind() == ErrorKind::NotFound => freed,
            Err(error) => {
                let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
                Freed { failed: [freed.failed, vec![format!("{name}: {error}")]].concat(), ..freed }
            }
        }
    })
}

/// A size as it's said: `512 B`, `19 KB`, `1.4 MB`, `38 MB`.
pub fn said(bytes: u64) -> String {
    let megabytes = bytes as f64 / MB as f64;
    match bytes {
        _ if bytes < KB => format!("{bytes} B"),
        _ if bytes < MB => format!("{} KB", bytes.div_ceil(KB)),
        _ if megabytes < 10.0 => format!("{megabytes:.1} MB"),
        _ => format!("{megabytes:.0} MB"),
    }
}

/// When a zip was written, from `now`: `today 14:39`, `yesterday 09:12`, `29 Oct 12:41`, `29 Oct 2025`.
pub fn when(taken: DateTime, now: &ZonedDateTime) -> String {
    let today = now.date();
    match taken.date() {
        day if day == today => taken.strftime("today %H:%M").to_string(),
        day if today.yesterday().is_ok_and(|yesterday| day == yesterday) => {
            taken.strftime("yesterday %H:%M").to_string()
        }
        day if day.year() == today.year() => taken.strftime("%-d %b %H:%M").to_string(),
        _ => taken.strftime("%-d %b %Y").to_string(),
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use lazyrunner_core::testing::TempDir;

    use super::*;

    /// A zip at `path` holding `held`.
    fn written(path: &Path, held: &[(&str, &str)]) {
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("made");
        let mut zip = zip::ZipWriter::new(File::create(path).expect("made"));
        for (name, text) in held {
            zip.start_file(*name, zip::write::SimpleFileOptions::default()).expect("started");
            zip.write_all(text.as_bytes()).expect("written");
        }
        zip.finish().expect("finished");
    }

    fn log(path: &Path, bytes: usize) {
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("made");
        std::fs::write(path, vec![b'x'; bytes]).expect("written");
    }

    #[test]
    fn the_zips_come_newest_first_with_their_version_and_whether_they_tell_of_the_project() {
        let temp = TempDir::new("diagnostics-zips");
        let state = temp.path();
        written(
            &state.join("diagnostics/lazyrunner-diagnostics-20261229-140100.zip"),
            &[("about.txt", "lazyrunner 1.210.1 (windows x86_64)\nopen for: 3 s"), ("lazyrunner.log", "started")],
        );
        written(
            &state.join("bug-reports/lazyrunner-bug-report-20261029-124100.zip"),
            &[("about.txt", "lazyrunner 1.35.0 (windows x86_64)"), ("output/orders.log", "select * from Customers")],
        );
        std::fs::write(state.join("diagnostics/lazyrunner-diagnostics-20261230-080000.zip"), "cut short")
            .expect("made");
        std::fs::write(state.join("diagnostics/notes.txt"), "mine").expect("made");
        let zips = zips(state);
        let seen: Vec<(String, Option<&str>, bool)> =
            zips.iter().map(|zip| (zip.taken.to_string(), zip.version.as_deref(), zip.tells_of_project)).collect();
        assert_eq!(
            seen,
            [
                ("2026-12-30T08:00:00".to_string(), None, false),
                ("2026-12-29T14:01:00".to_string(), Some("1.210.1"), false),
                ("2026-10-29T12:41:00".to_string(), Some("1.35.0"), true),
            ]
        );
        assert!(pages(&zips[0].path).is_err(), "a damaged one says so when it's opened");
    }

    #[test]
    fn a_zips_files_are_plain_text_a_picture_only_named() {
        let temp = TempDir::new("diagnostics-pages");
        let path = temp.path().join("a.zip");
        written(
            &path,
            &[
                ("about.txt", "\u{feff}lazyrunner 1.0.0\r\n\tone\u{1b}[31m"),
                ("screen.svg", "<svg/>"),
                ("long.log", &"y".repeat(READ_MOST as usize + 5)),
            ],
        );
        let pages = pages(&path).expect("read");
        assert_eq!(pages[0].text, "lazyrunner 1.0.0\n    one·[31m", "nothing a terminal would act on");
        assert!(pages[1].text.starts_with("A picture of the screen, 6 B"), "{}", pages[1].text);
        assert!(pages[2].text.ends_with("only its first 2.0 MB are shown: it has 2.0 MB."), "a long one says it's cut");
    }

    #[test]
    fn a_version_is_read_whatever_a_long_about_cuts_in_two() {
        let temp = TempDir::new("diagnostics-about");
        let path = temp.path().join("diagnostics/a.zip");
        for cells in 0..2 {
            let about = format!("lazyrunner 1.2.3 {}{}", "x".repeat(cells), "·".repeat(KB as usize));
            written(&path, &[("about.txt", &about)]);
            assert_eq!(zips(temp.path())[0].version.as_deref(), Some("1.2.3"));
        }
    }

    #[test]
    fn a_zip_with_too_much_in_it_is_cut_and_says_so() {
        let temp = TempDir::new("diagnostics-much");
        let path = temp.path().join("a.zip");
        let long = "z".repeat(READ_MOST as usize);
        let names: Vec<String> = (0..MOST_PAGES + 5).map(|at| format!("output/{at}.log")).collect();
        let held: Vec<(&str, &str)> = names.iter().map(|name| (name.as_str(), long.as_str())).take(6).collect();
        let rest = names.iter().skip(6).map(|name| (name.as_str(), "short"));
        written(&path, &held.into_iter().chain(rest).collect::<Vec<_>>());
        let pages = pages(&path).expect("read");
        assert_eq!(pages.len(), MOST_PAGES + 1);
        assert_eq!(pages[MOST_PAGES].text, "The zip has 55 files; only its first 50 are shown.");
        assert!(pages[4].text.ends_with("only its first 0 B are shown: it has 2.0 MB."), "{}", pages[4].text);
        assert!(pages.iter().map(|page| page.text.len() as u64).sum::<u64>() < READ_ALL + 10 * KB);
    }

    #[test]
    fn a_new_zip_keeps_the_last_five_and_nothing_else_goes() {
        let temp = TempDir::new("diagnostics-prune");
        let folder = temp.path().join(FOLDER);
        for day in 10..18 {
            log(&folder.join(format!("{PREFIX}202612{day}-120000.zip")), 1);
        }
        log(&folder.join("kept-by-hand.zip"), 1);
        prune(temp.path());
        let left: Vec<String> = files(&folder, |_| true)
            .iter()
            .map(|(path, _)| path.file_name().expect("a name").to_string_lossy().into_owned())
            .collect();
        assert_eq!(left.len(), KEPT + 1, "{left:?}");
        assert!(left.contains(&"kept-by-hand.zip".to_string()), "one it didn't write stays");
        assert!(
            left.contains(&format!("{PREFIX}20261217-120000.zip"))
                && left.contains(&format!("{PREFIX}20261213-120000.zip"))
        );
    }

    #[test]
    fn a_clean_up_lists_what_can_go_and_never_what_is_written_now() {
        let temp = TempDir::new("diagnostics-leftovers");
        let (state, shared) = (temp.path().join("shop"), temp.path().to_path_buf());
        for day in [27, 28, 29] {
            log(&state.join(format!("diagnostics/{PREFIX}202612{day}-120000.zip")), 100);
        }
        log(&state.join("bug-reports/lazyrunner-bug-report-20261029-124100.zip"), 40);
        for (name, bytes) in [("logs/orders.log", 9), ("logs/orders.prev.log", 3000), ("session.json", 5)] {
            log(&state.join(name), bytes);
        }
        std::fs::create_dir_all(state.join("logs/folder.prev.log")).expect("made");
        log(&shared.join("lazyrunner.log"), 7);
        log(&shared.join("lazyrunner.prev.log"), 70);
        let found = leftovers(&state, &shared, |key| if key == "orders" { "Orders".into() } else { key.into() });
        let seen: Vec<(&str, u64, bool)> =
            found.iter().map(|each| (each.what.as_str(), each.bytes, each.picked)).collect();
        assert_eq!(
            seen,
            [
                ("2 older diagnostics zips", 200, true),
                ("1 old bug report zip", 40, true),
                ("previous log of Orders", 3000, true),
                ("previous log of lazyrunner itself", 70, false),
            ]
        );
        let all: Vec<PathBuf> = found.into_iter().flat_map(|each| each.files).collect();
        assert_eq!(delete(&all), Freed { bytes: 3310, failed: Vec::new() });
        assert_eq!(delete(&all), Freed::default(), "gone already is no failure");
        for left in ["shop/logs/orders.log", "shop/session.json", "lazyrunner.log"] {
            assert!(temp.path().join(left).exists(), "{left} stays");
        }
        assert!(state.join(format!("diagnostics/{PREFIX}20261229-120000.zip")).exists(), "the newest stays");
        assert!(leftovers(&state, &shared, |key| key.to_string()).is_empty());
    }

    #[test]
    fn sizes_and_times_are_said_short() {
        assert_eq!(
            [0, 1023, 1024, 19_000, 1_500_000, 40_000_000].map(said),
            ["0 B", "1023 B", "1 KB", "19 KB", "1.4 MB", "38 MB"]
        );
        let now: ZonedDateTime = "2026-12-30T10:00:00[UTC]".parse().expect("a time");
        let at = |text: &str| when(text.parse().expect("a time"), &now);
        assert_eq!(at("2026-12-30T09:05:00"), "today 09:05");
        assert_eq!(at("2026-12-29T14:39:00"), "yesterday 14:39");
        assert_eq!(at("2026-10-09T12:41:00"), "9 Oct 12:41");
        assert_eq!(at("2025-10-29T12:41:00"), "29 Oct 2025");
    }
}
