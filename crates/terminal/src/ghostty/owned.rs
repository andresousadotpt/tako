use std::ptr;

use super::sys;
use crate::core::CoreFailed;

pub(super) struct Owned<T> {
    raw: *mut T,
    free: unsafe extern "C" fn(*mut T),
}

impl<T> Owned<T> {
    pub(super) fn create(
        free: unsafe extern "C" fn(*mut T),
        create: impl FnOnce(*mut *mut T) -> sys::Code,
    ) -> Result<Owned<T>, CoreFailed> {
        let mut raw = ptr::null_mut();
        let code = create(&raw mut raw);
        if code != sys::SUCCESS || raw.is_null() {
            return Err(CoreFailed);
        }
        Ok(Owned { raw, free })
    }

    pub(super) fn raw(&self) -> *mut T {
        self.raw
    }

    pub(super) fn free_now(&mut self) {
        if !self.raw.is_null() {
            unsafe { (self.free)(self.raw) };
            self.raw = ptr::null_mut();
        }
    }
}

impl<T> Drop for Owned<T> {
    fn drop(&mut self) {
        self.free_now();
    }
}

pub(super) fn check(code: sys::Code) -> Result<(), CoreFailed> {
    if code == sys::SUCCESS {
        Ok(())
    } else {
        Err(CoreFailed)
    }
}
