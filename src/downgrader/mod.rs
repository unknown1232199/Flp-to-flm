//! FL Studio project version downgrade transformations.
//!
//! Transformations must be conservative: preserve unknown events byte-for-byte
//! and report unsupported/newer plugin data instead of silently discarding it.
