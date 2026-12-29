use super::*;
use crate::profile::COMPOSE_PS;

fn infra() -> Compose {
    Compose { file: Some(r"ops\compose.yaml".into()), services: vec!["db".into()], ..Compose::default() }
}

fn env(pairs: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
    pairs.iter().map(|(name, value)| (name.into(), value.into())).collect()
}

/// The words `engine` starts its compose with, from the program on.
fn words(engine: &Engine, verb: &str, options: &[&str]) -> String {
    let args = engine.compose_args(&infra(), verb, options);
    let spec = engine.spec_of("it".into(), Path::new("repo"), Vec::new(), &args);
    let words: Vec<String> = spec.args.iter().map(|word| word.to_string_lossy().into_owned()).collect();
    format!("{} {}", spec.program.display(), words.join(" "))
}

#[test]
fn docker_on_path_comes_first_then_podman() {
    let among = |programs: &[&str]| Engine::among(|program| programs.contains(&program));
    assert_eq!(among(&["podman", "docker"]), Some(Engine::Docker));
    assert_eq!(among(&["podman", "wsl"]), Some(Engine::Podman));
    assert_eq!(among(&["wsl"]), None, "a Docker in WSL is asked for apart");
}

#[test]
fn each_engine_gets_the_same_compose_arguments_and_dockers_are_as_they_were() {
    let plain = r"compose --ansi never -f ops\compose.yaml ps --all --format json db";
    let ps = ["--all", "--format", "json"];
    assert_eq!(words(&Engine::Docker, COMPOSE_PS, &ps), format!("it {plain}"));
    assert_eq!(words(&Engine::Podman, COMPOSE_PS, &ps), format!("it {plain}"));
    let wsl = Engine::Wsl("Ubuntu 24.04".into());
    assert_eq!(
        words(&wsl, COMPOSE_UP, &[]),
        "it -d Ubuntu 24.04 --exec docker compose --ansi never -f ops/compose.yaml up db"
    );
    let spec =
        Engine::Docker.shared(Engine::Docker.spec_of("docker".into(), Path::new("repo"), env(&[("A", "1")]), &[]));
    assert_eq!((spec.env, spec.dir), (env(&[("A", "1")]), PathBuf::from("repo")), "nothing added");
    assert_eq!(linux_path(r"D:\Shop\compose.yaml"), "/mnt/d/Shop/compose.yaml");
    let podman = Engine::Podman.spec_of("podman".into(), Path::new("repo"), env(&[("A", "1")]), &[]);
    assert_eq!(podman.env, env(&[PODMAN_NOTICE, ("A", "1")]));
}

#[test]
fn what_wsl_runs_gets_the_apps_variables_beside_those_shared_already() {
    let wsl = Engine::Wsl("Ubuntu".into());
    let shared = |pairs: &[(&str, &str)]| {
        let spec = wsl.shared(wsl.spec_of("wsl".into(), Path::new("repo"), env(pairs), &[]));
        spec.env.into_iter().find(|(name, _)| name == WSLENV).map(|(_, value)| value.into_string().unwrap())
    };
    let own = [("WSLENV", "HOME/p:TAG/w"), ("TAG", "16"), ("DB_PASSWORD", "x:y"), ("Path", r"C:\bin")];
    assert_eq!(shared(&own).as_deref(), Some("HOME/p:TAG/w:DB_PASSWORD/u"), "the user's own way wins");
}

#[test]
fn the_distros_come_from_the_registry_the_default_first() {
    let key = r"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Lxss";
    let distro = |id: &str, name: &str| {
        format!("{key}\\{{{id}}}\r\n    State    REG_DWORD    0x1\r\n    DistributionName    REG_SZ    {name}\r\n\r\n")
    };
    let listed = [
        format!(
            "\r\n{key}\r\n    DefaultDistribution    REG_SZ    {{c}}\r\n    DefaultVersion    REG_DWORD    0x2\r\n\r\n"
        ),
        distro("a", "docker-desktop"),
        distro("b", "Debian"),
        distro("c", "Ubuntu 24.04"),
        distro("d", "podman-machine-default"),
    ];
    let all = parse_distros(&listed.concat());
    assert_eq!(all, ["Ubuntu 24.04", "docker-desktop", "Debian", "podman-machine-default"]);
    assert!(
        parse_distros(&format!("{key}\r\n    NatIpAddress    REG_SZ    172.28.2.189\r\n")).is_empty(),
        "WSL without one"
    );
}

#[test]
fn wsls_memory_cap_is_read_from_its_own_section() {
    let config = "# mine\r\n[experimental]\r\nmemory=1GB\r\n[WSL2]\r\nprocessors=4\r\nMemory = 4GB # enough\r\n";
    assert_eq!(memory_cap(config).as_deref(), Some("4GB"));
    assert_eq!(memory_cap("[wsl2]\nprocessors=4\n[experimental]\nmemory=1GB"), None);
    assert_eq!(memory_cap(""), None);
}

#[test]
fn what_an_engine_needs_is_said_with_the_command_for_it() {
    let wsl = Engine::Wsl("Ubuntu".into());
    assert!(
        wsl.not_running("Cannot connect to the Docker daemon").contains("wsl -d Ubuntu -u root service docker start")
    );
    assert!(wsl.not_running("Got permission denied while trying").contains("usermod -aG docker"));
    assert!(Engine::Podman.not_running("no connection").contains("podman machine start"));
    assert!(Engine::Podman.no_compose("no provider").contains("Docker.DockerCompose"));
}
