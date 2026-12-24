use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use futures::future::join_all;
use lsp_types::request::{
    CallHierarchyIncomingCalls, CallHierarchyOutgoingCalls, CallHierarchyPrepare,
};
use lsp_types::{
    CallHierarchyIncomingCall, CallHierarchyIncomingCallsParams, CallHierarchyItem,
    CallHierarchyOutgoingCall, CallHierarchyOutgoingCallsParams, CallHierarchyPrepareParams,
    Position, Range, TextDocumentPositionParams,
};
use tako_protocol::RpcError;
use tako_protocol::language_server::{
    CallDirection, CallId, CallsOf, FunctionCall, MAX_CALLS, TextPlace, TextSpan,
};

use super::answers::{file_path, text_on_disk};
use super::documents::Lines;
use super::found_places::Files;
use super::running::{Answer, Ask, Gone, Request, blocking, or_error};
use super::symbols::shown_name;

const MAX_KEPT: usize = 10 * MAX_CALLS;
const MAX_FUNCTIONS_IN_ONE_PLACE: usize = 10;

static NEXT_CALL: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FoundCalls {
    pub function: Option<CallId>,
    pub total: usize,
    pub calls: Vec<FunctionCall>,
}

#[derive(Debug, Clone)]
struct Found {
    function: CallHierarchyItem,
    path: PathBuf,
    name: String,
    at: Position,
}

#[derive(Debug)]
struct Kept {
    function: CallHierarchyItem,
    name_in_the_text: String,
}

type Functions = Vec<Kept>;

#[derive(Debug, Clone, Default)]
pub struct KeptCalls(Arc<Mutex<BTreeMap<CallId, Functions>>>);

impl Found {
    fn new(function: CallHierarchyItem, called_at: Option<Position>) -> Option<Found> {
        let path = file_path(&function.uri)?;
        let name = shown_name(&function.name);
        let named_at = function.selection_range;
        let is_a_whole_file = named_at.start == named_at.end;
        let at = called_at
            .filter(|_| is_a_whole_file)
            .unwrap_or(named_at.start);
        (!name.is_empty()).then_some(Found {
            function,
            path,
            name,
            at,
        })
    }

    fn caller(call: CallHierarchyIncomingCall) -> Option<Found> {
        let called_at = call.from_ranges.first().map(|range| range.start);
        Found::new(call.from, called_at)
    }

    fn callee(call: CallHierarchyOutgoingCall) -> Option<Found> {
        Found::new(call.to, None)
    }
}

impl KeptCalls {
    fn keep(
        &self,
        functions: &[CallHierarchyItem],
        mut found: Vec<Found>,
        files: &impl Files,
    ) -> FoundCalls {
        let mut seen = HashSet::new();
        found.retain(|found| seen.insert((found.path.clone(), found.at)));
        let total = found.len();
        found.truncate(MAX_CALLS);
        let mut in_each_file: BTreeMap<PathBuf, Vec<usize>> = BTreeMap::new();
        for (index, found) in found.iter().enumerate() {
            let in_one_file = in_each_file.entry(found.path.clone()).or_default();
            in_one_file.push(index);
        }
        let mut calls = BTreeMap::new();
        for (path, in_one_file) in in_each_file {
            let text = files
                .open_text(&path)
                .unwrap_or_else(|| text_on_disk(&path));
            let lines = Lines::of(&text);
            let shown_path = files.shown_path(&path);
            for index in in_one_file {
                let Found {
                    function, name, at, ..
                } = &found[index];
                let kept = Kept {
                    function: function.clone(),
                    name_in_the_text: name_in(&lines, function.selection_range),
                };
                let start_of_the_line = TextPlace {
                    line: at.line,
                    column: 0,
                };
                let start = lines.place(*at).unwrap_or(start_of_the_line);
                let name_length = kept.name_in_the_text.len() as u32;
                let end = TextPlace {
                    column: start.column + name_length,
                    ..start
                };
                let call = FunctionCall {
                    id: self.keep_functions(vec![kept]),
                    name: name.clone(),
                    path: shown_path.clone(),
                    at: TextSpan { start, end },
                };
                calls.insert(index, call);
            }
        }
        let functions = functions.iter().map(|function| Kept {
            function: function.clone(),
            name_in_the_text: name_now(function, files),
        });
        FoundCalls {
            function: Some(self.keep_functions(functions.collect())),
            total,
            calls: calls.into_values().collect(),
        }
    }

    fn keep_functions(&self, functions: Functions) -> CallId {
        let id = CallId(NEXT_CALL.fetch_add(1, Ordering::Relaxed));
        let mut kept = self.kept();
        kept.insert(id, functions);
        while kept.len() > MAX_KEPT {
            kept.pop_first();
        }
        id
    }

    fn find(&self, id: CallId, files: &impl Files) -> Option<Vec<CallHierarchyItem>> {
        let functions: Vec<(CallHierarchyItem, String)> = {
            let kept = self.kept();
            let functions = kept.get(&id)?.iter();
            functions
                .map(|kept| (kept.function.clone(), kept.name_in_the_text.clone()))
                .collect()
        };
        let still_there = functions.into_iter().map(|(function, name)| {
            let is_still_there = name_now(&function, files) == name;
            is_still_there.then_some(function)
        });
        still_there.collect()
    }

    fn kept(&self) -> MutexGuard<'_, BTreeMap<CallId, Functions>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn name_now(function: &CallHierarchyItem, files: &impl Files) -> String {
    let Some(path) = file_path(&function.uri) else {
        return String::new();
    };
    let text = files
        .open_text(&path)
        .unwrap_or_else(|| text_on_disk(&path));
    name_in(&Lines::of(&text), function.selection_range)
}

fn name_in(lines: &Lines<'_>, range: Range) -> String {
    let span = lines
        .place(range.start)
        .zip(lines.place(range.end))
        .map(|(start, end)| TextSpan { start, end });
    let name = span.and_then(|span| lines.on_one_line(span));
    name.unwrap_or_default().to_string()
}

impl Request {
    pub(super) async fn calls(
        self,
        of: CallsOf,
        direction: CallDirection,
        ask: &Ask,
        at: TextDocumentPositionParams,
    ) -> Result<Result<Answer, RpcError>, Gone> {
        let functions = match self.functions(of, ask, at).await? {
            Ok(functions) if functions.is_empty() => {
                return Ok(Ok(Answer::Calls(FoundCalls::default())));
            }
            Ok(functions) => functions,
            Err(error) => return Ok(Err(error)),
        };
        let functions: Vec<_> = functions
            .into_iter()
            .take(MAX_FUNCTIONS_IN_ONE_PLACE)
            .collect();
        let asking = functions.iter().cloned();
        let asking = asking.map(|function| self.found(function, direction));
        let mut found = Vec::new();
        for answer in join_all(asking).await {
            match answer? {
                Ok(calls) => found.extend(calls),
                Err(error) => return Ok(Err(error)),
            }
        }
        let files = self.files(ask);
        let kept = blocking(move || Answer::Calls(self.calls.keep(&functions, found, &files)));
        Ok(kept.await)
    }

    async fn functions(
        &self,
        of: CallsOf,
        ask: &Ask,
        at: TextDocumentPositionParams,
    ) -> Result<Result<Vec<CallHierarchyItem>, RpcError>, Gone> {
        match of {
            CallsOf::At(_) => {
                let params = CallHierarchyPrepareParams {
                    text_document_position_params: at,
                    work_done_progress_params: Default::default(),
                };
                let answer = self.client.request::<CallHierarchyPrepare>(params).await;
                Ok(or_error(answer)?.map(Option::unwrap_or_default))
            }
            CallsOf::Call(id) => {
                let (files, kept) = (self.files(ask), self.calls.clone());
                let functions = blocking(move || kept.find(id, &files)).await;
                let no_call = || RpcError::not_found("call", &id.0.to_string());
                Ok(functions.and_then(|functions| functions.ok_or_else(no_call)))
            }
        }
    }

    async fn found(
        &self,
        item: CallHierarchyItem,
        direction: CallDirection,
    ) -> Result<Result<Vec<Found>, RpcError>, Gone> {
        let work_done_progress_params = Default::default();
        let partial_result_params = Default::default();
        match direction {
            CallDirection::Callers => {
                let params = CallHierarchyIncomingCallsParams {
                    item,
                    work_done_progress_params,
                    partial_result_params,
                };
                let answer = self.client.request::<CallHierarchyIncomingCalls>(params);
                let calls = or_error(answer.await)?;
                Ok(calls.map(|calls| {
                    let calls = calls.unwrap_or_default().into_iter();
                    calls.filter_map(Found::caller).collect()
                }))
            }
            CallDirection::Callees => {
                let params = CallHierarchyOutgoingCallsParams {
                    item,
                    work_done_progress_params,
                    partial_result_params,
                };
                let answer = self.client.request::<CallHierarchyOutgoingCalls>(params);
                let calls = or_error(answer.await)?;
                Ok(calls.map(|calls| {
                    let calls = calls.unwrap_or_default().into_iter();
                    calls.filter_map(Found::callee).collect()
                }))
            }
        }
    }
}

#[cfg(test)]
mod tests;
