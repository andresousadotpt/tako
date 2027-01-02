use std::fs;
use std::io;
use std::path::PathBuf;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use tako_protocol::RpcError;
use tako_protocol::bot::Face;

use crate::atomic;
use crate::bots::found::Found;
use crate::daemon::Daemon;
use crate::definition_methods;
use crate::rules::write::RepoEdit;

pub const IN_BOTS: &str = "faces";
pub const IN_TAKO: &str = "bots/faces";
const MOST_BYTES: usize = 1024 * 1024;
const PNG_STARTS_WITH: &[u8] = b"\x89PNG\r\n\x1a\n";
const NO_PNG: &str = "This image isn't a PNG.";
const TOO_BIG: &str = "This image is too big. It can have at most 1 MB.";

pub fn read(png: &str) -> Result<Vec<u8>, String> {
    if png.len() / 4 * 3 > MOST_BYTES + 3 {
        return Err(TOO_BIG.to_string());
    }
    let bytes = STANDARD.decode(png).map_err(|_| NO_PNG)?;
    if bytes.len() > MOST_BYTES {
        return Err(TOO_BIG.to_string());
    }
    if !bytes.starts_with(PNG_STARTS_WITH) {
        return Err(NO_PNG.to_string());
    }
    Ok(bytes)
}

pub fn write(daemon: &Daemon, found: &Found, png: Vec<u8>) -> Result<Face, RpcError> {
    let in_bots = its_own(&found.id.name);
    let path = found.path.with_file_name(&in_bots);
    let cant_write = |error: io::Error| {
        let path = path.display();
        RpcError::internal(format!("tako can't write {path}: {error}"))
    };
    if let Some(folder) = &found.folder {
        let edit = RepoEdit {
            before: fs::read(&path).ok(),
            after: png.clone(),
        };
        definition_methods::trust_own_file(daemon, folder, IN_TAKO, &path, &edit)?;
    }
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(cant_write)?;
    }
    atomic::replace_file(&path, &png).map_err(cant_write)?;
    Ok(Face::Image(in_bots))
}

pub fn its_own(bot: &str) -> PathBuf {
    PathBuf::from(IN_BOTS).join(format!("{bot}.png"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_face_is_a_png_of_at_most_1_mb() {
        let image = |size: usize| {
            let mut image = PNG_STARTS_WITH.to_vec();
            image.resize(size, 0);
            STANDARD.encode(image)
        };
        assert_eq!(read(&image(MOST_BYTES)).unwrap().len(), MOST_BYTES);
        assert_eq!(read(&image(MOST_BYTES + 1)).unwrap_err(), TOO_BIG);
        assert_eq!(read(&image(MOST_BYTES * 2)).unwrap_err(), TOO_BIG);
        assert_eq!(read(&STANDARD.encode("GIF89a")).unwrap_err(), NO_PNG);
        assert_eq!(read("no base64!").unwrap_err(), NO_PNG);
    }
}
