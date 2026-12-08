//! The repo's worktrees in the controller (#36): read in the background when asked, each step's news folded into
//! the board as it comes ([`crate::run::worktrees::Board::apply`]).

use super::Controller;
use crate::run::{Event, worktrees};

impl Controller {
    /// Reads the worktrees again in the background; what an earlier read still says is dropped.
    pub fn refresh_worktrees(&mut self) {
        self.worktrees.generation += 1;
        self.worktrees.reading = true;
        let (root, events, generation) = (self.root.clone(), self.events.clone(), self.worktrees.generation);
        std::thread::spawn(move || {
            worktrees::read(&root, |news| {
                let _ = events.send(Event::Worktrees { generation, news });
            });
        });
    }

    /// Whether lazyrunner runs a linked worktree rather than the repo's main checkout.
    pub fn in_linked_worktree(&self) -> bool {
        self.git_dir.as_deref().is_some_and(worktrees::linked)
    }
}
