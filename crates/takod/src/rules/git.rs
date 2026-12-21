use super::shell::program_name;

const GIT: &str = "git";
const OPTIONS_WITH_A_VALUE: [&str; 9] = [
    "-C",
    "-c",
    "--git-dir",
    "--work-tree",
    "--namespace",
    "--config-env",
    "--attr-source",
    "--shallow-file",
    "--super-prefix",
];

pub fn without_global_options(words: &[String]) -> Vec<String> {
    let mut kept = Vec::with_capacity(words.len());
    let mut index = 0;
    while let Some(word) = words.get(index) {
        kept.push(word.clone());
        index += 1;
        if program_name(word) == GIT {
            index += options_length(&words[index..]);
        }
    }
    kept
}

fn options_length(words: &[String]) -> usize {
    let mut length = 0;
    while let Some(option) = words.get(length).filter(|word| word.starts_with('-')) {
        let takes_value = OPTIONS_WITH_A_VALUE.contains(&option.as_str());
        length += if takes_value { 2 } else { 1 };
    }
    length.min(words.len())
}

pub fn rules_past_options(body: &str, any: &str) -> Vec<String> {
    let Some((GIT, rest)) = body.split_once(char::is_whitespace) else {
        return Vec::new();
    };
    let rest = rest.trim();
    let (command, any_after) = match rest.strip_suffix(super::rule::ANY) {
        Some(command) => (command.trim_end(), true),
        None => (rest, false),
    };
    if command.is_empty() || command.starts_with('-') {
        return Vec::new();
    }
    let exact = format!("{GIT} -{any} {command}");
    if any_after {
        vec![exact.clone(), format!("{exact} {any}")]
    } else {
        vec![exact]
    }
}
