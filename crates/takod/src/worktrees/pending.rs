use std::sync::{Mutex, MutexGuard, PoisonError};

use tokio::sync::Notify;

use crate::copies::scope::Scope;

#[derive(Debug, Default)]
pub struct Pending {
    scope: Mutex<Option<Scope>>,
    added: Notify,
}

impl Pending {
    pub fn add(&self, scope: Scope) {
        let mut pending = self.scope();
        *pending = Some(match pending.take() {
            Some(before) => before.and(scope),
            None => scope,
        });
        self.added.notify_one();
    }

    pub async fn next(&self) {
        self.added.notified().await;
    }

    pub fn take(&self) -> Option<Scope> {
        self.scope().take()
    }

    fn scope(&self) -> MutexGuard<'_, Option<Scope>> {
        self.scope.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
