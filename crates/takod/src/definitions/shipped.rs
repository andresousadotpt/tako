use std::path::Path;

use super::arm::{self, Arm};

const SHIPPED: [(&str, &str); 9] = [
    ("splitter.yaml", include_str!("../../arms/splitter.yaml")),
    ("reader.yaml", include_str!("../../arms/reader.yaml")),
    (
        "researcher.yaml",
        include_str!("../../arms/researcher.yaml"),
    ),
    ("writer.yaml", include_str!("../../arms/writer.yaml")),
    ("tester.yaml", include_str!("../../arms/tester.yaml")),
    ("reviewer.yaml", include_str!("../../arms/reviewer.yaml")),
    ("skeptic.yaml", include_str!("../../arms/skeptic.yaml")),
    ("coach.yaml", include_str!("../../arms/coach.yaml")),
    ("scribe.yaml", include_str!("../../arms/scribe.yaml")),
];

pub fn shipped_arms() -> Vec<Arm> {
    SHIPPED
        .iter()
        .filter_map(|(file, text)| {
            arm::parse(Path::new(file), text)
                .inspect_err(|error| tracing::error!(?error, "a shipped arm doesn't parse"))
                .ok()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use tako_protocol::arm_file::ArmTool::{self, Edit, Fetch, Mcp, Read, Run};

    use super::*;

    #[test]
    fn every_shipped_arm_has_the_tools_of_tdd_0019() {
        let tools: Vec<(String, Vec<ArmTool>)> = shipped_arms()
            .into_iter()
            .map(|arm| (arm.name, arm.tools.into_iter().collect()))
            .collect();
        let expected: [(&str, &[ArmTool]); 9] = [
            ("splitter", &[Read]),
            ("reader", &[Read]),
            ("researcher", &[Read, Fetch]),
            ("writer", &[Read, Edit, Run, Fetch, Mcp]),
            ("tester", &[Read, Edit, Run]),
            ("reviewer", &[Read]),
            ("skeptic", &[Read, Run]),
            ("coach", &[Read]),
            ("scribe", &[Read]),
        ];
        assert_eq!(
            tools,
            expected.map(|(name, tools)| (name.to_string(), tools.to_vec()))
        );
    }

    #[test]
    fn only_the_splitter_writes_the_plan() {
        let planners: Vec<String> = shipped_arms()
            .into_iter()
            .filter(|arm| arm.output.is_some())
            .map(|arm| arm.name)
            .collect();
        assert_eq!(planners, ["splitter"]);
    }
}
