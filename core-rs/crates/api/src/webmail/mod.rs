//! Roundcube at `/roundcube/`: its PHP scripts through PHP-FPM's FastCGI
//! socket (`php`), its other files from the shared `webmail-data` folder.
//!
//! Only `public_html/index.php` runs, and only `plugins`, `program` and
//! `skins` are served, without scripts, hidden files and README/composer
//! files.

mod php;
mod sign_in;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};

use crate::state::AppState;
use crate::static_files::{self, Caching};

/// What a path below `/roundcube` leads to.
#[derive(Debug, PartialEq, Eq)]
enum Target<'a> {
    /// `index.php`, the only script that runs.
    Script,
    /// A public file, below Roundcube's folder.
    File(&'a str),
    Nothing,
}

fn target(path: &str) -> Target<'_> {
    let Some(rel) = path
        .strip_prefix("/roundcube")
        .filter(|rel| rel.is_empty() || rel.starts_with('/'))
    else {
        return Target::Nothing;
    };
    let rel = rel.trim_start_matches('/');
    if rel.is_empty() || rel == "index.php" {
        return Target::Script;
    }
    if static_files::relative(&format!("/{rel}")).is_none() {
        return Target::Nothing;
    }
    public_file(rel).map_or(Target::Nothing, Target::File)
}

/// The file below Roundcube's folder that a path without a script names:
/// only from the folders with public files, never a script or a note about
/// the software. Roundcube addresses them as `static.php/<file>`; they are
/// read here instead of through PHP.
fn public_file(rel: &str) -> Option<&str> {
    let rel = rel.strip_prefix("static.php/").unwrap_or(rel);
    let (folder, _) = rel.split_once('/')?;
    let name = rel.rsplit('/').next().unwrap_or_default();
    let public = ["plugins", "program", "skins"].contains(&folder)
        && !rel.split('/').any(|s| s.starts_with('.'))
        && !name.to_ascii_lowercase().ends_with(".php")
        && ![
            "README",
            "INSTALL",
            "LICENSE",
            "CHANGELOG",
            "UPGRADING",
            "SECURITY",
            "composer.",
        ]
        .iter()
        .any(|p| name.starts_with(p));
    public.then_some(rel)
}

/// `/roundcube` and everything below it.
pub async fn handle(State(state): State<AppState>, req: Request) -> Response {
    let file = match target(req.uri().path()) {
        Target::Script => return php::run(&state, req).await,
        Target::File(file) => state.config.webmail_root.join(file),
        Target::Nothing => return StatusCode::NOT_FOUND.into_response(),
    };
    static_files::file(&file, req.method(), req.headers(), Caching::Revalidate)
        .await
        .unwrap_or_else(|| StatusCode::NOT_FOUND.into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_script_runs() {
        for path in [
            "/roundcube",
            "/roundcube/",
            "/roundcube/index.php",
            "/roundcube//index.php",
        ] {
            assert_eq!(target(path), Target::Script, "{path}");
        }
        for path in [
            "/roundcube/index.php/",
            "/roundcube/index.php/x",
            "/roundcube/Index.php",
            "/roundcube/index.php5",
            "/roundcube/index%2ephp",
            "/roundcube/./index.php",
            "/roundcube/x/../index.php",
            "/roundcube/public_html/index.php",
            "/roundcube/installer/index.php",
            "/roundcubeindex.php",
            "/roundcube/bin/update.sh",
            "/index.php",
        ] {
            assert_eq!(target(path), Target::Nothing, "{path}");
        }
    }

    #[test]
    fn files_stay_below_their_folders() {
        assert_eq!(
            target("/roundcube/skins/elastic/styles.css"),
            Target::File("skins/elastic/styles.css")
        );
        for path in [
            "skins/../config/config.inc.php",
            "skins/..",
            "skins/%2e%2e/config/defaults.inc",
            "skins/x\\..\\y",
            "skins/x\0.css",
            "skins/.hidden/x.css",
            "/etc/passwd",
            "static.php//etc/passwd",
        ] {
            assert_eq!(
                target(&format!("/roundcube/{path}")),
                Target::Nothing,
                "{path}"
            );
        }
    }

    #[test]
    fn public_files() {
        for path in [
            "config/config.inc.php",
            "logs/errors.log",
            "temp/x",
            "installer/index.php",
            "installer.php",
            "static.php",
            "static.php/config/config.inc.php",
            "static.php/plugins/password/config.inc.php",
            "static.php/static.php/skins/x.css",
            ".htaccess",
            "plugins/x/.git/config",
            "plugins/x/composer.json",
            "plugins/x/x.php",
            "program/include/iniset.php",
            "public_html/index.php",
            "vendor/bin/rst2html5",
            "composer.json",
            "README.md",
            "SECURITY.md",
        ] {
            assert_eq!(public_file(path), None, "{path}");
        }
        for path in [
            "skins/elastic/styles.css",
            "program/js/app.js",
            "plugins/x/x.js",
        ] {
            assert_eq!(public_file(path), Some(path));
            assert_eq!(public_file(&format!("static.php/{path}")), Some(path));
        }
    }
}
