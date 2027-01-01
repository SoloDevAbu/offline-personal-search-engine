//! User exclusions only. Native path/owner checks and built-in exclusions
//! remain mandatory, independently of the configured rules.
use std::{
    borrow::Cow,
    collections::BTreeSet,
    ffi::OsStr,
    path::{Component, Path},
};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rules {
    names: BTreeSet<String>,
    paths: BTreeSet<String>,
    extensions: BTreeSet<String>,
    files: BTreeSet<String>,
    folders: BTreeSet<String>,
}

impl Rules {
    /// Old settings treated every line as an exact basename. In particular
    /// a Unix file named "ext:pdf" may already have been excluded.
    pub fn legacy(input: &str) -> Self {
        Self {
            names: input
                .lines()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_lowercase)
                .collect(),
            ..Self::default()
        }
    }

    pub fn parse(input: &str) -> Result<Self, &'static str> {
        if input.len() > 4096 {
            return Err("Limit exclusions to 4,096 bytes per list.");
        }
        // Preserve all existing literal matches when the list is edited.
        let mut rules = Self::legacy(input);
        for line in input.lines().map(str::trim).filter(|s| !s.is_empty()) {
            if line.chars().any(char::is_control) {
                return Err("Remove control characters from exclusion rules.");
            }
            let Some((kind, value)) = line.split_once(':') else {
                if line.contains(['/', '\\']) {
                    return Err("Use path: followed by a relative path inside the indexed folder.");
                }
                continue;
            };
            let value = value.trim().to_lowercase();
            if value.is_empty() {
                return Err("Enter a value after the exclusion prefix.");
            }
            match kind.to_ascii_lowercase().as_str() {
                "ext" => {
                    let suffix = value.strip_prefix('.').unwrap_or(&value);
                    if suffix.is_empty()
                        || !suffix
                            .chars()
                            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '+'))
                    {
                        return Err("Enter one extension per line, such as ext:pdf.");
                    }
                    rules.extensions.insert(suffix.to_owned());
                }
                "path" => {
                    let relative = value.replace('\\', "/");
                    if relative.contains([':', '?', '*'])
                        || relative.split('/').any(|s| matches!(s, "" | "." | ".."))
                    {
                        return Err(
                            "Use an exact relative path such as path:Finance/Taxes without drive letters, wildcards or traversal.",
                        );
                    }
                    rules.paths.insert(format!("/{relative}/"));
                }
                "file" | "folder" | "literal" => {
                    if value.contains(['/', '\\']) || matches!(value.as_str(), "." | "..") {
                        return Err("Use a single name or pattern. For a relative path use path:.");
                    }
                    if kind.eq_ignore_ascii_case("literal") {
                        rules.names.insert(value);
                        continue;
                    }
                    if value.chars().count() > 255 {
                        return Err("Limit each file or folder pattern to 255 characters.");
                    }
                    if kind.eq_ignore_ascii_case("file") {
                        rules.files.insert(value);
                    } else {
                        rules.folders.insert(value);
                    }
                    if rules.files.len() + rules.folders.len() > 64 {
                        return Err("Limit each list to 64 file and folder patterns.");
                    }
                }
                _ => {
                    return Err(
                        "Use ext:, file:, folder:, path: or literal: for a name with a colon.",
                    );
                }
            }
        }
        Ok(rules)
    }

    pub fn is_empty(&self) -> bool {
        // Includes the literal representation of every rule.
        self.names.is_empty()
    }

    /// Global exclusions must cover every route to a file, even if a user
    /// separately authorizes a nested folder. Match full path components at
    /// any depth, including the ancestors of the selected root.
    pub fn matches_global(&self, root: &Path, path: &Path, is_dir: bool) -> bool {
        !path.starts_with(root) || self.components(path, is_dir, true)
    }

    /// Per-location paths are anchored below the selected root. A bare name
    /// or a folder pattern may also exclude the root itself.
    pub fn matches(&self, root: &Path, path: &Path, is_dir: bool) -> bool {
        let Ok(relative) = path.strip_prefix(root) else {
            return true;
        };
        (!self.is_empty()
            && root
                .file_name()
                .is_some_and(|name| self.basename(&fold(name), true)))
            || self.components(relative, is_dir, false)
    }

    // Pure lexical matching works even when disconnected. Check every
    // ancestor so a file-only update observes the directory walk's policy.
    fn components(&self, path: &Path, is_dir: bool, global: bool) -> bool {
        let mut components = path.components().peekable();
        let mut prefix = String::new();
        if !self.paths.is_empty() {
            prefix.push('/');
        }
        while let Some(part) = components.next() {
            let name = match part {
                Component::ParentDir => return true,
                Component::Normal(name) if !self.is_empty() => fold(name),
                _ => continue,
            };
            if self.basename(&name, is_dir || components.peek().is_some()) {
                return true;
            }
            if !self.paths.is_empty() {
                prefix.push_str(&name);
                prefix.push('/');
                if !global && self.paths.contains(&prefix) {
                    return true;
                }
            }
        }
        global && self.paths.iter().any(|rule| prefix.contains(rule))
    }

    fn basename(&self, name: &str, directory: bool) -> bool {
        if self.names.contains(name) {
            return true;
        }
        if directory {
            return self.folders.iter().any(|p| wildcard(p, name));
        }
        self.files.iter().any(|p| wildcard(p, name))
            || name
                .rsplit_once('.')
                .is_some_and(|(stem, ext)| !stem.is_empty() && self.extensions.contains(ext))
    }
}

// Keep ordinary lowercase native names borrowed on the scan path.
fn fold(name: &OsStr) -> Cow<'_, str> {
    let name = name.to_string_lossy();
    if name.is_ascii() && !name.bytes().any(|ch| ch.is_ascii_uppercase()) {
        name
    } else {
        Cow::Owned(name.to_lowercase())
    }
}

// Single-component glob over Unicode scalars. Retrying only the latest '*'
// avoids recursive/exponential expansion or per-candidate scratch buffers.
fn wildcard(mut pattern: &str, mut text: &str) -> bool {
    let mut retry = None;
    while let Some(ch) = text.chars().next() {
        match pattern.chars().next() {
            Some('*') => {
                pattern = &pattern[1..];
                retry = Some((pattern, text));
            }
            Some(p) if p == '?' || p == ch => {
                pattern = &pattern[p.len_utf8()..];
                text = &text[ch.len_utf8()..];
            }
            _ => {
                let Some((suffix, rest)) = retry else {
                    return false;
                };
                let Some(next) = rest.chars().next() else {
                    return false;
                };
                pattern = suffix;
                text = &rest[next.len_utf8()..];
                retry = Some((pattern, text));
            }
        }
    }
    pattern.trim_start_matches('*').is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blocked(rules: &Rules, name: &str, directory: bool) -> bool {
        let root = Path::new("Workspace");
        rules.matches(root, &root.join(name), directory)
    }

    #[test]
    fn literal_names_apply_to_files_roots_and_subfolders() {
        let rules = Rules::parse("  Résumé \n\nArchive\r\n").unwrap();
        assert!(blocked(&rules, "Daily/RÉSUMÉ", false));
        assert!(blocked(&rules, "archive/notes.txt", false));
        assert!(!blocked(&rules, "archives/notes.txt", false));
        assert!(blocked(&Rules::parse("workspace").unwrap(), "a", false));
        let old = Rules::legacy("ext:pdf\nfile:*.json");
        assert!(blocked(&old, "EXT:PDF", false));
        assert!(!blocked(&old, "advice.pdf", false));
        let edited = Rules::parse("ext:pdf\nliteral:foo:bar").unwrap();
        assert!(blocked(&edited, "ext:pdf", false));
        assert!(blocked(&edited, "foo:bar", false));
    }

    #[test]
    fn whole_relative_path_and_descendants_match_with_either_separator() {
        let rules = Rules::parse("path:Team\\Sales\nPATH:Team/Wages/Salary.xlsx").unwrap();
        assert!(blocked(&rules, "team/sales", true));
        assert!(blocked(&rules, "team/Sales/2026/figures.csv", false));
        assert!(blocked(&rules, "Team/Wages/salary.XLSX", false));
        assert!(!blocked(&rules, "Team/Salesforce/reports", true));
        assert!(!blocked(&rules, "Other/Team/Sales/figures.csv", false));
        assert!(rules.matches(Path::new("Workspace"), Path::new("Elsewhere"), false));
        assert!(blocked(&rules, "../forbidden", false));
    }

    #[test]
    fn global_exclusions_cover_authorized_nested_roots() {
        let root = Path::new("library/staff");
        let nested = root.join("archive/taxes/old");
        let file = nested.join("details.csv");
        let rules = Rules::parse("path:archive/taxes").unwrap();
        assert!(rules.matches(root, &file, false));
        assert!(!rules.matches(&nested, &file, false));
        assert!(rules.matches_global(root, &file, false));
        assert!(rules.matches_global(&nested, &file, false));
        for line in ["library", "folder:sta?f", "path:old/details.csv"] {
            assert!(
                Rules::parse(line)
                    .unwrap()
                    .matches_global(&nested, &file, false)
            );
        }
        for other in [
            "myarchive/taxes/x",
            "archive/taxes-old/x",
            "archive/x/taxes/y",
        ] {
            assert!(!rules.matches_global(root, &root.join(other), false));
        }
        let empty = Rules::parse("  ").unwrap();
        assert!(empty.is_empty());
        assert!(!rules.is_empty());
        assert!(!empty.matches_global(&nested, &file, false));
        assert!(empty.matches_global(&nested, &root.join("other"), false));
        assert!(empty.matches_global(&nested, &nested.join("../other"), false));
    }

    #[test]
    fn typed_rules_observe_file_and_directory_kinds() {
        let rules = Rules::parse("EXT:.DocX\next:pdf\nfile:R?sum*.*\nfolder:Draft ?").unwrap();
        for name in ["file.DOCX", "dir/file.PDF", "RÉSUMÉ.ods", "draft 1/report"] {
            assert!(blocked(&rules, name, false), "{name}");
        }
        for name in [
            "file.docx/photo",
            "draft 1",
            "draft 11/report",
            "file.pdfx",
            ".pdf",
        ] {
            assert!(!blocked(&rules, name, false), "{name}");
        }
        assert!(!blocked(&rules, "resume.csv", true));
        assert!(blocked(&rules, "draft 文", true));
        assert!(wildcard("**a?*a*b", "aaaa文ab"));
        assert!(wildcard("?.txt", "🌿.txt"));
        assert!(!wildcard("*a*a*a*b", &"a".repeat(255)));
    }

    #[test]
    fn reject_ambiguous_unsafe_and_excessive_rules() {
        for value in [
            "path:/outside",
            "path:C:\\outside",
            "path:dir/../x",
            "path:a//b",
            "path:./x",
            "path:a/*.jpg",
            "ext:",
            "ext:jpg,png",
            "ext:*.pdf",
            "file:foo/bar",
            "folder:..",
            "unknown:value",
            "x\0y",
        ] {
            assert!(Rules::parse(value).is_err(), "{value}");
        }
        assert!(Rules::parse(&"z".repeat(4097)).is_err());
        assert!(Rules::parse(&format!("file:{}", "?".repeat(256))).is_err());
        let many = (0..65).map(|n| format!("folder:{n}\n")).collect::<String>();
        assert!(Rules::parse(&many).is_err());
    }
}
