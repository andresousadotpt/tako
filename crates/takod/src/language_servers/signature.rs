use lsp_types::{
    Documentation, ParameterInformation, ParameterLabel, SignatureHelp, SignatureInformation,
};
use tako_protocol::language_server::{LineSpan, Signature};

use super::answers::first_part;
use super::documents::{byte_column, small};

const LONGEST_LABEL: usize = 2_000;

pub fn signature(answer: Option<SignatureHelp>) -> Option<Signature> {
    let mut help = answer?;
    let active = help.active_signature.unwrap_or_default() as usize;
    let shown = active.min(help.signatures.len().checked_sub(1)?);
    let found = help.signatures.swap_remove(shown);
    if found.label.is_empty() || found.label.len() > LONGEST_LABEL {
        return None;
    }
    let parameters = parameters(&found);
    let active = found.active_parameter.or(help.active_parameter);
    let docs = found.documentation.as_ref().map(|docs| match docs {
        Documentation::String(text) => first_part(text),
        Documentation::MarkupContent(markup) => first_part(&markup.value),
    });
    Some(Signature {
        active: active
            .map(|active| active as usize)
            .filter(|active| *active < parameters.len()),
        parameters,
        label: found.label.replace(['\n', '\r', '\t'], " "),
        docs: docs.filter(|docs| !docs.is_empty()),
    })
}

fn parameters(found: &SignatureInformation) -> Vec<LineSpan> {
    let mut from = 0;
    let parameters = found.parameters.iter().flatten();
    parameters
        .filter_map(|parameter| {
            let span = span(&found.label, parameter, from)?;
            from = span.end as usize;
            Some(span)
        })
        .collect()
}

fn span(label: &str, parameter: &ParameterInformation, from: usize) -> Option<LineSpan> {
    let (start, end) = match &parameter.label {
        ParameterLabel::Simple(text) => {
            let start = from + label.get(from..)?.find(text)?;
            (start, start + text.len())
        }
        ParameterLabel::LabelOffsets([start, end]) => {
            (byte_column(label, *start), byte_column(label, *end))
        }
    };
    (start < end).then(|| LineSpan {
        start: small(start),
        end: small(end),
    })
}

#[cfg(test)]
mod tests {
    use lsp_types::{MarkupContent, MarkupKind};

    use super::*;

    fn parameter(label: ParameterLabel) -> ParameterInformation {
        ParameterInformation {
            label,
            documentation: None,
        }
    }

    fn information(label: &str, parameters: Vec<ParameterLabel>) -> SignatureInformation {
        SignatureInformation {
            label: label.to_string(),
            documentation: None,
            parameters: Some(parameters.into_iter().map(parameter).collect()),
            active_parameter: None,
        }
    }

    fn help(signatures: Vec<SignatureInformation>) -> SignatureHelp {
        SignatureHelp {
            signatures,
            active_signature: None,
            active_parameter: Some(1),
        }
    }

    fn shown_parameters(signature: &Signature) -> Vec<&str> {
        let spans = signature.parameters.iter();
        spans
            .map(|span| &signature.label[span.start as usize..span.end as usize])
            .collect()
    }

    #[test]
    fn parameters_are_places_in_the_label() {
        let label = "fn é(a: 🐙, b: u32, a: 🐙)";
        let offsets = vec![
            ParameterLabel::LabelOffsets([5, 10]),
            ParameterLabel::LabelOffsets([12, 18]),
        ];
        let from_offsets = signature(Some(help(vec![information(label, offsets)]))).unwrap();
        assert_eq!(shown_parameters(&from_offsets), ["a: 🐙", "b: u32"]);
        assert_eq!(from_offsets.active, Some(1));
        let names = ["a: 🐙", "b: u32", "a: 🐙"];
        let names = names.map(|name| ParameterLabel::Simple(name.to_string()));
        let from_names = signature(Some(help(vec![information(label, names.to_vec())]))).unwrap();
        assert_eq!(shown_parameters(&from_names), ["a: 🐙", "b: u32", "a: 🐙"]);
        assert!(from_names.parameters[0].end < from_names.parameters[2].start);
    }

    #[test]
    fn the_signature_the_server_picks_shows() {
        let mut second = information("fn b(x: u8)", vec![ParameterLabel::LabelOffsets([5, 10])]);
        second.active_parameter = Some(0);
        second.documentation = Some(Documentation::MarkupContent(MarkupContent {
            kind: MarkupKind::Markdown,
            value: "\nWaits. Then `runs`.\nIt waits.\n\n# Examples".to_string(),
        }));
        let mut both = help(vec![information("fn a()", Vec::new()), second]);
        both.active_signature = Some(1);
        let shown = signature(Some(both.clone())).unwrap();
        assert_eq!(
            (shown.label.as_str(), shown.active),
            ("fn b(x: u8)", Some(0))
        );
        assert_eq!(shown.docs.as_deref(), Some("Waits. Then `runs`. It waits."));
        both.active_signature = Some(9);
        assert_eq!(signature(Some(both)).unwrap().label, "fn b(x: u8)");
    }

    #[test]
    fn nothing_shows_without_a_signature() {
        assert_eq!(signature(None), None);
        assert_eq!(signature(Some(help(Vec::new()))), None);
        let shown = signature(Some(help(vec![information("fn a()", Vec::new())]))).unwrap();
        assert_eq!((shown.parameters.len(), shown.active), (0, None));
        let too_long = information(&"a".repeat(LONGEST_LABEL + 1), Vec::new());
        assert_eq!(signature(Some(help(vec![too_long]))), None);
    }
}
