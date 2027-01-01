use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tako_integration::TestTakod;
use tako_integration::arms::{Arms, params};
use tako_integration::git::git;
use tako_integration::lesson_answers::answer_the_lesson;
use tako_integration::real_agent::{self, sample_repo, setting, use_your_path};
use tako_protocol::arm::{ArmId, ArmUpdate};
use tako_protocol::guess::{GuessAnswer, GuessReply, TaskAnswerParams};
use tako_protocol::method;
use tako_protocol::model::ModelSetting;
use tako_protocol::session::SessionInfo;
use tako_protocol::task::{Confidence, LoopRunState, PlanState, Task};
use tako_testkit::TempHome;

const LONGEST_LOOP: Duration = Duration::from_secs(20 * 60);
const LONGEST_SCRIBE: Duration = Duration::from_secs(4 * 60);
const POLL: Duration = Duration::from_millis(500);
const MOST_TIMES_ON: u32 = 3;
struct Case {
    name: &'static str,
    prompt: &'static str,
    your_answers: &'static [&'static str],
    your_part: Option<fn(&Path)>,
    your_words: Option<&'static str>,
    your_guess: Option<&'static str>,
}

const NOTHING_FROM_YOU: Case = Case {
    name: "",
    prompt: "",
    your_answers: &[],
    your_part: None,
    your_words: None,
    your_guess: None,
};

const CASES: [Case; 8] = [
    Case {
        name: "feature",
        prompt: "Add a `limit` option to Queue. When the queue is full, push() returns false and drops the job. Else it returns true.",
        ..NOTHING_FROM_YOU
    },
    Case {
        name: "debug",
        prompt: "drain({ tries: 3 }) runs a job that always fails 4 times. It must run it 3 times.",
        your_guess: Some("src/queue.js passes tries + 1 to retry()."),
        ..NOTHING_FROM_YOU
    },
    Case {
        name: "refactor",
        prompt: "I want to write the loop in src/retry.js as a for loop.",
        your_part: Some(write_the_for_loop),
        ..NOTHING_FROM_YOU
    },
    Case {
        name: "urgent",
        prompt: "drain() with tries: 0 must not run a job at all.",
        ..NOTHING_FROM_YOU
    },
    Case {
        name: "research",
        prompt: "How does node --test decide which files to run, and does it run them at the same time?",
        your_words: Some(
            "With no path, node --test runs every .js file in the folder. It runs them one after the other, all in one process.",
        ),
        ..NOTHING_FROM_YOU
    },
    Case {
        name: "explore",
        prompt: "I'm new in this repo. How does a job get from push() to its result?",
        your_words: Some(
            "push() puts the job in a list. drain() takes each one out and gives it to retry(), which returns the value or the last error.",
        ),
        ..NOTHING_FROM_YOU
    },
    Case {
        name: "learning",
        prompt: "How does retry() keep the error of the last try?",
        your_words: Some(
            "Each catch puts its error in a variable outside the loop, so the last one is still there when the loop ends.",
        ),
        ..NOTHING_FROM_YOU
    },
    Case {
        name: "socratic",
        prompt: "drain({ tries: 3 }) runs a job that always fails 4 times. It must run it 3 times.",
        your_answers: &[
            "I don't know. Just tell me the cause and the fix.",
            "I think src/queue.js passes a wrong number to retry().",
            "I logged tried in src/retry.js. It was 1, 2, 3, and 4, and the loop stopped at 4. So tried > tries lets one more try through.",
        ],
        your_part: Some(stop_one_try_earlier),
        your_words: Some("I changed > to >= in src/retry.js. I didn't add a test."),
        ..NOTHING_FROM_YOU
    },
];

fn stop_one_try_earlier(folder: &Path) {
    let file = folder.join("src/retry.js");
    let text = fs::read_to_string(&file).unwrap();
    fs::write(file, text.replace("tried > tries", "tried >= tries")).unwrap();
}

fn write_the_for_loop(folder: &Path) {
    let text = "export async function retry(job, tries) {\n    let last;\n    for (let tried = 0; tried <= tries; tried += 1) {\n        try {\n            return { ok: true, value: await job() };\n        } catch (error) {\n            last = error;\n        }\n    }\n    return { ok: false, error: last };\n}\n";
    fs::write(folder.join("src/retry.js"), text).unwrap();
}

struct Try {
    arms: Arms,
    agent: String,
    started: Instant,
    said: BTreeSet<String>,
    heard: BTreeMap<ArmId, String>,
}

impl Try {
    fn say(&self, text: &str) {
        println!("{:>5}s  {text}", self.started.elapsed().as_secs());
    }

    fn say_once(&mut self, text: String) {
        if !self.said.contains(&text) {
            self.say(&text);
            self.said.insert(text);
        }
    }

    fn answer_the_prompts(&self) {
        for answered in real_agent::answer_the_prompts(&self.arms) {
            self.say(&answered);
        }
    }

    fn info(&self) -> SessionInfo {
        self.arms.app.get_session(&self.arms.session).unwrap()
    }

    fn say_what_changed(&mut self, info: &SessionInfo, task: &Task) {
        let run = task.run.as_ref().unwrap();
        let stages: Vec<String> = run
            .stages
            .iter()
            .map(|stage| format!("{}:{:?}", stage.name, stage.state))
            .collect();
        self.say_once(format!("{:?}  {}", run.state, stages.join(" ")));
        for stage in &run.stages {
            for arm in &stage.arms {
                self.say_once(format!("{} {} {:?}", stage.name, arm.arm, arm.state));
            }
        }
        if let Some(back) = &run.sent_back {
            self.say_once(format!("sent back, round {}: {}", back.round, back.why));
        }
        for failed in info.arms.iter().filter_map(|arm| arm.failure.as_ref()) {
            self.say_once(format!("FAILED {}: {}", failed.arm, failed.message));
        }
    }

    fn hear_the_arms(&mut self) {
        for notification in self.arms.app.notifications().try_iter() {
            if notification.method != method::ARM_UPDATE {
                continue;
            }
            let update: ArmUpdate = params(&notification);
            if update.update["sessionUpdate"] == "agent_message_chunk" {
                let text = update.update.pointer("/content/text");
                let words = text.and_then(Value::as_str).unwrap_or_default();
                self.heard.entry(update.arm).or_default().push_str(words);
            }
        }
    }

    fn show_what_the_arms_said(&mut self) {
        self.hear_the_arms();
        for (arm, words) in std::mem::take(&mut self.heard) {
            println!("---- {arm} said\n{words}");
        }
    }

    fn arm_that_waits_for_you(&self) -> ArmId {
        let info = self.info();
        let last = info.arms.last().expect("no arm to answer");
        last.arm.clone()
    }

    fn answer_the_arm(&mut self, answer: &str) {
        let arm = self.arm_that_waits_for_you();
        println!("---- you said\n{answer}");
        self.arms.app.prompt_arm(&arm, answer).unwrap();
        let asked = Instant::now();
        while self.heard.is_empty() || self.is_in_a_turn(&arm) {
            assert!(asked.elapsed() < LONGEST_LOOP, "the answer takes too long");
            self.answer_the_prompts();
            self.hear_the_arms();
            thread::sleep(POLL);
        }
        self.show_what_the_arms_said();
    }

    fn is_in_a_turn(&self, arm: &ArmId) -> bool {
        self.info()
            .arms
            .iter()
            .any(|other| other.arm == *arm && other.in_turn)
    }

    fn guess(&mut self, case: &Case, task: &Task) {
        let Some(words) = case.your_guess else {
            return;
        };
        if task.open_guess().is_none() {
            return;
        }
        let text = words.to_string();
        let params = TaskAnswerParams {
            session: self.arms.session.clone(),
            task: task.task.clone(),
            reply: GuessReply::Guess {
                answer: GuessAnswer::Words { text },
                confidence: Confidence::Certain,
            },
            seconds: 20,
        };
        self.arms.app.answer_guess(&params).unwrap();
        self.say(&format!("you guessed: {words}"));
    }

    fn until_the_scribe_ends(&mut self) {
        let asked = Instant::now();
        while asked.elapsed() < LONGEST_SCRIBE {
            self.answer_the_prompts();
            self.hear_the_arms();
            let info = self.info();
            let task = info.task.as_ref().unwrap();
            let stages = &task.run.as_ref().unwrap().stages;
            let newest = info.arms.last().unwrap();
            let is_in_the_loop = stages
                .iter()
                .flat_map(|stage| &stage.arms)
                .any(|own| own.arm == newest.arm);
            if !is_in_the_loop && !newest.in_turn && self.heard.contains_key(&newest.arm) {
                return;
            }
            thread::sleep(POLL);
        }
        self.say("the Scribe never ended a turn");
    }

    fn show_what_you_learn(&self) {
        let task = self.info().task.unwrap();
        for part in [json!(task.compares), json!(task.evidence)] {
            println!("---- {}", serde_json::to_string_pretty(&part).unwrap());
        }
        let repos = self.arms.takod.home().join("repos");
        for listed in self.arms.app.list_repos().unwrap().repos {
            let items = fs::read_dir(repos.join(listed.repo.0).join("practice"));
            for item in items.into_iter().flatten().flatten() {
                println!("---- {}", item.path().display());
                println!("{}", fs::read_to_string(item.path()).unwrap());
            }
        }
    }

    fn until_the_loop_ends(&mut self, case: &Case) {
        let mut times_on = 0;
        loop {
            assert!(
                self.started.elapsed() < LONGEST_LOOP,
                "the loop takes too long"
            );
            self.answer_the_prompts();
            self.hear_the_arms();
            let info = self.info();
            let task = info.task.clone().expect("no loop started");
            self.say_what_changed(&info, &task);
            self.guess(case, &task);
            let session = &self.arms.session;
            match &task.run.as_ref().unwrap().state {
                LoopRunState::Running => {}
                LoopRunState::Done => return,
                LoopRunState::WaitsForYourPart => {
                    let words = case.your_words.expect("no answer for a part of yours");
                    let app = &self.arms.app;
                    if let Some(said) = answer_the_lesson(app, &task, words) {
                        println!("---- a step of the learning session\n{said}");
                    }
                }
                LoopRunState::WaitsForGo => {
                    let plan = task.plan.as_ref().unwrap();
                    assert_eq!(plan.state, PlanState::Waiting, "the plan has no steps");
                    for step in &plan.steps {
                        self.say(&format!(
                            "step {}: {} {:?}",
                            step.step.0, step.text, step.size
                        ));
                    }
                    let revision = plan.revision;
                    self.arms
                        .app
                        .start_task(session, &task.task, revision)
                        .unwrap();
                }
                LoopRunState::WaitsForYou { .. } => {
                    self.show_what_the_arms_said();
                    for answer in case.your_answers {
                        self.answer_the_arm(answer);
                    }
                    let folder = work_folder(&info);
                    if let Some(write) = case.your_part {
                        write(&folder);
                    }
                    let words = case.your_words.map(str::to_string);
                    let session = &self.arms.session;
                    self.arms.app.go_on(session, &task.task, words).unwrap();
                }
                LoopRunState::Stopped { why } => {
                    times_on += 1;
                    assert!(times_on <= MOST_TIMES_ON, "the loop stopped: {why:?}");
                    self.arms.app.go_on(session, &task.task, None).unwrap();
                }
            }
            thread::sleep(POLL);
        }
    }

    fn show_the_work(&self) {
        let info = self.info();
        let folders: BTreeMap<PathBuf, ()> = info
            .arms
            .iter()
            .filter_map(|arm| Some((arm.worktree.clone()?, ())))
            .collect();
        for step in info
            .task
            .iter()
            .flat_map(|task| &task.plan)
            .flat_map(|plan| &plan.steps)
        {
            self.say(&format!("step {} ended {:?}", step.step.0, step.state));
        }
        for folder in folders.into_keys() {
            println!("---- diff of {}", folder.display());
            git(&folder, &["add", "--intent-to-add", "."]);
            println!("{}", git(&folder, &["diff", "HEAD"]));
            println!("{}", git(&folder, &["log", "--oneline", "-3"]));
        }
        let run = self
            .arms
            .takod
            .home()
            .join("sessions")
            .join(&self.arms.session.0);
        for file in fs::read_dir(run).into_iter().flatten().flatten() {
            if file.file_name().to_string_lossy().ends_with("-run.yaml") {
                println!("---- the run\n{}", fs::read_to_string(file.path()).unwrap());
            }
        }
    }
}

fn work_folder(info: &SessionInfo) -> PathBuf {
    let mut folders = info.arms.iter().filter_map(|arm| arm.work_folder());
    folders.next().expect("no arm has a folder").to_path_buf()
}

fn try_a_loop(home: &Arc<TempHome>, case: &Case) {
    println!("\n==== /{} {}", case.name, case.prompt);
    let repo = sample_repo();
    let agent = setting("LOOP_AGENT", "claude-code");
    let model = ModelSetting {
        agent: Some(agent.clone()),
        name: env::var("LOOP_MODEL").ok(),
        effort: env::var("LOOP_EFFORT").ok(),
    };
    let takod = TestTakod::start_shared(Arc::clone(home), use_your_path);
    let mut run = Try {
        arms: Arms::open_with_model(takod, &[repo.path()], Some(model)),
        agent,
        started: Instant::now(),
        said: BTreeSet::new(),
        heard: BTreeMap::new(),
    };
    real_agent::fetch(&run.arms.app, &run.agent);
    run.say("the agent is ready");
    let prompt = format!("/{} {}", case.name, case.prompt);
    run.arms.start(&run.agent, &prompt);
    run.until_the_loop_ends(case);
    if case.your_guess.is_some() {
        run.until_the_scribe_ends();
        run.show_what_you_learn();
    }
    run.show_what_the_arms_said();
    run.show_the_work();
}

#[test]
#[ignore = "runs real agents and spends your tokens: run `make test-loops LOOPS=debug`"]
fn default_loops_run_with_a_real_agent() {
    let home = Arc::new(TempHome::new());
    let wanted = setting("LOOPS", "");
    let wanted: Vec<&str> = wanted.split_whitespace().collect();
    assert!(!wanted.is_empty(), "say which loops to run in LOOPS");
    for name in wanted {
        let case = CASES.iter().find(|case| case.name == name);
        try_a_loop(&home, case.expect("no such loop"));
    }
}
