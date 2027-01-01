//! What the generated entry says under each gene's `link`.
//!
//! A gene links what it uses itself, organelles and other genes alike, so it
//! is read, checked and built alone. One file or module is one in the whole
//! program, whichever file links it, so mostly the entry has nothing to add:
//! the `mongodb` a gene calls `store` is the one the manifest configured.
//!
//! It has where the two are not the same: an organelle whose module the
//! manifest declares twice, one in its mock, one linked by a path, a gene
//! that comes with a stand-in of its own and finds the application's here.
//! There the entry says `use store for store` under the gene's link.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// A `link` at the top of a file.
pub struct Link {
    pub reference: String,
    pub name: String,
    /// `link new`: the file's own, which nobody gives it.
    pub new: bool,
}

/// What the entry itself links under a name.
pub struct Linked {
    /// See [`place`].
    pub place: String,
    /// Whether the entry has one of it, so that a gene's plain `link` is of
    /// this one.
    pub only: bool,
}

/// The top-level links of a `.code` text, in their order.
pub fn links_of(text: &str) -> Vec<Link> {
    text.lines().filter_map(link_of).collect()
}

fn link_of(line: &str) -> Option<Link> {
    let rest = line.strip_prefix("link ")?.trim_start();
    let (new, rest) = match rest.strip_prefix("new ") {
        Some(rest) => (true, rest.trim_start()),
        None => (false, rest),
    };
    let (reference, rest) = rest.strip_prefix('"')?.split_once('"')?;
    let name = rest.trim_start().strip_prefix("as ")?.split_whitespace();
    Some(Link {
        reference: reference.to_string(),
        name: name.into_iter().next()?.to_string(),
        new,
    })
}

/// What a reference written in `dir` is of: a module's name by the project it
/// is installed in, a file by where it stands.
pub fn place(dir: &Path, reference: &str) -> String {
    let named = !reference.contains(['/', '.']);
    if named && !dir.join(format!("{reference}.code")).is_file() {
        // The nearest `.code`, as the compiler looks for it: a gene that is
        // another project's, linked into `src/` on disk, has that one's modules.
        let dir = fs::canonicalize(dir).unwrap_or(dir.to_path_buf());
        let home = dir.ancestors().find(|dir| dir.join(".code").is_dir());
        return format!("{}:{reference}", home.unwrap_or(&dir).display());
    }
    let file = dir.join(reference);
    let file = if file.is_file() {
        file
    } else {
        dir.join(format!("{reference}.code"))
    };
    let file = fs::canonicalize(&file).unwrap_or(file);
    file.display().to_string()
}

/// The `link` lines of the genes at `paths` (relative to `root`), each with
/// what the entry has it use, after those it is given.
pub fn lines(
    root: &Path,
    paths: &[String],
    linked: &BTreeMap<String, Linked>,
) -> Result<Vec<String>, String> {
    let mut given = BTreeMap::new();
    let mut opens = BTreeMap::new();
    let of_place: BTreeMap<String, &str> = paths
        .iter()
        .map(|path| (place(root, path), path.as_str()))
        .collect();
    for path in paths {
        let file = root.join(path);
        // One that is not there is the compiler's to say, at this very line.
        let text = fs::read_to_string(&file).unwrap_or_default();
        given.insert(path.as_str(), gives(&file, &text, linked));
        let dir = file.parent().unwrap_or(root);
        let others: Vec<&str> = links_of(&text)
            .iter()
            .filter(|link| !link.new)
            .filter_map(|link| of_place.get(&place(dir, &link.reference)).copied())
            .collect();
        opens.insert(path.as_str(), others);
    }
    // What a file is given, and what those it links are, however far down:
    // linking it opens them all.
    let needs: BTreeMap<&str, Vec<String>> = paths
        .iter()
        .map(|path| {
            let mut open = vec![path.as_str()];
            let mut at = 0;
            while at < open.len() {
                for &other in &opens[open[at]] {
                    if !open.contains(&other) {
                        open.push(other);
                    }
                }
                at += 1;
            }
            let names = open.iter().flat_map(|path| given[path].clone());
            (path.as_str(), names.collect())
        })
        .collect();
    let mut done: Vec<&str> = Vec::new();
    let mut lines = Vec::new();
    // A gene given to another comes before all: whichever file first links the
    // other opens it, and by then what it is given has to be there.
    let giver = |path: &&String| {
        let name = crate::codegen::gene_alias(path);
        given.values().any(|names| names.contains(&name))
    };
    for path in paths.iter().filter(giver).chain(paths) {
        visit(path, paths, &needs, &mut Vec::new(), &mut done);
    }
    for path in done {
        lines.push(format!(
            "link \"{path}\" as {}",
            crate::codegen::gene_alias(path)
        ));
        for name in &given[path] {
            lines.push(format!("    use {name} for {name}"));
        }
    }
    Ok(lines)
}

/// The names of the gene at `file` that are to be the entry's.
fn gives(file: &Path, text: &str, linked: &BTreeMap<String, Linked>) -> Vec<String> {
    let file = fs::canonicalize(file).unwrap_or(file.to_path_buf());
    let dir = file.parent().unwrap_or(Path::new(""));
    links_of(text)
        .into_iter()
        .filter(|link| !link.new)
        .filter(|link| {
            linked
                .get(&link.name)
                .is_some_and(|ours| !ours.only || ours.place != place(dir, &link.reference))
        })
        .map(|link| link.name)
        .collect()
}

/// Puts `path` in `done`, after the genes it `needs`. Genes given to each
/// other in a circle come in the order they have: the compiler refuses them.
fn visit<'a>(
    path: &'a str,
    paths: &'a [String],
    needs: &BTreeMap<&str, Vec<String>>,
    above: &mut Vec<&'a str>,
    done: &mut Vec<&'a str>,
) {
    if done.contains(&path) || above.contains(&path) {
        return;
    }
    above.push(path);
    for name in &needs[path] {
        let giver = paths
            .iter()
            .find(|path| crate::codegen::gene_alias(path) == *name);
        if let Some(giver) = giver {
            visit(giver, paths, needs, above, done);
        }
    }
    above.pop();
    done.push(path);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root(tag: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!("euglena_links_{}_{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("src")).unwrap();
        fs::create_dir_all(root.join(".code/genes")).unwrap();
        root
    }

    fn entry(root: &Path, organelles: &[(&str, &str, bool)], paths: &[&str]) -> Vec<String> {
        let paths: Vec<String> = paths.iter().map(|p| p.to_string()).collect();
        let mut linked = BTreeMap::new();
        for (name, reference, only) in organelles {
            let (place, only) = (place(root, reference), *only);
            linked.insert(name.to_string(), Linked { place, only });
        }
        for path in &paths {
            let place = place(root, path);
            let name = crate::codegen::gene_alias(path);
            linked.insert(name, Linked { place, only: true });
        }
        lines(root, &paths, &linked).unwrap()
    }

    #[test]
    fn reads_the_links_of_a_file() {
        let links = links_of(
            "| link \"no\" as no\nlink \"json\" as json\nlink new \"fs\" as files | two\n    link x as y\n",
        );
        let found: Vec<_> = links
            .iter()
            .map(|l| (l.reference.as_str(), l.name.as_str(), l.new))
            .collect();
        assert_eq!(found, [("json", "json", false), ("fs", "files", true)]);
    }

    #[test]
    fn says_nothing_of_what_is_the_same_already() {
        let root = root("same");
        fs::write(
            root.join("src/a.gene.code"),
            "link \"mongodb\" as store\nlink \"b.gene.code\" as b_gene\n",
        )
        .unwrap();
        fs::write(root.join("src/b.gene.code"), "").unwrap();
        let lines = entry(
            &root,
            &[("store", "mongodb", true)],
            &["src/a.gene.code", "src/b.gene.code"],
        );
        assert_eq!(
            lines,
            [
                "link \"src/a.gene.code\" as a_gene",
                "link \"src/b.gene.code\" as b_gene"
            ]
        );
    }

    #[test]
    fn gives_a_module_that_is_there_twice_and_a_mock() {
        let root = root("twice");
        fs::write(
            root.join("src/a.gene.code"),
            "link \"localai\" as ai\nlink \"mongodb\" as store\nlink new \"timer\" as clock\n",
        )
        .unwrap();
        let lines = entry(
            &root,
            &[
                ("ai", "localai", false),
                ("ears", "localai", false),
                ("store", "mongodb_mock", true),
                ("clock", "timer", false),
            ],
            &["src/a.gene.code"],
        );
        assert_eq!(
            lines,
            [
                "link \"src/a.gene.code\" as a_gene",
                "    use ai for ai",
                "    use store for store"
            ]
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_gene_of_another_project_is_given_this_ones_modules() {
        let (root, other) = (root("ours"), root("theirs"));
        fs::write(
            other.join("src/a.gene.code"),
            "link \"mongodb\" as store\nlink \"env\" as env\n",
        )
        .unwrap();
        std::os::unix::fs::symlink(other.join("src/a.gene.code"), root.join("src/a.gene.code"))
            .unwrap();
        assert_eq!(
            entry(&root, &[("store", "mongodb", true)], &["src/a.gene.code"]),
            [
                "link \"src/a.gene.code\" as a_gene",
                "    use store for store"
            ]
        );
    }

    #[test]
    fn the_applications_gene_is_linked_above_who_is_given_it() {
        let root = root("stand_in");
        fs::write(
            root.join(".code/genes/outbox.gene.code"),
            "link \"outbox_sender.gene.code\" as outbox_sender_gene\n",
        )
        .unwrap();
        fs::write(root.join(".code/genes/outbox_sender.gene.code"), "").unwrap();
        fs::write(root.join("src/outbox_sender.gene.code"), "").unwrap();
        let lines = entry(
            &root,
            &[],
            &[
                "src/all.gene.code",
                ".code/genes/outbox.gene.code",
                "src/outbox_sender.gene.code",
            ],
        );
        assert_eq!(
            lines,
            [
                "link \"src/outbox_sender.gene.code\" as outbox_sender_gene",
                "link \"src/all.gene.code\" as all_gene",
                "link \".code/genes/outbox.gene.code\" as outbox_gene",
                "    use outbox_sender_gene for outbox_sender_gene"
            ]
        );
    }

    /// `steps` is given to `migrations` and links `versions`, which is given
    /// `versions_store`: that one has to be there before `steps` opens it.
    #[test]
    fn what_a_given_gene_opens_has_what_it_is_given() {
        let root = root("through");
        let gene = |path: &str, links: &[&str]| {
            let text: String = links
                .iter()
                .map(|link| {
                    let (_, name) = link.rsplit_once('/').unwrap_or(("", link));
                    format!("link \"{link}.gene.code\" as {name}_gene\n")
                })
                .collect();
            fs::write(root.join(format!("{path}.gene.code")), text).unwrap();
        };
        gene(".code/genes/migrations", &["steps"]);
        gene(".code/genes/steps", &[]);
        gene(".code/genes/versions", &["versions_store"]);
        gene(".code/genes/versions_store", &[]);
        gene("src/rules", &["../.code/genes/versions"]);
        gene("src/steps", &["rules"]);
        gene("src/versions_store", &["rules"]);
        let lines = entry(
            &root,
            &[],
            &[
                ".code/genes/migrations.gene.code",
                ".code/genes/versions.gene.code",
                "src/rules.gene.code",
                "src/steps.gene.code",
                "src/versions_store.gene.code",
            ],
        );
        assert_eq!(
            lines,
            [
                "link \"src/versions_store.gene.code\" as versions_store_gene",
                "link \"src/steps.gene.code\" as steps_gene",
                "link \".code/genes/migrations.gene.code\" as migrations_gene",
                "    use steps_gene for steps_gene",
                "link \".code/genes/versions.gene.code\" as versions_gene",
                "    use versions_store_gene for versions_store_gene",
                "link \"src/rules.gene.code\" as rules_gene"
            ]
        );
    }
}
