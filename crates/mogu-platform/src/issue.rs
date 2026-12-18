use std::io::{self, ErrorKind};

/// Run on a background thread only after an explicit user action.
pub fn open_issue(url: &str) -> io::Result<()> {
    open_with(url, |target| open::that(target))
}

fn open_with(url: &str, launch: impl FnOnce(&str) -> io::Result<()>) -> io::Result<()> {
    // Inspect the original spelling before a URL parser can normalize ports,
    // empty credentials, backslashes or dot segments.
    let path = url
        .strip_prefix("https://linear.app/")
        .ok_or(ErrorKind::InvalidInput)?;
    let mut segments = path.split('/');
    let workspace = segments.next().unwrap_or_default();
    if !workspace.starts_with(|c: char| c.is_ascii_alphanumeric())
        || !workspace
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        || segments.next() != Some("issue")
        || !segments.next().is_some_and(identifier)
        || segments.next().is_some_and(|slug| !valid_slug(slug))
        || segments.next().is_some()
    {
        return Err(ErrorKind::InvalidInput.into());
    }
    let parsed = url::Url::parse(url).map_err(|_| ErrorKind::InvalidInput)?;
    launch(parsed.as_str()).map_err(|_| io::Error::other("Could not open Linear issue"))
}

fn identifier(value: &str) -> bool {
    let Some((team, number)) = value.split_once('-') else {
        return false;
    };
    !team.is_empty()
        && team.bytes().all(|c| c.is_ascii_alphanumeric())
        && !number.is_empty()
        && !number.starts_with('0')
        && number.bytes().all(|c| c.is_ascii_digit())
}

fn valid_slug(slug: &str) -> bool {
    // Decode only after excluding form separators. Allow Korean titles, but
    // no encoded path separators, control characters or double escapes.
    if slug.contains(['&', '=', '+']) {
        return false;
    }
    let Some((decoded, _)) = url::form_urlencoded::parse(slug.as_bytes()).next() else {
        return false;
    };
    decoded
        .chars()
        .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launches_only_the_selected_issue() {
        for target in [
            "https://linear.app/demo/issue/APP-1",
            "https://linear.app/demo-org/issue/A2-42/test-title",
            "https://linear.app/demo/issue/APP-3/%ED%95%9C%EA%B8%80",
        ] {
            let mut called = false;
            open_with(target, |url| {
                assert_eq!(url, target);
                called = true;
                Ok(())
            })
            .unwrap();
            assert!(called);
        }
    }

    #[test]
    fn rejects_non_issue_and_ambiguous_urls_before_launch() {
        for url in [
            "http://linear.app/demo/issue/A-1",
            "file:///demo/issue/A-1",
            "https://user@linear.app/demo/issue/A-1",
            "https://@linear.app/demo/issue/A-1",
            "https://linear.app:443/demo/issue/A-1",
            "https://linear.app.evil.test/demo/issue/A-1",
            "https://linear.app@evil.test/demo/issue/A-1",
            "https://linear.app//issue/A-1",
            "https://linear.app/demo/project/A-1",
            "https://linear.app/demo/issue/new",
            "https://linear.app/demo/issue/A-x",
            "https://linear.app/demo/issue/A-1?redirect=x",
            "https://linear.app/demo/issue/A-1#title",
            "https://linear.app/other/../demo/issue/A-1",
            "https://linear.app/demo/issue/A-1/%2e%2e",
            "https://linear.app/demo/issue/A-1/x%2Fy",
            "https://linear.app/demo/issue/A-1/x%255Cy",
            "https://linear.app/demo/issue/A-1/x\\y",
            "https://linear.app/demo/issue/A-1/x/y",
            "https://linear.app/demo/issue/A-1/\n",
        ] {
            let err = open_with(url, |_| panic!("unexpected launch")).unwrap_err();
            assert_eq!(err.kind(), ErrorKind::InvalidInput);
            assert!(!format!("{err:?}").contains(url));
        }
    }

    #[test]
    fn suppresses_launcher_details() {
        let target = "https://linear.app/demo/issue/APP-1/private";
        let err = open_with(target, |url| Err(io::Error::other(url.to_owned()))).unwrap_err();
        assert!(!format!("{err:?}").contains("private"));
    }
}
