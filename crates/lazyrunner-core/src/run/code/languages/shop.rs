//! For the language readers' tests: a made-up shop's files, its apps, and the map of them by name.

use std::path::PathBuf;

use crate::profile::{App, AppKind, Command, Health, Layer, Ready, outgoing};
use crate::run::code::{CodeMap, FileCache, STACK, scan};
use crate::testing::{TempDir, write};

pub struct Shop {
    temp: TempDir,
    pub root: PathBuf,
    apps: Vec<App>,
    layers: Vec<Layer>,
}

/// An app of `language` run by `run` in `cwd`.
fn app(key: &str, language: &str, cwd: &str, run: &str) -> App {
    let command = Command {
        run: run.split_whitespace().map(str::to_string).collect(),
        cwd: cwd.into(),
        port: None,
        build: Vec::new(),
        install: Vec::new(),
        setup: Vec::new(),
        install_from: Vec::new(),
        ready: Ready::Started,
        watch: Vec::new(),
        errors: Vec::new(),
        warnings: Vec::new(),
        frames: None,
        requests: Vec::new(),
        calls: outgoing::Log::default(),
        database: outgoing::Database::default(),
        audit: None,
        preset: Some(language.into()),
        path: Vec::new(),
        tools: Vec::new(),
        compose: None,
        migrations: None,
        tests: None,
    };
    App {
        key: key.into(),
        name: key.into(),
        icon: None,
        nerd_icon: None,
        kind: AppKind::Command(Box::new(command)),
        tests: Vec::new(),
        migrations: None,
        env: Vec::new(),
        depends_on: Vec::new(),
        wait_for: Vec::new(),
        health: Health::default(),
        restart_on_crash: false,
        log_file: None,
        enabled: true,
    }
}

impl Shop {
    pub fn new(label: &str, files: &[(&str, &str)]) -> Self {
        let temp = TempDir::new(label);
        let root = temp.join("shop");
        let shop = Self { temp, root, apps: Vec::new(), layers: Vec::new() };
        files.iter().fold(shop, |shop, (file, text)| shop.with(file, text))
    }

    pub fn with(self, file: &str, text: &str) -> Self {
        write(self.root.join(file), text);
        self
    }

    /// A file outside the repo, beside it.
    pub fn beside(self, file: &str, text: &str) -> Self {
        write(self.temp.join(file), text);
        self
    }

    pub fn app(mut self, key: &str, language: &str, cwd: &str, run: &str) -> Self {
        self.apps.push(app(key, language, cwd, run));
        self
    }

    pub fn layer(mut self, parts: &str, must_not_reference: &str) -> Self {
        self.layers.push(Layer { parts: parts.into(), must_not_reference: vec![must_not_reference.into()] });
        self
    }

    pub fn map(&self) -> Mapped {
        Mapped(scan(&self.root, &self.apps, &self.layers, &mut FileCache::default()))
    }
}

/// A map, read by name.
pub struct Mapped(pub CodeMap);

impl Mapped {
    /// The projects, sorted: each one's name, what it is and how many files it has.
    pub fn projects(&self) -> Vec<String> {
        self.sorted(None, |map, at| {
            let part = &map.parts[at];
            format!("{} {} {}", part.name, part.kind.name(), part.files)
        })
    }

    /// The projects' links, sorted: `orders > core`.
    pub fn links(&self) -> Vec<String> {
        self.linked(None)
    }

    /// The parts inside a project, sorted.
    pub fn inside(&self, project: &str) -> Vec<String> {
        self.sorted(Some(&self.id(project)), |map, at| map.parts[at].name.clone())
    }

    /// The links of the parts inside a project, sorted; to another project with a `*`.
    pub fn uses(&self, project: &str) -> Vec<String> {
        self.linked(Some(&self.id(project)))
    }

    /// The apps' links.
    pub fn apps(&self) -> Vec<String> {
        self.linked(Some(STACK))
    }

    /// The projects an app's code is, sorted.
    pub fn of(&self, app: &str) -> Vec<String> {
        let mut names: Vec<String> = self.0.app_projects(app).iter().map(|&at| self.0.parts[at].name.clone()).collect();
        names.sort_unstable();
        names
    }

    fn id(&self, project: &str) -> String {
        let at = self.0.named(project).unwrap_or_else(|| panic!("{project} in {:?}", self.projects()));
        self.0.parts[at].id.clone()
    }

    fn sorted(&self, inside: Option<&str>, says: impl Fn(&CodeMap, usize) -> String) -> Vec<String> {
        let own = (0..self.0.parts.len()).filter(|&at| self.0.parts[at].inside.as_deref() == inside);
        let mut said: Vec<String> = own.map(|at| says(&self.0, at)).collect();
        said.sort_unstable();
        said
    }

    fn linked(&self, inside: Option<&str>) -> Vec<String> {
        let name = |at: usize| {
            let part = &self.0.parts[at];
            let is_outside = part.inside.as_deref() != inside;
            format!("{}{}", part.name, if is_outside { "*" } else { "" })
        };
        let (_, links) = self.0.level(inside);
        let own = links.iter().filter(|link| self.0.parts[link.from].inside.as_deref() == inside);
        let mut said: Vec<String> = own.map(|link| format!("{} > {}", name(link.from), name(link.to))).collect();
        said.sort_unstable();
        said
    }
}
