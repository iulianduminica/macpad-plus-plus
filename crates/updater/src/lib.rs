//! What MacPad++ is willing to download, and the proof it asks for first.
//!
//! The update check that exists today reads GitHub's `/releases/latest`, compares
//! versions, and opens the page. Nothing is downloaded and nothing is installed,
//! so there is nothing to authenticate. An updater changes that: it makes the
//! program write new binaries into its own folder, which is the moment a
//! code-signing question stops being paperwork.
//!
//! The answer here is a manifest, signed with an Ed25519 key in minisign's
//! format, verified against a public key compiled into the program. Three things
//! follow from that and none of them are negotiable in the code below:
//!
//! * The signature is checked **before** the manifest's contents are trusted -
//!   the version, the asset URLs, the sizes and the hashes. A manifest that does
//!   not verify is a text file from the network, and the program has no business
//!   reading a text file from the network as an instruction.
//! * The public key is not fetched. It is `include_bytes!` at build time, so
//!   taking over the release page is not enough to sign an update; the private
//!   key is needed, and it lives in one place.
//! * An asset is accepted by **its hash**, measured after download, against the
//!   hash the signed manifest names. The size is checked before the bytes are
//!   written. A download that does not match is deleted, and the person sees why.
//!
//! `macpad-updater` is deliberately a leaf: it parses, it verifies, it reports.
//! The elevation handoff and the file replacement live in the app, where the
//! existing installer code already knows how to ask Windows for permission.

mod apply;
mod base64;
mod elevate;
mod manifest;
mod sign;
mod stage;
mod verify;

pub use apply::{ApplyError, ApplyOutcome, apply, apply_keeping_backups};
pub use elevate::{INSTALLER, launch_installer, staged_installer};
pub use manifest::{Asset, Manifest, ManifestError, ParseOutcome, sha256_hex as asset_sha256};
pub use sign::{KeyPair, Signature, Signed, SignedManifest, sign, verify_signature};
pub use stage::{PlanError, Replace, backup_path, describe, needs_elevation, plan, staging_dir};
pub use verify::{Verifier, VerifyOutcome};

/// The public key compiled into the program, in minisign's own text format.
///
/// The file is committed and reviewed like code; the matching secret key is a
/// CI secret and is never in the repository. Replacing a key is a code change
/// that goes through review, which is the point: it is the only thing standing
/// between a GitHub account and every installed copy of this program.
pub const TRUSTED_PUBKEY: &str = include_str!("../../../keys/macpad-minisign.pub");
