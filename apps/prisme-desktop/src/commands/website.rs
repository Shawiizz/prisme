//! Prisme's website and its repository, opened in the system's browser.

use crate::error::{AppError, AppResult};

/// Where the website is.
const SITE: &str = "https://prisme.maelferi.com";

/// Where its sources are.
const REPOSITORY: &str = "https://github.com/Shawiizz/prisme";

/// Opens the repository in the system's browser.
#[tauri::command]
pub fn open_repository() -> AppResult<()> {
    Ok(browse(REPOSITORY)?)
}

/// Opens the page of the website at `path` (starting with a slash) in the system's browser.
#[tauri::command]
pub fn open_website(path: String) -> AppResult<()> {
    if !path.starts_with('/') {
        return Err(AppError::Other(format!("not a page of the website: {path}")));
    }
    Ok(browse(&format!("{SITE}{path}"))?)
}

#[cfg(desktop)]
fn browse(url: &str) -> std::io::Result<()> {
    use std::process::Command;
    #[cfg(target_os = "windows")]
    let opener = "explorer";
    #[cfg(target_os = "macos")]
    let opener = "open";
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let opener = "xdg-open";
    Command::new(opener).arg(url).spawn().map(drop)
}

/// A phone has no other browser to hand it to from here.
#[cfg(mobile)]
fn browse(_url: &str) -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_not_of_the_website_is_refused() {
        assert!(open_website("https://elsewhere.example".into()).is_err());
        assert!(open_website("docs".into()).is_err());
    }
}
