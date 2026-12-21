use std::iter::Peekable;
use std::str::Chars;

const WRAPPERS: [&str; 8] = [
    "timeout", "time", "nice", "nohup", "stdbuf", "command", "builtin", "noglob",
];
const SHELLS: [&str; 3] = ["bash", "zsh", "sh"];
const GIVE_UP_PROGRAMS: [&str; 2] = ["eval", "xargs"];
const FIND_RUNS: [&str; 4] = ["-exec", "-execdir", "-ok", "-okdir"];
const NULL_DEVICE: &str = "/dev/null";
pub const LOOSE_BREAKS: &str = "$()`'\"{}<>;|&\\";

pub type Command = Vec<String>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Split {
    Commands(Vec<Command>),
    GaveUp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct GaveUp;

pub fn split(line: &str) -> Split {
    match split_at_depth(line, 0) {
        Ok(commands) => Split::Commands(commands),
        Err(GaveUp) => Split::GaveUp,
    }
}

pub fn one_command(text: &str) -> Option<Command> {
    match tokenize(text) {
        Ok(mut parts) if parts.len() == 1 => parts.pop(),
        _ => None,
    }
}

pub fn join(words: &[&str]) -> String {
    words
        .iter()
        .map(|word| quoted(word))
        .collect::<Vec<String>>()
        .join(" ")
}

fn quoted(word: &str) -> String {
    let is_plain = !word.is_empty()
        && word
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "-_./=:,@%+".contains(character));
    if is_plain {
        word.to_string()
    } else {
        format!("'{}'", word.replace('\'', "'\\''"))
    }
}

pub fn loose_words(line: &str) -> Vec<String> {
    line.chars()
        .map(|character| {
            if LOOSE_BREAKS.contains(character) {
                ' '
            } else {
                character
            }
        })
        .collect::<String>()
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

pub fn program_name(word: &str) -> &str {
    word.rsplit('/').next().unwrap_or(word)
}

fn split_at_depth(line: &str, depth: u8) -> Result<Vec<Command>, GaveUp> {
    let mut commands = Vec::new();
    for part in tokenize(line)? {
        let command = strip_wrappers(strip_assignments(part));
        if command.is_empty() {
            continue;
        }
        check_program(&command)?;
        match shell_script(&command)? {
            Some(_) if depth > 0 => return Err(GaveUp),
            Some(script) => commands.extend(split_at_depth(&script, depth + 1)?),
            None => commands.push(command),
        }
    }
    Ok(commands)
}

fn strip_assignments(command: Command) -> Command {
    command
        .into_iter()
        .skip_while(|word| is_assignment(word))
        .collect()
}

fn is_assignment(word: &str) -> bool {
    let Some((name, _)) = word.split_once('=') else {
        return false;
    };
    let mut characters = name.chars();
    characters
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && characters.all(|character| character.is_ascii_alphanumeric() || character == '_')
}

fn strip_wrappers(mut command: Command) -> Command {
    while let Some(program) = command.first() {
        if !WRAPPERS.contains(&program.as_str()) {
            break;
        }
        let skipped = wrapper_length(&command);
        command.drain(..skipped.min(command.len()));
    }
    command
}

fn wrapper_length(command: &[String]) -> usize {
    let program = command[0].as_str();
    let mut index = 1;
    while let Some(word) = command.get(index).filter(|word| word.starts_with('-')) {
        index += 1;
        if takes_value(program, word) {
            index += 1;
        }
    }
    if program == "timeout" {
        index += 1;
    }
    index
}

fn takes_value(program: &str, option: &str) -> bool {
    match program {
        "timeout" => matches!(option, "-s" | "-k" | "--signal" | "--kill-after"),
        "nice" => matches!(option, "-n" | "--adjustment"),
        "stdbuf" => matches!(option, "-i" | "-o" | "-e"),
        _ => false,
    }
}

fn check_program(command: &[String]) -> Result<(), GaveUp> {
    let program = command[0].as_str();
    let runs_more = GIVE_UP_PROGRAMS.contains(&program)
        || (program == "find"
            && command
                .iter()
                .any(|word| FIND_RUNS.contains(&word.as_str())));
    if runs_more { Err(GaveUp) } else { Ok(()) }
}

fn shell_script(command: &[String]) -> Result<Option<String>, GaveUp> {
    let [program, flags, rest @ ..] = command else {
        return Ok(None);
    };
    let is_shell = SHELLS.contains(&program.as_str());
    let runs_script = flags.starts_with('-') && !flags.starts_with("--") && flags.contains('c');
    if !(is_shell && runs_script) {
        return Ok(None);
    }
    match rest {
        [script] => Ok(Some(script.clone())),
        _ => Err(GaveUp),
    }
}

fn tokenize(line: &str) -> Result<Vec<Command>, GaveUp> {
    let mut tokenizer = Tokenizer::default();
    let mut characters = line.chars().peekable();
    while let Some(character) = characters.next() {
        tokenizer.take(character, &mut characters)?;
    }
    Ok(tokenizer.finish())
}

#[derive(Default)]
struct Tokenizer {
    commands: Vec<Command>,
    words: Command,
    word: String,
    in_word: bool,
}

impl Tokenizer {
    fn take(&mut self, character: char, rest: &mut Peekable<Chars>) -> Result<(), GaveUp> {
        match character {
            ' ' | '\t' => self.end_word(),
            '\n' | ';' => self.end_command(),
            '|' => {
                rest.next_if(|next| matches!(next, '|' | '&'));
                self.end_command();
            }
            '&' if rest.peek() == Some(&'>') => self.redirect(rest)?,
            '&' => {
                rest.next_if_eq(&'&');
                self.end_command();
            }
            '>' | '<' => self.redirect_from(character, rest)?,
            '\'' => self.single_quoted(rest)?,
            '"' => self.double_quoted(rest)?,
            '\\' => self.escaped(rest),
            '$' if matches!(rest.peek(), Some('(' | '{')) => return Err(GaveUp),
            '`' | '(' | ')' => return Err(GaveUp),
            '{' | '}' | '#' if !self.in_word => return Err(GaveUp),
            other => self.push(other),
        }
        Ok(())
    }

    fn push(&mut self, character: char) {
        self.word.push(character);
        self.in_word = true;
    }

    fn end_word(&mut self) {
        if self.in_word {
            self.words.push(std::mem::take(&mut self.word));
            self.in_word = false;
        }
    }

    fn end_command(&mut self) {
        self.end_word();
        if !self.words.is_empty() {
            self.commands.push(std::mem::take(&mut self.words));
        }
    }

    fn finish(mut self) -> Vec<Command> {
        self.end_command();
        self.commands
    }

    fn single_quoted(&mut self, rest: &mut Peekable<Chars>) -> Result<(), GaveUp> {
        self.in_word = true;
        loop {
            match rest.next() {
                Some('\'') => return Ok(()),
                Some(character) => self.word.push(character),
                None => return Err(GaveUp),
            }
        }
    }

    fn double_quoted(&mut self, rest: &mut Peekable<Chars>) -> Result<(), GaveUp> {
        self.in_word = true;
        loop {
            match rest.next() {
                Some('"') => return Ok(()),
                Some('`') | None => return Err(GaveUp),
                Some('$') if matches!(rest.peek(), Some('(' | '{')) => return Err(GaveUp),
                Some('\\') => match rest.next() {
                    Some(escaped @ ('"' | '\\' | '$' | '`')) => self.word.push(escaped),
                    Some('\n') => {}
                    Some(other) => {
                        self.word.push('\\');
                        self.word.push(other);
                    }
                    None => return Err(GaveUp),
                },
                Some(character) => self.word.push(character),
            }
        }
    }

    fn escaped(&mut self, rest: &mut Peekable<Chars>) {
        match rest.next() {
            Some('\n') | None => {}
            Some(character) => self.push(character),
        }
    }

    fn redirect_from(&mut self, first: char, rest: &mut Peekable<Chars>) -> Result<(), GaveUp> {
        let is_fd = self.in_word && self.word.chars().all(|digit| digit.is_ascii_digit());
        if is_fd {
            self.word.clear();
            self.in_word = false;
        } else {
            self.end_word();
        }
        match (first, rest.peek()) {
            ('<', _) | (_, Some('(')) => Err(GaveUp),
            ('>', Some('&')) => {
                rest.next();
                self.redirect_to_fd(rest)
            }
            _ => {
                rest.next_if_eq(&'>');
                self.redirect_to_file(rest)
            }
        }
    }

    fn redirect(&mut self, rest: &mut Peekable<Chars>) -> Result<(), GaveUp> {
        self.end_word();
        rest.next();
        rest.next_if_eq(&'>');
        self.redirect_to_file(rest)
    }

    fn redirect_to_fd(&mut self, rest: &mut Peekable<Chars>) -> Result<(), GaveUp> {
        let target = target_word(rest);
        let is_fd = !target.is_empty() && target.chars().all(|digit| digit.is_ascii_digit());
        if is_fd || target == "-" || target == NULL_DEVICE {
            Ok(())
        } else {
            Err(GaveUp)
        }
    }

    fn redirect_to_file(&mut self, rest: &mut Peekable<Chars>) -> Result<(), GaveUp> {
        if target_word(rest) == NULL_DEVICE {
            Ok(())
        } else {
            Err(GaveUp)
        }
    }
}

fn target_word(rest: &mut Peekable<Chars>) -> String {
    while rest
        .next_if(|character| *character == ' ' || *character == '\t')
        .is_some()
    {}
    let mut target = String::new();
    while let Some(character) =
        rest.next_if(|character| !character.is_whitespace() && !";|&<>()".contains(*character))
    {
        target.push(character);
    }
    target
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commands(line: &str) -> Vec<Vec<&'static str>> {
        let Split::Commands(commands) = split(line) else {
            panic!("the splitter gave up on {line:?}");
        };
        commands
            .into_iter()
            .map(|command| {
                command
                    .into_iter()
                    .map(|word| &*Box::leak(word.into_boxed_str()))
                    .collect()
            })
            .collect()
    }

    #[test]
    fn splits_on_every_separator() {
        for line in [
            "a && b", "a || b", "a; b", "a | b", "a |& b", "a & b", "a\nb",
        ] {
            assert_eq!(commands(line), [vec!["a"], vec!["b"]], "{line}");
        }
    }

    #[test]
    fn keeps_separators_inside_quotes() {
        assert_eq!(
            commands("echo 'a && b' \"c; d\""),
            [vec!["echo", "a && b", "c; d"]]
        );
    }

    #[test]
    fn drops_assignments_and_wrappers() {
        assert_eq!(commands("CI=1 timeout 60 npm test"), [vec!["npm", "test"]]);
        assert_eq!(
            commands(
                "timeout -s KILL --preserve-status 5 nice -n 10 nohup stdbuf -oL time command cargo fmt"
            ),
            [vec!["cargo", "fmt"]]
        );
        assert_eq!(commands("noglob builtin echo hi"), [vec!["echo", "hi"]]);
    }

    #[test]
    fn splits_a_shell_script_once() {
        assert_eq!(commands("bash -lc 'npm test'"), [vec!["npm", "test"]]);
        assert_eq!(
            commands("zsh -c 'npm test && git push'"),
            [vec!["npm", "test"], vec!["git", "push"]]
        );
    }

    #[test]
    fn allows_redirects_to_null_and_to_other_streams() {
        assert_eq!(
            commands("npm test 2>&1 >/dev/null 2> /dev/null &>/dev/null"),
            [vec!["npm", "test"]]
        );
    }

    #[test]
    fn removes_quotes_the_way_the_shell_does() {
        assert_eq!(
            commands(r#"git commit -m "say \"hi\"" it\'s"#),
            [vec!["git", "commit", "-m", "say \"hi\"", "it's"]]
        );
    }

    #[test]
    fn gives_up_on_what_it_cant_follow() {
        for line in [
            "echo $(git push)",
            "echo \"$(git push -f)\"",
            "echo `git push`",
            "diff <(ls a) <(ls b)",
            "(cd a && make)",
            "{ make; }",
            "cat <<EOF\nhi\nEOF",
            "eval git push",
            "ls | xargs rm",
            "find . -exec rm {} ;",
            "bash -c 'sh -c \"git push\"'",
            "echo 'open",
            "npm test > out.txt",
            "cat < secrets",
            "echo ${HOME}",
        ] {
            assert_eq!(split(line), Split::GaveUp, "{line}");
        }
    }

    #[test]
    fn loose_words_find_commands_inside_constructs() {
        assert_eq!(
            loose_words("echo \"$(git push -f)\""),
            ["echo", "git", "push", "-f"]
        );
    }

    #[test]
    fn one_command_reads_a_rule_body() {
        assert_eq!(
            one_command("npm test *"),
            Some(vec!["npm".to_string(), "test".to_string(), "*".to_string()])
        );
        assert_eq!(one_command("a && b"), None);
    }
}
