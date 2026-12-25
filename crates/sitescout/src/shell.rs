//! Commands for `sh`. Names and paths come from the project, so they are
//! quoted whenever they could mean something else to a shell.

use std::borrow::Cow;

pub fn quote(word: &str) -> Cow<'_, str> {
    let plain = |c: char| c.is_ascii_alphanumeric() || "@/._-+=:,^".contains(c);
    // A leading `-` would be read as an option.
    if word.starts_with('-') {
        return Cow::Owned(quote(&format!("./{word}")).into_owned());
    }
    if !word.is_empty() && word.chars().all(plain) {
        Cow::Borrowed(word)
    } else {
        Cow::Owned(format!("'{}'", word.replace('\'', r"'\''")))
    }
}

/// The words of a command line, quotes removed, operators apart.
pub fn words(command: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word = String::new();
    let mut quoted = None;
    let mut started = false;
    for c in command.chars() {
        match quoted {
            Some(q) if c == q => quoted = None,
            Some(_) => word.push(c),
            None if c == '"' || c == '\'' => {
                quoted = Some(c);
                started = true;
            }
            None if c.is_whitespace() || "&|;()".contains(c) => {
                if started || !word.is_empty() {
                    out.push(std::mem::take(&mut word));
                    started = false;
                }
                if !c.is_whitespace() {
                    out.push(c.to_string());
                }
            }
            None => word.push(c),
        }
    }
    if started || !word.is_empty() {
        out.push(word);
    }
    out
}

/// The value of an option: `--out x`, `--out=x`.
pub fn option(words: &[String], names: &[&str]) -> Option<String> {
    words.iter().enumerate().find_map(|(i, w)| {
        let (flag, value) = match w.split_once('=') {
            Some((f, v)) => (f, Some(v.to_string())),
            None => (w.as_str(), None),
        };
        names
            .contains(&flag)
            .then(|| value.or_else(|| words.get(i + 1).cloned()))?
            .filter(|v| !v.is_empty() && !v.starts_with('-') && !v.contains('$'))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoting() {
        assert_eq!(quote("@acme/web"), "@acme/web");
        assert_eq!(quote("a b"), "'a b'");
        assert_eq!(quote("x; rm -rf ~"), "'x; rm -rf ~'");
        assert_eq!(quote("it's"), r"'it'\''s'");
        assert_eq!(quote("--help"), "./--help");
    }

    #[test]
    fn splitting() {
        assert_eq!(words("a 'b c'&&d"), ["a", "b c", "&", "&", "d"]);
        let w = words("vite build --outDir=\"my site\" -m prod");
        assert_eq!(option(&w, &["--outDir"]).as_deref(), Some("my site"));
        assert_eq!(option(&w, &["-m"]).as_deref(), Some("prod"));
        assert_eq!(option(&w, &["--base"]), None);
    }
}
