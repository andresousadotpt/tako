use std::path::Path;

use tako_protocol::scratch::CantSaveThereData;
use tako_protocol::{CallError, code};

use super::{NO_ANSWER_IN_TIME, home_path};

pub const SAVE_AS_A_FOLDER: &str = "Save as a folder…";
pub const THE_SCRATCH_FOLDER_IS_GONE: &str =
    "The scratch folder is gone. Arms work in your folder, and ask first.";
const NEW_FOLDER: &str = "new-folder";
const LONGEST_NAME: usize = 40;

pub fn saved_in(folder: &Path, home: Option<&Path>) -> String {
    let place = home_path(folder, home);
    format!("Saved in {place}. This session works there now.")
}

pub fn cant_save(error: &CallError, home: Option<&Path>) -> String {
    match error {
        CallError::Rpc(error) if error.code == code::CANT_SAVE_THERE => {
            match error.data_as::<CantSaveThereData>() {
                Some(data) => data.why.sentence(&home_path(&data.to, home)),
                None => error.message.clone(),
            }
        }
        CallError::Rpc(error) => error.message.clone(),
        CallError::TimedOut(_) => NO_ANSWER_IN_TIME.to_string(),
        other => other.to_string(),
    }
}

pub fn new_folder_name(title: &str) -> String {
    let words = title
        .split(|letter: char| !letter.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase);
    let mut name = String::new();
    for word in words {
        let longer = if name.is_empty() {
            word
        } else {
            format!("{name}-{word}")
        };
        if longer.chars().count() > LONGEST_NAME {
            break;
        }
        name = longer;
    }
    if name.is_empty() {
        NEW_FOLDER.to_string()
    } else {
        name
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use tako_protocol::RpcError;
    use tako_protocol::scratch::WhyNotThere;

    use super::*;

    const HOME: &str = "/Users/example";

    #[test]
    fn a_folder_goes_by_its_place_in_your_home() {
        let home = Some(Path::new(HOME));
        let folder = Path::new("/Users/example/code/btree");
        assert_eq!(
            saved_in(folder, home),
            "Saved in ~/code/btree. This session works there now."
        );
        let error = CallError::Rpc(RpcError::cant_save_there(CantSaveThereData {
            to: PathBuf::from(folder),
            why: WhyNotThere::NotEmpty,
        }));
        assert_eq!(
            cant_save(&error, home),
            "~/code/btree isn't empty. Pick another place."
        );
    }

    #[test]
    fn a_new_folder_gets_its_name_from_the_title() {
        assert_eq!(
            new_folder_name("How do B-trees work?"),
            "how-do-b-trees-work"
        );
        assert_eq!(new_folder_name("../../etc"), "etc");
        assert_eq!(new_folder_name("?!"), "new-folder");
        assert_eq!(new_folder_name(&"a".repeat(41)), "new-folder");
        let long = "one two three four five six seven eight nine ten";
        assert_eq!(
            new_folder_name(long),
            "one-two-three-four-five-six-seven-eight"
        );
    }
}
