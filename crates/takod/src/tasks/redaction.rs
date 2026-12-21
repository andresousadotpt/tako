use tako_protocol::task::{Compare, Found, Plan, Step, Task};
use tako_redact::redact;

pub fn redact_task(task: &mut Task, known_values: &[String]) {
    let hide = |text: &mut String| *text = redact(text, known_values);
    hide(&mut task.prompt);
    if let Some(Plan {
        found: Found { area, .. },
        steps,
        ..
    }) = &mut task.plan
    {
        area.iter_mut().for_each(hide);
        steps.iter_mut().for_each(|Step { text, .. }| hide(text));
    }
    for compare in &mut task.compares {
        texts_of(compare).for_each(hide);
    }
}

fn texts_of(compare: &mut Compare) -> impl Iterator<Item = &mut String> {
    let guess = compare.guess.iter_mut().map(|part| &mut part.text);
    let result = compare.result.iter_mut().map(|part| &mut part.text);
    let pins = compare
        .pins
        .iter_mut()
        .flat_map(|pin| [&mut pin.path, &mut pin.text]);
    [&mut compare.question, &mut compare.why]
        .into_iter()
        .chain(&mut compare.follow_up)
        .chain(guess)
        .chain(result)
        .chain(pins)
}

#[cfg(test)]
mod tests {
    use tako_redact::REDACTED;
    use tako_testkit::{SAMPLE_TASKS, sample, sample_task};

    use super::*;

    #[test]
    fn every_text_loses_its_secrets() {
        let token = sample::github_token();
        let value = sample::password();
        let mut task = sample_task("compare-open");
        let secret = format!("use {token} or {value}");
        let plan = task.plan.as_mut().unwrap();
        plan.found.area = Some(secret.clone());
        plan.steps[0].text = secret.clone();
        task.prompt = secret.clone();
        let compare = &mut task.compares[0];
        texts_of(compare).for_each(|text| *text = secret.clone());
        redact_task(&mut task, std::slice::from_ref(&value));
        let shown = serde_json::to_string(&task).unwrap();
        assert!(!shown.contains(&token), "{shown}");
        assert!(!shown.contains(&value), "{shown}");
        assert_eq!(
            task.plan.unwrap().steps[0].text,
            format!("use {REDACTED} or {REDACTED}")
        );
    }

    #[test]
    fn names_and_ids_stay() {
        let mut task = sample_task("compare-open");
        let before = task.clone();
        redact_task(&mut task, &["Writer".to_string(), "s3".to_string()]);
        assert_eq!(task.compares[0].by, before.compares[0].by);
        assert_eq!(task.compares[0].step, before.compares[0].step);
    }

    #[test]
    fn a_task_with_no_secret_stays_the_same() {
        for name in SAMPLE_TASKS {
            let mut task = sample_task(name);
            redact_task(&mut task, &[]);
            assert_eq!(task, sample_task(name));
        }
    }
}
