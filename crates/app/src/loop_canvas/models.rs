use std::path::Path;

use tako_protocol::agent::{Agent, model_name, shown_name};
use tako_protocol::arm_file::{ArmFields, ArmFileContent, ArmFileList};
use tako_protocol::definition::DefinitionPlace;
use tako_protocol::loop_file::{LoopFields, LoopStage};
use tako_protocol::model::{ModelSetting, ModelSource};
use tako_terminal::visible;

use crate::arms_page::nearest::{Definition, nearest};
use crate::labels::task::capitalized;

pub struct KnownArm<'a> {
    pub name: &'a str,
    pub fields: &'a ArmFields,
}

pub fn known_arms<'a>(arms: &'a ArmFileList, folder: Option<&Path>) -> Vec<KnownArm<'a>> {
    let files = nearest(&arms.files, folder).into_iter();
    files
        .filter_map(|file| match &file.content {
            ArmFileContent::Arm(fields) => Some(KnownArm {
                name: file.name(),
                fields,
            }),
            ArmFileContent::Error(_) => None,
        })
        .collect()
}

pub fn name_of(arm: &str, known: &[KnownArm]) -> String {
    let own = known.iter().find(|own| own.name == arm);
    match own.and_then(|own| own.fields.shown_name.as_deref()) {
        Some(shown) => visible(shown),
        None => capitalized(&visible(arm)),
    }
}

pub fn model_of<'a>(
    own: Option<&'a ModelSetting>,
    stage: Option<&'a LoopStage>,
    fields: &'a LoopFields,
) -> Option<(&'a ModelSetting, ModelSource)> {
    let of_the_stage = || Some((stage?.model.as_ref()?, ModelSource::LoopStage));
    let of_the_loop = || Some((fields.model.as_ref()?, ModelSource::Loop));
    own.map(|model| (model, ModelSource::Arm))
        .or_else(of_the_stage)
        .or_else(of_the_loop)
}

pub fn short_model(model: Option<&ModelSetting>, agents: &[Agent]) -> String {
    let Some(model) = model else {
        return super::labels::AGENTS_DEFAULT.to_string();
    };
    let agent = model.agent.as_deref();
    let name = model
        .name
        .as_deref()
        .map(|id| without_its_version(model_name(agents, agent.unwrap_or_default(), id)))
        .or_else(|| Some(shown_name(agents, agent?).to_string()));
    let parts = [name, model.effort.clone()];
    let parts: Vec<String> = parts
        .into_iter()
        .flatten()
        .map(|part| visible(&part))
        .collect();
    parts.join(" · ")
}

fn without_its_version(name: &str) -> String {
    let is_a_version = |word: &&str| word.starts_with(|first: char| first.is_ascii_digit());
    let words: Vec<&str> = name
        .split(' ')
        .take_while(|word| !is_a_version(word))
        .collect();
    match words.is_empty() {
        true => name.to_string(),
        false => words.join(" "),
    }
}

pub struct Swap {
    pub folder: std::path::PathBuf,
    pub arm: String,
    pub of: String,
}

pub fn swaps(arms: &ArmFileList, fields: &LoopFields) -> Option<Swap> {
    let is_in_the_loop = |arm: &str| {
        let mut stages = fields.stages();
        stages.any(|stage| stage.arms.iter().any(|own| own == arm))
    };
    arms.files.iter().find_map(|file| {
        let DefinitionPlace::Repo { folder, .. } = &file.place else {
            return None;
        };
        let ArmFileContent::Arm(own) = &file.content else {
            return None;
        };
        let of = own.replaces.clone().filter(|of| is_in_the_loop(of))?;
        Some(Swap {
            folder: folder.clone(),
            arm: file.name.clone(),
            of,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_node_shows_the_model_with_no_version() {
        assert_eq!(without_its_version("Sonnet 5.5"), "Sonnet");
        assert_eq!(without_its_version("gpt-5.2-codex"), "gpt-5.2-codex");
        assert_eq!(without_its_version("5.2"), "5.2");
        let setting = |agent: &str, name: Option<&str>, effort: Option<&str>| ModelSetting {
            agent: Some(agent.to_string()),
            name: name.map(str::to_string),
            effort: effort.map(str::to_string),
        };
        let codex = setting("codex", None, Some("high"));
        assert_eq!(short_model(Some(&codex), &[]), "codex · high");
        assert_eq!(short_model(None, &[]), "Agent's default");
    }
}
