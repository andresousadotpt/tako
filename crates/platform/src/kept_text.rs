use objc2_foundation::{NSString, NSUserDefaults};

pub fn read(name: &str) -> Option<String> {
    NSUserDefaults::standardUserDefaults()
        .stringForKey(&NSString::from_str(name))
        .map(|text| text.to_string())
}

pub fn keep(name: &str, text: &str) {
    let name = NSString::from_str(name);
    let text = NSString::from_str(text);
    unsafe { NSUserDefaults::standardUserDefaults().setObject_forKey(Some(&text), &name) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_nobody_kept_isnt_there() {
        assert_eq!(read("a_text_nobody_kept"), None);
    }
}
