//! One sync, prepared on the UI thread and run on another.
//!
//! [`Session::prepare_sync`](crate::Session::prepare_sync) gathers everything
//! a sync needs -- where the vault's private gitdir is, which token store and
//! device identity to use -- into a [`SyncJob`] that owns its data, so it can
//! move to a background thread without the session. Where the credentials
//! come from is `crate::credentials`' job and where the gitdir lives is
//! `crate::appdata`'s; this module is the call into `immermemo_sync`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use immermemo_credentials::TokenStore;
use immermemo_identity::DeviceIdentity;
use immermemo_sync::{CertificateVerifier, CredentialProvider, SyncReport, Vault};
use immermemo_vault::appdata::AppData;

use crate::credentials::TokenCredentials;

/// Everything one sync of one vault needs, owned.
pub struct SyncJob {
    pub(crate) vault_dir: PathBuf,
    pub(crate) gitdir: PathBuf,
    pub(crate) remote: String,
    pub(crate) token_store: Arc<dyn TokenStore>,
    pub(crate) app_data: AppData,
    /// Plain data, loaded before the job runs. It signs every commit this
    /// sync makes and is what later lets a conflict be labeled
    /// "Mine"/"Theirs" honestly (see
    /// `immermemo_sync::Vault::conflict_authorship`).
    pub(crate) identity: Option<DeviceIdentity>,
}

impl SyncJob {
    /// Runs the sync and returns what changed. `certificate_verifier` is the
    /// platform's TLS trust, where libgit2's own is not available.
    pub fn run(
        self,
        certificate_verifier: Option<Box<dyn CertificateVerifier>>,
    ) -> anyhow::Result<SyncReport> {
        let credentials = TokenCredentials::with_app_data(self.token_store, self.app_data);
        sync_vault(
            &self.vault_dir,
            &self.gitdir,
            &self.remote,
            &credentials,
            certificate_verifier,
            self.identity,
        )
    }
}

/// Runs a sync of `vault_dir` against `remote` and returns the resulting
/// `SyncReport`.
fn sync_vault(
    vault_dir: &Path,
    gitdir: &Path,
    remote: &str,
    credentials: &dyn CredentialProvider,
    certificate_verifier: Option<Box<dyn CertificateVerifier>>,
    identity: Option<DeviceIdentity>,
) -> anyhow::Result<SyncReport> {
    if !gitdir.exists() {
        std::fs::create_dir_all(gitdir)?;
    }
    let mut vault = Vault::open(vault_dir, gitdir)?;
    vault.set_certificate_verifier(certificate_verifier);
    vault.set_identity(identity);
    vault.set_remote(remote)?;
    vault.sync(credentials)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CONFLICT_MARKER;
    use immermemo_sync::testing::{NoCredentials, shared_remote};
    use immermemo_vault::appdata::AppData;
    use std::path::PathBuf;
    use tempfile::TempDir;

    /// One "device": a notes folder plus its own app-data base beside it.
    struct Device {
        notes: TempDir,
        app_data: AppData,
        _app_data_dir: TempDir,
    }

    impl Device {
        fn new() -> Self {
            let app_data_dir = TempDir::new().unwrap();
            Self {
                notes: TempDir::new().unwrap(),
                app_data: AppData::new(app_data_dir.path().to_owned()),
                _app_data_dir: app_data_dir,
            }
        }

        fn write(&self, name: &str, text: &str) {
            std::fs::write(self.notes.path().join(name), text).unwrap();
        }

        fn read(&self, name: &str) -> String {
            std::fs::read_to_string(self.notes.path().join(name)).unwrap()
        }

        fn sync(&self, remote: &TempDir) -> anyhow::Result<Vec<PathBuf>> {
            let gitdir = self.app_data.gitdir(self.notes.path())?;
            let report = sync_vault(
                self.notes.path(),
                &gitdir,
                remote.path().to_str().unwrap(),
                &NoCredentials,
                None,
                None,
            )?;
            Ok(report
                .notes_needing_resolution
                .into_iter()
                .map(|p| self.notes.path().join(p))
                .collect())
        }
    }

    #[test]
    fn an_edit_on_one_device_reaches_the_other() {
        let remote = shared_remote();
        let (a, b) = (Device::new(), Device::new());

        a.write("note.tmt", "こんにちは\n");
        assert!(a.sync(&remote).unwrap().is_empty());

        assert!(b.sync(&remote).unwrap().is_empty());
        assert_eq!(b.read("note.tmt"), "こんにちは\n");
    }

    #[test]
    fn concurrent_edits_come_back_as_absolute_conflicted_paths() {
        let remote = shared_remote();
        let (a, b) = (Device::new(), Device::new());
        a.write("note.tmt", "Bring a laptop.\n");
        a.sync(&remote).unwrap();
        b.sync(&remote).unwrap();

        a.write("note.tmt", "Bring a charger.\n");
        a.sync(&remote).unwrap();
        b.write("note.tmt", "Bring a notebook.\n");
        let conflicted = b.sync(&remote).unwrap();

        // The window reopens notes by path, so they must be absolute.
        assert_eq!(conflicted, vec![b.notes.path().join("note.tmt")]);
        assert!(b.read("note.tmt").contains(CONFLICT_MARKER));
    }

    #[test]
    fn the_git_directory_stays_out_of_the_notes_folder() {
        let remote = shared_remote();
        let a = Device::new();
        a.write("note.tmt", "x\n");
        a.sync(&remote).unwrap();

        let names: Vec<_> = std::fs::read_dir(a.notes.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["note.tmt"]);
    }

    #[test]
    fn in_tree_git_repository_is_used_when_already_present() {
        let remote = shared_remote();
        let a = Device::new();
        // User clones or inits repo in the notes directory
        git2::Repository::init(a.notes.path()).unwrap();

        a.write("note.tmt", "In-tree repo\n");
        assert!(a.sync(&remote).unwrap().is_empty());

        // .git is inside notes folder
        assert!(a.notes.path().join(".git").exists());

        // Private app-data git directory was NOT created
        let private_vault_git = a.app_data.base().join("vaults");
        let private_has_git = if private_vault_git.exists() {
            std::fs::read_dir(&private_vault_git)
                .unwrap()
                .any(|e| e.unwrap().path().join("git").exists())
        } else {
            false
        };
        assert!(
            !private_has_git,
            "Private git directory should not be created when in-tree .git exists"
        );

        // The commit exists in the in-tree .git repo
        let repo = git2::Repository::open(a.notes.path()).unwrap();
        let head = repo.head().unwrap().peel_to_commit().unwrap();
        assert_eq!(head.summary().unwrap(), Some("sync"));
    }
}
