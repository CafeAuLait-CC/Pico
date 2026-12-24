//! A single locale for all windows and image-processing workers.
use std::sync::atomic::{AtomicBool, Ordering};

static ENGLISH: AtomicBool = AtomicBool::new(false);

pub fn english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

pub fn set_english(value: bool) {
    ENGLISH.store(value, Ordering::Relaxed);
}
