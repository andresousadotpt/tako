use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::language_server::{
    CallsOf, EditAction, EditSet, Language, LanguageServer, LanguageServerCalls,
    LanguageServerCanRename, LanguageServerChoices, LanguageServerChoicesInARepo,
    LanguageServerChooseInARepoParams, LanguageServerChooseParams, LanguageServerColors,
    LanguageServerCompletion, LanguageServerCompletionDocs, LanguageServerEditParams,
    LanguageServerFixes, LanguageServerFoundSymbols, LanguageServerHints, LanguageServerHover,
    LanguageServerPlaces, LanguageServerSameSymbol, LanguageServerSignature, LanguageServerSymbols,
    MAX_TEXT_BYTES, PlaceKind, ProgramFile, RunIn, TextPlace, TextSpan,
};
use tako_protocol::repo_or_folder::RepoOrFolder;
use tako_protocol::storage::RepoId;
use tako_protocol::types::{Empty, SessionId};

use crate::clients::ConnectionId;
use crate::daemon::Daemon;
use crate::language_servers::choices::{self, Choice, FolderKind};
use crate::language_servers::place::Place;
use crate::language_servers::program_files::accepted::{Accepted, NewVersions};
use crate::language_servers::program_files::{Content, Found};
use crate::language_servers::reach::Reach;
use crate::language_servers::{
    Answer, Asked, NewText, NewestSymbolSearch, Question, StateLater, SymbolSearch,
};
use crate::params::field;
use crate::settings::SetError;
use crate::{repo_methods, storage, trust_methods};

const CHOOSE_IN_THE_EDITOR: &str = "Choose in the editor first.";

pub fn open(
    daemon: &Arc<Daemon>,
    connection: ConnectionId,
    params: Option<&Value>,
) -> Result<StateLater, RpcError> {
    let session: SessionId = field(params, "session")?;
    let path: PathBuf = field(params, "path")?;
    let text: String = field(params, "text")?;
    let version = field(params, "version")?;
    if text.len() > MAX_TEXT_BYTES {
        return Err(RpcError::invalid_params("text"));
    }
    let (place, file, language) = locate(daemon, &session, &path)?;
    let new = NewText {
        path,
        file,
        connection,
        version,
        text,
    };
    Ok(daemon.language_servers().open(daemon, place, language, new))
}

pub fn edit(daemon: &Daemon, params: Option<&Value>) -> Result<Empty, RpcError> {
    let params = LanguageServerEditParams {
        path: field(params, "path")?,
        version: field(params, "version")?,
        edits: field(params, "edits")?,
    };
    daemon.language_servers().edit(&params).map(|()| Empty {})
}

pub fn save(daemon: &Daemon, params: Option<&Value>) -> Result<Empty, RpcError> {
    let path: PathBuf = field(params, "path")?;
    daemon.language_servers().save(&path).map(|()| Empty {})
}

pub fn close(daemon: &Daemon, params: Option<&Value>) -> Result<Empty, RpcError> {
    let path: PathBuf = field(params, "path")?;
    daemon.language_servers().close(&path).map(|()| Empty {})
}

pub fn ask_places(daemon: &Daemon, params: Option<&Value>) -> Result<Asked, RpcError> {
    let kind: PlaceKind = field(params, "kind")?;
    ask(daemon, params, field(params, "at")?, Question::Places(kind))
}

pub fn ask_hover(daemon: &Daemon, params: Option<&Value>) -> Result<Asked, RpcError> {
    ask(daemon, params, field(params, "at")?, Question::Hover)
}

pub fn ask_same_symbol(daemon: &Daemon, params: Option<&Value>) -> Result<Asked, RpcError> {
    ask(daemon, params, field(params, "at")?, Question::SameSymbol)
}

pub fn ask_symbols(daemon: &Daemon, params: Option<&Value>) -> Result<Asked, RpcError> {
    ask(daemon, params, TextPlace::default(), Question::Symbols)
}

pub fn ask_completion(daemon: &Daemon, params: Option<&Value>) -> Result<Asked, RpcError> {
    let question = Question::Complete(field(params, "asked")?);
    ask(daemon, params, field(params, "at")?, question)
}

pub fn ask_completion_docs(daemon: &Daemon, params: Option<&Value>) -> Result<Asked, RpcError> {
    let question = Question::CompletionDocs;
    ask(daemon, params, TextPlace::default(), question)
}

pub fn ask_signature(daemon: &Daemon, params: Option<&Value>) -> Result<Asked, RpcError> {
    ask(daemon, params, field(params, "at")?, Question::Signature)
}

pub fn ask_fixes(daemon: &Daemon, params: Option<&Value>) -> Result<Asked, RpcError> {
    let span: TextSpan = field(params, "span")?;
    ask(daemon, params, span.start, Question::Fixes(span))
}

pub fn ask_can_rename(daemon: &Daemon, params: Option<&Value>) -> Result<Asked, RpcError> {
    ask(daemon, params, field(params, "at")?, Question::CanRename)
}

pub fn ask_edits(daemon: &Daemon, params: Option<&Value>) -> Result<Asked, RpcError> {
    let action: EditAction = field(params, "action")?;
    let at = match &action {
        EditAction::Rename { at, .. } => *at,
        _ => TextPlace::default(),
    };
    ask(daemon, params, at, Question::MakeEdits(action))
}

pub fn ask_calls(daemon: &Daemon, params: Option<&Value>) -> Result<Asked, RpcError> {
    let of: CallsOf = field(params, "of")?;
    let direction = field(params, "direction")?;
    let at = match of {
        CallsOf::At(at) => at,
        CallsOf::Call(_) => TextPlace::default(),
    };
    ask(daemon, params, at, Question::Calls { of, direction })
}

pub fn ask_hints(daemon: &Daemon, params: Option<&Value>) -> Result<Asked, RpcError> {
    let question = Question::Hints(field(params, "lines")?);
    ask(daemon, params, TextPlace::default(), question)
}

pub fn ask_colors(daemon: &Daemon, params: Option<&Value>) -> Result<Asked, RpcError> {
    let question = Question::Colors(field(params, "lines")?);
    ask(daemon, params, TextPlace::default(), question)
}

fn ask(
    daemon: &Daemon,
    params: Option<&Value>,
    at: TextPlace,
    question: Question,
) -> Result<Asked, RpcError> {
    let path: PathBuf = field(params, "path")?;
    let version = field(params, "version")?;
    daemon.language_servers().ask(&path, version, at, question)
}

pub async fn places(
    daemon: Arc<Daemon>,
    asked: Result<Asked, RpcError>,
) -> Result<LanguageServerPlaces, RpcError> {
    let asked = asked?;
    let version = asked.version;
    let Answer::Places(found) = answer(&daemon, asked).await? else {
        return Err(another_answer());
    };
    Ok(LanguageServerPlaces {
        version,
        total: found.total,
        places: found.places,
    })
}

pub async fn hover(
    daemon: Arc<Daemon>,
    asked: Result<Asked, RpcError>,
) -> Result<LanguageServerHover, RpcError> {
    let asked = asked?;
    let version = asked.version;
    let Answer::Hover(text) = answer(&daemon, asked).await? else {
        return Err(another_answer());
    };
    Ok(LanguageServerHover { version, text })
}

pub async fn same_symbol(
    daemon: Arc<Daemon>,
    asked: Result<Asked, RpcError>,
) -> Result<LanguageServerSameSymbol, RpcError> {
    let asked = asked?;
    let version = asked.version;
    let Answer::SameSymbol(spans) = answer(&daemon, asked).await? else {
        return Err(another_answer());
    };
    Ok(LanguageServerSameSymbol { version, spans })
}

pub async fn symbols(
    daemon: Arc<Daemon>,
    asked: Result<Asked, RpcError>,
) -> Result<LanguageServerSymbols, RpcError> {
    let asked = asked?;
    let version = asked.version;
    let Answer::Symbols(symbols) = answer(&daemon, asked).await? else {
        return Err(another_answer());
    };
    Ok(LanguageServerSymbols { version, symbols })
}

pub async fn completion(
    daemon: Arc<Daemon>,
    asked: Result<Asked, RpcError>,
) -> Result<LanguageServerCompletion, RpcError> {
    let asked = asked?;
    let version = asked.version;
    let Answer::Completion(rows) = answer(&daemon, asked).await? else {
        return Err(another_answer());
    };
    Ok(LanguageServerCompletion { version, rows })
}

pub async fn completion_docs(
    daemon: Arc<Daemon>,
    asked: Result<Asked, RpcError>,
) -> Result<LanguageServerCompletionDocs, RpcError> {
    let asked = asked?;
    let version = asked.version;
    let Answer::CompletionDocs(rows) = answer(&daemon, asked).await? else {
        return Err(another_answer());
    };
    Ok(LanguageServerCompletionDocs { version, rows })
}

pub async fn signature(
    daemon: Arc<Daemon>,
    asked: Result<Asked, RpcError>,
) -> Result<LanguageServerSignature, RpcError> {
    let asked = asked?;
    let version = asked.version;
    let Answer::Signature(signature) = answer(&daemon, asked).await? else {
        return Err(another_answer());
    };
    Ok(LanguageServerSignature { version, signature })
}

pub async fn fixes(
    daemon: Arc<Daemon>,
    asked: Result<Asked, RpcError>,
) -> Result<LanguageServerFixes, RpcError> {
    let asked = asked?;
    let version = asked.version;
    let Answer::Fixes(fixes) = answer(&daemon, asked).await? else {
        return Err(another_answer());
    };
    Ok(LanguageServerFixes { version, fixes })
}

pub async fn can_rename(
    daemon: Arc<Daemon>,
    asked: Result<Asked, RpcError>,
) -> Result<LanguageServerCanRename, RpcError> {
    let asked = asked?;
    let version = asked.version;
    let Answer::CanRename(name) = answer(&daemon, asked).await? else {
        return Err(another_answer());
    };
    Ok(LanguageServerCanRename { version, name })
}

pub async fn edits(
    daemon: Arc<Daemon>,
    asked: Result<Asked, RpcError>,
) -> Result<EditSet, RpcError> {
    let Answer::EditSet(set) = answer(&daemon, asked?).await? else {
        return Err(another_answer());
    };
    Ok(set)
}

pub async fn calls(
    daemon: Arc<Daemon>,
    asked: Result<Asked, RpcError>,
) -> Result<LanguageServerCalls, RpcError> {
    let asked = asked?;
    let version = asked.version;
    let Answer::Calls(found) = answer(&daemon, asked).await? else {
        return Err(another_answer());
    };
    Ok(LanguageServerCalls {
        version,
        function: found.function,
        total: found.total,
        calls: found.calls,
    })
}

pub async fn colors(
    daemon: Arc<Daemon>,
    asked: Result<Asked, RpcError>,
) -> Result<LanguageServerColors, RpcError> {
    let asked = asked?;
    let version = asked.version;
    let Answer::Colors(names) = answer(&daemon, asked).await? else {
        return Err(another_answer());
    };
    Ok(LanguageServerColors { version, names })
}

pub async fn hints(
    daemon: Arc<Daemon>,
    asked: Result<Asked, RpcError>,
) -> Result<LanguageServerHints, RpcError> {
    let asked = asked?;
    let version = asked.version;
    let Answer::Hints(hints) = answer(&daemon, asked).await? else {
        return Err(another_answer());
    };
    Ok(LanguageServerHints { version, hints })
}

pub fn search_symbols(
    daemon: &Daemon,
    newest: &mut NewestSymbolSearch,
    params: Option<&Value>,
) -> Result<SymbolSearch, RpcError> {
    let session: SessionId = field(params, "session")?;
    let query: String = field(params, "query")?;
    let session = daemon.session_file(&session)?;
    let servers = daemon.language_servers();
    Ok(servers.search_symbols(newest, &session, &daemon.config().home, query))
}

pub async fn found_symbols(
    daemon: Arc<Daemon>,
    search: Result<SymbolSearch, RpcError>,
) -> Result<LanguageServerFoundSymbols, RpcError> {
    let limit = daemon.config().language_servers.answer;
    search?.run(daemon, limit).await
}

async fn answer(daemon: &Daemon, asked: Asked) -> Result<Answer, RpcError> {
    let limit = daemon.config().language_servers.answer;
    daemon.language_servers().answer(asked, limit).await
}

fn another_answer() -> RpcError {
    RpcError::internal("The language server answered another question.")
}

pub fn start(daemon: &Daemon, params: Option<&Value>) -> Result<StateLater, RpcError> {
    let worktree: PathBuf = field(params, "worktree")?;
    let language: Language = field(params, "language")?;
    daemon.language_servers().try_again(&worktree, language)
}

pub async fn state(later: Result<StateLater, RpcError>) -> Result<LanguageServer, RpcError> {
    later?
        .await
        .map_err(|_| RpcError::internal("The language server's session is gone."))
}

pub async fn choices(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<LanguageServerChoices, RpcError> {
    let session: SessionId = field(params.as_ref(), "session")?;
    let path: PathBuf = field(params.as_ref(), "path")?;
    let (repo, place, language) = locate_with_its_id(&daemon, &session, &path).await?;
    blocking(move || Ok(look(&daemon, &repo, &place, language)?.choices)).await
}

pub async fn choices_in_a_repo(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<LanguageServerChoicesInARepo, RpcError> {
    let repo: RepoId = field(params.as_ref(), "repo")?;
    let language: Language = field(params.as_ref(), "language")?;
    let folders = repo_methods::folders_newest_first(&daemon, &repo)?;
    blocking(move || {
        if saved_choice(&daemon, &repo, language)?.is_none() {
            return Ok(LanguageServerChoicesInARepo::default());
        }
        let place = place_in_your_repo(&daemon, &repo, folders)?;
        let looked = look(&daemon, &repo, &place, language)?;
        Ok(LanguageServerChoicesInARepo {
            choices: Some(looked.choices),
            accepted_files: looked.accepted_files,
        })
    })
    .await
}

struct Looked {
    choices: LanguageServerChoices,
    accepted_files: u32,
}

fn look(
    daemon: &Daemon,
    repo: &RepoId,
    place: &Place,
    language: Language,
) -> Result<Looked, RpcError> {
    let home = &daemon.config().home;
    let kept_for = place.choice_is_kept_for(repo);
    let choice =
        saved_choice(daemon, &kept_for, language)?.map(|choice| choice.allowed_in(place.kind));
    let (found, reach) = find_program_files(daemon, place, language)?;
    let accepted = Accepted::of(home, &kept_for);
    let own = RepoOrFolder::of(Some(repo));
    let repo_folders = reach.map_or_else(Vec::new, |reach| reach.repo_folders(home));
    let choices = LanguageServerChoices {
        language,
        has_repo: own == RepoOrFolder::Repo,
        run_in: choice.map(|choice| choice.run_in),
        repo_code: choice.map(|choice| choice.repo_code),
        digest: found.digest(),
        program_files: found
            .files
            .iter()
            .map(|(path, content)| ProgramFile {
                repo_programs: found.repo_programs(path, &repo_folders),
                ..shown_file(&accepted, path, content, own)
            })
            .collect(),
    };
    Ok(Looked {
        choices,
        accepted_files: accepted.how_many(&found),
    })
}

fn saved_choice(
    daemon: &Daemon,
    repo: &RepoId,
    language: Language,
) -> Result<Option<Choice>, RpcError> {
    choices::read(&daemon.config().home, repo, language).map_err(RpcError::settings_broken)
}

fn place_in_your_repo(
    daemon: &Daemon,
    repo: &RepoId,
    newest_first: Vec<PathBuf>,
) -> Result<Place, RpcError> {
    let has_the_repo =
        |folder: &PathBuf| trust_methods::repo_now(daemon, folder, None).as_ref() == Some(repo);
    newest_first
        .into_iter()
        .filter(has_the_repo)
        .find_map(|folder| {
            let used_with = daemon.folders_used_with(&folder);
            Place::of_your_repo(&daemon.config().home, folder, repo, used_with)
        })
        .ok_or_else(|| RpcError::not_found("folder of the repo", &repo.0))
}

fn shown_file(
    accepted: &Accepted,
    path: &str,
    content: &Content,
    own: RepoOrFolder,
) -> ProgramFile {
    let (diff, problem) = match content {
        Content::Text(text) => (accepted.diff(path, text), None),
        Content::Problem(problem) => (Vec::new(), Some(problem.text(own))),
    };
    ProgramFile {
        path: PathBuf::from(path),
        diff,
        problem,
        repo_programs: Vec::new(),
    }
}

pub async fn choose(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<LanguageServer, RpcError> {
    let params = LanguageServerChooseParams {
        session: field(params.as_ref(), "session")?,
        path: field(params.as_ref(), "path")?,
        run_in: field(params.as_ref(), "run_in")?,
        repo_code: field(params.as_ref(), "repo_code")?,
        digest: field(params.as_ref(), "digest")?,
    };
    let choice = Choice {
        run_in: params.run_in,
        repo_code: params.repo_code,
    };
    let (repo, place, language) =
        locate_with_its_id(&daemon, &params.session, &params.path).await?;
    check_the_choice(choice, &repo, &place)?;
    let (writer, chosen_in) = (Arc::clone(&daemon), place.clone());
    let kept_for = place.choice_is_kept_for(&repo);
    blocking(move || {
        write_choice(
            &writer,
            &kept_for,
            &chosen_in,
            language,
            choice,
            &params.digest,
        )
    })
    .await?;
    let shown = daemon.language_servers().check(&daemon, &place, language);
    state(Ok(shown)).await
}

pub async fn choose_in_a_repo(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<Empty, RpcError> {
    let params = LanguageServerChooseInARepoParams {
        repo: field(params.as_ref(), "repo")?,
        language: field(params.as_ref(), "language")?,
        run_in: field(params.as_ref(), "run_in")?,
        repo_code: field(params.as_ref(), "repo_code")?,
        digest: field(params.as_ref(), "digest")?,
        shown_run_in: field(params.as_ref(), "shown_run_in")?,
        shown_repo_code: field(params.as_ref(), "shown_repo_code")?,
    };
    let folders = repo_methods::folders_newest_first(&daemon, &params.repo)?;
    let writer = Arc::clone(&daemon);
    blocking(move || {
        let (repo, language) = (&params.repo, params.language);
        if saved_choice(&writer, repo, language)?.is_none() {
            return Err(RpcError::invalid_request(CHOOSE_IN_THE_EDITOR));
        }
        let choice = Choice {
            run_in: params.run_in,
            repo_code: params.repo_code,
        };
        let shown = Choice {
            run_in: params.shown_run_in,
            repo_code: params.shown_repo_code,
        };
        let place = place_in_your_repo(&writer, repo, folders)?;
        check_the_choice(choice, repo, &place)?;
        let new_versions =
            versions_to_accept(&writer, repo, &place, language, choice, &params.digest)?;
        choices::write_over(&writer.config().home, repo, language, shown, choice)
            .map_err(cant_write)?;
        accept(new_versions)
    })
    .await?;
    daemon.language_servers().check_all();
    Ok(Empty {})
}

fn check_the_choice(choice: Choice, repo: &RepoId, place: &Place) -> Result<(), RpcError> {
    let is_scratch = place.kind == FolderKind::ScratchFolder;
    if choice.repo_code > choice.run_in || (is_scratch && choice.repo_code != RunIn::Off) {
        return Err(RpcError::invalid_params("repo_code"));
    }
    if repo.is_a_folder() && choice.run_in == RunIn::Everywhere {
        return Err(RpcError::invalid_params("run_in"));
    }
    Ok(())
}

fn write_choice(
    daemon: &Daemon,
    repo: &RepoId,
    place: &Place,
    language: Language,
    choice: Choice,
    shown_digest: &str,
) -> Result<(), RpcError> {
    let new_versions = versions_to_accept(daemon, repo, place, language, choice, shown_digest)?;
    choices::write(&daemon.config().home, repo, language, choice).map_err(cant_write)?;
    accept(new_versions)
}

fn versions_to_accept(
    daemon: &Daemon,
    repo: &RepoId,
    place: &Place,
    language: Language,
    choice: Choice,
    shown_digest: &str,
) -> Result<NewVersions, RpcError> {
    match choice.run_in {
        RunIn::Off => Ok(NewVersions::default()),
        RunIn::YourFolder | RunIn::Everywhere => {
            prepare_shown_versions(daemon, repo, place, language, shown_digest)
        }
    }
}

fn accept(new_versions: NewVersions) -> Result<(), RpcError> {
    new_versions
        .accept()
        .map_err(|error| cant_write(SetError::Write(error)))
}

fn prepare_shown_versions(
    daemon: &Daemon,
    repo: &RepoId,
    place: &Place,
    language: Language,
    shown_digest: &str,
) -> Result<NewVersions, RpcError> {
    let (found, _) = find_program_files(daemon, place, language)?;
    let digest = found.digest();
    if digest != shown_digest {
        return Err(RpcError::trust_changed(&place.folder, None, &digest));
    }
    Accepted::of(&daemon.config().home, repo)
        .prepare(&found)
        .map_err(|error| cant_write(SetError::Write(error)))
}

fn find_program_files(
    daemon: &Daemon,
    place: &Place,
    language: Language,
) -> Result<(Found, Option<Reach>), RpcError> {
    if language != Language::Rust {
        return Ok((Found::default(), None));
    }
    let reach = Reach::now(daemon, place, language).map_err(cant_look)?;
    let found = reach.scan().map_err(cant_look)?;
    Ok((found, Some(reach)))
}

fn cant_look(error: io::Error) -> RpcError {
    RpcError::internal(format!("Can't look for program files: {error}"))
}

fn locate(
    daemon: &Daemon,
    session: &SessionId,
    path: &Path,
) -> Result<(Place, PathBuf, Language), RpcError> {
    let file = daemon.session_file(session)?;
    let (place, real) = Place::of(&file, &daemon.config().home, path)
        .ok_or_else(|| RpcError::not_found("file", &path.display().to_string()))?;
    let language = Language::of(path).ok_or_else(|| RpcError::invalid_params("path"))?;
    Ok((place, real, language))
}

async fn locate_with_its_id(
    daemon: &Arc<Daemon>,
    session: &SessionId,
    path: &Path,
) -> Result<(RepoId, Place, Language), RpcError> {
    let (mut place, _, language) = locate(daemon, session, path)?;
    if place.repo.is_none() {
        place.repo = trust_methods::repo_of(daemon, &place.folder).await;
    }
    let repo = place
        .repo
        .clone()
        .ok_or_else(|| RpcError::not_found("folder", &place.folder.display().to_string()))?;
    Ok((repo, place, language))
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, RpcError> + Send + 'static,
) -> Result<T, RpcError> {
    tokio::task::spawn_blocking(work)
        .await
        .unwrap_or_else(|error| Err(RpcError::internal(error.to_string())))
}

pub fn connection_ended(daemon: &Arc<Daemon>, connection: ConnectionId) {
    if daemon.language_servers().is_empty() {
        return;
    }
    let daemon = Arc::clone(daemon);
    tokio::spawn(async move {
        tokio::time::sleep(daemon.config().language_servers.without_an_app).await;
        daemon.language_servers().close_texts_of(connection);
        if !daemon.has_ready_app() {
            daemon.language_servers().stop_all().await;
        }
    });
}

fn cant_write(error: SetError) -> RpcError {
    storage::set_error(vec!["language_servers".to_string()], error)
}
