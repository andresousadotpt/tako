use gpui::{Context, Task};
use tako_protocol::CallError;
use tako_protocol::schedule::{
    CronRead, ReadCronParams, ScheduleAddParams, ScheduleAdded, ScheduleId, ScheduleList,
    ScheduleLog, ScheduleParams, ScheduleRunParams, ScheduleRuns, ScheduleSetOnParams,
    ScheduleStarted,
};
use tako_protocol::types::Empty;

use super::Connection;

type Answer<T> = Task<Result<T, CallError>>;

impl Connection {
    pub fn list_schedules(&self, cx: &mut Context<Connection>) -> Answer<ScheduleList> {
        self.call(cx, |takod| takod.list_schedules())
    }

    pub fn list_schedule_runs(
        &self,
        schedule: ScheduleId,
        cx: &mut Context<Connection>,
    ) -> Answer<ScheduleRuns> {
        self.call(cx, move |takod| {
            takod.list_schedule_runs(&ScheduleParams { schedule })
        })
    }

    pub fn read_schedule_log(
        &self,
        run: ScheduleRunParams,
        cx: &mut Context<Connection>,
    ) -> Answer<ScheduleLog> {
        self.call(cx, move |takod| takod.read_schedule_log(&run))
    }

    pub fn saw_schedule_run(
        &self,
        run: ScheduleRunParams,
        cx: &mut Context<Connection>,
    ) -> Answer<Empty> {
        self.call(cx, move |takod| takod.saw_schedule_run(&run))
    }

    pub fn run_schedule_now(
        &self,
        schedule: ScheduleId,
        cx: &mut Context<Connection>,
    ) -> Answer<ScheduleStarted> {
        self.call(cx, move |takod| {
            takod.run_schedule_now(&ScheduleParams { schedule })
        })
    }

    pub fn stop_schedule(
        &self,
        schedule: ScheduleId,
        cx: &mut Context<Connection>,
    ) -> Answer<Empty> {
        self.call(cx, move |takod| {
            takod.stop_schedule(&ScheduleParams { schedule })
        })
    }

    pub fn set_schedule_on(
        &self,
        params: ScheduleSetOnParams,
        cx: &mut Context<Connection>,
    ) -> Answer<Empty> {
        self.call(cx, move |takod| takod.set_schedule_on(&params))
    }

    pub fn read_cron(&self, cron: String, cx: &mut Context<Connection>) -> Answer<CronRead> {
        self.call(cx, move |takod| takod.read_cron(&ReadCronParams { cron }))
    }

    pub fn add_schedule(
        &self,
        params: ScheduleAddParams,
        cx: &mut Context<Connection>,
    ) -> Answer<ScheduleAdded> {
        self.call(cx, move |takod| takod.add_schedule(&params))
    }

    pub fn delete_schedule(
        &self,
        schedule: ScheduleId,
        cx: &mut Context<Connection>,
    ) -> Answer<Empty> {
        self.call(cx, move |takod| {
            takod.delete_schedule(&ScheduleParams { schedule })
        })
    }
}
