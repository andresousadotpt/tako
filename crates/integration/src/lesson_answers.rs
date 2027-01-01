use tako_protocol::blank::{BlankReply, BlankState, TaskBlankParams};
use tako_protocol::client::{CallError, Client};
use tako_protocol::explain::{ExplainReply, ExplainState, TaskExplainParams};
use tako_protocol::learning_session::{
    LearningSession, Pretest, PretestReply, TaskDueParams, TaskPretestParams,
};
use tako_protocol::retro::{Retro, RetroReply, TaskRetroParams};
use tako_protocol::task::Task;
use tako_protocol::trace::{TaskTraceParams, TraceNow, TraceReply};
use tako_protocol::types::Empty;

const SECONDS: u32 = 20;

enum Answer {
    Pretest(PretestReply),
    Trace { hop: usize, reply: TraceReply },
    Part(BlankReply),
    Idea(ExplainReply),
    SkipTheRest,
    SkipTheLastLine,
}

pub fn answer_the_lesson(app: &Client, task: &Task, your_words: &str) -> Option<String> {
    let answer = next_answer(task, your_words)?;
    let said = what_you_see(task);
    send(app, task, answer).ok()?;
    Some(said)
}

fn next_answer(task: &Task, your_words: &str) -> Option<Answer> {
    let learning = task.learning.as_ref()?;
    let of_the_pretest = task.pretest().and_then(|pretest| match pretest {
        Pretest::Coming => None,
        Pretest::Asks { question, .. } => Some(PretestReply::DontKnow {
            question: *question,
        }),
        Pretest::Shows { .. } | Pretest::NotReady => Some(PretestReply::GoOn),
    });
    if let Some(reply) = of_the_pretest {
        return Some(Answer::Pretest(reply));
    }
    if let Some(answer) = next_hop(learning) {
        return Some(answer);
    }
    if task.retro == Some(Retro::Open) {
        return Some(Answer::SkipTheLastLine);
    }
    if learning.due.is_some() {
        return Some(Answer::SkipTheRest);
    }
    if let Some(explain) = &task.explain {
        return match &explain.state {
            ExplainState::Open => Some(Answer::Idea(ExplainReply::Check {
                text: your_words.to_string(),
            })),
            ExplainState::OneGap { .. } | ExplainState::NotChecked { .. } => {
                Some(Answer::Idea(ExplainReply::Skip))
            }
            _ => None,
        };
    }
    if learning.has_no_part_for_you {
        return Some(Answer::Part(BlankReply::GoOn));
    }
    match &task.blank.as_ref()?.state {
        BlankState::Open => Some(Answer::Part(BlankReply::HandBack)),
        BlankState::HandedBack | BlankState::NotChecked => Some(Answer::Part(BlankReply::GoOn)),
        BlankState::New | BlankState::Refused | BlankState::Done { .. } => None,
    }
}

fn next_hop(learning: &LearningSession) -> Option<Answer> {
    let hop = learning.trace.as_ref().map_or(0, |own| own.hops.len());
    let now = learning.trace.as_ref().map(|own| &own.now);
    let reply = match now {
        Some(TraceNow::Asks { .. }) => TraceReply::ShowMe,
        Some(TraceNow::Ended) => TraceReply::GoOn,
        None if learning.has_no_path => TraceReply::GoOn,
        Some(TraceNow::Over) | None => return None,
    };
    Some(Answer::Trace { hop, reply })
}

fn send(app: &Client, task: &Task, answer: Answer) -> Result<Empty, CallError> {
    let (session, task) = (task.session.clone(), task.task.clone());
    match answer {
        Answer::Pretest(reply) => app.answer_pretest(&TaskPretestParams {
            session,
            task,
            reply,
            seconds: SECONDS,
        }),
        Answer::Trace { hop, reply } => app
            .answer_trace(&TaskTraceParams {
                session,
                task,
                hop,
                reply,
                seconds: SECONDS,
            })
            .map(|_| Empty {}),
        Answer::Part(reply) => app.answer_blank(&TaskBlankParams {
            session,
            task,
            reply,
        }),
        Answer::Idea(reply) => app.explain_back(&TaskExplainParams {
            session,
            task,
            reply,
            seconds: SECONDS,
        }),
        Answer::SkipTheRest => app.end_due_items(&TaskDueParams { session, task }),
        Answer::SkipTheLastLine => app.answer_retro(&TaskRetroParams {
            session,
            task,
            reply: RetroReply::Skip,
        }),
    }
}

fn what_you_see(task: &Task) -> String {
    let form = task.learning.as_ref().and_then(|own| own.form);
    format!(
        "pretest: {:?}\ntrace: {:?}\nform: {form:?}\nyour part: {:?}\nexplain back: {:?}\nretro: {:?}",
        task.pretest(),
        task.trace(),
        task.blank,
        task.explain,
        task.retro,
    )
}
