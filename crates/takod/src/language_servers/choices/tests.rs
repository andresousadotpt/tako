use std::fs;

use super::*;
use crate::trust::record::{create_folder, repo_folder};

const SCOPES: [RunIn; 3] = [RunIn::Off, RunIn::YourFolder, RunIn::Everywhere];

fn repo() -> RepoId {
    RepoId("git.example.com/acme/api".to_string())
}

fn chosen(run_in: RunIn, repo_code: RunIn, folder: FolderKind) -> Facts {
    Facts {
        is_trusted: true,
        choice: Some(Choice { run_in, repo_code }),
        folder,
        needs_repo_code: None,
        not_accepted: None,
    }
}

fn runs_everything() -> Facts {
    chosen(
        RunIn::Everywhere,
        RunIn::Everywhere,
        FolderKind::ArmsWorktree,
    )
}

#[test]
fn every_choice_covers_only_the_folders_it_names() {
    for run_in in SCOPES {
        for repo_code in SCOPES {
            let in_your_folder = match run_in {
                RunIn::Off => Verdict::Off(OffReason::YourChoice),
                _ => Verdict::MayRun {
                    repo_code: repo_code != RunIn::Off,
                },
            };
            let in_a_worktree = match run_in {
                RunIn::Off => Verdict::Off(OffReason::YourChoice),
                RunIn::YourFolder => Verdict::Off(OffReason::ArmsWorktree),
                RunIn::Everywhere => Verdict::MayRun {
                    repo_code: repo_code == RunIn::Everywhere,
                },
            };
            let your_folder = chosen(run_in, repo_code, FolderKind::YourFolder);
            let worktree = chosen(run_in, repo_code, FolderKind::ArmsWorktree);
            assert_eq!(verdict(&your_folder), in_your_folder);
            assert_eq!(verdict(&worktree), in_a_worktree);
        }
    }
}

#[test]
fn the_codes_own_scripts_never_run_in_a_scratch_folder() {
    for run_in in [RunIn::YourFolder, RunIn::Everywhere] {
        for repo_code in SCOPES {
            let scratch = chosen(run_in, repo_code, FolderKind::ScratchFolder);
            assert_eq!(verdict(&scratch), Verdict::MayRun { repo_code: false });
        }
    }
    let off = chosen(RunIn::Off, RunIn::Off, FolderKind::ScratchFolder);
    assert_eq!(verdict(&off), Verdict::Off(OffReason::YourChoice));
}

#[test]
fn nothing_runs_with_no_trust_or_no_choice() {
    let not_trusted = Facts {
        is_trusted: false,
        ..runs_everything()
    };
    let no_choice = Facts {
        choice: None,
        ..runs_everything()
    };
    assert_eq!(verdict(&not_trusted), Verdict::Off(OffReason::Untrusted));
    assert_eq!(verdict(&no_choice), Verdict::Ask);
}

#[test]
fn a_program_file_you_havent_accepted_names_itself() {
    let facts = Facts {
        not_accepted: Some("rust-toolchain.toml".to_string()),
        ..runs_everything()
    };
    let changed = Verdict::Changed {
        path: "rust-toolchain.toml".to_string(),
    };
    assert_eq!(verdict(&facts), changed);
}

#[test]
fn a_folder_that_needs_the_repos_own_code_stays_off_without_it() {
    for reason in [OffReason::RustAnalyzerToml, OffReason::RepoProgram] {
        let need = NeedsRepoCode {
            reason,
            file: "native/.cargo/config.toml".to_string(),
        };
        let needs_it = |repo_code| Facts {
            needs_repo_code: Some(need.clone()),
            ..chosen(RunIn::Everywhere, repo_code, FolderKind::YourFolder)
        };
        assert_eq!(
            verdict(&needs_it(RunIn::Off)),
            Verdict::NeedsRepoCode(need.clone())
        );
        assert_eq!(
            verdict(&needs_it(RunIn::YourFolder)),
            Verdict::MayRun { repo_code: true }
        );
    }
}

fn home_with(text: &str) -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    let folder = repo_folder(home.path(), &repo());
    create_folder(&folder).unwrap();
    fs::write(folder.join("settings.yaml"), text).unwrap();
    home
}

#[test]
fn each_language_has_its_own_choice() {
    let home = home_with("language_servers:\n    typescript:\n        run_in: off\n");
    let off = Choice {
        run_in: RunIn::Off,
        repo_code: RunIn::Off,
    };
    let read = |language| read(home.path(), &repo(), language).unwrap();
    assert_eq!(read(Language::Typescript), Some(off));
    assert_eq!(read(Language::Rust), None);
}

#[test]
fn repo_code_is_never_wider_than_run_in() {
    let home = home_with(
        "language_servers:\n    rust:\n        run_in: your_folder\n        repo_code: everywhere\n",
    );
    let choice = read(home.path(), &repo(), Language::Rust).unwrap().unwrap();
    assert_eq!(choice.repo_code, RunIn::YourFolder);
}

#[test]
fn a_wrong_value_is_an_error_and_not_a_choice() {
    let home = home_with("language_servers:\n    rust:\n        run_in: yes\n");
    let error = read(home.path(), &repo(), Language::Rust).unwrap_err();
    assert!(error.path.ends_with("settings.yaml"));
}

#[test]
fn a_written_choice_comes_back_and_keeps_the_rest_of_the_file() {
    let home = home_with("# Work\ngit:\n    host: gitlab\n");
    let choice = Choice {
        run_in: RunIn::Everywhere,
        repo_code: RunIn::Off,
    };
    for choice in [
        choice,
        Choice {
            repo_code: RunIn::YourFolder,
            ..choice
        },
    ] {
        write(home.path(), &repo(), Language::Rust, choice).unwrap();
        assert_eq!(
            read(home.path(), &repo(), Language::Rust).unwrap(),
            Some(choice)
        );
    }
    let settings = repo_folder(home.path(), &repo()).join("settings.yaml");
    let text = fs::read_to_string(settings).unwrap();
    assert!(text.starts_with("# Work\ngit:\n    host: gitlab\n"));
}
