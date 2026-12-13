//! Asset preparation: merge client-JAR assets + index objects into `dest`.
//! Implemented by Agent 1 (launcher build batch). Skeleton contract below.

use super::{AssetError, Installation, PrepareOptions, PrepareProgress, PrepareReport};

pub fn prepare_assets(
    _install: &Installation,
    _opts: &PrepareOptions,
    _progress: &dyn Fn(PrepareProgress) -> bool,
) -> Result<PrepareReport, AssetError> {
    Err(AssetError::NotImplemented(
        "prepare_assets (Agent 1: implement jar+index merge, sha1 verify, MANIFEST.txt)",
    ))
}
