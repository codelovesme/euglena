//! Genes an application installs rather than writes.
//!
//! A gene is `.code` source whose handlers join the one program-wide table,
//! so there is no alias and no namespace — which is exactly why the things
//! worth testing here are the ones a reader cannot see: that the bytes match
//! what was published, that the pin lives in its own section of the lockfile
//! rather than among the modules, and that the generated entry links an
//! installed gene *before* the application's own.
//!
//! These run against a registry on disk, through `EUGLENA_GENE_RELEASE` —
//! which is also how a gene is tried before it is published. Nothing here
//! reaches the network.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_euglena")
}

fn tmp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("euglena_genes_{}_{}", std::process::id(), tag));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// A `cdlvsm-code` that satisfies the version check and does nothing else,
/// so `euglena run` reaches codegen and writes a real `main.code` without CI
/// needing an interpreter.
fn fake_code_on_path(dir: &Path) -> PathBuf {
    let bindir = dir.join("bin");
    fs::create_dir_all(&bindir).unwrap();
    let shim = bindir.join("cdlvsm-code");
    fs::write(
        &shim,
        "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then echo 'Code v9.9.9-fake'; fi\nexit 0\n",
    )
    .unwrap();
    let mut perms = fs::metadata(&shim).unwrap().permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&shim, perms).unwrap();
    // The shim first, and then the real PATH — `curl` is how a gene is
    // fetched, registry on disk or not.
    match std::env::var("PATH") {
        Ok(rest) => format!("{}:{rest}", bindir.display()).into(),
        Err(_) => bindir,
    }
}

/// The digest, computed by something other than the code under test — a test
/// that hashes with the same function it is checking proves nothing.
fn sha256_of(path: &Path) -> String {
    let out = Command::new("sha256sum")
        .arg(path)
        .output()
        .expect("sha256sum");
    String::from_utf8_lossy(&out.stdout)
        .split_whitespace()
        .next()
        .expect("sha256sum printed nothing")
        .to_string()
}

struct App {
    work: PathBuf,
    root: PathBuf,
    home: PathBuf,
    path: PathBuf,
    registry: PathBuf,
}

impl App {
    /// Scaffold an app with a registry of its own beside it.
    fn new(tag: &str) -> App {
        let work = tmp_dir(tag);
        let home = work.join("home");
        fs::create_dir_all(&home).unwrap();
        let path = fake_code_on_path(&work);
        let registry = work.join("registry");
        fs::create_dir_all(&registry).unwrap();

        let init = Command::new(bin())
            .args(["init", "demo"])
            .current_dir(&work)
            .env("HOME", &home)
            .status()
            .unwrap();
        assert!(init.success(), "euglena init failed");

        App {
            root: work.join("demo"),
            work,
            home,
            path,
            registry,
        }
    }

    /// Publish a gene: its source, and the metadata naming the digest.
    fn publish(&self, name: &str, version: &str, body: &str) {
        let asset = format!("{name}.gene.code");
        fs::write(self.registry.join(&asset), body).unwrap();
        let sum = sha256_of(&self.registry.join(&asset));
        fs::write(
            self.registry.join(format!("{name}.gene.json")),
            format!(
                "{{\"name\":\"{name}\",\"version\":\"{version}\",\
                  \"asset\":\"{asset}\",\"sha256\":\"{sum}\"}}\n"
            ),
        )
        .unwrap();
    }

    /// Rewrite a published gene's bytes behind its metadata's back.
    fn tamper_with_the_registry(&self, name: &str, body: &str) {
        fs::write(self.registry.join(format!("{name}.gene.code")), body).unwrap();
    }

    fn euglena(&self, args: &[&str]) -> (bool, String) {
        self.euglena_with(args, true)
    }

    /// Without the registry override: the default release on GitHub. Used
    /// only where the answer comes before anything is fetched.
    fn euglena_with(&self, args: &[&str], registry: bool) -> (bool, String) {
        let mut command = Command::new(bin());
        command
            .args(args)
            .current_dir(&self.root)
            .env("HOME", &self.home)
            .env("PATH", &self.path)
            .env_remove("EUGLENA_GENE_RELEASE");
        if registry {
            command.env(
                "EUGLENA_GENE_RELEASE",
                format!("file://{}", self.registry.display()),
            );
        }
        let out = command.output().unwrap();
        let combined = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        (out.status.success(), combined)
    }

    fn installed(&self, name: &str) -> PathBuf {
        self.root
            .join(".code")
            .join("genes")
            .join(format!("{name}.gene.code"))
    }

    fn lock(&self) -> serde_json::Value {
        let text = fs::read_to_string(self.root.join(".code").join("lock.json")).unwrap();
        serde_json::from_str(&text).unwrap()
    }

    fn manifest(&self) -> serde_json::Value {
        let text = fs::read_to_string(self.root.join("manifest.json")).unwrap();
        serde_json::from_str(&text).unwrap()
    }

    fn entry(&self) -> String {
        fs::read_to_string(self.root.join("main.code")).unwrap()
    }

    fn cleanup(self) {
        let _ = fs::remove_dir_all(&self.work);
    }
}

const PALETTE: &str = "Palette =>\n    return Colours { bg = \"#0d1117\" }\n";

/// The whole path, in one test because the parts are only interesting
/// together: declared, fetched, verified, pinned under `genes`, and linked
/// into the generated entry ahead of the application's own genes.
#[test]
fn a_gene_is_installed_pinned_and_linked_before_the_app_s_own() {
    let app = App::new("install");
    app.publish("palette", "9.9.9", PALETTE);

    let (ok, out) = app.euglena(&["install", "palette", "--gene"]);
    assert!(ok, "install --gene failed:\n{out}");

    // The bytes land beside the other genes, whatever the version.
    let installed = app.installed("palette");
    assert!(installed.is_file(), "not written to {installed:?}:\n{out}");
    assert_eq!(fs::read_to_string(&installed).unwrap(), PALETTE);

    // Installing by name also makes the manifest say so, so a fresh
    // checkout gets the same gene from `euglena install` alone.
    assert_eq!(app.manifest()["genes"][0], "palette");

    // The pin is in `genes`, not among the modules. They are different kinds
    // of thing — an artifact with an ABI against source that links into the
    // root — and the lockfile is where that stops being a matter of opinion.
    let lock = app.lock();
    let pinned = &lock["genes"]["palette"];
    assert_eq!(pinned["version"], "9.9.9");
    assert_eq!(pinned["asset"], "palette.gene.code");
    assert_eq!(pinned["sha256"], sha256_of(&installed));
    assert!(
        lock.get("modules").and_then(|m| m.get("palette")).is_none(),
        "a gene must not be pinned as a module:\n{lock:#}"
    );

    // And the entry links it first.
    let (ok, out) = app.euglena(&["run"]);
    assert!(ok, "run should regenerate the entry:\n{out}");
    let entry = app.entry();
    let gene_link = entry
        .find("link \".code/genes/palette.gene.code\"")
        .unwrap_or_else(|| panic!("the installed gene is not linked:\n{entry}"));
    let own_link = entry
        .find("link \"src/")
        .unwrap_or_else(|| panic!("the app's own genes are not linked:\n{entry}"));
    assert!(
        gene_link < own_link,
        "an installed gene should be linked before the app's own:\n{entry}"
    );

    // The pin is written into the body, not just the path — see below.
    assert!(
        entry.contains("| gene palette@9.9.9 sha256:"),
        "the entry should record the pin:\n{entry}"
    );

    app.cleanup();
}

/// A gene republished at the same version changes nothing about the *path*
/// the entry names, so without the pin in the body every application would
/// go on reporting "up to date" while compiling in bytes that had changed.
#[test]
fn a_gene_republished_at_the_same_version_makes_the_entry_stale() {
    let app = App::new("stale");
    app.publish("palette", "9.9.9", PALETTE);
    assert!(app.euglena(&["install", "palette", "--gene"]).0);
    assert!(app.euglena(&["run"]).0);

    let (ok, out) = app.euglena(&["doctor"]);
    assert!(ok, "doctor should pass after a run:\n{out}");
    assert!(out.contains("main.code: up to date"), "got:\n{out}");

    // Same name, same version, different bytes. Naming the gene refetches
    // it; a bare `euglena install` keeps whatever already verifies, which is
    // what a fresh checkout wants and not what this is testing.
    app.publish(
        "palette",
        "9.9.9",
        "Palette =>\n    return Colours { bg = \"#fff\" }\n",
    );
    let (ok, out) = app.euglena(&["install", "palette", "--gene"]);
    assert!(ok, "reinstall failed:\n{out}");

    let (_, out) = app.euglena(&["doctor"]);
    assert!(
        out.contains("main.code: STALE"),
        "a moved pin should make the entry stale:\n{out}"
    );
    app.cleanup();
}

/// A gene edited in place after it was installed is refused rather than
/// quietly compiled in. An installed file nobody wrote is the one place a
/// change is invisible.
#[test]
fn a_gene_edited_in_place_is_refused() {
    let app = App::new("tamper");
    app.publish("palette", "9.9.9", PALETTE);
    assert!(app.euglena(&["install", "palette", "--gene"]).0);
    assert!(app.euglena(&["run"]).0);
    fs::write(
        app.installed("palette"),
        "Palette =>\n    return Colours { bg = \"#ffffff\" }\n",
    )
    .unwrap();

    let (ok, out) = app.euglena(&["doctor"]);
    assert!(
        out.contains("does not match the sha256"),
        "a hand-edited gene should be refused:\n{out}"
    );
    assert!(
        !ok,
        "and doctor should fail rather than say everything checks out:\n{out}"
    );
    app.cleanup();
}

/// The registry serving bytes it did not publish a digest for is a refusal,
/// not a silent install.
#[test]
fn bytes_that_do_not_match_the_published_digest_are_refused() {
    let app = App::new("digest");
    app.publish("palette", "9.9.9", PALETTE);
    app.tamper_with_the_registry("palette", "Palette =>\n    return Something\n");

    let (ok, out) = app.euglena(&["install", "palette", "--gene"]);
    assert!(!ok, "a digest mismatch should fail:\n{out}");
    assert!(
        out.contains("does not match the sha256"),
        "and should say why:\n{out}"
    );
    assert!(
        !app.installed("palette").exists(),
        "nothing should be left behind"
    );
    app.cleanup();
}

/// Declared but never fetched is a message naming the fix, not a failure
/// inside `code` about a file that does not exist.
#[test]
fn a_declared_but_uninstalled_gene_names_the_fix() {
    let app = App::new("missing");
    app.publish("palette", "9.9.9", PALETTE);
    assert!(app.euglena(&["install", "palette", "--gene"]).0);
    assert!(app.euglena(&["run"]).0);
    fs::remove_dir_all(app.root.join(".code").join("genes")).unwrap();

    let (ok, out) = app.euglena(&["doctor"]);
    assert!(!ok, "doctor should fail:\n{out}");
    assert!(
        out.contains("palette") && out.contains("euglena install"),
        "should name the gene and the fix:\n{out}"
    );
    app.cleanup();
}

/// A gene takes no alias: its handlers link into the root, which is what
/// makes it a gene rather than an organelle. Asking for one is a mistake
/// about what is being installed, so it is said rather than ignored.
#[test]
fn a_gene_refuses_an_alias() {
    let app = App::new("alias");
    app.publish("palette", "9.9.9", PALETTE);

    let (ok, out) = app.euglena(&["install", "palette", "--gene", "--as", "p"]);
    assert!(!ok, "an alias on a gene should fail:\n{out}");
    assert!(out.contains("a gene has no alias"), "got:\n{out}");
    app.cleanup();
}

/// Undeclaring a gene takes its bytes and its pin with it: nothing else can
/// be holding onto it, since the manifest naming it is the only thing that
/// puts it in the build.
#[test]
fn uninstalling_a_gene_undeclares_unpins_and_removes_it() {
    let app = App::new("uninstall");
    app.publish("palette", "9.9.9", PALETTE);
    assert!(app.euglena(&["install", "palette", "--gene"]).0);
    assert!(app.euglena(&["run"]).0);

    let (ok, out) = app.euglena(&["uninstall", "palette"]);
    assert!(ok, "uninstall failed:\n{out}");
    assert_eq!(app.manifest()["genes"], serde_json::json!([]));
    assert!(app.lock()["genes"].get("palette").is_none(), "still pinned");
    assert!(!app
        .root
        .join(".code")
        .join("genes")
        .join("palette.gene.code")
        .exists());

    // And the entry stops linking it, rather than failing on a file that is gone.
    let (ok, out) = app.euglena(&["run"]);
    assert!(ok, "run after uninstall failed:\n{out}");
    assert!(
        !app.entry().contains("genes/palette"),
        "got:\n{}",
        app.entry()
    );
    app.cleanup();
}

/// A schema-1 description (ticket 155) installs exactly as a legacy one does,
/// and lands beside the bytes so what the gene needs can be read offline.
#[test]
fn a_described_gene_installs_and_keeps_its_description() {
    let app = App::new("described");
    let asset = app.registry.join("palette.gene.code");
    fs::write(&asset, PALETTE).unwrap();
    let sum = sha256_of(&asset);
    let description = format!(
        "{{\"schema\":1,\"id\":\"euglena/palette\",\"name\":\"palette\",\"title\":\"Palette\",\
          \"version\":\"9.9.9\",\"asset\":\"palette.gene.code\",\"sha256\":\"{sum}\",\
          \"bindings\":{{\"required\":[],\"dynamic\":[]}},\
          \"handlers\":[{{\"class\":\"Palette\",\"fields\":[]}}],\"future_field\":true}}"
    );
    fs::write(app.registry.join("palette.gene.json"), &description).unwrap();
    let (ok, out) = app.euglena(&["install", "palette", "--gene"]);
    assert!(ok, "install failed:\n{out}");
    assert_eq!(app.lock()["genes"]["palette"]["sha256"], sum);
    let kept = app.installed("palette").with_file_name("palette.gene.json");
    assert_eq!(fs::read_to_string(kept).unwrap(), description);
    app.cleanup();
}

/// A description this euglena cannot read — a newer schema, an instance's
/// field — is refused before anything is written, and the pin already there
/// stays exactly as it was.
#[test]
fn an_unreadable_description_leaves_the_existing_pin() {
    let app = App::new("unreadable");
    app.publish("palette", "9.9.9", PALETTE);
    let (ok, out) = app.euglena(&["install", "palette", "--gene"]);
    assert!(ok, "install failed:\n{out}");
    let before = app.lock();

    let asset = app.registry.join("palette.gene.code");
    fs::write(
        &asset,
        "Palette =>\n    return Colours { bg = \"#ffffff\" }\n",
    )
    .unwrap();
    let sum = sha256_of(&asset);
    for (entry, said) in [
        (
            format!("{{\"schema\":2,\"id\":\"euglena/palette\",\"name\":\"palette\",\"version\":\"10.0.0\",\"sha256\":\"{sum}\"}}"),
            "upgrade euglena",
        ),
        (
            format!("{{\"schema\":1,\"id\":\"euglena/palette\",\"name\":\"palette\",\"version\":\"10.0.0\",\"sha256\":\"{sum}\",\"owner\":\"someone\"}}"),
            "saved copy",
        ),
        ("{\"name\":\"palette\"}".to_string(), "names no sha256"),
    ] {
        fs::write(app.registry.join("palette.gene.json"), &entry).unwrap();
        let (ok, out) = app.euglena(&["install", "palette", "--gene"]);
        assert!(!ok, "a bad description was accepted: {entry}");
        assert!(out.contains(said), "expected '{said}' in:\n{out}");
        assert_eq!(app.lock(), before, "the pin moved for: {entry}");
        assert_eq!(
            fs::read_to_string(app.installed("palette")).unwrap(),
            PALETTE
        );
    }
    app.cleanup();
}

/// A fresh checkout has the lock but not the gene files (they are not
/// committed). A build fetches what the lock pins and goes on, rather than
/// stopping to ask for `euglena install`.
#[test]
fn a_build_fetches_a_pinned_gene_the_checkout_does_not_have() {
    let app = App::new("fresh");
    app.publish("palette", "9.9.9", PALETTE);
    assert!(app.euglena(&["install", "palette", "--gene"]).0);
    let pinned = app.lock()["genes"]["palette"].clone();
    fs::remove_dir_all(app.root.join(".code").join("genes")).unwrap();

    let (ok, out) = app.euglena(&["run"]);
    assert!(ok, "the build should fetch the pinned gene:\n{out}");
    assert!(
        out.contains("pinned but not installed"),
        "and say so:\n{out}"
    );
    assert!(app.installed("palette").is_file());
    assert_eq!(
        app.lock()["genes"]["palette"],
        pinned,
        "the pin should not move"
    );
    app.cleanup();
}

/// A bare install takes exactly what was pinned. Bytes republished at the
/// same version since are refused, with the way to take them on purpose.
#[test]
fn a_bare_install_refuses_bytes_republished_since_the_pin() {
    let app = App::new("republished");
    app.publish("palette", "9.9.9", PALETTE);
    assert!(app.euglena(&["install", "palette", "--gene"]).0);
    let pinned = app.lock()["genes"]["palette"].clone();
    fs::remove_dir_all(app.root.join(".code").join("genes")).unwrap();
    app.publish(
        "palette",
        "9.9.9",
        "Palette =>\n    return Colours { bg = \"#fff\" }\n",
    );

    let (ok, out) = app.euglena(&["install"]);
    assert!(
        !ok,
        "a republished gene should not be taken silently:\n{out}"
    );
    assert!(
        out.contains("euglena install palette"),
        "and should name the fix:\n{out}"
    );
    assert_eq!(
        app.lock()["genes"]["palette"],
        pinned,
        "the pin should not move"
    );

    let (ok, out) = app.euglena(&["install", "palette"]);
    assert!(ok, "naming the gene takes the new bytes:\n{out}");
    assert_ne!(app.lock()["genes"]["palette"]["sha256"], pinned["sha256"]);
    app.cleanup();
}

/// A lock pinning a gene newer than this euglena is refused before anything
/// is fetched, and the lock is left as it was — an older euglena once wrote
/// a 0.10.0 lock down to its own 0.9.0.
#[test]
fn a_pin_newer_than_this_euglena_is_refused_and_kept() {
    let app = App::new("newer");
    app.publish("palette", "9.9.9", PALETTE);
    assert!(app.euglena(&["install", "palette", "--gene"]).0);
    fs::remove_dir_all(app.root.join(".code").join("genes")).unwrap();
    let before = fs::read_to_string(app.root.join(".code").join("lock.json")).unwrap();

    for args in [&["install"][..], &["run"][..]] {
        let (ok, out) = app.euglena_with(args, false);
        assert!(!ok, "`euglena {}` should refuse:\n{out}", args.join(" "));
        assert!(
            out.contains("newer than this euglena") && out.contains("cdlvsm install euglena"),
            "and say why and what to do:\n{out}"
        );
        assert_eq!(
            fs::read_to_string(app.root.join(".code").join("lock.json")).unwrap(),
            before,
            "the lock should be left as it was"
        );
    }
    app.cleanup();
}

/// A gene links the genes it uses, which stand beside it. Installing it
/// installs them, and the entry links them too. One the application has its
/// own of is given to the gene in the stand-in's place.
#[test]
fn what_a_gene_links_is_installed_with_it() {
    let app = App::new("needs");
    app.publish("palette", "9.9.9", PALETTE);
    app.publish("post", "9.9.9", "Deliver =>\n    return Asked { id = 0 }\n");
    app.publish(
        "page",
        "9.9.9",
        "link \"palette.gene.code\" as palette_gene\nlink \"post.gene.code\" as post_gene\n",
    );
    let own = app.root.join("src/post.gene.code");
    fs::write(&own, "Deliver =>\n    return Asked { id = 7 }\n").unwrap();

    let (ok, out) = app.euglena(&["install", "page", "--gene"]);
    assert!(ok, "install failed:\n{out}");
    for name in ["page", "palette", "post"] {
        assert!(app.installed(name).is_file(), "no {name}:\n{out}");
        assert_eq!(app.lock()["genes"][name]["version"], "9.9.9");
    }
    // The manifest says what was asked for, not what came along.
    assert_eq!(app.manifest()["genes"], serde_json::json!(["page"]));

    let (ok, out) = app.euglena(&["run"]);
    assert!(ok, "run failed:\n{out}");
    let entry = app.entry();
    assert!(
        entry.contains("link \".code/genes/palette.gene.code\" as palette_gene\n"),
        "{entry}"
    );
    assert!(
        entry.contains(
            "link \"src/post.gene.code\" as post_gene\n\
             link \".code/genes/page.gene.code\" as page_gene\n    use post_gene for post_gene\n"
        ),
        "{entry}"
    );
    assert!(!entry.contains(".code/genes/post"), "{entry}");
    app.cleanup();
}

/// Every gene is linked by its file's name, so the application's own may not
/// have the name of a shared one it asked for: said before anything is built.
#[test]
fn an_own_gene_with_the_name_of_an_asked_for_one_is_refused() {
    let app = App::new("same-name");
    app.publish("palette", "9.9.9", PALETTE);
    assert!(app.euglena(&["install", "palette", "--gene"]).0);
    fs::write(app.root.join("src/palette.gene.code"), PALETTE).unwrap();

    let (ok, out) = app.euglena(&["run"]);
    assert!(!ok, "it ran:\n{out}");
    assert!(
        out.contains(".code/genes/palette.gene.code and src/palette.gene.code have the same name"),
        "{out}"
    );
    app.cleanup();
}

/// A pin moves to another version only when asked: `--upgrade`.
#[test]
fn only_upgrade_moves_a_gene_pin_to_another_version() {
    let app = App::new("upgrade");
    app.publish("palette", "9.9.9", PALETTE);
    assert!(app.euglena(&["install", "palette", "--gene"]).0);
    app.publish(
        "palette",
        "9.9.10",
        "Palette =>\n    return Colours { bg = \"#fff\" }\n",
    );

    let (ok, out) = app.euglena(&["install"]);
    assert!(ok, "a bare install keeps what verifies:\n{out}");
    assert_eq!(app.lock()["genes"]["palette"]["version"], "9.9.9");

    let (ok, out) = app.euglena(&["install", "--upgrade"]);
    assert!(ok, "--upgrade should move the pin:\n{out}");
    assert_eq!(app.lock()["genes"]["palette"]["version"], "9.9.10");
    assert!(app.installed("palette").is_file());
    app.cleanup();
}
