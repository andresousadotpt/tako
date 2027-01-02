use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use tako_platform::account::Account;
use tako_platform::awake::{Awake, SystemAwake};
use tako_platform::power::{PowerMode, SystemPowerMode};
use tako_platform::secrets::{NoStore, SecretStore};
use tako_platform::system_protection::{SystemIntegrityProtection, SystemProtection};

use crate::agents::env::AgentEnvSetup;
use crate::agents::installer::{Installer, NpmInstaller};
use crate::agents::shipped::{SHIPPED, ShippedProfile};
use crate::app_check::{AppRule, Program};
use crate::arms::kept_agent::Waits;
use crate::clock::{Clock, SystemClock};
use crate::definitions::loop_file::Loop;
use crate::definitions::shipped_loops;
use crate::filevault::{DiskEncryption, FdeSetup};
use crate::ghost_prediction;
use crate::language_servers::Limits;
use crate::mcp::context::KEY_LINE;
use crate::mcp::relay;
use crate::meaning::{MODEL_PROGRAM, ModelSource};
use crate::notifications::{NotifierApp, NotifierTimes, OpenNotifier};
use crate::peer;
use tako_platform::sandbox::{self, Sandbox};
use tako_protocol::practice::WORDS_TIMEOUT;

pub const HELLO_TIMEOUT: Duration = Duration::from_secs(5);
pub const POLL_PULL_REQUESTS_EVERY: Duration = Duration::from_secs(60);
pub const LOOK_AT_THE_CLOCK_EVERY: Duration = Duration::from_secs(30);
pub const GIT: &str = "/usr/bin/git";
pub const GH: &str = "gh";
pub const GLAB: &str = "glab";
pub const CACHE_IN_HOME: &str = "cache";
const LONGEST_TEST: Duration = Duration::from_secs(60);
const KEEPS_THE_HELPER: Duration = Duration::from_secs(2 * 60);
pub const ARM_TEMP: [&str; 2] = ["tako", "arms"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadsTheWorktree {
    WhileTheAgentStarts,
    BeforeThePrompt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BotTimes {
    pub at_work: Duration,
    pub for_last_words: Duration,
}

impl Default for BotTimes {
    fn default() -> BotTimes {
        BotTimes {
            at_work: Duration::from_secs(2 * 60 * 60),
            for_last_words: Duration::from_secs(30),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct CoachTimes {
    pub for_a_question: Duration,
    pub for_a_verdict: Duration,
    pub for_a_sentence: Duration,
    pub for_a_pretest: Duration,
}

impl Default for CoachTimes {
    fn default() -> CoachTimes {
        CoachTimes {
            for_a_question: Duration::from_secs(20),
            for_a_verdict: Duration::from_secs(60),
            for_a_sentence: Duration::from_secs(20),
            for_a_pretest: Duration::from_secs(60),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Config {
    pub home: PathBuf,
    pub cache: PathBuf,
    pub user_id: u32,
    pub hello_timeout: Duration,
    pub secrets: Arc<dyn SecretStore>,
    pub git: PathBuf,
    pub gh: PathBuf,
    pub glab: PathBuf,
    pub arm_temp: PathBuf,
    pub disk_encryption: Arc<dyn DiskEncryption>,
    pub agent_env: AgentEnvSetup,
    pub installer: Arc<dyn Installer>,
    pub shipped_agents: Vec<ShippedProfile>,
    pub auto_picks_from: Vec<Loop>,
    pub tako_cli: PathBuf,
    pub key_line: &'static str,
    pub model_program: PathBuf,
    pub model_source: ModelSource,
    pub power: Arc<dyn PowerMode>,
    pub awake: Arc<dyn Awake>,
    pub app_rule: AppRule,
    pub notifier_rule: AppRule,
    pub notifier: Arc<dyn OpenNotifier>,
    pub notifier_times: NotifierTimes,
    pub system_protection: Arc<dyn SystemProtection>,
    pub account: Option<Account>,
    pub language_servers: Limits,
    pub ghost_predictions: ghost_prediction::Limits,
    pub sandbox: Arc<dyn Sandbox>,
    pub poll_pull_requests_every: Duration,
    pub reads_the_worktree: ReadsTheWorktree,
    pub coach: CoachTimes,
    pub bots: BotTimes,
    pub practice_words: Waits,
    pub practice_test: Duration,
    pub clock: Arc<dyn Clock>,
    pub look_at_the_clock_every: Duration,
}

impl Config {
    pub fn new(home: PathBuf) -> Config {
        Config {
            cache: home.join(CACHE_IN_HOME),
            home,
            user_id: peer::own_user_id(),
            hello_timeout: HELLO_TIMEOUT,
            secrets: Arc::new(NoStore),
            git: PathBuf::from(GIT),
            gh: PathBuf::from(GH),
            glab: PathBuf::from(GLAB),
            arm_temp: ARM_TEMP
                .iter()
                .fold(std::env::temp_dir(), |folder, part| folder.join(part)),
            disk_encryption: Arc::new(FdeSetup),
            agent_env: AgentEnvSetup::default(),
            installer: Arc::new(NpmInstaller),
            shipped_agents: SHIPPED.to_vec(),
            auto_picks_from: shipped_loops(),
            tako_cli: next_to_takod(relay::TAKO_CLI),
            key_line: KEY_LINE,
            model_program: next_to_takod(MODEL_PROGRAM),
            model_source: ModelSource::release(),
            power: Arc::new(SystemPowerMode),
            awake: Arc::new(SystemAwake),
            app_rule: AppRule::of_this_build(Program::App),
            notifier_rule: AppRule::of_this_build(Program::Notifier),
            notifier: Arc::new(NotifierApp::next_to_takod()),
            notifier_times: NotifierTimes::default(),
            system_protection: Arc::new(SystemIntegrityProtection),
            account: None,
            language_servers: Limits::default(),
            ghost_predictions: ghost_prediction::Limits::default(),
            sandbox: sandbox::of_this_system(),
            poll_pull_requests_every: POLL_PULL_REQUESTS_EVERY,
            reads_the_worktree: ReadsTheWorktree::WhileTheAgentStarts,
            coach: CoachTimes::default(),
            bots: BotTimes::default(),
            practice_words: Waits {
                answer: WORDS_TIMEOUT,
                unused: KEEPS_THE_HELPER,
            },
            practice_test: LONGEST_TEST,
            clock: Arc::new(SystemClock),
            look_at_the_clock_every: LOOK_AT_THE_CLOCK_EVERY,
        }
    }

    pub fn with_cache(mut self, cache: PathBuf) -> Config {
        self.cache = cache;
        self
    }

    pub fn with_secrets(mut self, secrets: Arc<dyn SecretStore>) -> Config {
        self.secrets = secrets;
        self
    }
}

impl Config {
    pub fn user_home(&self) -> Option<PathBuf> {
        self.agent_env.user_home.clone().or_else(std::env::home_dir)
    }
}

fn next_to_takod(program: &str) -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|takod| takod.parent().map(|folder| folder.join(program)))
        .unwrap_or_else(|| PathBuf::from(program))
}
