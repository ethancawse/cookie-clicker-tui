use napi_derive::napi;
mod terminal;
mod sixel;
mod composite;
#[cfg(feature="gpu")]
mod gpu;
#[napi]
pub fn renderer_version() -> u32 { 1 }
