//! CPU and memory of processes, sampled with sysinfo.

use std::collections::HashMap;

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

/// The machine's memory in MB, read once: the Health tab's capacity bar (#35).
pub fn machine_memory_mb() -> f32 {
    static TOTAL: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *TOTAL.get_or_init(|| {
        let mut system = system();
        system.refresh_memory();
        system.total_memory() as f32 / 1_048_576.0
    })
}

/// The machine's memory free now, in MB: what a stack about to start has (#36).
pub fn available_memory_mb() -> f32 {
    let mut system = system();
    system.refresh_memory();
    system.available_memory() as f32 / 1_048_576.0
}

/// A view of this computer with nothing read yet: there is one on every system lazyrunner runs on.
pub(crate) fn system() -> System {
    System::new().expect("sysinfo knows this system")
}

/// What a look at the process table reads: the processes alone. On Linux sysinfo otherwise lists each thread as a
/// process too, a child of its own process with all of that one's memory, so a sum counts it once per thread.
fn without_threads() -> ProcessRefreshKind {
    ProcessRefreshKind::nothing().without_tasks()
}

/// The processes of the trees under `roots`, the roots too: who is lazyrunner's own among a database's sessions.
pub fn tree_pids(roots: &[u32]) -> std::collections::HashSet<u32> {
    let mut system = system();
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, without_threads());
    let mut children: HashMap<Pid, Vec<Pid>> = HashMap::new();
    for (pid, process) in system.processes() {
        if let Some(parent) = process.parent() {
            children.entry(parent).or_default().push(*pid);
        }
    }
    let mut seen = std::collections::HashSet::new();
    let mut pending: Vec<Pid> = roots.iter().map(|root| Pid::from_u32(*root)).collect();
    while let Some(pid) = pending.pop() {
        if seen.insert(pid.as_u32()) {
            pending.extend(children.get(&pid).into_iter().flatten().copied());
        }
    }
    seen
}

/// The programs that the processes of the tree under `root` run.
pub fn tree_programs(root: u32) -> Vec<std::path::PathBuf> {
    let pids: Vec<Pid> = tree_pids(&[root]).into_iter().map(Pid::from_u32).collect();
    let mut system = system();
    let program = without_threads().with_exe(sysinfo::UpdateKind::OnlyIfNotSet);
    system.refresh_processes_specifics(ProcessesToUpdate::Some(&pids), true, program);
    system.processes().values().filter_map(|process| Some(process.exe()?.to_path_buf())).collect()
}

/// The processes of the tree under `root`, each with its depth (the root's is 0); none once the root is gone.
pub fn tree_depths(root: u32) -> Vec<(u32, usize)> {
    let mut system = system();
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, without_threads());
    if system.process(Pid::from_u32(root)).is_none() {
        return Vec::new();
    }
    let mut children: HashMap<Pid, Vec<Pid>> = HashMap::new();
    for (pid, process) in system.processes() {
        if let Some(parent) = process.parent() {
            children.entry(parent).or_default().push(*pid);
        }
    }
    let mut seen = std::collections::HashSet::new();
    let mut found = Vec::new();
    let mut pending = vec![(Pid::from_u32(root), 0)];
    while let Some((pid, depth)) = pending.pop() {
        if seen.insert(pid) {
            found.push((pid.as_u32(), depth));
            pending.extend(children.get(&pid).into_iter().flatten().map(|child| (*child, depth + 1)));
        }
    }
    found
}

/// CPU and memory of whole process trees (dotnet run and its API, npm and node): what an app costs.
pub struct TreeSampler {
    system: System,
    cores: f32,
}

impl Default for TreeSampler {
    fn default() -> Self {
        Self::new()
    }
}

impl TreeSampler {
    pub fn new() -> Self {
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f32;
        Self { system: system(), cores }
    }

    /// Per (name, root pid): CPU as a share of the machine since the last call (0 on the first), and memory in MB.
    pub fn sample(&mut self, roots: &[(String, u32)]) -> Vec<(String, f32, f32)> {
        self.system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            without_threads().with_cpu().with_memory(),
        );
        let mut children: HashMap<Pid, Vec<Pid>> = HashMap::new();
        for (pid, process) in self.system.processes() {
            if let Some(parent) = process.parent() {
                children.entry(parent).or_default().push(*pid);
            }
        }
        roots
            .iter()
            .map(|(name, root)| {
                let (mut cpu, mut memory) = (0.0, 0u64);
                let mut pending = vec![Pid::from_u32(*root)];
                let mut seen = std::collections::HashSet::new();
                while let Some(pid) = pending.pop() {
                    if !seen.insert(pid) {
                        continue;
                    }
                    if let Some(process) = self.system.process(pid) {
                        cpu += process.cpu_usage();
                        memory += process.memory();
                    }
                    pending.extend(children.get(&pid).into_iter().flatten().copied());
                }
                (name.clone(), (cpu / self.cores).clamp(0.0, 100.0), memory as f32 / 1_048_576.0)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tree_holds_its_root() {
        assert!(tree_pids(&[std::process::id()]).contains(&std::process::id()));
    }

    #[test]
    fn a_tree_says_how_deep_each_process_is() {
        assert!(tree_depths(std::process::id()).contains(&(std::process::id(), 0)));
        assert_eq!(tree_depths(u32::MAX - 7), Vec::new(), "no such process: no tree");
    }

    #[test]
    fn threads_arent_listed_as_processes() {
        assert!(!without_threads().tasks(), "sysinfo lists them unless told not to");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_tree_leaves_out_the_threads_of_its_processes() {
        let looked = std::thread::spawn(|| {
            let this = std::fs::read_link("/proc/thread-self").unwrap();
            let thread: u32 = this.file_name().unwrap().to_string_lossy().parse().unwrap();
            assert!(!tree_pids(&[std::process::id()]).contains(&thread));
        });
        looked.join().unwrap();
    }

    #[test]
    fn a_tree_sums_its_processes() {
        let mut sampler = TreeSampler::new();
        let samples = sampler.sample(&[("me".into(), std::process::id())]);
        assert_eq!(samples[0].0, "me");
        assert!(samples[0].2 > 0.0, "some memory");
    }
}
