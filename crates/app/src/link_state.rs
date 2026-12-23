#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkState {
    Connecting,
    Connected,
    Reconnecting,
    NotStarted,
    NeedsApproval,
    Stopped,
    WaitingForRestartAnswer,
    Restarting { arms: u32, bots: u32 },
    RestartPostponed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BannerAction {
    TryAgain,
    OpenLoginItems,
    StopAllAndRestart,
    RestartNow,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Banner {
    pub message: String,
    pub action: Option<BannerAction>,
}

impl BannerAction {
    pub fn label(self) -> &'static str {
        match self {
            BannerAction::TryAgain => "Try again",
            BannerAction::OpenLoginItems => "Open Login Items",
            BannerAction::StopAllAndRestart => "Stop all and restart",
            BannerAction::RestartNow => "Restart now",
        }
    }
}

impl LinkState {
    pub fn takod_cant_answer(self) -> bool {
        !matches!(
            self,
            LinkState::Connecting | LinkState::Connected | LinkState::Reconnecting
        )
    }

    pub fn banner(self) -> Option<Banner> {
        let (message, action) = match self {
            LinkState::Connecting | LinkState::Connected | LinkState::WaitingForRestartAnswer => {
                return None;
            }
            LinkState::Reconnecting => ("Reconnecting to takod".to_string(), None),
            LinkState::NotStarted => (
                "takod didn't start".to_string(),
                Some(BannerAction::TryAgain),
            ),
            LinkState::NeedsApproval => (
                "tako can't run in the background".to_string(),
                Some(BannerAction::OpenLoginItems),
            ),
            LinkState::Stopped => ("takod stopped".to_string(), Some(BannerAction::TryAgain)),
            LinkState::Restarting { arms, bots } => (
                restart_message(arms, bots),
                Some(BannerAction::StopAllAndRestart),
            ),
            LinkState::RestartPostponed => (
                "Restart takod to finish the update".to_string(),
                Some(BannerAction::RestartNow),
            ),
        };
        Some(Banner { message, action })
    }
}

pub fn restart_message(arms: u32, bots: u32) -> String {
    let running = match (arms, bots) {
        (0, 0) => return "Restarting takod".to_string(),
        (arms, 0) => counted(arms, "arm"),
        (0, bots) => counted(bots, "bot"),
        (arms, bots) => format!("{} and {}", counted(arms, "arm"), counted(bots, "bot")),
    };
    let verb = if arms + bots == 1 {
        "finishes"
    } else {
        "finish"
    };
    format!("Restarting takod when {running} {verb}")
}

pub fn arms_working(arms: u32) -> String {
    match arms {
        0 => "No arms working".to_string(),
        arms => format!("{} working", counted(arms, "arm")),
    }
}

fn counted(count: u32, noun: &str) -> String {
    if count == 1 {
        format!("1 {noun}")
    } else {
        format!("{count} {noun}s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_restart_message_counts_what_still_runs() {
        assert_eq!(restart_message(0, 0), "Restarting takod");
        assert_eq!(
            restart_message(1, 0),
            "Restarting takod when 1 arm finishes"
        );
        assert_eq!(restart_message(3, 0), "Restarting takod when 3 arms finish");
        assert_eq!(restart_message(0, 2), "Restarting takod when 2 bots finish");
        assert_eq!(
            restart_message(3, 1),
            "Restarting takod when 3 arms and 1 bot finish"
        );
    }

    #[test]
    fn arms_working_counts_arms() {
        assert_eq!(arms_working(0), "No arms working");
        assert_eq!(arms_working(1), "1 arm working");
        assert_eq!(arms_working(5), "5 arms working");
    }

    #[test]
    fn a_working_link_shows_no_banner() {
        assert_eq!(LinkState::Connected.banner(), None);
        assert_eq!(LinkState::Connecting.banner(), None);
    }

    #[test]
    fn each_problem_shows_its_banner_and_action() {
        let cases = [
            (LinkState::Reconnecting, "Reconnecting to takod", None),
            (
                LinkState::NotStarted,
                "takod didn't start",
                Some(BannerAction::TryAgain),
            ),
            (
                LinkState::NeedsApproval,
                "tako can't run in the background",
                Some(BannerAction::OpenLoginItems),
            ),
            (
                LinkState::Restarting { arms: 3, bots: 0 },
                "Restarting takod when 3 arms finish",
                Some(BannerAction::StopAllAndRestart),
            ),
            (
                LinkState::RestartPostponed,
                "Restart takod to finish the update",
                Some(BannerAction::RestartNow),
            ),
        ];
        for (state, message, action) in cases {
            let banner = state.banner().unwrap();
            assert_eq!(banner.message, message);
            assert_eq!(banner.action, action);
        }
    }
}
