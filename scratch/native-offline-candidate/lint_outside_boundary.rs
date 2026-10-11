//! Compile-fail fixture: deny cannot be bypassed by an unapproved unsafe block.
#![deny(unsafe_code)]
pub fn unapproved() {
    unsafe {
        std::ptr::read_volatile(&0_u8);
    }
}
