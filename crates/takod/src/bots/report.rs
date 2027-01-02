pub fn first_line(report: &str) -> Option<&str> {
    report
        .lines()
        .map(|line| line.trim_start_matches(['#', '-', '*', ' ']).trim_end())
        .find(|line| !line.is_empty())
}
