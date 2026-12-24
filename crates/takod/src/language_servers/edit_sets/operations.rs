use std::path::PathBuf;

use lsp_types::{
    DocumentChangeOperation, DocumentChanges, OneOf, ResourceOp, TextDocumentEdit, TextEdit, Url,
    WorkspaceEdit,
};

use crate::language_servers::answers::file_path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edited {
    pub path: PathBuf,
    pub version: Option<i32>,
    pub edits: Vec<TextEdit>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Operation {
    Edit(Edited),
    Create(PathBuf),
    Rename { from: PathBuf, to: PathBuf },
    Delete(PathBuf),
}

impl Operation {
    pub fn paths(&self) -> Vec<&PathBuf> {
        match self {
            Operation::Edit(Edited { path, .. })
            | Operation::Create(path)
            | Operation::Delete(path) => vec![path],
            Operation::Rename { from, to } => vec![from, to],
        }
    }
}

pub fn operations(edit: WorkspaceEdit) -> Vec<Operation> {
    match edit.document_changes {
        Some(DocumentChanges::Edits(files)) => files.into_iter().map(text_edits).collect(),
        Some(DocumentChanges::Operations(changes)) => changes.into_iter().map(operation).collect(),
        None => {
            let files = edit.changes.unwrap_or_default().into_iter();
            let files = files.map(|(uri, edits)| {
                Operation::Edit(Edited {
                    path: path_of(&uri),
                    version: None,
                    edits,
                })
            });
            files.collect()
        }
    }
}

fn operation(change: DocumentChangeOperation) -> Operation {
    match change {
        DocumentChangeOperation::Edit(edit) => text_edits(edit),
        DocumentChangeOperation::Op(ResourceOp::Create(create)) => {
            Operation::Create(path_of(&create.uri))
        }
        DocumentChangeOperation::Op(ResourceOp::Rename(rename)) => Operation::Rename {
            from: path_of(&rename.old_uri),
            to: path_of(&rename.new_uri),
        },
        DocumentChangeOperation::Op(ResourceOp::Delete(delete)) => {
            Operation::Delete(path_of(&delete.uri))
        }
    }
}

fn text_edits(file: TextDocumentEdit) -> Operation {
    let edits = file.edits.into_iter().map(|edit| match edit {
        OneOf::Left(edit) => edit,
        OneOf::Right(annotated) => annotated.text_edit,
    });
    Operation::Edit(Edited {
        path: path_of(&file.text_document.uri),
        version: file.text_document.version,
        edits: edits.collect(),
    })
}

fn path_of(uri: &Url) -> PathBuf {
    file_path(uri).unwrap_or_else(|| PathBuf::from(uri.as_str()))
}
