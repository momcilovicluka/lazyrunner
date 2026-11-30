//! lazyrunner's core: the apps it runs, their output, and the processes behind them. No terminal code here.

pub mod apptypes;
pub mod changelog;
pub mod config;
pub mod contributors;
pub mod ipc;
pub mod json;
pub mod json_edit;
pub mod links;
pub mod metrics;
pub mod output;
pub mod paths;
pub mod profile;
pub mod profiletools;
pub mod run;
pub mod settings;
#[cfg(any(test, feature = "test-support"))]
pub mod testing;
pub mod time;
pub mod update;
