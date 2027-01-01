use crate::mcp::bot_tools::fits;

pub const LONGEST_DESCRIPTION: usize = 200;
pub const LONGEST_TEXT: usize = 4_000;

pub fn description(text: &str, known_values: &[String]) -> Result<String, String> {
    let text = fits("description", text, LONGEST_DESCRIPTION)?;
    if text.contains('\n') {
        return Err("Write the description on one line.".to_string());
    }
    Ok(tako_redact::redact(text, known_values))
}

pub fn text(text: &str, known_values: &[String]) -> Result<String, String> {
    fits("text", text, LONGEST_TEXT).map(|text| tako_redact::redact(text, known_values))
}
