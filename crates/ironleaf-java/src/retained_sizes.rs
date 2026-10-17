//! Compile-time widths for the intentionally inline borrowed login descriptors.
use crate::{
    login::{ClientboundLogin, Properties, Property, ServerboundLogin},
    login_gate::{LoginGate, LoginHello},
};
use core::mem::size_of;

pub const RETAINED_SIZE_NAMES: [&str; 6] = [
    "Property",
    "Properties",
    "ServerboundLogin",
    "ClientboundLogin",
    "LoginHello",
    "LoginGate",
];
const VALUE_SIZES: [usize; 6] = [
    size_of::<Property<'static>>(),
    size_of::<Properties<'static>>(),
    size_of::<ServerboundLogin<'static>>(),
    size_of::<ClientboundLogin<'static>>(),
    size_of::<LoginHello<'static>>(),
    size_of::<LoginGate>(),
];
pub static RETAINED_SIZES: [usize; 6] = VALUE_SIZES;
const _: () = {
    let mut index = 0;
    while index < VALUE_SIZES.len() {
        assert!(VALUE_SIZES[index] <= 1024);
        index += 1;
    }
};
