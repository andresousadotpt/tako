use gpui::{Context, Task};
use tako_protocol::CallError;
use tako_protocol::business_knowledge::{
    KeepRuleParams, KeepRuleResult, RuleInAPromptParams, RuleInAPromptResult,
};
use tako_protocol::learner::{
    Area, LearnerAreaResult, LearnerClearParams, LearnerClearResult, LearnerDebtResult,
    LearnerGraphParams, LearnerGraphResult, LearnerKnowParams, LearnerMapParams, LearnerMapResult,
    LearnerReadParams, LearnerReminderResult, LearnerReplayResult, LearnerReposResult,
    LearnerStateResult, LearnerWroteParams,
};
use tako_protocol::progress::ProgressMonthResult;
use tako_protocol::types::{Empty, SessionId};

use super::Connection;

impl Connection {
    pub fn you_read(&self, file: LearnerReadParams, cx: &mut Context<Connection>) {
        self.call(cx, move |takod| takod.learner_read(&file))
            .detach();
    }

    pub fn you_wrote(&self, file: LearnerWroteParams, cx: &mut Context<Connection>) {
        self.call(cx, move |takod| takod.learner_wrote(&file))
            .detach();
    }

    pub fn learner_state(
        &self,
        cx: &mut Context<Connection>,
    ) -> Task<Result<LearnerStateResult, CallError>> {
        self.call(cx, |takod| takod.learner_state())
    }

    pub fn learner_area(
        &self,
        area: Area,
        cx: &mut Context<Connection>,
    ) -> Task<Result<LearnerAreaResult, CallError>> {
        self.call(cx, move |takod| takod.learner_area(&area))
    }

    pub fn learner_know(
        &self,
        params: LearnerKnowParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<Empty, CallError>> {
        self.call(cx, move |takod| takod.learner_know(&params))
    }

    pub fn learner_map(
        &self,
        params: LearnerMapParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<LearnerMapResult, CallError>> {
        self.call(cx, move |takod| takod.learner_map(&params))
    }

    pub fn learner_repos(
        &self,
        cx: &mut Context<Connection>,
    ) -> Task<Result<LearnerReposResult, CallError>> {
        self.call(cx, |takod| takod.learner_repos())
    }

    pub fn learner_graph(
        &self,
        params: LearnerGraphParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<LearnerGraphResult, CallError>> {
        self.call(cx, move |takod| takod.learner_graph(&params))
    }

    pub fn learner_replay(
        &self,
        cx: &mut Context<Connection>,
    ) -> Task<Result<LearnerReplayResult, CallError>> {
        self.call(cx, |takod| takod.learner_replay())
    }

    pub fn progress_month(
        &self,
        cx: &mut Context<Connection>,
    ) -> Task<Result<ProgressMonthResult, CallError>> {
        self.call(cx, |takod| takod.progress_month())
    }

    pub fn clear_a_skip(
        &self,
        params: LearnerClearParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<LearnerClearResult, CallError>> {
        self.call(cx, move |takod| takod.learner_clear(&params))
    }

    pub fn learner_debt(
        &self,
        cx: &mut Context<Connection>,
    ) -> Task<Result<LearnerDebtResult, CallError>> {
        self.call(cx, |takod| takod.learner_debt())
    }

    pub fn debt_reminder(
        &self,
        session: SessionId,
        cx: &mut Context<Connection>,
    ) -> Task<Result<LearnerReminderResult, CallError>> {
        self.call(cx, move |takod| takod.learner_reminder(&session))
    }

    pub fn you_were_reminded(&self, session: SessionId, cx: &mut Context<Connection>) {
        self.call(cx, move |takod| takod.learner_reminded(&session))
            .detach();
    }

    pub fn reset_the_learner(
        &self,
        cx: &mut Context<Connection>,
    ) -> Task<Result<Empty, CallError>> {
        self.call(cx, |takod| takod.learner_reset())
    }

    pub fn find_a_rule(
        &self,
        params: RuleInAPromptParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<RuleInAPromptResult, CallError>> {
        self.call(cx, move |takod| takod.rule_in_a_prompt(&params))
    }

    pub fn keep_rule(
        &self,
        params: KeepRuleParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<KeepRuleResult, CallError>> {
        self.call(cx, move |takod| takod.keep_rule(&params))
    }

    pub fn take_back_rule(
        &self,
        params: KeepRuleParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<Empty, CallError>> {
        self.call(cx, move |takod| takod.take_back_rule(&params))
    }
}
