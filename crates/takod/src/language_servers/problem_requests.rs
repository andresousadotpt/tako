use std::path::PathBuf;
use std::time::Duration;

use lsp_types::request::{DocumentDiagnosticRequest, Request};
use lsp_types::{
    Diagnostic, DocumentDiagnosticReport, DocumentDiagnosticReportResult, PublishDiagnosticsParams,
    Url,
};
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tokio::task::JoinSet;
use tokio::time::sleep;

use super::client::{Client, Event, url};

const YOU_STOPPED_TYPING: Duration = Duration::from_millis(150);

enum ProblemsWithNoEmptyFields {}

impl Request for ProblemsWithNoEmptyFields {
    type Params = Value;
    type Result = DocumentDiagnosticReportResult;
    const METHOD: &'static str = DocumentDiagnosticRequest::METHOD;
}

pub struct ProblemRequests {
    client: Client,
    events: mpsc::UnboundedSender<Event>,
    asking: JoinSet<()>,
}

impl ProblemRequests {
    pub fn new(client: Client, events: mpsc::UnboundedSender<Event>) -> ProblemRequests {
        ProblemRequests {
            client,
            events,
            asking: JoinSet::new(),
        }
    }

    pub fn ask_soon(&mut self, texts: Vec<(PathBuf, i32)>) {
        self.asking = JoinSet::new();
        let (client, events) = (self.client.clone(), self.events.clone());
        self.asking.spawn(async move {
            sleep(YOU_STOPPED_TYPING).await;
            for (file, version) in texts {
                let Some(uri) = url(&file) else {
                    continue;
                };
                if let Some(diagnostics) = problems(&client, &uri).await {
                    let _ = events.send(Event::Problems(PublishDiagnosticsParams {
                        uri,
                        diagnostics,
                        version: Some(version),
                    }));
                }
            }
        });
    }
}

pub async fn problems(client: &Client, uri: &Url) -> Option<Vec<Diagnostic>> {
    let params = json!({ "textDocument": { "uri": uri } });
    match client.request::<ProblemsWithNoEmptyFields>(params).await {
        Ok(DocumentDiagnosticReportResult::Report(DocumentDiagnosticReport::Full(report))) => {
            Some(report.full_document_diagnostic_report.items)
        }
        other => {
            tracing::info!(?other, "a language server didn't list its problems");
            None
        }
    }
}
