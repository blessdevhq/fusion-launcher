//! An interrupted restore rolls back, including workspace file bindings. The
//! pending directory is published before the first slot move and atomically
//! retired only after all slots and bindings agree. Rollback needs no payload copy.

use super::{
    copy_tree, fs_safety, has_any_file, invalid, io_error, is_reparse, parse_path,
    persistence_path, Cancellation, PersistenceBindings, PersistenceManager, QualifiedGameId,
    SavePathKind,
};
use crate::errors::FusionError;
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
};

const STAGING: &str = ".restore-preparing";
const PENDING: &str = ".restore-pending";
const RETIRED: &str = ".restore-retired";

pub(super) type RestoreSlot = (PathBuf, PathBuf, SavePathKind);

impl PersistenceManager {
    pub(crate) fn has_pending_restore(
        library_root: &Path,
        game: &QualifiedGameId,
    ) -> Result<bool, FusionError> {
        let root = library_root.join(persistence_path(game)?);
        let pending = root.join(PENDING);
        if !entry_exists(&pending, true)? {
            return Ok(false);
        }
        let _root = fs_safety::guard(&root)?;
        entry_exists(&pending, true)
    }

    pub(super) fn require_no_pending_restore(&self) -> Result<(), FusionError> {
        if entry_exists(&self.root.join(PENDING), true)? {
            return Err(invalid(
                "An interrupted save restore must be recovered first.",
            ));
        }
        Ok(())
    }

    // Caller holds the persistence lock and the active workspace lease.
    pub(super) fn commit_restore(
        &self,
        workspace: &Path,
        bindings: &PersistenceBindings,
        plan: &[RestoreSlot],
        cancel: &Cancellation,
    ) -> Result<(), FusionError> {
        check_distinct_slots(&self.root.join("data"), plan)?;
        check_workspace(workspace, bindings, false)?;
        let _root = fs_safety::guard(&self.root)?;
        let staging = self.root.join(STAGING);
        let pending = self.root.join(PENDING);
        remove_scratch(&staging)?;
        remove_scratch(&self.root.join(RETIRED))?;
        fs::create_dir(&staging)
            .map_err(|error| io_error("create restore staging", &staging, error))?;
        let prepared = (|| {
            for name in ["incoming", "previous", "discarded"] {
                fs_safety::ensure_directory(&staging.join(name))?;
            }
            for (index, (_, source, kind)) in plan.iter().enumerate() {
                cancel.check()?;
                let target = staging.join("incoming").join(index.to_string());
                if *kind == SavePathKind::Directory {
                    copy_tree(source, &target, &mut BTreeMap::new(), "")?;
                } else {
                    fs_safety::copy_file(source, &target)?;
                }
            }
            fs_safety::atomic_write(
                &staging.join("binding"),
                binding_digest(workspace, bindings)?.as_bytes(),
            )?;
            cancel.check()?;
            // If a game replaced a workspace hardlink, capture its latest bytes
            // before preserving the original slots. The workspace bytes do not change.
            self.reconcile_workspace_locked(workspace, bindings)?;
            // Reattach detached files before there is anything to undo. A
            // cross-volume symlink then keeps pointing at the same slot path
            // throughout publication and recovery, with no rebind required.
            self.bind_workspace_locked(workspace, bindings)?;
            if has_any_file(&self.root.join("data"))? {
                self.create_snapshot_locked(None, true)?;
            }
            cancel.check()?;
            fs_safety::publish_directory(&staging, &pending)
        })();
        if let Err(error) = prepared {
            let _ = remove_scratch(&staging);
            return Err(error);
        }

        // No cancellation from here through commit/rollback. The same pending
        // record is used for synchronous errors and process termination.
        let applied = (|| {
            for (index, (live, _, kind)) in plan.iter().enumerate() {
                let key = index.to_string();
                let directory = *kind == SavePathKind::Directory;
                move_entry(live, &pending.join("previous").join(&key), directory)?;
                #[cfg(test)]
                checkpoint("parked", index);
                move_entry(&pending.join("incoming").join(&key), live, directory)?;
                #[cfg(test)]
                checkpoint("replaced", index);
            }
            self.bind_workspace_locked(workspace, bindings)?;
            #[cfg(test)]
            checkpoint("rebound", 0);
            self.retire(&pending)
        })();
        if let Err(error) = applied {
            self.recover_locked(workspace, bindings)?;
            return Err(error);
        }
        Ok(())
    }

    pub(crate) fn recover_restore(
        &self,
        workspace: &Path,
        bindings: &PersistenceBindings,
    ) -> Result<(), FusionError> {
        let _lock = self.acquire_lock(false)?;
        self.recover_locked(workspace, bindings)
    }

    fn recover_locked(
        &self,
        workspace: &Path,
        bindings: &PersistenceBindings,
    ) -> Result<(), FusionError> {
        let pending = self.root.join(PENDING);
        if !entry_exists(&pending, true)? {
            return Ok(());
        }
        let _workspace = fs_safety::guard(workspace)?;
        {
            let _pending = fs_safety::guard(&pending)?;
            let marker = pending.join("binding");
            let mut saved = Vec::new();
            fs_safety::open_read(&marker)?
                .take(65)
                .read_to_end(&mut saved)
                .map_err(|error| io_error("read save restore binding", &marker, error))?;
            if binding_digest(workspace, bindings)?.as_bytes() != saved {
                return Err(invalid(
                    "Pending save restore does not match the active workspace.",
                ));
            }
            let incoming = pending.join("incoming");
            let previous = pending.join("previous");
            let discarded = pending.join("discarded");
            let _incoming = fs_safety::guard(&incoming)?;
            let _previous = fs_safety::guard(&previous)?;
            let _discarded = fs_safety::guard(&discarded)?;
            for (index, binding) in bindings.bindings.iter().enumerate().rev() {
                let parsed = parse_path(&binding.declared_path)?;
                let live = self
                    .root
                    .join("data")
                    .join(parsed.namespace)
                    .join(parsed.relative);
                if live != binding.persistent_path {
                    return Err(invalid("Save binding does not belong to this game."));
                }
                let _parent = fs_safety::guard(live.parent().expect("save slot parent"))?;
                let directory = binding.kind == SavePathKind::Directory;
                let key = index.to_string();
                let original = previous.join(&key);
                let rejected = discarded.join(&key);
                let state = (
                    entry_exists(&original, directory)?,
                    entry_exists(&incoming.join(&key), directory)?,
                    entry_exists(&rejected, directory)?,
                    entry_exists(&live, directory)?,
                );
                match state {
                    // Not started (or already undone), or fully rolled back.
                    (false, true, false, true) | (false, false, true, true) => continue,
                    // Parked before publication, or already parked during undo.
                    (true, true, false, false) | (true, false, true, false) => {}
                    (true, false, false, true) => move_entry(&live, &rejected, directory)?,
                    _ => return Err(invalid("Pending save restore has an inconsistent slot.")),
                }
                #[cfg(test)]
                checkpoint("undo_parked", index);
                move_entry(&original, &live, directory)?;
            }
            check_workspace(workspace, bindings, true)?;
            self.bind_workspace_locked(workspace, bindings)?;
        }
        self.retire(&pending)
    }

    fn retire(&self, pending: &Path) -> Result<(), FusionError> {
        let _root = fs_safety::guard(&self.root)?;
        let retired = self.root.join(RETIRED);
        fs_safety::publish_directory(pending, &retired)?;
        // Retirement, not deletion, is the commit boundary. Interruption during
        // scratch cleanup must never undo a committed restore.
        #[cfg(test)]
        checkpoint("retired", 0);
        let _ = remove_scratch(&retired);
        Ok(())
    }
}

// Textual checks alone cannot rule out filesystem aliases (Unicode case,
// Windows short names, or hardlinks). No parked slot may hide another slot.
fn check_distinct_slots(data: &Path, plan: &[RestoreSlot]) -> Result<(), FusionError> {
    let key = |path: &Path| {
        let identity = fs_safety::file_identity(path)?;
        Ok::<_, FusionError>((identity.volume, identity.index))
    };
    let mut slots = HashSet::with_capacity(plan.len());
    for (live, _, _) in plan {
        if !slots.insert(key(live)?) {
            return Err(invalid(
                "Restore save slots refer to the same filesystem entry.",
            ));
        }
    }
    for (live, _, _) in plan {
        for ancestor in live.ancestors().skip(1).take_while(|path| *path != data) {
            if slots.contains(&key(ancestor)?) {
                return Err(invalid("Restore save slots overlap on disk."));
            }
        }
    }
    Ok(())
}

fn check_workspace(
    workspace: &Path,
    bindings: &PersistenceBindings,
    recovering: bool,
) -> Result<(), FusionError> {
    for binding in &bindings.bindings {
        let Some(relative) = &binding.workspace_relative else {
            continue;
        };
        let target = workspace.join(fs_safety::validate_relative_path(relative)?);
        let _parent = fs_safety::guard(target.parent().expect("workspace save parent"))?;
        let metadata = match fs::symlink_metadata(&target) {
            Ok(metadata) => metadata,
            // Accept a missing leaf left by the former unlink-then-link code
            // when recovering a journal from before atomic rebind.
            Err(error)
                if recovering
                    && binding.kind == SavePathKind::File
                    && error.kind() == std::io::ErrorKind::NotFound =>
            {
                continue
            }
            Err(error) => return Err(io_error("inspect workspace save", &target, error)),
        };
        if is_reparse(&metadata) {
            let actual = fs::read_link(&target)
                .map_err(|error| io_error("read workspace save link", &target, error))?;
            let expected = fs::canonicalize(&binding.persistent_path)
                .map_err(|error| io_error("resolve save slot", &binding.persistent_path, error))?;
            if actual == expected || actual == binding.persistent_path {
                continue;
            }
        } else if binding.kind == SavePathKind::File && metadata.is_file() {
            continue;
        }
        return Err(invalid(
            "Workspace save binding does not match its recorded slot.",
        ));
    }
    Ok(())
}

fn binding_digest(workspace: &Path, bindings: &PersistenceBindings) -> Result<String, FusionError> {
    let identity = fs_safety::file_identity(workspace)?;
    let bytes = serde_json::to_vec(&(workspace, identity, bindings))
        .map_err(|error| fs_safety::io_error("Serialize save restore binding", workspace, error))?;
    Ok(blake3::hash(&bytes).to_hex().to_string())
}

fn entry_exists(path: &Path, directory: bool) -> Result<bool, FusionError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            fs_safety::check_metadata(&metadata, path)?;
            if metadata.is_dir() != directory {
                return Err(invalid("A save restore entry changed its filesystem kind."));
            }
            Ok(true)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(io_error("inspect save restore entry", path, error)),
    }
}

fn move_entry(source: &Path, destination: &Path, directory: bool) -> Result<(), FusionError> {
    let _source = fs_safety::guard(source.parent().expect("source parent"))?;
    let _destination = fs_safety::guard(destination.parent().expect("destination parent"))?;
    fs_safety::publish_plain_no_replace(source, destination, directory)
}

fn remove_scratch(path: &Path) -> Result<(), FusionError> {
    if entry_exists(path, true)? {
        fs_safety::safe_remove_tree(path)?;
    }
    Ok(())
}

#[cfg(test)]
thread_local! {
    pub(crate) static CRASH_AT: std::cell::Cell<Option<(&'static str, usize)>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
fn checkpoint(step: &str, index: usize) {
    if CRASH_AT.with(|point| point.get() == Some((step, index))) {
        // Native child process only; no unwinding or cleanup can make this pass.
        std::process::exit(73);
    }
}
