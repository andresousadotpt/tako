const DIGITS: &str = "0123456789";
const UPPER_BASE32: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
const ALPHANUMERIC: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
const URL_SAFE: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
const BASE64: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

struct SampleChars {
    state: u64,
}

impl SampleChars {
    fn new(seed: u64) -> SampleChars {
        SampleChars {
            state: seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1,
        }
    }

    fn next_index(&mut self, count: usize) -> usize {
        self.state ^= self.state << 13;
        self.state ^= self.state >> 7;
        self.state ^= self.state << 17;
        usize::try_from(self.state % count as u64).unwrap_or_default()
    }

    fn take(&mut self, alphabet: &str, length: usize) -> String {
        let symbols: Vec<char> = alphabet.chars().collect();
        (0..length)
            .map(|_| symbols[self.next_index(symbols.len())])
            .collect()
    }
}

fn chars(seed: u64, alphabet: &str, length: usize) -> String {
    SampleChars::new(seed).take(alphabet, length)
}

pub fn aws_access_key_id() -> String {
    format!("AKIA{}", chars(1, UPPER_BASE32, 16))
}

pub fn github_token() -> String {
    format!("ghp_{}", chars(2, ALPHANUMERIC, 36))
}

pub fn github_fine_grained_token() -> String {
    format!("github_pat_{}", chars(3, ALPHANUMERIC, 82))
}

pub fn gitlab_token() -> String {
    format!("glpat-{}", chars(4, ALPHANUMERIC, 20))
}

pub fn slack_bot_token() -> String {
    format!(
        "xoxb-{}-{}-{}",
        chars(5, DIGITS, 12),
        chars(6, DIGITS, 12),
        chars(7, ALPHANUMERIC, 24)
    )
}

pub fn anthropic_key() -> String {
    format!("sk-ant-api03-{}AA", chars(8, URL_SAFE, 93))
}

pub fn stripe_key() -> String {
    format!("sk_{}_{}", "live", chars(9, ALPHANUMERIC, 24))
}

pub fn jwt() -> String {
    format!(
        "eyJ{}.eyJ{}.{}",
        chars(10, ALPHANUMERIC, 30),
        chars(11, ALPHANUMERIC, 40),
        chars(12, URL_SAFE, 43)
    )
}

pub fn private_key_block() -> String {
    let label = ["RSA", "PRIVATE", "KEY"].join(" ");
    let body: Vec<String> = (20..24).map(|seed| chars(seed, BASE64, 64)).collect();
    format!(
        "-----BEGIN {label}-----\n{}\n-----END {label}-----",
        body.join("\n")
    )
}

pub fn password() -> String {
    chars(30, ALPHANUMERIC, 24)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_sample_comes_back_each_time() {
        assert_eq!(github_token(), github_token());
    }

    #[test]
    fn samples_have_the_right_shape() {
        assert_eq!(aws_access_key_id().len(), 20);
        assert_eq!(github_token().len(), 40);
        assert!(private_key_block().ends_with("KEY-----"));
        assert_eq!(jwt().split('.').count(), 3);
    }
}
