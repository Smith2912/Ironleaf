//! Compile-fail fixture: the retained production forbid rejects unsafe code.
#![forbid(unsafe_code)]
mod boundary {
    pub fn unapproved() {
        unsafe {
            std::ptr::read_volatile(&0_u8);
        }
    }
}
