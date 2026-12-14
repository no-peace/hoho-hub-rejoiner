use anyhow::Result;
use semver::Version;
use serde::Deserialize;
use std::time::Duration;

#[derive(Debug, Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    html_url: String,
}

pub fn run() -> Result<()> {
    let local = Version::parse(env!("CARGO_PKG_VERSION"))?;
    println!("Hoho Rejoiner · Update check");
    println!("Installed version: v{local}");

    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(8))
        .redirects(0)
        .build();
    let release_url = "https://api.github.com/repos/no-peace/hoho-hub-rejoiner/releases/latest";
    let release = agent
        .get(release_url)
        .set(
            "User-Agent",
            concat!("Hoho-Rejoiner/", env!("CARGO_PKG_VERSION")),
        )
        .set("Accept", "application/vnd.github+json")
        .set("X-GitHub-Api-Version", "2022-11-28")
        .call()
        .ok()
        .and_then(|response| response.into_string().ok())
        .and_then(|body| serde_json::from_str::<Release>(&body).ok());

    let (remote_text, notes, url) = if let Some(release) = release {
        (release.tag_name, release.body, release.html_url)
    } else {
        let version_url =
            "https://raw.githubusercontent.com/no-peace/hoho-hub-rejoiner/main/VERSION";
        let Some(version) = agent
            .get(version_url)
            .set(
                "User-Agent",
                concat!("Hoho-Rejoiner/", env!("CARGO_PKG_VERSION")),
            )
            .call()
            .ok()
            .and_then(|response| response.into_string().ok())
        else {
            println!("Update check unavailable. Check your network and try again later.");
            return Ok(());
        };
        (version.trim().to_owned(), String::new(), String::new())
    };

    let remote = match Version::parse(remote_text.trim().trim_start_matches('v')) {
        Ok(version) => version,
        Err(_) => {
            println!("The remote version file did not contain a valid semantic version.");
            return Ok(());
        }
    };

    if remote <= local {
        println!("You are running the latest published version (v{local}).");
        return Ok(());
    }

    println!("Update available: v{remote}");
    if !notes.trim().is_empty() {
        println!(
            "\nRelease notes:\n{}",
            notes.chars().take(900).collect::<String>()
        );
    }
    if !url.is_empty() {
        println!("\nRelease: {url}");
    }
    println!("\nTo upgrade safely, run the current installer again:");
    println!("  bash install.sh");
    println!("The installer builds and verifies the replacement before swapping the installed executable.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use semver::Version;

    #[test]
    fn semantic_versions_compare_patch_and_minor_releases() {
        assert!(Version::parse("0.6.0").unwrap() > Version::parse("0.5.99").unwrap());
        assert!(Version::parse("0.5.3").unwrap() > Version::parse("0.5.2").unwrap());
    }

    #[test]
    fn stable_release_is_newer_than_its_prerelease() {
        assert!(Version::parse("1.0.0").unwrap() > Version::parse("1.0.0-beta").unwrap());
    }

    #[test]
    fn numeric_prerelease_identifiers_use_numeric_order() {
        assert!(Version::parse("1.0.0-beta.10").unwrap() > Version::parse("1.0.0-beta.2").unwrap());
    }
}
