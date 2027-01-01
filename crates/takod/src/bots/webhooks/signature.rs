use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

const STARTS_WITH: &str = "sha256=";

pub fn is_right(secret: &str, body: &[u8], signature: &str) -> bool {
    let Some(claimed) = signature.strip_prefix(STARTS_WITH).and_then(bytes_of) else {
        return false;
    };
    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(secret.as_bytes()) else {
        return false;
    };
    mac.update(body);
    mac.verify_slice(&claimed).is_ok()
}

fn bytes_of(hex: &str) -> Option<Vec<u8>> {
    let pairs = hex.as_bytes().chunks(2);
    pairs
        .map(|pair| match pair {
            [high, low] => {
                let digit = |letter: &u8| char::from(*letter).to_digit(16);
                u8::try_from(digit(high)? * 16 + digit(low)?).ok()
            }
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "It's a Secret to Everybody";
    const BODY: &[u8] = b"Hello, World!";
    const SIGNATURE: &str =
        "sha256=757107ea0eb2509fc211221cce984b8a37570b6d7586c22c46f4379c8b043e17";

    #[test]
    fn github_s_own_example_is_right() {
        assert!(is_right(SECRET, BODY, SIGNATURE));
    }

    #[test]
    fn anything_else_is_wrong() {
        assert!(!is_right("another secret", BODY, SIGNATURE));
        assert!(!is_right(SECRET, b"Hello, World", SIGNATURE));
        assert!(!is_right(SECRET, BODY, &SIGNATURE.replace("757", "657")));
        for signature in [
            "",
            "sha256=",
            "sha256=75",
            "sha256=é",
            "sha256=zz",
            "sha1=75",
        ] {
            assert!(!is_right(SECRET, BODY, signature), "{signature}");
        }
        assert!(!is_right(SECRET, BODY, &SIGNATURE["sha256=".len()..]));
    }
}
