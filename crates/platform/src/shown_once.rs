use objc2_foundation::{NSString, NSUserDefaults};

pub fn was_shown(note: &str) -> bool {
    NSUserDefaults::standardUserDefaults().boolForKey(&NSString::from_str(note))
}

pub fn remember(note: &str) {
    NSUserDefaults::standardUserDefaults().setBool_forKey(true, &NSString::from_str(note));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_note_wasnt_shown_yet() {
        assert!(!was_shown("a_note_nobody_remembered"));
    }
}
