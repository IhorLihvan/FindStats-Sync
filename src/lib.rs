use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

pub fn get_file_id(path: &Path) -> io::Result<(u64, u64)> {
    let meta = fs::symlink_metadata(path)?;
    Ok((meta.dev(), meta.ino()))
}

pub fn is_same_file(p1: &Path, p2: &Path) -> io::Result<bool> {
    Ok(get_file_id(p1)? == get_file_id(p2)?)
}