//! Bash completion adapter that shows candidate descriptions.
//!
//! Bash's completion API (`COMPREPLY`) is a flat list of words without
//! a slot for descriptions, so the stock `clap_complete` bash adapter
//! drops the help text of completion candidates. This adapter uses the
//! same trick as cobra: when bash only *lists* the alternatives (e.g.
//! on a second TAB) and there is more than one candidate, the
//! description is appended to each entry. In all cases where bash
//! inserts text into the command line (a single match, normal TAB,
//! menu completion) only the bare value is returned.
//!
//! It is registered as an alternative to the stock bash adapter and
//! can be enabled with `source <(COMPLETE=bash-desc rnk)`.

use clap_complete::env::EnvCompleter;
use std::ffi::OsString;
use std::io::Write;

/// The value of `COMP_TYPE` that triggered the completion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompType {
    /// `TAB` (9): normal completion, text is inserted.
    Normal,
    /// `?` (63): listing completions after successive tabs.
    List,
    /// `!` (33): listing alternatives on partial word completion
    /// (`show-all-if-ambiguous`).
    Alternatives,
    /// `@` (64): listing if the word is not modified
    /// (`show-all-if-unmodified`).
    Unmodified,
    /// `%` (37): menu completion, text is inserted.
    Menu,
    /// Anything else, treated like normal completion.
    Other,
}

impl CompType {
    pub fn from_env_value(s: &str) -> Self {
        match s {
            "9" => CompType::Normal,
            "63" => CompType::List,
            "33" => CompType::Alternatives,
            "64" => CompType::Unmodified,
            "37" => CompType::Menu,
            _ => CompType::Other,
        }
    }

    /// Whether bash will display the candidates to the user (as
    /// opposed to inserting them into the command line).
    fn is_listing(self) -> bool {
        matches!(
            self,
            CompType::List | CompType::Alternatives | CompType::Unmodified
        )
    }
}

/// A completion candidate reduced to what the bash adapter needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub value: String,
    pub help: Option<String>,
}

/// Format the candidates to be put into `COMPREPLY`.
///
/// Descriptions are only added when bash is listing more than one
/// candidate. Entries are padded so that descriptions line up and are
/// truncated to fit into `columns` (if known).
pub fn format_candidates(
    candidates: &[Candidate],
    comp_type: CompType,
    columns: Option<usize>,
) -> Vec<String> {
    let has_help = candidates
        .iter()
        .any(|c| c.help.as_deref().is_some_and(|h| !h.trim().is_empty()));
    if candidates.len() < 2 || !comp_type.is_listing() || !has_help {
        return candidates.iter().map(|c| c.value.clone()).collect();
    }

    let value_width = candidates
        .iter()
        .map(|c| c.value.chars().count())
        .max()
        .unwrap_or_default();

    candidates
        .iter()
        .map(|c| {
            let help = c
                .help
                .as_deref()
                .and_then(|h| h.lines().map(str::trim).find(|l| !l.is_empty()));
            match help {
                None => c.value.clone(),
                Some(help) => {
                    let pad = value_width - c.value.chars().count();
                    let prefix = format!("{}{}  (", c.value, " ".repeat(pad));
                    let help = truncate_help(help, &prefix, columns);
                    format!("{prefix}{help})")
                }
            }
        })
        .collect()
}

/// Truncate `help` so that `{prefix}{help})` fits into `columns`.
fn truncate_help<'a>(
    help: &'a str,
    prefix: &str,
    columns: Option<usize>,
) -> std::borrow::Cow<'a, str> {
    let Some(columns) = columns else {
        return help.into();
    };
    // keep one column spare, bash may otherwise wrap the line
    let available = columns
        .saturating_sub(1)
        .saturating_sub(prefix.chars().count() + 1);
    let help_len = help.chars().count();
    if help_len <= available {
        help.into()
    } else if available <= 1 {
        "…".into()
    } else {
        let mut s: String = help.chars().take(available - 1).collect();
        s.push('…');
        s.into()
    }
}

/// Bash completion adapter that shows descriptions of candidates when
/// bash lists them.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct BashWithDescriptions;

impl BashWithDescriptions {
    /// The value of the `COMPLETE` env variable selecting this adapter.
    pub const NAME: &'static str = "bash-desc";
}

impl EnvCompleter for BashWithDescriptions {
    fn name(&self) -> &'static str {
        Self::NAME
    }

    fn is(&self, name: &str) -> bool {
        name == Self::NAME
    }

    fn write_registration(
        &self,
        var: &str,
        name: &str,
        bin: &str,
        completer: &str,
        buf: &mut dyn Write,
    ) -> Result<(), std::io::Error> {
        // Same as the clap_complete script, but additionally passes
        // `COLUMNS` so descriptions can be truncated to the terminal
        // width.
        let escaped_name = name.replace('-', "_");
        let completer =
            shlex::try_quote(completer).unwrap_or(std::borrow::Cow::Borrowed(completer));

        let script = r#"
_clap_complete_NAME() {
    local IFS=$'\013'
    local _CLAP_COMPLETE_INDEX=${COMP_CWORD}
    local _CLAP_COMPLETE_COMP_TYPE=${COMP_TYPE}
    if compopt +o nospace 2> /dev/null; then
        local _CLAP_COMPLETE_SPACE=false
    else
        local _CLAP_COMPLETE_SPACE=true
    fi
    local words=("${COMP_WORDS[@]}")
    if [[ "${BASH_VERSINFO[0]}" -ge 4 ]]; then
        words[COMP_CWORD]="$2"
    fi
    COMPREPLY=( $( \
        _CLAP_IFS="$IFS" \
        _CLAP_COMPLETE_INDEX="$_CLAP_COMPLETE_INDEX" \
        _CLAP_COMPLETE_COMP_TYPE="$_CLAP_COMPLETE_COMP_TYPE" \
        _CLAP_COMPLETE_SPACE="$_CLAP_COMPLETE_SPACE" \
        _CLAP_COMPLETE_COLUMNS="${COLUMNS-}" \
        VAR="ADAPTER" \
        "COMPLETER" -- "${words[@]}" \
    ) )
    if [[ $? != 0 ]]; then
        unset COMPREPLY
    elif [[ $_CLAP_COMPLETE_SPACE == false ]] && [[ "${COMPREPLY-}" =~ [=/:]$ ]]; then
        compopt -o nospace
    fi
}
if [[ "${BASH_VERSINFO[0]}" -eq 4 && "${BASH_VERSINFO[1]}" -ge 4 || "${BASH_VERSINFO[0]}" -gt 4 ]]; then
    complete -o nospace -o bashdefault -o nosort -F _clap_complete_NAME BIN
else
    complete -o nospace -o bashdefault -F _clap_complete_NAME BIN
fi
"#
        .replace("NAME", &escaped_name)
        .replace("BIN", bin)
        .replace("COMPLETER", &completer)
        .replace("VAR", var)
        .replace("ADAPTER", Self::NAME);

        writeln!(buf, "{script}")
    }

    fn write_complete(
        &self,
        cmd: &mut clap::Command,
        args: Vec<OsString>,
        current_dir: Option<&std::path::Path>,
        buf: &mut dyn Write,
    ) -> Result<(), std::io::Error> {
        let index: usize = std::env::var("_CLAP_COMPLETE_INDEX")
            .ok()
            .and_then(|i| i.parse().ok())
            .unwrap_or_default();
        let comp_type = std::env::var("_CLAP_COMPLETE_COMP_TYPE")
            .map(|s| CompType::from_env_value(&s))
            .unwrap_or(CompType::Normal);
        let columns: Option<usize> = std::env::var("_CLAP_COMPLETE_COLUMNS")
            .ok()
            .and_then(|c| c.parse().ok())
            .filter(|c| *c > 0);
        let ifs = std::env::var("_CLAP_IFS").ok();

        let candidates: Vec<Candidate> =
            clap_complete::engine::complete(cmd, args, index, current_dir)?
                .into_iter()
                .map(|c| Candidate {
                    value: c.get_value().to_string_lossy().into_owned(),
                    help: c.get_help().map(|h| h.to_string()),
                })
                .collect();

        let lines = format_candidates(&candidates, comp_type, columns);
        write!(buf, "{}", lines.join(ifs.as_deref().unwrap_or("\n")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cand(value: &str, help: Option<&str>) -> Candidate {
        Candidate {
            value: value.into(),
            help: help.map(Into::into),
        }
    }

    fn sample() -> Vec<Candidate> {
        vec![
            cand("1", Some("small: 1 CPU")),
            cand("10", Some("large: 8 CPUs")),
            cand("abc", None),
        ]
    }

    #[test]
    fn no_descriptions_when_inserting() {
        for ct in [CompType::Normal, CompType::Menu, CompType::Other] {
            assert_eq!(
                format_candidates(&sample(), ct, None),
                vec!["1", "10", "abc"]
            );
        }
    }

    #[test]
    fn descriptions_when_listing() {
        for ct in [CompType::List, CompType::Alternatives, CompType::Unmodified] {
            assert_eq!(
                format_candidates(&sample(), ct, None),
                vec!["1    (small: 1 CPU)", "10   (large: 8 CPUs)", "abc"]
            );
        }
    }

    #[test]
    fn single_candidate_is_bare() {
        let c = vec![cand("1", Some("small"))];
        assert_eq!(format_candidates(&c, CompType::List, None), vec!["1"]);
    }

    #[test]
    fn no_help_at_all_is_bare() {
        let c = vec![cand("a", None), cand("b", Some("  "))];
        assert_eq!(format_candidates(&c, CompType::List, None), vec!["a", "b"]);
    }

    #[test]
    fn multiline_help_uses_first_line() {
        let c = vec![cand("a", Some("\nfirst\nsecond")), cand("b", Some("x"))];
        assert_eq!(
            format_candidates(&c, CompType::List, None),
            vec!["a  (first)", "b  (x)"]
        );
    }

    #[test]
    fn truncates_to_columns() {
        let c = vec![
            cand("a", Some("a very long description")),
            cand("b", Some("short")),
        ];
        // "a  (" is 4 chars, ")" 1 char, 1 spare column => 10 for help
        let out = format_candidates(&c, CompType::List, Some(16));
        assert_eq!(out, vec!["a  (a very lo…)", "b  (short)"]);
        assert!(out.iter().all(|l| l.chars().count() < 16));
    }

    #[test]
    fn comp_type_parsing() {
        assert_eq!(CompType::from_env_value("9"), CompType::Normal);
        assert_eq!(CompType::from_env_value("63"), CompType::List);
        assert_eq!(CompType::from_env_value("33"), CompType::Alternatives);
        assert_eq!(CompType::from_env_value("64"), CompType::Unmodified);
        assert_eq!(CompType::from_env_value("37"), CompType::Menu);
        assert_eq!(CompType::from_env_value("x"), CompType::Other);
    }
}
