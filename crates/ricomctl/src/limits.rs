// SPDX-FileCopyrightText: 2026 Mohamed Hammad <Mohamed.Hammad@SpacecraftSoftware.org>
// SPDX-License-Identifier: MPL-2.0
//! The bound of every value, in one place for whatever checks or describes them. The ranges
//! that ricom checks as well are in `proto`.

use std::ops::RangeInclusive;

/// Characters in a message: far more than fits on a screen, well below the request size
/// ricom accepts.
pub const TEXT: usize = 4096;
/// Bytes in a path, as in the kernel's `PATH_MAX`.
pub const PATH: usize = 4096;
/// Bytes in the path of a Unix socket, without the NUL that ends it.
pub const SOCKET_PATH: usize = 107;
/// Characters in an effect name, or in one `key=value`.
pub const WORD: usize = 128;
/// Parameters of one effect. None has more than six.
pub const PARAMS: usize = 16;
/// Seconds a message may stay: what fits the whole milliseconds of the protocol.
pub const SECONDS: RangeInclusive<f64> = 0.0..=(u32::MAX / 1000) as f64;
