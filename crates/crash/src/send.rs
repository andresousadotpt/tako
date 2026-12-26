use crate::encode::percent_encode;
use crate::report::CrashReport;

pub const NEW_ISSUE_URL: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/issues/new");
pub const MAX_URL_BYTES: usize = 6000;
pub const SHORTENED_NOTE: &str =
    "[Cut short to fit the link. The full report is in ~/.tako/crashes.]";
const TEMPLATE: &str = "crash.yml";

pub fn send_url(report: &CrashReport) -> String {
    let draft = draft(report);
    format!(
        "{}{}",
        url_before_the_trace(&draft),
        percent_encode(&draft.trace)
    )
}

pub fn draft(report: &CrashReport) -> CrashReport {
    let mut draft = report.clone().scrubbed(&[], None);
    let room = MAX_URL_BYTES.saturating_sub(url_before_the_trace(&draft).len());
    draft.trace = cut_to_fit(draft.trace, room);
    draft
}

fn url_before_the_trace(draft: &CrashReport) -> String {
    let title = format!("{} crashed", draft.program);
    let fields = [
        ("template", TEMPLATE),
        ("title", &title),
        ("program", &draft.program),
        ("tako-version", &draft.tako_version),
        ("macos-version", &draft.macos_version),
    ];
    let mut url = format!("{NEW_ISSUE_URL}?");
    for (name, value) in fields {
        url.push_str(&format!("{name}={}&", percent_encode(value)));
    }
    url.push_str("stack-trace=");
    url
}

fn cut_to_fit(trace: String, room: usize) -> String {
    if percent_encode(&trace).len() <= room {
        return trace;
    }
    let note = format!("\n{SHORTENED_NOTE}");
    let room = room.saturating_sub(percent_encode(&note).len());
    format!("{}{note}", longest_start(&trace, room))
}

fn longest_start(trace: &str, room: usize) -> &str {
    let mut used = 0;
    let mut end = 0;
    let mut end_of_last_line = 0;
    let mut buffer = [0; 4];
    for character in trace.chars() {
        used += percent_encode(character.encode_utf8(&mut buffer)).len();
        if used > room {
            break;
        }
        end += character.len_utf8();
        if character == '\n' {
            end_of_last_line = end;
        }
    }
    if end_of_last_line > 0 {
        &trace[..end_of_last_line]
    } else {
        &trace[..end]
    }
}

#[cfg(test)]
mod tests {
    use tako_redact::REDACTED;
    use tako_testkit::sample;

    use super::*;
    use crate::encode::percent_encode;

    fn report_with_trace(trace: String) -> CrashReport {
        CrashReport {
            program: "takod".to_string(),
            tako_version: "0.1.0".to_string(),
            macos_version: "15.2".to_string(),
            time: "2026-12-19T00:53:53Z".to_string(),
            trace,
        }
    }

    fn query_value(url: &str, name: &str) -> String {
        let query = url.split_once('?').unwrap().1;
        query
            .split('&')
            .find_map(|pair| pair.strip_prefix(&format!("{name}=")))
            .unwrap_or_else(|| panic!("no {name} in {url}"))
            .to_string()
    }

    fn long_trace(lines: usize) -> String {
        (0..lines)
            .map(|number| format!("  {number}: tako::module::function_with_a_long_name\n"))
            .collect()
    }

    #[test]
    fn the_url_fills_every_field_of_the_crash_form() {
        let url = send_url(&report_with_trace("boom\n".to_string()));
        assert!(url.starts_with("https://github.com/andresousadotpt/tako/issues/new?"));
        assert_eq!(query_value(&url, "template"), "crash.yml");
        assert_eq!(query_value(&url, "title"), "takod%20crashed");
        assert_eq!(query_value(&url, "program"), "takod");
        assert_eq!(query_value(&url, "tako-version"), "0.1.0");
        assert_eq!(query_value(&url, "macos-version"), "15.2");
        assert_eq!(query_value(&url, "stack-trace"), "boom%0A");
    }

    #[test]
    fn a_short_trace_stays_whole() {
        let trace = long_trace(10);
        let url = send_url(&report_with_trace(trace.clone()));
        assert_eq!(query_value(&url, "stack-trace"), percent_encode(&trace));
    }

    #[test]
    fn a_long_trace_is_cut_short_at_a_line_end() {
        let trace = long_trace(1000);
        let url = send_url(&report_with_trace(trace.clone()));
        assert!(url.len() <= MAX_URL_BYTES, "the URL is {} bytes", url.len());
        let sent = query_value(&url, "stack-trace");
        let note = percent_encode(&format!("\n{SHORTENED_NOTE}"));
        let kept = sent.strip_suffix(&note).expect("no note at the end");
        assert!(kept.ends_with("%0A"));
        assert!(percent_encode(&trace).starts_with(kept));
    }

    #[test]
    fn one_long_line_is_cut_inside_the_line() {
        let trace = "é".repeat(5000);
        let url = send_url(&report_with_trace(trace));
        assert!(url.len() <= MAX_URL_BYTES);
        assert!(query_value(&url, "stack-trace").starts_with("%C3%A9%C3%A9"));
    }

    #[test]
    fn the_draft_is_exactly_what_the_url_sends() {
        let token = sample::github_token();
        for trace in [
            format!("token {token}\n"),
            long_trace(1000),
            "é".repeat(5000),
        ] {
            let report = report_with_trace(trace);
            let draft = draft(&report);
            let url = send_url(&report);
            assert_eq!(
                query_value(&url, "stack-trace"),
                percent_encode(&draft.trace)
            );
            assert_eq!(send_url(&draft), url);
            assert!(!draft.trace.contains(&token));
        }
    }

    #[test]
    fn the_url_holds_no_secret() {
        let token = sample::github_token();
        let url = send_url(&report_with_trace(format!("token {token} in a panic\n")));
        assert!(!url.contains(&token));
        assert!(url.contains(&percent_encode(REDACTED)));
    }
}
