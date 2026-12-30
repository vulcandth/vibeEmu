//! Only public app releases with a download for the running player qualify.
//! The repository also publishes library versions and Android builds.
use semver::Version;
use serde::Deserialize;
use std::time::Duration;

const API: &str = "https://api.github.com/repos/vulcandth/vibeEmu/releases?per_page=100";

#[derive(Debug, Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Debug, Deserialize)]
struct Asset {
    name: String,
    state: String,
    size: u64,
}

fn matches_player(file: &str, os: &str, arch: &str) -> bool {
    if !matches!(arch, "x86_64" | "aarch64") {
        return false;
    }
    match os {
        "windows" => {
            let stem = format!("vibeEmu-windows-{arch}-pc-windows-msvc");
            matches!(file.strip_prefix(&stem), Some(".zip" | "-setup.exe"))
        }
        "linux" => {
            let stem = format!("vibeEmu-linux-{arch}-unknown-linux-gnu");
            matches!(file.strip_prefix(&stem), Some(".tar.gz" | ".deb"))
        }
        "macos" => matches!(file, "vibeEmu.app.zip" | "vibeEmu.dmg"),
        _ => false,
    }
}

// Keep release detection in step with scripts/desktop_release.py. In
// particular, neither dev builds nor build metadata identify an update.
fn player_version(tag: &str) -> Option<Version> {
    let version = Version::parse(tag.strip_prefix("app-v")?).ok()?;
    let preview = version
        .pre
        .strip_prefix("preview.")
        .and_then(|n| n.parse::<u32>().ok());
    let public = version.pre.is_empty() || preview.is_some_and(|n| n > 0);
    (public && version.build.is_empty()).then_some(version)
}

#[derive(Default, Debug, PartialEq)]
pub(super) struct Catalog {
    pub stable: Option<Version>,
    pub preview: Option<Version>,
}

impl Catalog {
    pub(super) fn latest(&self, previews: bool) -> Option<&Version> {
        let stable = self.stable.as_ref();
        if previews {
            stable.max(self.preview.as_ref())
        } else {
            stable
        }
    }

    pub(super) fn parse(data: &[u8], os: &str, arch: &str) -> Result<Self, Failure> {
        let releases: Vec<Release> = serde_json::from_slice(data).map_err(|_| Failure::Response)?;
        let mut catalog = Self::default();
        for release in releases {
            if release.draft {
                continue;
            }
            let Some(version) = player_version(&release.tag_name) else {
                continue;
            };
            if !release
                .assets
                .iter()
                .any(|a| a.state == "uploaded" && a.size > 0 && matches_player(&a.name, os, arch))
            {
                continue;
            }
            let best = if release.prerelease || !version.pre.is_empty() {
                &mut catalog.preview
            } else {
                &mut catalog.stable
            };
            if best.as_ref().is_none_or(|old| version > *old) {
                *best = Some(version);
            }
        }
        Ok(catalog)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Failure {
    Network,
    RateLimit,
    Response,
}

pub(super) fn query() -> Result<Catalog, Failure> {
    let http: ureq::Agent = ureq::Agent::config_builder()
        .user_agent("vibeEmu")
        .https_only(true)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(12)))
        .build()
        .into();
    let mut response = http
        .get(API)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2026-03-10")
        .call()
        .map_err(|_| Failure::Network)?;
    match response.status().as_u16() {
        200 => {}
        403 | 429 => return Err(Failure::RateLimit),
        _ => return Err(Failure::Response),
    }
    let bytes = response
        .body_mut()
        .with_config()
        .limit(4 * 1024 * 1024)
        .read_to_vec()
        .map_err(|_| Failure::Response)?;
    Catalog::parse(&bytes, std::env::consts::OS, std::env::consts::ARCH)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn release(tag: &str) -> Value {
        json!({"tag_name":tag,"draft":false,"prerelease":false,
            "assets":[{"name":"vibeEmu.app.zip","state":"uploaded","size":10}],
            "html_url":"https://example.invalid/ignored"})
    }

    fn mac(releases: Value) -> Catalog {
        Catalog::parse(&serde_json::to_vec(&releases).unwrap(), "macos", "aarch64").unwrap()
    }

    #[test]
    fn published_apps_are_compared_numerically_on_each_channel() {
        let mut marked = release("app-v0.9.0");
        marked["prerelease"] = json!(true);
        let list = mac(json!([
            release("app-v0.7.2"),
            marked,
            release("core-v3.0.0"),
            release("app-v0.10.0-preview.10"),
            release("app-v0.10.0-preview.2"),
            release("app-v0.7.12"),
            release("app-v0.7.3")
        ]));
        assert_eq!(list.latest(false).unwrap().to_string(), "0.7.12");
        assert_eq!(list.latest(true).unwrap().to_string(), "0.10.0-preview.10");
        let list = mac(json!([
            release("app-v1.0.0-preview.2"),
            release("app-v1.0.0")
        ]));
        assert_eq!(list.latest(true).unwrap().to_string(), "1.0.0");
    }

    #[test]
    fn drafts_empty_assets_and_non_desktop_builds_are_ineligible() {
        let mut draft = release("app-v1.0.0");
        draft["draft"] = json!(true);
        let mut incomplete = release("app-v1.0.0");
        incomplete["assets"][0]["state"] = json!("starter");
        let mut empty = release("app-v1.0.0");
        empty["assets"][0]["size"] = json!(0);
        let mut android = release("app-v1.0.0");
        android["assets"][0]["name"] = json!("vibeEmu-android-preview.apk");
        let list = mac(json!([
            draft,
            incomplete,
            empty,
            android,
            release("app-v2026"),
            release("other-v3.0.0"),
            release("app-v0.2.0+local"),
            release("app-v2.0.0-dev.1"),
            release("app-v2.0.0-preview.0"),
            release("app-v2.0.0-preview.1.2"),
            release("app-v2.0.0/extra")
        ]));
        assert_eq!(list, Catalog::default());
        assert_eq!(
            Catalog::parse(b"{}", "linux", "aarch64"),
            Err(Failure::Response)
        );
    }

    #[test]
    fn packages_and_portable_archives_match_only_their_target() {
        for (os, name) in [
            ("windows", "vibeEmu-windows-x86_64-pc-windows-msvc.zip"),
            (
                "windows",
                "vibeEmu-windows-x86_64-pc-windows-msvc-setup.exe",
            ),
            ("linux", "vibeEmu-linux-x86_64-unknown-linux-gnu.deb"),
            ("linux", "vibeEmu-linux-x86_64-unknown-linux-gnu.tar.gz"),
        ] {
            assert!(matches_player(name, os, "x86_64"));
            assert!(!matches_player(name, os, "aarch64"));
            assert!(matches_player(
                &name.replace("x86_64", "aarch64"),
                os,
                "aarch64"
            ));
            assert!(!matches_player(name, "macos", "x86_64"));
        }
        assert!(matches_player("vibeEmu.dmg", "macos", "x86_64"));
        assert!(!matches_player("vibeEmu.dmg", "macos", "powerpc"));
    }

    /// Explicit opt-in check for the production TLS stack and GitHub API.
    #[test]
    #[ignore = "contacts the public GitHub release catalog"]
    fn public_desktop_feed() {
        let list = query().expect("request public releases");
        let release = list
            .latest(true)
            .expect("no desktop release for this target");
        println!("Latest desktop release including previews: {release}");
    }
}
