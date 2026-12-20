#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod auth;
mod cloud;
mod common;
#[cfg(test)]
mod live;
mod transfer;
fn main() {}
