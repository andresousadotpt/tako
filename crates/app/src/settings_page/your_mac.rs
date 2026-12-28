use std::sync::Arc;
use std::time::Duration;

use gpui::{AppContext, AsyncApp, Context, Task, WeakEntity};
use tako_protocol::storage::FileVaultState;

use crate::link_state::LinkState;
use crate::settings_page::SettingsPage;
use crate::tako_home::{
    self,
    sizes::{self, Sizes, StillWanted},
};

const BETWEEN_LOOKS: Duration = Duration::from_secs(1);

#[derive(Default)]
pub struct YourMac {
    pub sizes: Option<Sizes>,
    pub filevault: Option<FileVaultState>,
    pub rebuild_error: Option<String>,
    counting: Option<(Arc<StillWanted>, Task<()>)>,
    checking: Option<Task<()>>,
    rebuilding: Option<Task<()>>,
    is_looked_at: bool,
    has_asked_takod: bool,
}

impl YourMac {
    pub fn is_rebuilding(&self) -> bool {
        self.rebuilding.is_some()
    }
}

impl SettingsPage {
    pub(super) fn look_at_your_mac(&mut self, cx: &mut Context<SettingsPage>) {
        if !self.your_mac.is_looked_at {
            self.your_mac.is_looked_at = true;
            self.count_the_sizes(cx);
            self.ask_takod_about_your_mac(cx);
        }
    }

    pub(super) fn forget_your_mac(&mut self) {
        self.your_mac = YourMac::default();
    }

    pub(super) fn is_linked(&self, cx: &Context<SettingsPage>) -> bool {
        self.connection.read(cx).state() == LinkState::Connected
    }

    pub(super) fn ask_takod_about_your_mac(&mut self, cx: &mut Context<SettingsPage>) {
        if !self.is_linked(cx) {
            self.your_mac.has_asked_takod = false;
            return;
        }
        if self.your_mac.has_asked_takod || !self.your_mac.is_looked_at {
            return;
        }
        self.your_mac.has_asked_takod = true;
        self.check_filevault(cx);
        self.follow_a_rebuild(cx);
        self.reset.update(cx, |reset, cx| reset.look(cx));
        self.connection
            .update(cx, |connection, cx| connection.list_agents(cx))
            .detach();
    }

    pub(super) fn came_back_to_tako(&mut self, cx: &mut Context<SettingsPage>) {
        if self.your_mac.filevault == Some(FileVaultState::Off) {
            self.check_filevault(cx);
        }
    }

    fn count_the_sizes(&mut self, cx: &mut Context<SettingsPage>) {
        let Some(home) = tako_home::folder(cx).map(ToOwned::to_owned) else {
            return;
        };
        let wanted = Arc::new(StillWanted);
        let still_wanted = Arc::downgrade(&wanted);
        let counted = cx.background_spawn(async move { sizes::count(&home, &still_wanted) });
        let counting = cx.spawn(async move |page, cx| {
            let sizes = counted.await;
            page.update(cx, |page, cx| {
                page.your_mac.sizes = sizes;
                cx.notify();
            })
            .ok();
        });
        self.your_mac.counting = Some((wanted, counting));
    }

    fn check_filevault(&mut self, cx: &mut Context<SettingsPage>) {
        let checked = self
            .connection
            .update(cx, |connection, cx| connection.check_filevault(cx));
        self.your_mac.checking = Some(cx.spawn(async move |page, cx| {
            let state = checked.await.ok().map(|checked| checked.state);
            page.update(cx, |page, cx| {
                page.your_mac.filevault = state;
                cx.notify();
            })
            .ok();
        }));
    }

    pub fn rebuild_the_indexes(&mut self, cx: &mut Context<SettingsPage>) {
        let started = self
            .connection
            .update(cx, |connection, cx| connection.rebuild_index(cx));
        self.your_mac.rebuild_error = None;
        self.your_mac.rebuilding = Some(cx.spawn(async move |page, cx| match started.await {
            Ok(_) => wait_for_the_rebuild(&page, cx).await,
            Err(error) => rebuild_ended(&page, Some(error.to_string()), cx),
        }));
        cx.notify();
    }

    fn follow_a_rebuild(&mut self, cx: &mut Context<SettingsPage>) {
        let looking = self
            .connection
            .update(cx, |connection, cx| connection.index_status(cx));
        cx.spawn(async move |page, cx| {
            if looking.await.is_ok_and(|status| status.rebuilding) {
                page.update(cx, |page, cx| {
                    page.your_mac.rebuilding =
                        Some(cx.spawn(async move |page, cx| wait_for_the_rebuild(&page, cx).await));
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }
}

async fn wait_for_the_rebuild(page: &WeakEntity<SettingsPage>, cx: &mut AsyncApp) {
    loop {
        let looking = page.update(cx, |page, cx| {
            page.connection
                .update(cx, |connection, cx| connection.index_status(cx))
        });
        let Ok(looking) = looking else {
            return;
        };
        if !looking.await.is_ok_and(|status| status.rebuilding) {
            return rebuild_ended(page, None, cx);
        }
        cx.background_executor().timer(BETWEEN_LOOKS).await;
    }
}

fn rebuild_ended(page: &WeakEntity<SettingsPage>, error: Option<String>, cx: &mut AsyncApp) {
    page.update(cx, |page, cx| {
        page.your_mac.rebuilding = None;
        page.your_mac.rebuild_error = error;
        cx.notify();
    })
    .ok();
}
