//! Atlas time-integration policy and orchestration foundation.
//!
//! Horae advances caller-owned state through borrowed slice contracts. Method
//! markers and subcycle plans are zero-sized, stage counts are const generic,
//! and a caller-owned workspace keeps stepping allocation-free.

#![doc = include_str!("../README.md")]
#![no_std]
#![forbid(unsafe_code)]
#![deny(missing_docs)]

// Mnemosyne ADR 0016 selects the owner by target, independently of crate features.
// Bare-metal applications supply the allocator used by Core's process policy.
#[cfg(not(target_os = "none"))]
use mnemosyne::RegionSlice;
#[cfg(target_os = "none")]
use mnemosyne_core::region::RegionSlice;

pub mod adaptive;
pub mod events;
pub mod integration;
pub mod subcycling;
pub mod system;
pub mod time;
