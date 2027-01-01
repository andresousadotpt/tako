use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tako_protocol::repo_or_folder::RepoOrFolder;
use tako_protocol::storage::FileError;

use super::fields::Fields;
use super::folder::{DefinitionFile, Kind};
use super::name;
use crate::cron::Cron;
use crate::file_methods::error_at;

pub const SCHEDULES: Kind<Schedule> = Kind {
    folder: "schedules",
    extensions: &["yaml"],
    parse,
};

const FIELDS: [&str; 4] = ["name", "run", "cron", "folder"];
const NAMES_TAKO_USES: [&str; 2] = ["local", "folder"];
const HOME: &str = "~";
const HOME_PREFIX: &str = "~/";

#[derive(Debug, Clone, PartialEq)]
pub struct Schedule {
    pub name: String,
    pub run: String,
    pub cron: Cron,
    pub folder: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScheduleYaml {
    pub name: String,
    pub run: String,
    pub cron: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
}

pub fn parse(path: &Path, text: &str) -> Result<Schedule, FileError> {
    let fields = Fields::of_yaml(path, text);
    let values = fields.check_names(&FIELDS, "a schedule file")?;
    fields.check_has_name(&values, "schedule")?;
    for (field, example) in [("run", "./backup.sh"), ("cron", "0 3 * * *")] {
        if !values.contains_key(field) {
            let message = format!("The schedule needs {field}, like {field}: {example}.");
            return Err(fields.error_at(None, "name", message));
        }
    }
    let yaml: ScheduleYaml = fields.parse()?;
    let at = |field: &'static str| move |message: String| (field, message);
    let checked = name::check_matches_file(&yaml.name, path)
        .and_then(|()| check_name(&yaml.name))
        .map_err(at("name"))
        .and_then(|()| check_run(&yaml.run).map_err(at("run")))
        .and_then(|()| check_folder(yaml.folder.as_deref()).map_err(at("folder")))
        .and_then(|()| Cron::parse(&yaml.cron).map_err(at("cron")));
    let cron = checked.map_err(|(field, message)| fields.error_at(None, field, message))?;
    Ok(Schedule {
        name: yaml.name,
        run: yaml.run.trim_end().to_string(),
        cron,
        folder: yaml.folder,
    })
}

pub fn check_name(name: &str) -> Result<(), String> {
    name::check(name)?;
    if NAMES_TAKO_USES.contains(&name) {
        return Err(format!(
            "A schedule can't be named {name}. tako uses that name for its own folders."
        ));
    }
    Ok(())
}

pub fn check_run(run: &str) -> Result<(), String> {
    if run.trim().is_empty() {
        return Err("run is empty. Write the command, like ./backup.sh.".to_string());
    }
    if tako_terminal::visible_lines(run) != run {
        return Err("run has a character that you can't see. Remove it.".to_string());
    }
    Ok(())
}

pub fn check_folder(folder: Option<&str>) -> Result<(), String> {
    match folder {
        None | Some(HOME) => Ok(()),
        Some(folder) if folder.starts_with(HOME_PREFIX) => Ok(()),
        Some(folder) if Path::new(folder).is_absolute() => Ok(()),
        Some(_) => Err("folder must start with ~/ or /.".to_string()),
    }
}

pub fn folder_of(schedule: &Schedule, user_home: &Path) -> PathBuf {
    match schedule.folder.as_deref() {
        None | Some(HOME) => user_home.to_path_buf(),
        Some(folder) => match folder.strip_prefix(HOME_PREFIX) {
            Some(rest) => user_home.join(rest),
            None => PathBuf::from(folder),
        },
    }
}

pub fn in_a_repo(repo: &Path, own: RepoOrFolder) -> Vec<DefinitionFile<Schedule>> {
    let mut files = super::repo_files(repo, own, &SCHEDULES);
    files.iter_mut().for_each(refuse_a_folder);
    files
}

fn refuse_a_folder(file: &mut DefinitionFile<Schedule>) {
    let has_a_folder = file.read.as_ref().is_ok_and(|read| read.folder.is_some());
    if has_a_folder {
        let message = "A repo schedule runs at the repo's root. Remove folder.".to_string();
        file.read = Err(error_at(&file.path, "folder:", message));
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    const PATH: &str = "/Users/example/.tako/schedules/stale-branches.yaml";
    const GOOD: &str = "name: stale-branches\nrun: ts-node scripts/stale-branches.ts\ncron: \"0 9 * * 1\"\nfolder: ~/repos/api\n";

    fn read(text: &str) -> Result<Schedule, FileError> {
        parse(Path::new(PATH), text)
    }

    fn error(text: &str) -> (Option<u64>, String) {
        let error = read(text).unwrap_err();
        (error.line, error.message)
    }

    #[test]
    fn reads_every_field() {
        let schedule = read(GOOD).unwrap();
        assert_eq!(schedule.name, "stale-branches");
        assert_eq!(schedule.run, "ts-node scripts/stale-branches.ts");
        assert_eq!(schedule.cron.words(), "Mondays at 09:00");
        assert_eq!(
            folder_of(&schedule, Path::new("/Users/example")),
            Path::new("/Users/example/repos/api")
        );
    }

    #[test]
    fn a_global_schedule_with_no_folder_runs_in_your_home_folder() {
        let home = Path::new("/Users/example");
        for (folder, expected) in [
            ("", "/Users/example"),
            ("folder: \"~\"\n", "/Users/example"),
            ("folder: /opt/jobs\n", "/opt/jobs"),
        ] {
            let text = format!("name: stale-branches\nrun: ls\ncron: 0 9 * * 1\n{folder}");
            let schedule = read(&text).unwrap();
            assert_eq!(folder_of(&schedule, home), Path::new(expected));
        }
    }

    #[test]
    fn an_error_says_its_line() {
        assert_eq!(
            error("name: stale-branches\nrun: ls\ncron: 0 9 * *\n"),
            (
                Some(3),
                "\"0 9 * *\" has 4 parts. A cron line has 5.".to_string()
            )
        );
        assert_eq!(
            error("name: stale-branches\nrun: ls\ncron: 0 9 * * 1\nfolder: repos/api\n"),
            (Some(4), "folder must start with ~/ or /.".to_string())
        );
        assert_eq!(
            error("name: stale-branches\nrun: \"\"\ncron: 0 9 * * 1\n"),
            (
                Some(2),
                "run is empty. Write the command, like ./backup.sh.".to_string()
            )
        );
    }

    #[test]
    fn a_missing_field_shows_an_example() {
        assert_eq!(
            error("name: stale-branches\nrun: ls\n").1,
            "The schedule needs cron, like cron: 0 3 * * *."
        );
        assert_eq!(
            error("run: ls\ncron: 0 9 * * 1\n").1,
            "The schedule needs a name, like name: stale-branches."
        );
    }

    #[test]
    fn an_unknown_field_gets_the_closest_name() {
        assert_eq!(
            error("name: stale-branches\nrunn: ls\ncron: 0 9 * * 1\n"),
            (
                Some(2),
                "\"runn\" isn't a field of a schedule file. Did you mean \"run\"?".to_string()
            )
        );
    }

    #[test]
    fn a_name_that_tako_uses_is_refused() {
        let path = Path::new("/Users/example/.tako/schedules/local.yaml");
        let error = parse(path, "name: local\nrun: ls\ncron: 0 9 * * 1\n").unwrap_err();
        assert_eq!(
            error.message,
            "A schedule can't be named local. tako uses that name for its own folders."
        );
    }

    #[test]
    fn a_command_with_a_hidden_character_is_refused() {
        let text = "name: stale-branches\nrun: \"ls \\u202Etxt.sh\"\ncron: 0 9 * * 1\n";
        assert_eq!(
            error(text).1,
            "run has a character that you can't see. Remove it."
        );
        let lines = "name: stale-branches\nrun: |\n    cd api\n    make\ncron: 0 9 * * 1\n";
        assert_eq!(read(lines).unwrap().run, "cd api\nmake");
    }

    #[test]
    fn a_repo_schedule_has_no_folder() {
        let repo = tempfile::tempdir().unwrap();
        let folder = repo.path().join(".tako/schedules");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("stale-branches.yaml"), GOOD).unwrap();
        let files = in_a_repo(repo.path(), RepoOrFolder::Repo);
        let error = files[0].read.as_ref().unwrap_err();
        assert_eq!(
            error.message,
            "A repo schedule runs at the repo's root. Remove folder."
        );
        assert_eq!(error.line, Some(4));
    }
}
