use std::path::Path;

use tako_protocol::definition::DefinitionKind;
use tako_protocol::storage::FileError;

use super::arm::{self, Arm};
use super::loop_file::{self, Loop};
use super::name;

pub const ARM_FILES: [(&str, &str); 9] = [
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

pub const LOOP_FILES: [(&str, &str); 8] = [
    ("feature.yaml", include_str!("../../loops/feature.yaml")),
    ("debug.yaml", include_str!("../../loops/debug.yaml")),
    ("socratic.yaml", include_str!("../../loops/socratic.yaml")),
    ("refactor.yaml", include_str!("../../loops/refactor.yaml")),
    ("urgent.yaml", include_str!("../../loops/urgent.yaml")),
    ("research.yaml", include_str!("../../loops/research.yaml")),
    ("explore.yaml", include_str!("../../loops/explore.yaml")),
    ("learning.yaml", include_str!("../../loops/learning.yaml")),
];

pub fn shipped_arms() -> Vec<Arm> {
    parse_all(&ARM_FILES, arm::parse)
}

pub fn shipped_loops() -> Vec<Loop> {
    parse_all(&LOOP_FILES, loop_file::parse)
}

pub fn shipped_file(kind: DefinitionKind, name: &str) -> Option<(&'static str, &'static str)> {
    let files: &[(&str, &str)] = match kind {
        DefinitionKind::Arm => &ARM_FILES,
        DefinitionKind::Loop => &LOOP_FILES,
    };
    files
        .iter()
        .find(|(file, _)| name::of_file(Path::new(file)) == name)
        .copied()
}

fn parse_all<T>(files: &[(&str, &str)], parse: fn(&Path, &str) -> Result<T, FileError>) -> Vec<T> {
    files
        .iter()
        .filter_map(|(file, text)| {
            parse(Path::new(file), text)
                .inspect_err(|error| tracing::error!(?error, "a shipped file doesn't parse"))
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

    #[test]
    fn every_shipped_loop_names_arms_that_are_there() {
        let arms: Vec<String> = shipped_arms().into_iter().map(|arm| arm.name).collect();
        let loops = shipped_loops();
        assert_eq!(loops.len(), LOOP_FILES.len());
        for shipped in &loops {
            for arm in shipped.fields.stages().flat_map(|stage| &stage.arms) {
                assert!(arms.contains(arm), "{}: {arm}", shipped.name);
            }
        }
    }

    #[test]
    fn each_shipped_loop_has_its_own_intent_and_only_you_pick_socratic() {
        for shipped in shipped_loops() {
            let intent = serde_json::to_value(shipped.fields.intent).unwrap();
            if shipped.name == "socratic" {
                assert!(intent.is_null());
            } else {
                assert_eq!(intent, shipped.name.as_str());
            }
        }
    }
}
